use std::sync::Arc;

use crate::evaluate::nnue::{Accumulator, NNUE};
use crate::search::score::Score;
use chess_core::types::board::board::Board;
use chess_core::types::color::Color;
use chess_core::types::piece::PieceType;
use super::data::*;

use super::material::material_eval;
use super::pst::evaluate_location;
use super::mobility::mobility_eval;

#[inline(always)]
pub fn game_phase(board: &Board) -> i32{
    let mut phase = 0i32;
    phase += board.pieces[PieceType::Knight as usize].count() as i32 * KNIGHT_PHASE_VALUE;
    phase += board.pieces[PieceType::Bishop as usize].count() as i32 * BISHOP_PHASE_VALUE;
    phase += board.pieces[PieceType::Rook as usize].count() as i32 * ROOK_PHASE_VALUE;
    phase += board.pieces[PieceType::Queen as usize].count() as i32 * QUEEN_PHASE_VALUE;
    phase = phase.clamp(0, PHASE_SCALE);
    phase
}

#[inline(always)]
pub fn color_eval(color: Color) -> i16{
    match color{
        Color::White => 12,
        Color::Black => -12,
        _ => panic!()
    }
}

#[inline(always)]
pub fn evaluate_relative(board: &mut Board) -> Score {
    let phase = game_phase(board);
    let mut score: i16 = 0;
    score += color_eval(board.state.color);
    score += evaluate_location(board, phase);
    //score += mobility_eval(board, phase);
    score += material_eval(board, phase);
    Score(score)
}

#[inline(always)]
pub fn evaluate_for(board: &mut Board) -> Score {
    match board.state.color {
        Color::White => evaluate_relative(board),
        Color::Black => -evaluate_relative(board),
        _ => panic!(),
    }
}

#[inline(always)]
pub fn evaluate_nnue(board: &mut Board, nnue: &Arc<NNUE>, acc: &Accumulator) -> Score {
    match board.state.color {
        Color::White => {
            Score(nnue.evaluate(&acc.white, &acc.black).clamp(-20000, 20000) as i16)
        },
        Color::Black => {
            Score(nnue.evaluate(&acc.black, &acc.white).clamp(-20000, 20000) as i16)
        },
        _ => panic!(),
    }
}

