use std::time::Duration;

use arena_core::{
    training_scenario, Arena, ArenaConfig, ArenaError, BotAction, DeathReason, Direction,
    GameEvent, MatchEndReason, MatchState, Position, SnakeConfig, SnakeId, SnakeStatus,
    TrainingObjective, TrainingScenarioKind,
};

fn straight(name: &str, x: i32, y: i32, length: usize, direction: Direction) -> SnakeConfig {
    SnakeConfig::straight(name, Position::new(x, y), length, direction).unwrap()
}

fn no_food_config() -> ArenaConfig {
    ArenaConfig {
        food_count: 0,
        auto_spawn_food: false,
        ..ArenaConfig::default()
    }
}

fn start(config: ArenaConfig, seed: u64) -> Arena {
    let mut arena = Arena::new(config, seed).unwrap();
    arena.start().unwrap();
    arena
}

fn action(id: u32, direction: Direction) -> BotAction {
    BotAction {
        snake_id: SnakeId(id),
        direction,
    }
}

#[test]
fn bot_failure_is_applied_as_one_deterministic_step() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("failed", 4, 4, 3, Direction::Right),
            straight("native", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 901);
    let report = arena
        .step_with_disqualified(&[action(2, Direction::Down)], &[SnakeId(1)])
        .unwrap();
    let snapshot = arena.snapshot();
    assert_eq!(report.died, vec![SnakeId(1)]);
    assert_eq!(report.moved, vec![SnakeId(2)]);
    assert!(matches!(
        &snapshot.snakes[0].status,
        SnakeStatus::Dead(DeathReason::BotFailure)
    ));
    assert_eq!(snapshot.snakes[1].head, Position::new(12, 9));
    assert_eq!(snapshot.logical_step, 1);
}

#[test]
fn invalid_disqualification_is_rejected_before_arena_mutation() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("first", 4, 4, 3, Direction::Right),
            straight("second", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 902);
    let before = arena.snapshot();
    assert_eq!(
        arena.step_with_disqualified(&[], &[SnakeId(1), SnakeId(1)]),
        Err(ArenaError::DuplicateDisqualification(SnakeId(1))),
    );
    assert_eq!(arena.snapshot(), before);
}

#[test]
fn one_failed_decision_does_not_skip_other_callbacks_in_the_same_tick() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("failed", 4, 4, 3, Direction::Right),
            straight("continues", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 903);
    let mut observed = Vec::new();
    let steps = arena.advance_with_outcomes(Duration::from_millis(100), |id, observation| {
        observed.push((id, observation.logical_step));
        if id == SnakeId(1) {
            Err("bot failed")
        } else {
            Ok(Direction::Down)
        }
    });
    assert_eq!(steps, 1);
    assert_eq!(observed, vec![(SnakeId(1), 0), (SnakeId(2), 0)]);
    let snapshot = arena.snapshot();
    assert!(matches!(
        &snapshot.snakes[0].status,
        SnakeStatus::Dead(DeathReason::BotFailure)
    ));
    assert_eq!(snapshot.snakes[1].head, Position::new(12, 9));
}

#[test]
fn empty_single_and_multi_snake_arenas_are_supported() {
    let mut arena = Arena::new(no_food_config(), 1).unwrap();
    assert!(arena.snakes().is_empty());
    let first = arena
        .add_snake(straight("one", 4, 4, 3, Direction::Right))
        .unwrap();
    let second = arena
        .add_snake(straight("two", 12, 9, 3, Direction::Left))
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(arena.snakes().len(), 2);
    assert!(arena.start().is_ok());
}

#[test]
fn configured_ids_are_unique_and_start_positions_are_validated() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 4, 4, 3, Direction::Right),
            straight("beta", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let arena = Arena::new(config, 2).unwrap();
    assert_eq!(arena.snakes()[0].id(), SnakeId(1));
    assert_eq!(arena.snakes()[1].id(), SnakeId(2));

    let overlapping = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 5, 5, 3, Direction::Right),
            straight("beta", 4, 5, 2, Direction::Up),
        ],
        ..no_food_config()
    };
    assert!(Arena::new(overlapping, 2).is_err());
}

#[test]
fn all_snakes_move_once_from_the_same_pre_step_state() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 4, 4, 3, Direction::Right),
            straight("beta", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 3);
    let report = arena
        .step(&[action(1, Direction::Up), action(2, Direction::Down)])
        .unwrap();
    let snapshot = arena.snapshot();
    assert_eq!(report.moved, vec![SnakeId(1), SnakeId(2)]);
    assert_eq!(snapshot.snakes[0].head, Position::new(4, 3));
    assert_eq!(snapshot.snakes[1].head, Position::new(12, 9));
    assert_eq!(snapshot.logical_step, 1);
}

#[test]
fn command_order_does_not_change_the_result() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 4, 4, 3, Direction::Right),
            straight("beta", 12, 8, 3, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut first = start(config.clone(), 4);
    let mut second = start(config, 4);
    first
        .step(&[action(1, Direction::Up), action(2, Direction::Down)])
        .unwrap();
    second
        .step(&[action(2, Direction::Down), action(1, Direction::Up)])
        .unwrap();
    assert_eq!(first.snapshot(), second.snapshot());
}

#[test]
fn result_does_not_depend_on_snake_storage_order() {
    let alpha = straight("alpha", 4, 4, 3, Direction::Right);
    let beta = straight("beta", 12, 8, 3, Direction::Left);
    let mut first = start(
        ArenaConfig {
            starting_snakes: vec![alpha.clone(), beta.clone()],
            ..no_food_config()
        },
        5,
    );
    let mut second = start(
        ArenaConfig {
            starting_snakes: vec![beta, alpha],
            ..no_food_config()
        },
        5,
    );
    first
        .step(&[action(1, Direction::Up), action(2, Direction::Down)])
        .unwrap();
    second
        .step(&[action(1, Direction::Down), action(2, Direction::Up)])
        .unwrap();
    let canonical = |arena: &Arena| {
        let mut snakes: Vec<_> = arena
            .snapshot()
            .snakes
            .into_iter()
            .map(|snake| (snake.name, snake.segments, snake.score, snake.status))
            .collect();
        snakes.sort_by(|left, right| left.0.cmp(&right.0));
        snakes
    };
    assert_eq!(canonical(&first), canonical(&second));
}

#[test]
fn duplicate_unknown_and_inactive_actions_are_rejected_without_partial_step() {
    let config = ArenaConfig {
        starting_snakes: vec![straight("alpha", 4, 4, 3, Direction::Right)],
        ..no_food_config()
    };
    let mut arena = start(config, 6);
    let before = arena.snapshot();
    assert_eq!(
        arena.step(&[action(1, Direction::Up), action(1, Direction::Down)]),
        Err(ArenaError::DuplicateAction(SnakeId(1)))
    );
    assert_eq!(
        arena.step(&[action(99, Direction::Up)]),
        Err(ArenaError::UnknownSnake(SnakeId(99)))
    );
    assert_eq!(arena.snapshot(), before);
}

#[test]
fn action_for_a_snake_eliminated_on_the_previous_step_is_rejected() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("edge", 0, 0, 1, Direction::Right),
            straight("second", 10, 10, 1, Direction::Right),
            straight("third", 10, 15, 1, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 83);
    arena.step(&[action(1, Direction::Up)]).unwrap();
    assert_eq!(arena.state(), MatchState::Running);
    assert_eq!(
        arena.step(&[action(1, Direction::Right)]),
        Err(ArenaError::InactiveSnake(SnakeId(1)))
    );
}

#[test]
fn forbidden_reverse_and_missing_action_continue_current_direction() {
    let config = ArenaConfig {
        starting_snakes: vec![straight("alpha", 6, 5, 3, Direction::Right)],
        ..no_food_config()
    };
    let mut arena = start(config, 7);
    arena.step(&[action(1, Direction::Left)]).unwrap();
    assert_eq!(arena.snapshot().snakes[0].direction, Direction::Right);
    arena.step(&[]).unwrap();
    assert_eq!(arena.snapshot().snakes[0].head, Position::new(8, 5));
}

#[test]
fn collision_with_another_snakes_non_vacating_body_kills_the_mover() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("mover", 4, 4, 2, Direction::Up),
            straight("blocker", 5, 6, 4, Direction::Down),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 8);
    arena.step(&[action(1, Direction::Right)]).unwrap();
    let snapshot = arena.snapshot();
    let mover = &snapshot.snakes[0];
    assert!(matches!(
        &mover.status,
        SnakeStatus::Dead(DeathReason::SnakeBody {
            owner: SnakeId(2),
            ..
        })
    ));
    assert_eq!(arena.snapshot().survivors, 1);
}

#[test]
fn collision_with_own_body_and_obstacle_records_the_reason() {
    let loop_snake = SnakeConfig {
        name: "self-collider".to_owned(),
        segments: vec![
            Position::new(3, 3),
            Position::new(3, 2),
            Position::new(2, 2),
            Position::new(2, 3),
            Position::new(2, 4),
        ],
        direction: Direction::Down,
    };
    let mut self_arena = start(
        ArenaConfig {
            starting_snakes: vec![loop_snake],
            ..no_food_config()
        },
        81,
    );
    self_arena.step(&[action(1, Direction::Left)]).unwrap();
    assert!(matches!(
        &self_arena.snapshot().snakes[0].status,
        SnakeStatus::Dead(DeathReason::OwnBody { .. })
    ));

    let obstacle_config = ArenaConfig {
        obstacles: vec![Position::new(5, 4)],
        starting_snakes: vec![straight("obstacle", 4, 4, 2, Direction::Up)],
        ..no_food_config()
    };
    let mut obstacle_arena = start(obstacle_config, 82);
    obstacle_arena.step(&[action(1, Direction::Right)]).unwrap();
    assert!(matches!(
        &obstacle_arena.snapshot().snakes[0].status,
        SnakeStatus::Dead(DeathReason::Obstacle { .. })
    ));
}

fn two_head_config(long_first: bool) -> ArenaConfig {
    let first_len = if long_first { 3 } else { 2 };
    ArenaConfig {
        starting_snakes: vec![
            straight("west", 4, 5, first_len, Direction::Up),
            straight("north", 5, 4, 2, Direction::Right),
        ],
        ..no_food_config()
    }
}

#[test]
fn equal_length_head_collision_eliminates_both_snakes() {
    let mut arena = start(two_head_config(false), 9);
    arena
        .step(&[action(1, Direction::Right), action(2, Direction::Down)])
        .unwrap();
    assert_eq!(arena.snapshot().survivors, 0);
    assert!(arena.snapshot().snakes.iter().all(|snake| matches!(
        &snake.status,
        SnakeStatus::Dead(DeathReason::HeadCollision { .. })
    )));
    assert_eq!(
        arena.result().unwrap().reason,
        MatchEndReason::AllEliminated
    );
    assert_eq!(arena.result().unwrap().winner, None);
}

#[test]
fn unique_longest_snake_wins_a_head_collision_using_pre_step_lengths() {
    let mut arena = start(two_head_config(true), 10);
    arena
        .step(&[action(1, Direction::Right), action(2, Direction::Down)])
        .unwrap();
    let snapshot = arena.snapshot();
    assert!(matches!(&snapshot.snakes[0].status, SnakeStatus::Alive));
    assert!(matches!(
        &snapshot.snakes[1].status,
        SnakeStatus::Dead(DeathReason::HeadCollision { .. })
    ));
    assert_eq!(snapshot.snakes[0].length, 3);
    assert_eq!(arena.result().unwrap().winner, Some(SnakeId(1)));
}

#[test]
fn three_equal_heads_all_die_in_the_same_collision_group() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("west", 4, 5, 2, Direction::Up),
            straight("north", 5, 4, 2, Direction::Right),
            straight("east", 6, 5, 2, Direction::Down),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 11);
    arena
        .step(&[
            action(1, Direction::Right),
            action(2, Direction::Down),
            action(3, Direction::Left),
        ])
        .unwrap();
    assert_eq!(arena.snapshot().survivors, 0);
    assert!(arena.snapshot().snakes.iter().all(|snake| matches!(
        &snake.status,
        SnakeStatus::Dead(DeathReason::HeadCollision { .. })
    )));
}

#[test]
fn head_swap_eliminates_both_snakes() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("left", 4, 4, 2, Direction::Up),
            straight("right", 5, 4, 2, Direction::Down),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 12);
    arena
        .step(&[action(1, Direction::Right), action(2, Direction::Left)])
        .unwrap();
    assert!(arena.snapshot().snakes.iter().all(|snake| matches!(
        &snake.status,
        SnakeStatus::Dead(DeathReason::HeadSwap { .. })
    )));
}

#[test]
fn moving_into_a_tail_that_vacates_this_step_is_allowed() {
    let wrapped = SnakeConfig {
        name: "loop".to_owned(),
        segments: vec![
            Position::new(2, 2),
            Position::new(1, 2),
            Position::new(1, 1),
            Position::new(2, 1),
            Position::new(3, 1),
            Position::new(3, 2),
        ],
        direction: Direction::Right,
    };
    let config = ArenaConfig {
        starting_snakes: vec![wrapped],
        ..no_food_config()
    };
    let mut arena = start(config, 13);
    arena.step(&[]).unwrap();
    let snapshot = arena.snapshot();
    let snake = &snapshot.snakes[0];
    assert_eq!(snake.head, Position::new(3, 2));
    assert!(matches!(&snake.status, SnakeStatus::Alive));
    assert_eq!(snake.length, 6);
}

#[test]
fn two_snakes_can_eat_different_food_in_one_logical_step() {
    let config = ArenaConfig {
        initial_food: vec![Position::new(5, 4), Position::new(11, 8)],
        starting_snakes: vec![
            straight("alpha", 4, 4, 2, Direction::Right),
            straight("beta", 12, 8, 2, Direction::Left),
        ],
        food_count: 2,
        ..no_food_config()
    };
    let mut arena = start(config, 14);
    let report = arena.step(&[]).unwrap();
    let snapshot = arena.snapshot();
    assert_eq!(report.ate_food, vec![SnakeId(1), SnakeId(2)]);
    assert!(snapshot
        .snakes
        .iter()
        .all(|snake| snake.score == 10 && snake.length == 3 && snake.food_eaten == 1));
    assert!(snapshot.food.is_empty());
}

#[test]
fn automatic_food_refill_restores_the_configured_count_after_consumption() {
    let config = ArenaConfig {
        initial_food: vec![Position::new(5, 4)],
        starting_snakes: vec![straight("alpha", 4, 4, 2, Direction::Right)],
        food_count: 2,
        auto_spawn_food: true,
        ..ArenaConfig::default()
    };
    let mut arena = start(config, 84);
    arena.step(&[]).unwrap();
    assert_eq!(arena.snakes()[0].score(), 10);
    assert_eq!(arena.food().len(), 2);
}

#[test]
fn a_snake_that_dies_while_contending_for_food_gets_no_points_or_growth() {
    let config = ArenaConfig {
        initial_food: vec![Position::new(5, 5)],
        starting_snakes: vec![
            straight("long", 4, 5, 3, Direction::Up),
            straight("short", 5, 4, 2, Direction::Right),
        ],
        food_count: 1,
        ..no_food_config()
    };
    let mut arena = start(config, 15);
    arena
        .step(&[action(1, Direction::Right), action(2, Direction::Down)])
        .unwrap();
    let snapshot = arena.snapshot();
    assert_eq!(snapshot.snakes[0].score, 10);
    assert_eq!(snapshot.snakes[0].length, 4);
    assert_eq!(snapshot.snakes[1].score, 0);
    assert_eq!(snapshot.snakes[1].length, 2);
    assert!(matches!(&snapshot.snakes[1].status, SnakeStatus::Dead(_)));
}

#[test]
fn food_generation_avoids_snakes_obstacles_and_other_food_and_stops_when_full() {
    let config = ArenaConfig {
        width: 5,
        height: 5,
        obstacles: vec![Position::new(2, 2)],
        starting_snakes: vec![straight("alpha", 1, 1, 2, Direction::Right)],
        food_count: 10,
        ..ArenaConfig::default()
    };
    let arena = Arena::new(config, 16).unwrap();
    let snapshot = arena.snapshot();
    let mut positions = std::collections::BTreeSet::new();
    for food in snapshot.food {
        assert!(positions.insert(food.position));
        assert!(!snapshot.obstacles.contains(&food.position));
        assert!(snapshot.snakes[0]
            .segments
            .iter()
            .all(|part| *part != food.position));
    }
    assert!(positions.len() <= 22);
}

#[test]
fn single_snake_training_match_does_not_end_after_one_survivor_rule() {
    let mut arena = training_scenario(TrainingScenarioKind::DirectPath, 17).unwrap();
    arena.start().unwrap();
    arena.step(&[]).unwrap();
    assert_eq!(arena.snapshot().state, MatchState::Running);
    assert_eq!(arena.snapshot().survivors, 1);
}

#[test]
fn step_score_and_reach_objectives_finish_training_matches() {
    let objective_cases = [
        (TrainingObjective::Steps(1), Vec::new(), Position::new(6, 5)),
        (
            TrainingObjective::ScoreAtLeast(10),
            vec![Position::new(7, 5)],
            Position::new(6, 5),
        ),
        (
            TrainingObjective::Reach(Position::new(7, 5)),
            Vec::new(),
            Position::new(6, 5),
        ),
    ];
    for (index, (objective, initial_food, head)) in objective_cases.into_iter().enumerate() {
        let config = ArenaConfig {
            width: 14,
            height: 12,
            initial_snake_length: 1,
            initial_food,
            food_count: 0,
            auto_spawn_food: false,
            end_when_one_snake_remains: false,
            training_objective: Some(objective),
            starting_snakes: vec![straight("student", head.x, head.y, 1, Direction::Right)],
            ..ArenaConfig::default()
        };
        let mut arena = start(config, 90 + index as u64);
        arena.step(&[]).unwrap();
        assert_eq!(
            arena.result().unwrap().reason,
            MatchEndReason::ObjectiveCompleted
        );
        assert_eq!(arena.result().unwrap().winner, Some(SnakeId(1)));
    }
}

#[test]
fn step_limit_uses_score_then_length_and_records_draws() {
    let config = ArenaConfig {
        max_steps: 1,
        starting_snakes: vec![
            straight("alpha", 4, 4, 2, Direction::Right),
            straight("beta", 12, 8, 2, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut draw = start(config.clone(), 18);
    draw.step(&[]).unwrap();
    assert_eq!(draw.result().unwrap().reason, MatchEndReason::StepLimit);
    assert_eq!(draw.result().unwrap().winner, None);

    let scored = ArenaConfig {
        initial_food: vec![Position::new(5, 4)],
        food_count: 1,
        ..config.clone()
    };
    let mut winner = start(scored, 18);
    winner.step(&[]).unwrap();
    assert_eq!(winner.result().unwrap().winner, Some(SnakeId(1)));

    let length_tiebreak = ArenaConfig {
        starting_snakes: vec![
            straight("longer", 4, 4, 3, Direction::Right),
            straight("shorter", 12, 8, 2, Direction::Left),
        ],
        ..config
    };
    let mut winner = start(length_tiebreak, 18);
    winner.step(&[]).unwrap();
    assert_eq!(winner.result().unwrap().winner, Some(SnakeId(1)));
}

#[test]
fn automatic_fixed_step_pause_and_manual_single_step_share_the_same_update() {
    let config = ArenaConfig {
        starting_snakes: vec![straight("alpha", 6, 5, 3, Direction::Right)],
        ..no_food_config()
    };
    let mut automatic = start(config.clone(), 19);
    let mut manual = start(config, 19);
    assert_eq!(automatic.advance(Duration::from_millis(100)), 1);
    manual.pause();
    manual.step(&[]).unwrap();
    assert_eq!(automatic.snapshot().snakes[0], manual.snapshot().snakes[0]);
    assert_eq!(automatic.logical_step(), manual.logical_step());
}

#[test]
fn restart_reuses_seed_and_reproduces_food_and_match_state() {
    let config = ArenaConfig {
        food_count: 8,
        starting_snakes: vec![straight("alpha", 6, 5, 4, Direction::Right)],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config.clone(), 20).unwrap();
    let initial = arena.snapshot();
    arena.start().unwrap();
    arena.step(&[]).unwrap();
    arena.restart().unwrap();
    assert_eq!(arena.seed(), 20);
    assert_eq!(arena.snapshot(), initial);
    let same = Arena::new(config, 20).unwrap();
    assert_eq!(arena.snapshot().food, same.snapshot().food);
}

#[test]
fn equal_seed_and_actions_produce_equal_arena_snapshots() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 4, 4, 3, Direction::Right),
            straight("beta", 12, 8, 3, Direction::Left),
        ],
        ..ArenaConfig::default()
    };
    let mut first = start(config.clone(), 21);
    let mut second = start(config, 21);
    for _ in 0..8 {
        let actions = [action(1, Direction::Down), action(2, Direction::Up)];
        if first.state() == MatchState::Running {
            first.step(&actions).unwrap();
        }
        if second.state() == MatchState::Running {
            second.step(&actions).unwrap();
        }
    }
    assert_eq!(first.snapshot(), second.snapshot());
}

#[test]
fn fixed_educational_scenarios_are_ready_to_start_and_have_food() {
    for kind in [
        TrainingScenarioKind::DirectPath,
        TrainingScenarioKind::ObstacleDetour,
        TrainingScenarioKind::SimpleMaze,
    ] {
        let mut arena = training_scenario(kind, 22).unwrap();
        assert_eq!(arena.state(), MatchState::Ready);
        assert_eq!(arena.snakes().len(), 1);
        assert_eq!(arena.food().len(), 1);
        assert_eq!(
            arena.config().training_objective,
            Some(TrainingObjective::EatFood(1))
        );
        arena.start().unwrap();
    }
}

#[test]
fn observation_is_a_read_only_copy_with_cell_queries() {
    let config = ArenaConfig {
        obstacles: vec![Position::new(8, 8)],
        initial_food: vec![Position::new(10, 10)],
        food_count: 1,
        starting_snakes: vec![straight("alpha", 4, 4, 2, Direction::Right)],
        ..no_food_config()
    };
    let arena = Arena::new(config, 23).unwrap();
    let observation = arena.observe(SnakeId(1)).unwrap();
    assert_eq!(
        observation.cell_at(Position::new(4, 4)),
        arena_core::CellState::OwnHead
    );
    assert_eq!(
        observation.cell_at(Position::new(3, 4)),
        arena_core::CellState::OwnBody
    );
    assert_eq!(
        observation.cell_at(Position::new(8, 8)),
        arena_core::CellState::Obstacle
    );
    assert_eq!(
        observation.cell_at(Position::new(10, 10)),
        arena_core::CellState::Food
    );
    assert_eq!(
        observation.cell_at(Position::new(-1, 0)),
        arena_core::CellState::OutOfBounds
    );
}

#[test]
fn one_automatic_tick_gives_each_bot_an_observation_of_the_same_state() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("alpha", 4, 4, 1, Direction::Right),
            straight("beta", 12, 8, 1, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 91);
    let mut seen = Vec::new();
    assert_eq!(
        arena.advance_with(Duration::from_millis(100), |_, observation| {
            seen.push((observation.logical_step, observation.own_snake.head));
            observation.own_snake.direction
        }),
        1
    );
    assert_eq!(seen.len(), 2);
    assert!(seen.iter().all(|(step, _)| *step == 0));
}

#[test]
fn event_queue_keeps_only_the_latest_256_events() {
    let config = ArenaConfig {
        width: 200,
        height: 3,
        initial_snake_length: 1,
        starting_snakes: vec![straight("walker", 100, 1, 1, Direction::Right)],
        ..no_food_config()
    };
    let mut arena = start(config, 92);
    let mut direction = Direction::Right;
    for _ in 0..300 {
        let head = arena.snakes()[0].head();
        // Circle the track with legal quarter-turns, rather than reversing on the spot.
        direction = match (direction, head.x, head.y) {
            (Direction::Right, 199, _) => Direction::Down,
            (Direction::Down, _, 2) => Direction::Left,
            (Direction::Left, 0, _) => Direction::Up,
            (Direction::Up, _, 1) => Direction::Right,
            _ => direction,
        };
        arena
            .step(&[BotAction {
                snake_id: SnakeId(1),
                direction,
            }])
            .unwrap();
    }
    assert_eq!(arena.pending_event_count(), 256);
}

#[test]
fn events_include_movements_deaths_and_match_result() {
    let config = ArenaConfig {
        starting_snakes: vec![
            straight("edge", 0, 0, 1, Direction::Right),
            straight("safe", 8, 8, 1, Direction::Left),
        ],
        ..no_food_config()
    };
    let mut arena = start(config, 24);
    arena.step(&[action(1, Direction::Up)]).unwrap();
    let events = arena.drain_events();
    assert!(events.iter().any(|event| matches!(
        event,
        GameEvent::SnakeDied {
            snake_id: SnakeId(1),
            reason: DeathReason::Wall { .. }
        }
    )));
    assert!(events.iter().any(|event| matches!(event, GameEvent::MatchFinished { result } if result.winner == Some(SnakeId(2)))));
}
