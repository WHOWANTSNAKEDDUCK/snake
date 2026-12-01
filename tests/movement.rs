use std::time::Duration;

use snake_evolution::{core::{Direction, GameConfig, InputCommand, Position, Snake}, Game};

#[test]
fn snake_constructor_places_segments_behind_head() {
    let snake = Snake::new(Position::new(5, 4), 4, Direction::Right).unwrap();
    assert_eq!(snake.segments().iter().copied().collect::<Vec<_>>(), vec![
        Position::new(5, 4), Position::new(4, 4), Position::new(3, 4), Position::new(2, 4),
    ]);
}

#[test]
fn movement_supports_all_four_directions() {
    for (direction, expected) in [
        (Direction::Up, Position::new(0, -1)),
        (Direction::Down, Position::new(0, 1)),
        (Direction::Left, Position::new(-1, 0)),
        (Direction::Right, Position::new(1, 0)),
    ] {
        assert_eq!(Position::new(0, 0).stepped(direction), Some(expected));
    }
}

#[test]
fn rapid_turns_are_buffered_without_reversing() {
    let mut game = Game::new(GameConfig::default(), 4).unwrap();
    game.handle_command(InputCommand::Start);
    assert!(game.handle_command(InputCommand::ChangeDirection(Direction::Up)));
    assert!(game.handle_command(InputCommand::ChangeDirection(Direction::Left)));
    assert!(!game.handle_command(InputCommand::ChangeDirection(Direction::Right)));
    assert_eq!(game.queued_direction_count(), 2);
    game.advance(Duration::from_millis(150));
    assert_eq!(game.snapshot().direction, Direction::Up);
    game.advance(Duration::from_millis(150));
    assert_eq!(game.snapshot().direction, Direction::Left);
}

#[test]
fn direction_queue_respects_configured_capacity() {
    let config = GameConfig { max_direction_buffer: 1, ..GameConfig::default() };
    let mut game = Game::new(config, 7).unwrap();
    game.handle_command(InputCommand::Start);
    assert!(game.handle_command(InputCommand::ChangeDirection(Direction::Up)));
    assert!(!game.handle_command(InputCommand::ChangeDirection(Direction::Left)));
}

