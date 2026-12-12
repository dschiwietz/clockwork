use crate::evaluate::evaluate::{evaluate_for, evaluate_nnue, evaluate_relative};
use crate::search::{
    config::SearchParams,
    order::MoveOrder,
    score::Score,
    thread::SearchThread,
    transposition::{TTEntry, TableEntryFlag},
};
use chess_core::types::{
    board::{self, board::Board},
    color::Color,
    moves::Move,
};
use std::{collections::btree_map::Entry, time::Instant};

pub struct QSearch<'a> {
    board: &'a mut Board,
    thread: &'a mut SearchThread,
    pub seldepth: usize,
}

impl<'a> QSearch<'a> {
    pub fn new(board: &'a mut Board, thread: &'a mut SearchThread) -> Self {
        return Self {
            board,
            thread,
            seldepth: 0,
        };
    }

    pub fn search(&mut self, mut params: SearchParams, ply: usize) -> Score {
        if let Some(score) = self.check_time_limit() {
            return score;
        }

        if ply > self.seldepth {
            self.seldepth = ply
        }

        self.thread.nodes += 1;

        let in_check = self.board.in_check();

        if !in_check {
            let evaluation = self.evaluate_nnue();
            if evaluation >= params.beta {
                return params.beta;
            }
            if evaluation > params.alpha {
                params.alpha = evaluation;
            }
        }
        let mut legal_moves = 0;

        let mut order = MoveOrder::qsearch(self.board, ply, &self.thread, in_check);
        while let Some(mv) = order.next() {
            let mut next = *self.thread.acc_stack.current();
            self.thread.evaluator.accumulator_move(&mut next, self.board, mv);
            if self.board.apply_move(&mv).is_ok() {
                self.thread.acc_stack.push(next);
                legal_moves += 1; // -> Check extension
                let score = -self.search(
                    SearchParams {
                        alpha: -params.beta,
                        beta: -params.alpha,
                        depth: 0,
                    },
                    ply + 1,
                );
                self.board.undo_move(&mv);
                self.thread.acc_stack.pop();

                if score >= params.beta {
                    return params.beta;
                }

                if score > params.alpha {
                    params.alpha = score;
                }
            }
        }

        if in_check && legal_moves == 0 { //-> Check extension
            return -Score::CHECKMATE + ply as i16;
        }
        params.alpha
    }

    #[inline(always)]
    fn evaluate(&mut self) -> Score {
        return evaluate_for(self.board);
    }

    #[inline(always)]
    fn evaluate_nnue(&mut self) -> Score {
        let acc = self.thread.acc_stack.current();
        return evaluate_nnue(self.board, &self.thread.evaluator, acc)
    }

    fn check_time_limit(&self) -> Option<Score> {
        if self.thread.nodes % 1024 == 0{
            if self.thread.is_over() {
                self.thread.set_terminator(true);
            }
        }

        self.thread.get_terminator().then_some(Score::INVALID)
    }
}
