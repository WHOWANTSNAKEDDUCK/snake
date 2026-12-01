use std::collections::HashSet;

use snake_evolution::core::{spawn_food, Board, Position, RandomSource, SeededRng};

struct FixedRng(u64);
impl RandomSource for FixedRng { fn next_u64(&mut self) -> u64 { self.0 } }

#[test]
fn food_uses_only_free_cells_on_nearly_full_board() {
    let board = Board::new(3, 2, &[Position::new(0, 0)]).unwrap();
    let occupied = HashSet::from([
        Position::new(1, 0), Position::new(2, 0),
        Position::new(0, 1), Position::new(1, 1),
    ]);
    let food = spawn_food(&board, &occupied, &mut FixedRng(99)).unwrap();
    assert_eq!(food.position, Position::new(2, 1));
}

#[test]
fn food_returns_none_when_no_cell_is_available() {
    let board = Board::new(2, 1, &[]).unwrap();
    let occupied = HashSet::from([Position::new(0, 0), Position::new(1, 0)]);
    assert!(spawn_food(&board, &occupied, &mut FixedRng(0)).is_none());
}

#[test]
fn seeded_food_generation_is_reproducible() {
    let board = Board::new(10, 8, &[Position::new(4, 4)]).unwrap();
    let occupied = HashSet::from([Position::new(1, 1), Position::new(2, 1)]);
    let mut first_rng = SeededRng::new(0xC0FFEE);
    let mut second_rng = SeededRng::new(0xC0FFEE);
    let first = spawn_food(&board, &occupied, &mut first_rng);
    let second = spawn_food(&board, &occupied, &mut second_rng);
    assert_eq!(first, second);
}

#[test]
fn board_reports_occupied_and_free_cells() {
    let board = Board::new(3, 2, &[Position::new(1, 0)]).unwrap();
    let occupied = HashSet::from([Position::new(2, 1)]);
    assert!(!board.is_free(Position::new(1, 0), &occupied));
    assert!(!board.is_free(Position::new(2, 1), &occupied));
    assert!(board.is_free(Position::new(0, 0), &occupied));
    assert!(!board.is_free(Position::new(-1, 0), &occupied));
}

