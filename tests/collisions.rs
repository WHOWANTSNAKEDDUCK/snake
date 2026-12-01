use std::time::Duration;

use snake_evolution::{core::{GameConfig, GameEvent, GameState, InputCommand, Position}, Game};

#[test]
fn wall_collision_ends_the_session_and_emits_reason() {
    let config = GameConfig { width: 4, height: 5, initial_snake_length: 4, ..GameConfig::default() };
    let mut game = Game::new(config, 1).unwrap();
    game.handle_command(InputCommand::Start);
    game.advance(Duration::from_secs(1));
    assert_eq!(game.state(), GameState::GameOver);
    let events = game.drain_events();
    assert!(events.iter().any(|event| matches!(event,
        GameEvent::CollisionOccurred { position: Position { x: 4, y: 2 }, .. }
    )));
    assert!(events.iter().any(|event| matches!(event, GameEvent::GameOver { .. })));
}

#[test]
fn obstacle_configuration_is_validated_and_collision_is_a_game_over() {
    let config = GameConfig {
        width: 8,
        height: 6,
        initial_snake_length: 3,
        obstacles: vec![Position::new(5, 3)],
        ..GameConfig::default()
    };
    let mut game = Game::new(config, 12).unwrap();
    game.handle_command(InputCommand::Start);
    game.advance(Duration::from_secs(1));
    assert_eq!(game.state(), GameState::GameOver);
    assert!(game.drain_events().iter().any(|event| matches!(event,
        GameEvent::CollisionOccurred { kind: snake_evolution::core::CollisionKind::Obstacle, .. }
    )));
}

