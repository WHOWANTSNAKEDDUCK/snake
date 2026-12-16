use std::{collections::BTreeMap, time::Instant};

use arena_core::{
    Arena, ArenaConfig, BotAction, CompetitionMode, CompetitionRules, DeathReason, Direction,
    FoodSchedule, MatchState, Position, SnakeConfig, SnakeId, SnakeStatus,
};
use snake_dsl::{Features, Limits, Program, step_arena};

fn rules(mode: CompetitionMode) -> CompetitionRules {
    CompetitionRules {
        mode,
        length_advantage: true,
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

fn battle(starts: Vec<SnakeConfig>, food: Vec<Position>, rules: CompetitionRules) -> Arena {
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
fn three_heads_share_one_food_and_length_is_measured_before_eating() {
    let starts = vec![
        straight("a", 2, 3, 3, Direction::Right),
        straight("b", 6, 3, 2, Direction::Left),
        straight("c", 4, 5, 2, Direction::Up),
    ];
    for advantage in [true, false] {
        let mut r = rules(CompetitionMode::FoodHunt);
        r.length_advantage = advantage;
        let mut arena = battle(starts.clone(), vec![Position::new(4, 3)], r);
        arena.step(&[]).unwrap();
        let step = arena.step(&[]).unwrap();
        assert_eq!(
            step.ate_food,
            if advantage { vec![SnakeId(1)] } else { vec![] }
        );
        assert_eq!(arena.snakes()[0].len(), if advantage { 4 } else { 3 });
        assert_eq!(
            arena.snakes().iter().map(|s| s.food_eaten()).sum::<u32>(),
            u32::from(advantage)
        );
    }
}

#[test]
fn starvation_can_be_prevented_by_food_on_the_last_step() {
    let mut r = rules(CompetitionMode::Survival);
    r.energy = Some(1);
    let mut arena = battle(
        vec![
            straight("a", 2, 3, 2, Direction::Right),
            straight("b", 7, 5, 2, Direction::Left),
        ],
        vec![Position::new(3, 3)],
        r,
    );
    arena.step(&[]).unwrap();
    assert_eq!(arena.snakes()[0].energy(), Some(1));
    assert_eq!(
        arena.snakes()[1].death_reason(),
        Some(&DeathReason::Starvation)
    );
    assert_eq!(arena.result().unwrap().winner, Some(SnakeId(1)));
}

#[test]
fn a_head_swap_kills_both_and_identical_eliminations_are_a_draw() {
    let mut arena = battle(
        vec![
            straight("a", 2, 3, 2, Direction::Right),
            straight("b", 5, 3, 2, Direction::Left),
        ],
        vec![],
        rules(CompetitionMode::Survival),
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
fn temporary_elimination_restarts_program_and_keeps_score() {
    let mut r = rules(CompetitionMode::FoodHunt);
    r.respawn_delay = Some(2);
    let mut arena = battle(
        vec![straight("a", 6, 3, 2, Direction::Right)],
        vec![Position::new(7, 3)],
        r,
    );
    let program = Program::prepare(
        "повторить 9 раз\nвправо\nконец",
        Features::ADVANCED,
        Limits::default(),
    )
    .unwrap();
    let mut bots = BTreeMap::from([(SnakeId(1), program.instantiate())]);
    for _ in 0..4 {
        step_arena(&mut arena, &mut bots).unwrap();
    }
    assert!(arena.snakes()[0].awaiting_respawn());
    step_arena(&mut arena, &mut bots).unwrap();
    let report = step_arena(&mut arena, &mut bots).unwrap();
    assert_eq!(report.step.respawned, vec![SnakeId(1)]);
    assert_eq!(arena.snakes()[0].len(), 2);
    assert_eq!(arena.snakes()[0].food_eaten(), 1);
    assert_eq!(bots[&SnakeId(1)].last_move(), None);
}

#[test]
fn no_free_spawn_retries_and_runtime_failure_cannot_respawn() {
    let mut r = rules(CompetitionMode::FoodHunt);
    r.respawn_delay = Some(1);
    r.food = FoodSchedule {
        initial: 1,
        minimum: 6,
        maximum: 6,
        period: 0,
    };
    let config = ArenaConfig {
        width: 3,
        height: 2,
        max_steps: 5,
        starting_snakes: vec![straight("a", 1, 0, 2, Direction::Right)],
        initial_food: vec![Position::new(2, 0)],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new_competition(config.clone(), 1, r).unwrap();
    arena.start().unwrap();
    arena.step(&[]).unwrap();
    arena.step(&[]).unwrap();
    assert!(arena.snakes()[0].awaiting_respawn());
    assert!(arena.step(&[]).unwrap().respawned.is_empty());
    assert!(arena.step(&[]).unwrap().respawned.is_empty());
    assert_eq!(arena.state(), MatchState::Running);
    arena.step(&[]).unwrap();
    assert_eq!(arena.state(), MatchState::Finished);
    let mut arena = Arena::new_competition(config, 1, r).unwrap();
    arena.start().unwrap();
    arena.step_with_disqualified(&[], &[SnakeId(1)]).unwrap();
    assert!(!arena.snakes()[0].awaiting_respawn());
    assert_eq!(arena.state(), MatchState::Finished);
}

#[test]
fn territory_grows_keeps_corpses_and_ignores_food() {
    let mut arena = battle(
        vec![
            straight("a", 8, 3, 2, Direction::Right),
            straight("b", 6, 5, 2, Direction::Right),
            straight("c", 1, 1, 1, Direction::Right),
        ],
        vec![Position::new(9, 3)],
        rules(CompetitionMode::Territory),
    );
    assert!(arena.food().is_empty());
    arena.step(&[]).unwrap();
    assert_eq!(arena.snakes()[0].len(), 3);
    arena.step(&[]).unwrap();
    assert_eq!(
        arena.snakes()[0].status(),
        &SnakeStatus::Dead(DeathReason::Wall {
            position: Position::new(10, 3)
        })
    );
    for _ in 0..2 {
        arena
            .step(&[BotAction {
                snake_id: SnakeId(2),
                direction: Direction::Up,
            }])
            .unwrap();
    }
    assert!(matches!(
        arena.snakes()[1].death_reason(),
        Some(DeathReason::SnakeBody {
            owner: SnakeId(1),
            ..
        })
    ));
    assert_eq!(arena.result().unwrap().winner, Some(SnakeId(3)));
}

#[test]
fn dsl_reads_snapshot_direction_food_rival_danger_and_energy() {
    let mut r = rules(CompetitionMode::Survival);
    r.energy = Some(100);
    let arena = battle(
        vec![
            straight("a", 3, 3, 2, Direction::Right),
            straight("b", 3, 2, 1, Direction::Up),
        ],
        vec![Position::new(4, 3), Position::new(3, 4)],
        r,
    );
    let src = "если движусь вправо и справа ближайшая еда и сверху соперник и сверху опасно и энергия равна 100 и энергия больше 50 и не энергия меньше 30\nвправо\nиначе\nвниз\nконец";
    assert!(Program::prepare(src, Features::ADVANCED, Limits::default()).is_err());
    let permitted = Features {
        energy: true,
        ..Features::ADVANCED
    };
    let mut vm = Program::prepare(src, permitted, Limits::default())
        .unwrap()
        .instantiate();
    assert_eq!(
        vm.decide(&arena.observe(SnakeId(1)).unwrap()).unwrap(),
        Direction::Right
    );
}

#[test]
fn free_cell_can_still_be_threatened_by_a_rival_head() {
    let arena = battle(
        vec![
            straight("a", 3, 3, 1, Direction::Up),
            straight("b", 5, 3, 1, Direction::Down),
        ],
        vec![],
        rules(CompetitionMode::FoodHunt),
    );
    let source = "если справа свободно и справа опасно\nвверх\nиначе\nвправо\nконец";
    let mut vm = Program::prepare(source, Features::ADVANCED, Limits::default())
        .unwrap()
        .instantiate();
    assert_eq!(
        vm.decide(&arena.observe(SnakeId(1)).unwrap()).unwrap(),
        Direction::Up
    );
    let intermediate = Features {
        conditions: true,
        ..Features::INTERMEDIATE
    };
    assert!(
        Program::prepare(
            "если справа свободно\nвправо\nконец",
            intermediate,
            Limits::default()
        )
        .is_ok()
    );
    assert!(
        Program::prepare(
            "если справа опасно\nвправо\nконец",
            intermediate,
            Limits::default()
        )
        .is_err()
    );
}

#[test]
fn different_dsl_strategies_repeat_deterministically_at_class_sizes() {
    let sources = [
        "повторять всегда\nесли справа ближайшая еда и справа свободно\nвправо\nиначе если снизу свободно\nвниз\nиначе\nвверх\nконец\nконец",
        "повторять всегда\nесли сверху свободно\nвверх\nиначе если слева свободно\nвлево\nиначе\nвниз\nконец\nконец",
        "повторять всегда\nвправо\nконец",
        "повторять всегда\nесли снизу свободно\nвниз\nиначе если справа свободно\nвправо\nиначе\nвлево\nконец\nконец",
    ].map(|source| Program::prepare(source,Features::ADVANCED,Limits::default()).unwrap());
    for mode in [
        CompetitionMode::FoodHunt,
        CompetitionMode::Survival,
        CompetitionMode::Territory,
    ] {
        for size in [4usize, 8, 16, 30] {
            let run = || {
                let mut r = rules(mode);
                r.food = FoodSchedule {
                    initial: 20,
                    minimum: 8,
                    maximum: 25,
                    period: 4,
                };
                r.energy = Some(25);
                r.respawn_delay = Some(3);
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
                "{mode:?} n={size} steps={} compute_us={} mean_step_us={:.1}",
                snapshot.logical_step,
                elapsed.as_micros(),
                elapsed.as_micros() as f64 / snapshot.logical_step as f64
            );
        }
    }
}
