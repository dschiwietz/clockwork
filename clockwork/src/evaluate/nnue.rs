use chess_core::types::{board::board::Board, color::{self, Color}, moves::{Move, MoveType}, piece::{self, Piece, PieceType}};

use crate::search::timecontrol::MAX_SEARCH_DEPTH;
const FILE_MAGIC: u32 = u32::from_le_bytes(*b"CWNN");
pub const MAX_WIDTH: usize = 2048;
pub const HIDDEN_SIZE: usize = 128;
pub const INPUT_SIZE: usize = 384*2;



#[derive(Debug)]
pub enum NNUEError { TooShort, BadMagic, BadVersion(u32), BadShape }

struct Reader<'a> { bytes: &'a [u8], pos: usize }

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], NNUEError> {
        let b = self.bytes.get(self.pos..self.pos + n).ok_or(NNUEError::TooShort)?;
        self.pos += n;
        Ok(b)
    }
    fn u32(&mut self) -> Result<u32, NNUEError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, NNUEError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i16s(&mut self, n: usize) -> Result<Vec<i16>, NNUEError> {
        Ok(self.take(2 * n)?.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect())
    }
    fn i32s(&mut self, n: usize) -> Result<Vec<i32>, NNUEError> {
        Ok(self.take(4 * n)?.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect())
    }
}


pub struct Dense{
    pub inputs: usize,
    pub outputs: usize,
    pub weights: Vec<i16>,
    pub bias: Vec<i32>,
}

#[derive(Clone, Copy)]
#[repr(C, align(64))]
pub struct Accumulator {
    pub white: [i16; HIDDEN_SIZE],
    pub black: [i16; HIDDEN_SIZE],
}

pub struct AccumulatorStack {
    pub stack: Vec<Accumulator>,
}

impl AccumulatorStack{

    pub fn new() -> Self{
        AccumulatorStack { stack: Vec::new() }
    }

    pub fn current(&self) -> &Accumulator{
        self.stack.last().unwrap()
    }

    pub fn pop(&mut self) -> Option<Accumulator> {
        self.stack.pop()
    }

    pub fn push(&mut self, acc: Accumulator) {
        self.stack.push(acc);
    }
}


pub struct NNUE {
    pub inputs: usize,
    pub hidden: usize,        // accumulator width for one perspective
    pub ft_weights: Vec<i16>,           // INPUT_SIZE * HIDDEN_SIZE
    pub ft_bias: [i16; HIDDEN_SIZE],
    pub hidden_layer: Dense,
    pub qa: i32,
    pub qb: i32,
    pub scale: i32,
}


impl Dense{
    pub fn forward(&self, x: &mut [i32], y: &mut [i32]){
        for o in 0..self.outputs {
            let row = &self.weights[o * self.inputs..(o + 1) * self.inputs];
            let dot: i32 = row.iter().zip(&x[..self.inputs]).map(|(&w, &v)| w as i32 * v).sum();
            y[o] = self.bias[o] + dot;
        }
    }
}

impl NNUE {
    pub fn from_bytes(bytes: &[u8]) -> Result<NNUE, NNUEError> {

        // header
        let mut r = Reader { bytes, pos: 0 };
        if r.u32()? != FILE_MAGIC { return Err(NNUEError::BadMagic); }
        let version = r.u32()?;
        if version != 1 { return Err(NNUEError::BadVersion(version)); }

        // layout definitions
        let inputs = r.u32()? as usize;
        let n = r.u32()? as usize;
        let sizes = (0..n).map(|_| r.u32().map(|s| s as usize)).collect::<Result<Vec<_>, _>>()?;
        if sizes.len() < 2 || *sizes.last().unwrap() != 1 { return Err(NNUEError::BadShape); }
        let (qa, qb, scale) = (r.i32()?, r.i32()?, r.i32()?);

        // input
        let hidden = sizes[0];
        if inputs != INPUT_SIZE || sizes != [HIDDEN_SIZE, 1] { return Err(NNUEError::BadShape); }
        let ft_weights = r.i16s(inputs * hidden)?;
        let ft_bias: [i16; HIDDEN_SIZE] = r.i16s(hidden)?.try_into().map_err(|_| NNUEError::BadShape)?;

        // hidden 
        let mut width = 2 * hidden; // both perspectives concatenated
        let outputs = sizes[1];
        let hidden_layer = Dense {
            inputs: width,
            outputs,
            weights: r.i16s(outputs * width)?,
            bias: r.i32s(outputs)?,
        };

        Ok(NNUE { inputs, hidden, ft_weights, ft_bias, hidden_layer, qa, qb, scale })
    }


    pub fn evaluate(&self, us: &[i16], them: &[i16]) -> i32 {
        
        // 2 fixed buffers that get swapped in place, one stores the last result, the other is storing the next result
        let mut a = [0i32; HIDDEN_SIZE*2];
        let mut b = [0i32; HIDDEN_SIZE*2];

        let h = self.hidden;
        for i in 0..h {
            a[i] = (us[i] as i32).clamp(0, self.qa);
            a[h + i] = (them[i] as i32).clamp(0, self.qa);
        }

        let (mut x, mut y) = (&mut a, &mut b);

        self.hidden_layer.forward(x, y);
        return y[0] * self.scale / (self.qa * self.qb); // undo quantization
    }

    fn feature(perspective: Color, piece_color: Color, piece: usize, sq: usize) -> usize {
        match perspective {
            Color::White => piece_color as usize * 384 + piece * 64 + sq,
            Color::Black => (1 - piece_color as usize) * 384 + piece * 64 + (sq ^ 56),
            _ => panic!(),
        }
    }

    fn add_feature(&self, acc: &mut [i16], idx: usize) {
        let row: &[i16; HIDDEN_SIZE] = self.ft_weights[idx * HIDDEN_SIZE..][..HIDDEN_SIZE].try_into().unwrap();
        for (a, &w) in acc.iter_mut().zip(row) {
            *a += w;
        }
    }

    fn sub_feature(&self, acc: &mut [i16], idx: usize) {
        let row: &[i16; HIDDEN_SIZE] = self.ft_weights[idx * HIDDEN_SIZE..][..HIDDEN_SIZE].try_into().unwrap();
        for (a, &w) in acc.iter_mut().zip(row) {
            *a -= w;
        }
    }

    pub fn accumulator_from_board(&self, board: &Board) -> Accumulator {
        let mut acc = Accumulator {
            white: self.ft_bias,
            black: self.ft_bias,
        };
        for piece in 0..6 {
            for color in [Color::White, Color::Black] {
                for sq in board.pieces[piece] & board.colors[color as usize] {
                    let sq = sq as usize;
                    self.add_feature(&mut acc.white, Self::feature(Color::White, color, piece, sq));
                    self.add_feature(&mut acc.black, Self::feature(Color::Black, color, piece, sq));
                }
            }
        }
        acc
    }

    fn update_feature(&self, acc: &mut Accumulator, color: Color, piece: usize, sq: usize, add: bool) {
        let white = Self::feature(Color::White, color, piece, sq);
        let black = Self::feature(Color::Black, color, piece, sq);
        if add {
            self.add_feature(&mut acc.white, white);
            self.add_feature(&mut acc.black, black);
        } else {
            self.sub_feature(&mut acc.white, white);
            self.sub_feature(&mut acc.black, black);
        }
    }

    pub fn accumulator_move(&self, acc: &mut Accumulator, board: &Board, mv: Move){
        let from = mv.from() as usize;
        let to = mv.to() as usize;
        let piece = board.get_piece_on_square(&mv.from_sq()).unwrap().piece_type() as usize;
        let us = board.state.color;
        let them = us.invert();

        let set_piece = if mv.is_promotion() {
            (mv.kind() as usize & 3) + 1
        }else{
            piece
        };

        self.update_feature(acc, us, piece, from, false);
        self.update_feature(acc, us, set_piece, to, true);

        if mv.is_en_passant() {
            let sq = if us == Color::White { to - 8 } else { to + 8 };
            self.update_feature(acc, them, PieceType::Pawn as usize, sq, false);
        } else if mv.is_capture() {
            let captured = board.get_piece_on_square(&mv.to_sq()).unwrap().piece_type() as usize;
            self.update_feature(acc, them, captured, to, false);
        }

        let rook = match mv.kind() {
            MoveType::KingCastle => Some((to + 1, to - 1)),
            MoveType::QueenCastle => Some((to - 2, to + 1)),
            _ => None,
        };
        if let Some((rook_from, rook_to)) = rook {
            self.update_feature(acc, us, PieceType::Rook as usize, rook_from, false);
            self.update_feature(acc, us, PieceType::Rook as usize, rook_to, true);
        }

        

    }
}