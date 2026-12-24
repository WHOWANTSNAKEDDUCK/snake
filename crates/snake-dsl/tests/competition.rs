use std::{collections::BTreeMap, time::Instant};

use arena_core::{
    Arena, ArenaConfig, BotAction, CompetitionMode, CompetitionRules, DeathReason, Direction,
    FoodSchedule, MatchState, Position, SnakeConfig, SnakeId, SnakeStatus,
};
use snake_dsl::{Features, Limits, Program, step_arena};

fn rules() -> CompetitionRules {
    CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: false,
        food: FoodSchedule {
            initial: 0,
            minimum: 0,
            maximum: 0,
            period: 0,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    }
}

fn straight(name: &str, x: i32, y: i32, length: usize, direction: Direction) -> SnakeConfig {
    SnakeConfig::straight(name, Position::new(x, y), length, direction).unwrap()
}

fn battle(starts: Vec<SnakeConfig>, food: Vec<Position>, mut rules: CompetitionRules) -> Arena {
    rules.food.initial = rules.food.initial.max(food.len());
    let mut arena = Arena::new_competition(
        ArenaConfig {
            width: 10,
            height: 8,
            max_steps: 30,
            starting_snakes: starts,
            initial_food: food,
            ..ArenaConfig::default()
        },
        17,
        rules,
    )
    .unwrap();
    arena.start().unwrap();
    arena
}

#[test]
fn three_unequal_heads_colliding_all_die_and_apple_remains() {
    let starts = vec![
        straight("a", 2, 3, 3, Direction::Right),
        straight("b", 6, 3, 2, Direction::Left),
        straight("c", 4, 5, 2, Direction::Up),
    ];
    // The obsolete length-advantage switch must no longer change collisions.
    for advantage in [true, false] {
        let mut r = rules();
        r.length_advantage = advantage;
        let mut arena = battle(starts.clone(), vec![Position::new(4, 3)], r);
        let vm = Program::prepare("вперед", Features::ADVANCED, Limits::default()).unwrap();
        let mut bots = [SnakeId(1), SnakeId(2), SnakeId(3)]
            .into_iter()
            .map(|id| (id, vm.instantiate()))
            .collect();
        assert!(
            step_arena(&mut arena, &mut bots)
                .unwrap()
                .failures
                .is_empty()
        );
        let tick = step_arena(&mut arena, &mut bots).unwrap();
        assert!(tick.failures.is_empty() && tick.step.ate_food.is_empty());
        assert_eq!(arena.food().len(), 1);
        assert_eq!(arena.food()[0].position, Position::new(4, 3));
        for (snake, expected_len) in arena.snakes().iter().zip([3, 2, 2]) {
            assert_eq!(snake.len(), expected_len);
            assert_eq!(snake.food_eaten(), 0);
            assert_eq!(
                snake.death_reason(),
                Some(&DeathReason::HeadCollision {
                    position: Position::new(4, 3)
                })
            );
        }
    }
}

#[test]
fn legacy_energy_is_ignored_and_only_eating_grows_the_snake() {
    let mut r = rules();
    r.energy = Some(1);
    let mut arena = battle(
        vec![
            straight("a", 2, 3, 2, Direction::Right),
            straight("b", 7, 5, 2, Direction::Left),
        ],
        vec![Position::new(3, 3)],
        r,
    );
    let mut bots = BTreeMap::from([
        (
            SnakeId(1),
            Program::prepare("вперед", Features::ADVANCED, Limits::default())
                .unwrap()
                .instantiate(),
        ),
        (
            SnakeId(2),
            Program::prepare("вперед", Features::ADVANCED, Limits::default())
                .unwrap()
                .instantiate(),
        ),
    ]);
    let first = step_arena(&mut arena, &mut bots).unwrap();
    assert!(first.failures.is_empty());
    assert_eq!(first.step.ate_food, vec![SnakeId(1)]);
    assert_eq!(arena.food().len(), 1); // immediate replacement on this very tick
    assert_eq!(arena.snakes()[0].len(), 3);
    assert_eq!(arena.snakes()[1].len(), 2);
    for s in arena.snakes() {
        assert_eq!(s.energy(), None);
        assert_eq!(s.status(), &SnakeStatus::Alive);
    }
    let second = step_arena(&mut arena, &mut bots).unwrap();
    assert!(second.failures.is_empty());
    assert_eq!(arena.food().len(), 1);
    for snake in arena.snakes() {
        assert_eq!(snake.len(), 2 + snake.food_eaten() as usize);
    }
    assert_eq!(arena.state(), MatchState::Running);
}

#[test]
fn a_head_swap_kills_both_and_identical_eliminations_are_a_draw() {
    let mut arena = battle(
        vec![
            straight("a", 2, 3, 2, Direction::Right),
            straight("b", 5, 3, 2, Direction::Left),
        ],
        vec![],
        rules(),
    );
    arena.step(&[]).unwrap();
    arena.step(&[]).unwrap();
    assert_eq!(
        arena.snakes()[0].death_reason(),
        Some(&DeathReason::HeadSwap { other: SnakeId(2) })
    );
    assert_eq!(
        arena.snakes()[1].death_reason(),
        Some(&DeathReason::HeadSwap { other: SnakeId(1) })
    );
    assert_eq!(arena.result().unwrap().winner, None);
}

#[test]
fn head_swap_at_unequal_lengths_also_kills_both() {
    let mut arena = battle(
        vec![
            straight("a", 3, 3, 3, Direction::Right),
            straight("b", 6, 3, 1, Direction::Left),
        ],
        vec![],
        rules(),
    );
    let p = Program::prepare("вперед", Features::ADVANCED, Limits::default()).unwrap();
    let mut bots = BTreeMap::from([(SnakeId(1), p.instantiate()), (SnakeId(2), p.instantiate())]);
    step_arena(&mut arena, &mut bots).unwrap();
    let report = step_arena(&mut arena, &mut bots).unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(
        arena.snakes()[0].death_reason(),
        Some(&DeathReason::HeadSwap { other: SnakeId(2) })
    );
    assert_eq!(
        arena.snakes()[1].death_reason(),
        Some(&DeathReason::HeadSwap { other: SnakeId(1) })
    );
}

#[test]
fn eliminated_bot_never_respawns_even_with_legacy_respawn_setting() {
    let mut r = rules();
    r.respawn_delay = Some(1);
    let mut arena = battle(
        vec![
            straight("a", 8, 3, 2, Direction::Right),
            straight("b", 2, 5, 2, Direction::Right),
            straight("c", 2, 1, 2, Direction::Right),
        ],
        vec![Position::new(9, 3)],
        r,
    );
    let program = Program::prepare(
        "повторить 9 раз\nвперед\nконец",
        Features::ADVANCED,
        Limits::default(),
    )
    .unwrap();
    let mut bots = [SnakeId(1), SnakeId(2), SnakeId(3)]
        .into_iter()
        .map(|id| (id, program.instantiate()))
        .collect();
    for _ in 0..5 {
        let report = step_arena(&mut arena, &mut bots).unwrap();
        assert!(report.failures.is_empty() && report.step.respawned.is_empty());
    }
    assert!(matches!(
        arena.snakes()[0].death_reason(),
        Some(DeathReason::Wall { .. })
    ));
    assert!(!arena.snakes()[0].awaiting_respawn());
    assert_eq!(arena.snakes()[0].food_eaten(), 1);
    assert_eq!(arena.snakes()[1].status(), &SnakeStatus::Alive);
    assert_eq!(arena.snakes()[2].status(), &SnakeStatus::Alive);
    assert!(!arena.retains_bodies());
}

#[test]
fn runtime_failure_is_permanent_and_does_not_stop_survivors() {
    let mut r = rules();
    r.respawn_delay = Some(1);
    let mut arena = battle(
        vec![
            straight("a", 2, 3, 2, Direction::Right),
            straight("b", 2, 5, 2, Direction::Right),
            straight("c", 2, 1, 2, Direction::Right),
        ],
        vec![],
        r,
    );
    let p = Program::prepare("вперед", Features::ADVANCED, Limits::default()).unwrap();
    let bad = Program::prepare("ошибка = 1 / 0", Features::ADVANCED, Limits::default()).unwrap();
    let mut bots = BTreeMap::from([
        (SnakeId(1), bad.instantiate()),
        (SnakeId(2), p.instantiate()),
        (SnakeId(3), p.instantiate()),
    ]);
    let first = step_arena(&mut arena, &mut bots).unwrap();
    assert_eq!(first.failures.len(), 1);
    assert_eq!(
        first.failures[&SnakeId(1)].kind,
        snake_dsl::ErrorKind::Runtime
    );
    for _ in 0..3 {
        let report = step_arena(&mut arena, &mut bots).unwrap();
        assert!(report.failures.is_empty() && report.step.respawned.is_empty());
    }
    assert_eq!(
        arena.snakes()[0].death_reason(),
        Some(&DeathReason::BotFailure)
    );
    assert!(!arena.snakes()[0].awaiting_respawn());
    assert_eq!(arena.state(), MatchState::Running);
}

#[test]
fn dead_body_disappears_even_if_legacy_territory_mode_is_requested() {
    let mut r = rules();
    r.mode = CompetitionMode::Territory;
    let mut arena = battle(
        vec![
            straight("a", 8, 3, 2, Direction::Right),
            straight("b", 6, 5, 2, Direction::Right),
            straight("c", 1, 1, 1, Direction::Right),
        ],
        vec![Position::new(9, 3)],
        r,
    );
    assert!(!arena.retains_bodies());
    assert_eq!(arena.food().len(), 1);
    arena.step(&[]).unwrap();
    assert_eq!(arena.snakes()[0].len(), 3);
    assert_eq!(arena.snakes()[1].len(), 2);
    assert_eq!(arena.food().len(), 1);
    arena.step(&[]).unwrap();
    assert_eq!(
        arena.snakes()[0].status(),
        &SnakeStatus::Dead(DeathReason::Wall {
            position: Position::new(10, 3)
        })
    );
    let observation = arena_core::RelativeObservation::from_snapshot(
        &arena.snapshot(),
        SnakeId(2),
        11,
        arena.retains_bodies(),
    )
    .unwrap();
    assert!(!observation.opponents.iter().any(|o| o.id == SnakeId(1)));
    for _ in 0..2 {
        arena
            .step(&[BotAction {
                snake_id: SnakeId(2),
                direction: Direction::Up,
            }])
            .unwrap();
    }
    assert_eq!(arena.snakes()[1].status(), &SnakeStatus::Alive);
    assert_eq!(arena.snakes()[1].head(), Position::new(8, 3));
}

#[test]
fn user_computes_danger_from_visible_heads_and_cells() {
    let arena = battle(
        vec![
            straight("a", 3, 3, 1, Direction::Up),
            straight("b", 5, 3, 1, Direction::Down),
        ],
        vec![],
        rules(),
    );
    let view =
        arena_core::RelativeObservation::from_snapshot(&arena.snapshot(), SnakeId(1), 5, false)
            .unwrap();
    let src = "опасно = ложь\nдля каждого другой из соперники\n если есть_голова(другой) и модуль(другой.голова.x - 1) + модуль(другой.голова.y) = 1\n опасно = истина\n конец\nконец\nесли клетка(1,0) = свободно и не опасно\n направо\nиначе\n вперед\nконец";
    let mut vm = Program::prepare(src, Features::ADVANCED, Limits::default())
        .unwrap()
        .instantiate();
    assert_eq!(vm.decide(&view).unwrap(), Direction::Up);
    assert_eq!(vm.variables()["опасно"], "истина");
}

#[test]
fn no_hidden_energy_direction_or_automatic_targeting_commands() {
    for predicate in [
        "движусь вправо",
        "справа ближайшая еда",
        "справа опасно",
        "энергия > 0",
    ] {
        assert!(
            Program::check(
                &format!("если {predicate}\nвперед\nконец"),
                Features {
                    energy: true,
                    ..Features::ADVANCED
                },
                Limits::default()
            )
            .is_err()
        );
    }
}

#[test]
fn different_dsl_strategies_repeat_deterministically_at_class_sizes() {
    let sources = [
        include_str!("../../../bots/dsl-examples/09-competitive-food.snake"),
        "если клетка(-1,0) = свободно\nналево\nиначе\nвперед\nконец",
        "вперед",
        "если клетка(1,0) = свободно\nнаправо\nиначе\nналево\nконец",
    ]
    .map(|source| Program::prepare(source, Features::ADVANCED, Limits::default()).unwrap());
    for size in [4usize, 8, 16, 30] {
        let run = || {
            let mut r = rules();
            r.food = FoodSchedule {
                initial: 20,
                minimum: 8,
                maximum: 25,
                period: 4,
            };
            let mut arena = Arena::new_competition(
                ArenaConfig {
                    width: 36,
                    height: 30,
                    max_steps: 80,
                    max_snakes: 30,
                    starting_snakes: (0..size)
                        .map(|i| {
                            straight(
                                &format!("bot-{i}"),
                                2 + (i % 6) as i32 * 5,
                                2 + (i / 6) as i32 * 5,
                                3,
                                Direction::Right,
                            )
                        })
                        .collect(),
                    ..ArenaConfig::default()
                },
                12,
                r,
            )
            .unwrap();
            arena.start().unwrap();
            let mut bots = arena
                .snakes()
                .iter()
                .enumerate()
                .map(|(i, s)| (s.id(), sources[i % 4].instantiate()))
                .collect();
            let clock = Instant::now();
            while arena.state() != MatchState::Finished {
                step_arena(&mut arena, &mut bots).unwrap();
                assert_eq!(arena.food().len(), 20);
            }
            (
                arena.snapshot(),
                clock.elapsed(),
                arena
                    .snakes()
                    .iter()
                    .map(|s| (s.deaths(), s.food_eaten(), s.max_length()))
                    .collect::<Vec<_>>(),
            )
        };
        let (snapshot, elapsed, stats) = run();
        let (replay, _, replay_stats) = run();
        assert_eq!(snapshot, replay);
        assert_eq!(stats, replay_stats);
        assert!(stats.iter().any(|stat| stat.0 > 0));
        assert!(stats.windows(2).any(|pair| pair[0] != pair[1]));
        println!(
            "Survival n={size} steps={} compute_us={} mean_step_us={:.1}",
            snapshot.logical_step,
            elapsed.as_micros(),
            elapsed.as_micros() as f64 / snapshot.logical_step as f64
        );
    }
}

#[test]
fn ranking_prefers_liveness_then_length_for_survivors_and_ticks_for_losers() {
    let r = rules();
    let mut arena = battle(
        vec![
            straight("long but lazy", 8, 1, 5, Direction::Right),
            straight("short but persistent", 6, 3, 2, Direction::Right),
            straight("small living", 3, 5, 1, Direction::Right),
            straight("large living", 3, 7, 3, Direction::Right),
        ],
        vec![],
        r,
    );
    let p = Program::prepare("вперед", Features::ADVANCED, Limits::default()).unwrap();
    let mut bots = (1..=4).map(|id| (SnakeId(id), p.instantiate())).collect();
    for _ in 0..4 {
        let report = step_arena(&mut arena, &mut bots).unwrap();
        assert!(report.failures.is_empty());
    }
    let mut ranking = arena.snakes().iter().collect::<Vec<_>>();
    ranking.sort_by_key(|s| std::cmp::Reverse(r.ranking(s)));
    assert_eq!(
        ranking.iter().map(|s| s.id()).collect::<Vec<_>>(),
        [SnakeId(4), SnakeId(3), SnakeId(2), SnakeId(1)]
    );
    arena.finish_manually();
    assert_eq!(arena.result().unwrap().winner, Some(SnakeId(4)));
}
