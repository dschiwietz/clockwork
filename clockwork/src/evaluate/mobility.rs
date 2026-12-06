use chess_core::types::{board::board::Board, color::Color};

pub fn mobility_eval(board: &mut Board, phase: i32) -> i32 {
    let mut score: i32 = 0;

    let original_color = board.state.color;

    board.state.color = Color::White;
    score += 2*board.generate_all_moves().len() as i32;

    board.state.color = Color::Black;
    score -= 2*board.generate_all_moves().len() as i32;
    
    board.state.color = original_color;
    score
}