use crate::api::uci::uci::UciCommand;
use crate::evaluate::evaluate::{evaluate_for, evaluate_nnue, evaluate_relative};
use crate::evaluate::nnue::{AccumulatorStack, NNUE};
use crate::search::absearch::ABSearch;
use crate::search::config::{EngineConfig, max_threads};
use crate::search::iterative::iterative_absearch;
use crate::search::perft::{self, start_perft};
use crate::search::thread::SearchThread;
use crate::search::timecontrol::TimeControl;
use crate::search::transposition::TranspositionTable;
use chess_core::types::board::board::Board;
use chess_core::types::board::parse::FenError;
use chess_core::types::moves::Move;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::thread;
use std::io::{self, Write};




pub struct Engine {
    pub board: Board,
    pub terminator: Arc<AtomicBool>,
    pub config: EngineConfig,
    pub cache: Arc<TranspositionTable>,
    pub search_thread_handles: Vec<Option<JoinHandle<()>>>,
    pub tt_age: u8,
    pub evaluator: Arc<NNUE>
}

impl Engine {
    pub fn new() -> Self {
        let config: EngineConfig = Default::default();
        let mut search_thread_handles = Vec::with_capacity(max_threads);
        for _ in 0..max_threads {
            search_thread_handles.push(None);
        }
        Engine {
            board: Board::start(),
            terminator: Default::default(),
            config: Default::default(),
            cache: Arc::new(TranspositionTable::new(config.tt_size_mb)),
            search_thread_handles: search_thread_handles,
            tt_age: 0u8,
            evaluator: Arc::new(NNUE::from_bytes(include_bytes!("../../networks/nnue_128.bin")).expect("Invalid network"))
        }
    }

    pub fn set_position(&mut self, fen: String, moves: Vec<String>) -> Result<(), FenError> {
        self.board = Board::from_fen(&fen)?;
        for mv in moves {
            let _mv = Move::from_lan(&self.board, &mv);
            self.board.apply_move(&_mv);
        }
        //self.cache.clear();
        Ok(())
    }

    pub fn set_terminator(&mut self, set: bool) {
        self.terminator.store(set, Ordering::Relaxed);
    }

    pub fn reset(&mut self) {
        self.cache.clear();
        self.board = Board::start();
        self.set_terminator(false);
    }

    pub fn go(&mut self, time_control: TimeControl) {
        self.terminator.store(false, Ordering::Relaxed);
        self.tt_age = self.tt_age.wrapping_add(1);

        let tc = time_control.clone();
        let mut acc_stack = AccumulatorStack::new();
        acc_stack.push(self.evaluator.accumulator_from_board(&self.board));
        let mut thread = SearchThread::new(tc, self.cache.clone(), self.terminator.clone(), true, self.tt_age, acc_stack, self.evaluator.clone());
        let mut board = self.board.clone();
        let handle = thread::spawn(move || {iterative_absearch(board, thread);});
        self.search_thread_handles[0] = Some(handle);

        for n in 1..(self.config.threads) {
            let tc = time_control.clone();
            let mut acc_stack = AccumulatorStack::new();
            acc_stack.push(self.evaluator.accumulator_from_board(&self.board));
            let mut thread = SearchThread::new(tc, self.cache.clone(), self.terminator.clone(), false, self.tt_age, acc_stack, self.evaluator.clone());
            let mut board = self.board.clone();
            let handle = thread::spawn(move || {iterative_absearch(board, thread);});
            self.search_thread_handles[n] = Some(handle);
        }
    }

    pub fn perft(&mut self, depth: u8) {
        let mut board = self.board.clone();
        let handle = thread::spawn(move || {
            start_perft(&mut board, depth);
        });
        self.search_thread_handles[0] = Some(handle);
    }

    pub fn eval(&mut self) {
        let acc = self.evaluator.accumulator_from_board(&self.board);
        println!("{}", evaluate_nnue(&mut self.board, &self.evaluator, &acc).0)
    }

    pub fn execute(&mut self, command: UciCommand) {
        match command {
            UciCommand::UciNewGame => self.reset(),
            UciCommand::Handshake => uci_handshake(),
            UciCommand::IsReady => {
                for h in &mut self.search_thread_handles{
                    if let Some(handle) = h.take() {
                        handle.join().unwrap();
                    }
                }
                
                io::stdout().flush().unwrap();
                println!("readyok")
            },
            UciCommand::Position { fen, moves } => {
                match self.set_position(fen, moves) {
                Err(_) => println!("Failed to parse position"),
                Ok(_) => (),
            }},
            UciCommand::Quit => self.set_terminator(true),
            UciCommand::Stop => self.set_terminator(true),
            UciCommand::SetOption { name, value } => {
                if let Some(val) = value {
                    match name.as_str() {
                        "Hash" => {
                            if let Ok(mb) = val.parse::<usize>() {
                                self.config.tt_size_mb = mb;
                                self.cache = Arc::new(TranspositionTable::new(mb));
                            }
                        }
                        "Threads" => {
                            if let Ok(threads) = val.parse::<usize>() {
                                self.config.threads = threads;
                            }
                        }
                        _ => {}
                    }
                }
            }
            UciCommand::Hash => (),
            UciCommand::Go { time_control } => {
                self.go(time_control);
            }
            UciCommand::Eval => self.eval(),
            UciCommand::Perft { depth } => {
                self.perft(depth);
            }
            UciCommand::Print => {
                println!("{}", self.board);
            }
        }
    }
}

fn uci_handshake() {
    println!("id name Clockwork {}", env!("CARGO_PKG_VERSION"));
    println!("id author Dominik Schiwietz");
    println!("option name Threads type spin default 1 min 1 max {}", max_threads);
    println!("option name Hash type spin default 16 min 1 max 1024");
    println!("uciok");
}
