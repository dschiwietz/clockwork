use std::{
    iter::Inspect,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use chess_core::types::{board::board::Board, moves::Move};

use crate::{evaluate::nnue::{AccumulatorStack, NNUE}, search::{
    heuristics::Heuristics, score::Score, timecontrol::TimeControl, transposition::{TTEntry, TranspositionTable}, variation::Variation
}};

pub struct SearchThread {
    pub tc: TimeControl,
    pub terminator: Arc<AtomicBool>,
    pub tt: Arc<TranspositionTable>,
    pub tt_age: u8,
    pub start_time: Instant,
    pub nodes: u64,
    pub current_depth: usize,
    pub seldepth: usize,
    pub heuristics: Heuristics,
    pub main: bool,
    pub acc_stack: AccumulatorStack,
    pub evaluator: Arc<NNUE>
}

impl SearchThread {
    pub fn new(
        tc: TimeControl,
        tt: Arc<TranspositionTable>,
        terminator: Arc<AtomicBool>,
        main: bool,
        tt_age: u8,
        acc_stack: AccumulatorStack,
        evaluator: Arc<NNUE>
    ) -> Self {
        return Self {
            tc,
            terminator,
            tt,
            tt_age,
            start_time: Instant::now(),
            nodes: 0,
            current_depth: 0,
            seldepth: 0,
            heuristics: Heuristics::new(),
            main,
            acc_stack,
            evaluator
        };
    }

    pub fn get_terminator(&self) -> bool {
        self.terminator.load(Ordering::Relaxed)
    }

    pub fn set_terminator(&self, val: bool) {
        self.terminator.store(val, Ordering::Relaxed)
    }

    pub fn is_over(&self) -> bool {
        self.tc
            .is_over(self.current_depth, self.start_time.elapsed())
            || self.terminator.load(Ordering::Relaxed)
    }

    pub fn no_new_iteration(&self) -> bool {
        self.tc
            .no_new_iteration(self.current_depth, self.start_time.elapsed())
    }

    pub fn get_pv(&self, board: &mut Board, depth: usize, variation: &mut Variation) {
        if depth == 0 {
            return;
        }

        // Recursively fill the vector by going through the chain of moves in the TT
        if let Some(entry) = self.get_pv_entry(board) {
            let mv = entry.best_move;
            variation.push_last(mv);
            board.apply_move(&mv).unwrap();
            if !board.check_draw_wo_stalemate(){
                self.get_pv(board, depth - 1, variation);
            }
            board.undo_move(&mv);
        }
    }

    pub fn get_pv_entry(&self, board: &Board) -> Option<TTEntry> {
        let entry = self.tt.probe(board.state.hash, 0);
        entry
    }
}
