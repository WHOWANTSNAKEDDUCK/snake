use std::time::Duration;

use snake_evolution::{core::{GameConfig, GameEvent, GameState, InputCommand, Position}, Game};

#[test]
fn pause_resume_and_restart_reset_session_data() {
    let mut game = Game::new(GameConfig::default(), 44).unwrap();
    let initial_snapshot = game.snapshot();
    assert_eq!(game.state(), GameState::Ready);
    assert!(game.handle_command(InputCommand::Start));
    game.advance(Duration::from_secs(1));
    let steps_before_pause = game.stats().logical_steps;
    assert!(game.handle_command(InputCommand::TogglePause));
    assert_eq!(game.advance(Duration::from_secs(5)), 0);
    assert_eq!(game.stats().logical_steps, steps_before_pause);
    let paused_snapshot = game.snapshot();
    assert_eq!(paused_snapshot.previous_snake_segments, paused_snapshot.snake_segments);
    assert!(game.handle_command(InputCommand::TogglePause));
    game.advance(Duration::from_millis(150));
    assert!(game.stats().logical_steps > steps_before_pause);

    assert!(game.handle_command(InputCommand::Restart));
    assert_eq!(game.state(), GameState::Ready);
    assert_eq!(game.stats().score, 0);
    assert_eq!(game.stats().food_eaten, 0);
    assert_eq!(game.stats().logical_steps, 0);
    assert_eq!(game.stats().active_time, Duration::ZERO);
    assert_eq!(game.snapshot().snake_segments, initial_snapshot.snake_segments);
    assert_eq!(game.snapshot().direction, initial_snapshot.direction);
    assert_eq!(game.snapshot().food, initial_snapshot.food);
    let events = game.drain_events();
    assert!(events.iter().any(|event| matches!(event, GameEvent::GamePaused)));
    assert!(events.iter().any(|event| matches!(event, GameEvent::GameResumed)));
    assert!(events.iter().any(|event| matches!(event, GameEvent::GameRestarted)));
}

#[test]
fn invalid_configuration_is_rejected() {
    let config = GameConfig { width: 3, initial_snake_length: 4, ..GameConfig::default() };
    assert!(Game::new(config, 0).is_err());
    let config = GameConfig { speed_cells_per_second: f64::NAN, ..GameConfig::default() };
    assert!(Game::new(config, 0).is_err());
    let config = GameConfig { obstacles: vec![Position::new(16, 10)], ..GameConfig::default() };
    assert!(Game::new(config, 0).is_err());
    let config = GameConfig {
        width: 6,
        height: 1,
        initial_snake_length: 4,
        obstacles: vec![Position::new(0, 0), Position::new(5, 0)],
        ..GameConfig::default()
    };
    assert!(Game::new(config, 0).is_err());
}

#[test]
fn update_results_do_not_depend_on_render_frame_partitioning() {
    let config = GameConfig { width: 80, height: 20, speed_cells_per_second: 5.0, ..GameConfig::default() };
    let mut fine = Game::new(config.clone(), 5).unwrap();
    let mut coarse = Game::new(config, 5).unwrap();
    fine.handle_command(InputCommand::Start);
    coarse.handle_command(InputCommand::Start);
    for _ in 0..100 { fine.advance(Duration::from_millis(10)); }
    for _ in 0..20 { coarse.advance(Duration::from_millis(50)); }
    assert_eq!(fine.snapshot().snake_segments, coarse.snapshot().snake_segments);
    assert_eq!(fine.stats().logical_steps, coarse.stats().logical_steps);
    assert_eq!(fine.stats().active_time, coarse.stats().active_time);
}

