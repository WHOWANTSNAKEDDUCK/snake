use arena_core::{
    Arena, ArenaConfig, ArenaError, CompetitionMode, CompetitionRules, ConfigError, DeathReason,
    Direction, FoodSchedule, MatchState, Position, SnakeConfig, SnakeId, SnakeStatus,
};
use snake_dsl::{
    ExecutionState, Features, Limits, Location, Program, step_arena, step_arena_with_vision,
};
use std::collections::BTreeMap;

fn pos(x: i32, y: i32) -> Position {
    Position::new(x, y)
}
fn compile(src: &str) -> snake_dsl::Interpreter {
    Program::prepare(src, Features::ADVANCED, Limits::default())
        .unwrap()
        .instantiate()
}
fn rules(count: usize) -> CompetitionRules {
    CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: false,
        food: FoodSchedule {
            initial: count,
            minimum: count,
            maximum: count,
            period: 0,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    }
}
fn solo(direction: Direction) -> Arena {
    Arena::new_competition(
        ArenaConfig {
            width: 12,
            height: 12,
            max_steps: 20,
            end_when_one_snake_remains: false,
            starting_snakes: vec![SnakeConfig::straight("solo", pos(6, 6), 3, direction).unwrap()],
            ..ArenaConfig::default()
        },
        7,
        rules(0),
    )
    .unwrap()
}
fn delta(d: Direction) -> (i32, i32) {
    match d {
        Direction::Up => (0, -1),
        Direction::Right => (1, 0),
        Direction::Down => (0, 1),
        Direction::Left => (-1, 0),
    }
}
fn compass(d: Direction, turn: usize) -> Direction {
    let order = [
        Direction::Up,
        Direction::Right,
        Direction::Down,
        Direction::Left,
    ];
    order[(order.iter().position(|&x| x == d).unwrap() + turn) % 4]
}

#[test]
fn actual_arena_ticks_cover_all_twelve_relative_heading_combinations() {
    // All four headings × all three legal relative directions, verified via actual
    // coordinates independent of the interpreter's rotation helpers.
    for initial in Direction::ALL {
        for (command, turn) in [("вперед", 0), ("направо", 1), ("налево", 3)] {
            let mut a = solo(initial);
            a.start().unwrap();
            let vm = compile(&format!("x = 1\n{command}\nналево\nx = 2"));
            let mut vms = BTreeMap::from([(SnakeId(1), vm)]);
            let expected = compass(initial, turn);
            let d = delta(expected);
            let report = step_arena_with_vision(&mut a, &mut vms, 3).unwrap();
            assert!(report.failures.is_empty());
            assert_eq!(report.step.moved, [SnakeId(1)]);
            let snake = &a.snapshot().snakes[0];
            assert_eq!(snake.direction, expected);
            assert_eq!(snake.head, pos(6 + d.0, 6 + d.1));
            assert_eq!(snake.segments[1], pos(6, 6));
            let vm = &vms[&SnakeId(1)];
            assert_eq!(vm.last_move(), Some(Location { line: 2, column: 1 }));
            assert_eq!(vm.variables()["x"], "1");
        }
    }
}

#[test]
fn first_turn_in_nested_loop_is_terminal_each_tick_and_restarts_from_program_top() {
    for initial in Direction::ALL {
        let mut a = solo(initial);
        a.start().unwrap();
        let vm =
            compile("n = 0\nповторить 8 раз\n n = n + 1\n налево\n n = n + 100\n направо\nконец");
        let mut bots = BTreeMap::from([(SnakeId(1), vm)]);
        let mut head = pos(6, 6);
        for tick in 1..=4 {
            let expected = compass(initial, (4 - tick % 4) % 4);
            let (dx, dy) = delta(expected);
            head = pos(head.x + dx, head.y + dy);
            let report = step_arena(&mut a, &mut bots).unwrap();
            assert!(report.failures.is_empty());
            assert_eq!(a.snapshot().snakes[0].head, head);
            assert_eq!(a.snapshot().snakes[0].direction, expected);
            let vm = &bots[&SnakeId(1)];
            assert_eq!(vm.variables()["n"], "1");
            assert_eq!(vm.last_move(), Some(Location { line: 4, column: 2 }));
        }
        assert_eq!(head, pos(6, 6));
        a.restart().unwrap();
        bots.get_mut(&SnakeId(1)).unwrap().restart();
        a.start().unwrap();
        assert_eq!(bots[&SnakeId(1)].state(), &ExecutionState::Ready);
        assert!(bots[&SnakeId(1)].variables().is_empty());
        step_arena(&mut a, &mut bots).unwrap();
        let expected = compass(initial, 3);
        assert_eq!(a.snapshot().snakes[0].direction, expected);
        assert_eq!(bots[&SnakeId(1)].variables()["n"], "1");
    }
}

#[test]
fn invalid_tick_requests_leave_real_arena_and_interpreter_unchanged() {
    let mut a = solo(Direction::Up);
    let mut bots = BTreeMap::from([(SnakeId(1), compile("x = 1\nнаправо"))]);
    let initial = a.snapshot();
    assert_eq!(
        step_arena(&mut a, &mut bots).unwrap_err(),
        ArenaError::MatchNotRunning
    );
    assert_eq!(a.snapshot(), initial);
    assert_eq!(bots[&SnakeId(1)].state(), &ExecutionState::Ready);
    assert!(bots[&SnakeId(1)].variables().is_empty());
    a.start().unwrap();
    let before = a.snapshot();
    for invalid in [0, 2, 4, 42, u16::MAX] {
        assert_eq!(
            step_arena_with_vision(&mut a, &mut bots, invalid).unwrap_err(),
            ArenaError::Config(ConfigError::InvalidVisionSize(invalid))
        );
        assert_eq!(a.snapshot(), before);
        assert_eq!(bots[&SnakeId(1)].state(), &ExecutionState::Ready);
        assert!(bots[&SnakeId(1)].variables().is_empty());
    }
    step_arena(&mut a, &mut bots).unwrap();
    a.finish_manually();
    let after = a.snapshot();
    let vm_state = bots[&SnakeId(1)].state().clone();
    assert_eq!(
        step_arena(&mut a, &mut bots).unwrap_err(),
        ArenaError::MatchFinished
    );
    assert_eq!(a.snapshot(), after);
    assert_eq!(bots[&SnakeId(1)].state(), &vm_state);
    assert_eq!(bots[&SnakeId(1)].variables()["x"], "1");
}

#[test]
fn same_pre_tick_observation_of_shared_apple_does_not_allow_order_advantage() {
    for reverse in [false, true] {
        let mut starts = vec![
            SnakeConfig::straight("a", pos(3, 3), 3, Direction::Up).unwrap(),
            SnakeConfig::straight("b", pos(5, 3), 1, Direction::Down).unwrap(),
        ];
        if reverse {
            starts.reverse();
        }
        let mut a = Arena::new_competition(
            ArenaConfig {
                width: 8,
                height: 8,
                starting_snakes: starts,
                initial_food: vec![pos(4, 3)],
                ..ArenaConfig::default()
            },
            17,
            rules(1),
        )
        .unwrap();
        a.start().unwrap();
        let mut bots = BTreeMap::from([
            (
                SnakeId(1),
                compile("если клетка(1,0) = пища\n направо\nиначе\n вперед\nконец"),
            ),
            (
                SnakeId(2),
                compile("если клетка(1,0) = пища\n направо\nиначе\n вперед\nконец"),
            ),
        ]);
        let report = step_arena_with_vision(&mut a, &mut bots, 3).unwrap();
        assert!(report.failures.is_empty());
        assert_eq!(report.step.died.len(), 2);
        assert!(report.step.ate_food.is_empty());
        assert_eq!(a.food()[0].position, pos(4, 3));
        assert_eq!(a.state(), MatchState::Finished);
        assert_eq!(a.result().unwrap().winner, None);
    }
}

#[test]
fn real_runtime_error_eliminates_owner_without_blocking_others_that_tick() {
    let mut a = Arena::new_competition(
        ArenaConfig {
            width: 8,
            height: 8,
            starting_snakes: vec![
                SnakeConfig::straight("failed", pos(4, 4), 2, Direction::Up).unwrap(),
                SnakeConfig::straight("continues", pos(3, 4), 1, Direction::Down).unwrap(),
            ],
            ..ArenaConfig::default()
        },
        12,
        rules(0),
    )
    .unwrap();
    a.start().unwrap();
    let mut bots = BTreeMap::from([
        (SnakeId(1), compile("x = 1 / 0")),
        (SnakeId(2), compile("налево")),
    ]);
    let report = step_arena(&mut a, &mut bots).unwrap();
    assert!(report.failures.contains_key(&SnakeId(1)));
    assert_eq!(report.step.moved, [SnakeId(2)]);
    let snap = a.snapshot();
    assert_eq!(
        snap.snakes[0].status,
        SnakeStatus::Dead(DeathReason::BotFailure)
    );
    assert!(snap.snakes[0].segments.is_empty());
    assert_eq!(snap.snakes[1].head, pos(4, 4));
    assert_eq!(snap.snakes[1].status, SnakeStatus::Alive);
}

#[test]
fn mixed_strategies_controlled_random_seeds_match_manual_and_debug_ticking() {
    use arena_core::{
        BotAction, CellState, RandomSource, RelativeObservation, SeededRng, demo_starts,
    };
    use snake_dsl::step_arena_with_debug_frames;
    let strategies = [
        "если клетка(0,1) = свободно или клетка(0,1) = пища\n вперед\nиначе если клетка(1,0) = свободно или клетка(1,0) = пища\n направо\nиначе\n налево\nконец",
        "если клетка(-1,0) = свободно или клетка(-1,0) = пища\n налево\nиначе если клетка(0,1) = свободно или клетка(0,1) = пища\n вперед\nиначе\n направо\nконец",
        "направо\nналево",
        "налево\nнаправо",
        "x = 2", // default forward
        "x = 1 / 0",
    ];
    let mut ticks = 0;
    let mut grows = 0;
    let mut eliminated = 0;
    for seed in 0..64 {
        let mut rng = SeededRng::new(seed);
        let w = 4 + (rng.next_u64() % 13) as u16;
        let h = 4 + (rng.next_u64() % 13) as u16;
        let len = 1 + (rng.next_u64() % 3) as usize;
        let span = len + 1;
        let cap = (usize::from(w) / span * usize::from(h))
            .max(usize::from(h) / span * usize::from(w))
            .min(8);
        let n = 1 + (rng.next_u64() % cap as u64) as usize;
        let starts = demo_starts(w, h, n, len).unwrap();
        let config = ArenaConfig {
            width: w,
            height: h,
            max_steps: 20,
            starting_snakes: starts,
            end_when_one_snake_remains: n > 1,
            ..ArenaConfig::default()
        };
        let count = (rng.next_u64() % 5) as usize;
        let new_arena = || {
            let mut a = Arena::new_competition(config.clone(), seed, rules(count)).unwrap();
            a.start().unwrap();
            a
        };
        let (mut plain, mut debug, mut direct) = (new_arena(), new_arena(), new_arena());
        let vision = 3 + 2 * (rng.next_u64() % 5) as u16;
        while plain.state() != MatchState::Finished {
            ticks += 1;
            let snap = plain.snapshot();
            let mut normal_bots = BTreeMap::new();
            let mut debug_bots = BTreeMap::new();
            let mut frames = BTreeMap::new();
            let mut actions = Vec::new();
            let mut failures = Vec::new();
            for s in snap
                .snakes
                .iter()
                .filter(|s| s.status == SnakeStatus::Alive)
            {
                // Bias towards movement but occasionally exercise a disqualified bot.
                let pick = match rng.next_u64() % 23 {
                    22 => 5,
                    x => (x % 5) as usize,
                };
                let view = RelativeObservation::from_snapshot(&snap, s.id, vision, false).unwrap();
                let open = |p| matches!(view.cell_at(p), Some(CellState::Empty | CellState::Food));
                let turn = match pick {
                    0 => {
                        if open(pos(0, 1)) {
                            0
                        } else if open(pos(1, 0)) {
                            1
                        } else {
                            3
                        }
                    }
                    1 => {
                        if open(pos(-1, 0)) {
                            3
                        } else if open(pos(0, 1)) {
                            0
                        } else {
                            1
                        }
                    }
                    2 => 1,
                    3 => 3,
                    4 => 0,
                    _ => {
                        failures.push(s.id);
                        0
                    }
                };
                if pick != 5 {
                    actions.push(BotAction {
                        snake_id: s.id,
                        direction: compass(s.direction, turn),
                    });
                }
                let normal = compile(strategies[pick]);
                let debug_vm = compile(strategies[pick]);
                let frame = debug_vm.debug_step(&view, usize::MAX);
                assert!(frame.terminal);
                frames.insert(s.id, frame);
                normal_bots.insert(s.id, normal);
                debug_bots.insert(s.id, debug_vm);
            }
            let normal = step_arena_with_vision(&mut plain, &mut normal_bots, vision).unwrap();
            let debugged =
                step_arena_with_debug_frames(&mut debug, &mut debug_bots, vision, &frames)
                    .unwrap()
                    .unwrap();
            actions.reverse();
            failures.reverse();
            let manual = direct.step_with_disqualified(&actions, &failures).unwrap();
            assert_eq!(normal.step, debugged.step);
            assert_eq!(normal.failures, debugged.failures);
            assert_eq!(normal.step, manual);
            assert_eq!(plain.snapshot(), debug.snapshot());
            assert_eq!(plain.snapshot(), direct.snapshot());
            grows += manual.ate_food.len();
            eliminated += manual.died.len();
        }
    }
    eprintln!("mixed movement stress: {ticks} ticks, {grows} growths, {eliminated} deaths");
    assert!(
        ticks > 64 && grows > 0 && eliminated > 0,
        "{ticks} ticks, {grows} growths, {eliminated} deaths"
    );
}

#[test]
fn real_dsl_turn_into_tail_depends_on_simultaneous_food_growth() {
    use arena_core::RelativeObservation;
    use snake_dsl::step_arena_with_debug_frames;
    for growing in [false, true] {
        let config = ArenaConfig {
            width: 8,
            height: 8,
            starting_snakes: vec![
                SnakeConfig::straight("owner", pos(4, 3), 2, Direction::Right).unwrap(),
                SnakeConfig::straight("follower", pos(3, 4), 1, Direction::Left).unwrap(),
            ],
            initial_food: if growing { vec![pos(5, 3)] } else { vec![] },
            ..ArenaConfig::default()
        };
        let new_arena = || {
            let mut a =
                Arena::new_competition(config.clone(), 9, rules(usize::from(growing))).unwrap();
            a.start().unwrap();
            a
        };
        let (mut normal, mut debug) = (new_arena(), new_arena());
        let make_bots = || {
            BTreeMap::from([
                (SnakeId(1), compile("вперед")),
                (SnakeId(2), compile("направо")),
            ])
        };
        let mut plain_bots = make_bots();
        let mut debug_bots = make_bots();
        let snap = normal.snapshot();
        let frames = debug_bots
            .iter()
            .map(|(id, vm)| {
                let v = RelativeObservation::from_snapshot(&snap, *id, 3, false).unwrap();
                (*id, vm.debug_step(&v, usize::MAX))
            })
            .collect();
        let plain = step_arena_with_vision(&mut normal, &mut plain_bots, 3).unwrap();
        let debugged = step_arena_with_debug_frames(&mut debug, &mut debug_bots, 3, &frames)
            .unwrap()
            .unwrap();
        assert_eq!(plain.step, debugged.step);
        assert_eq!(normal.snapshot(), debug.snapshot());
        let after = normal.snapshot();
        assert_eq!(after.snakes[0].length, 2 + usize::from(growing));
        if growing {
            assert_eq!(
                after.snakes[1].status,
                SnakeStatus::Dead(DeathReason::SnakeBody {
                    position: pos(3, 3),
                    owner: SnakeId(1)
                })
            );
        } else {
            assert_eq!(after.snakes[1].head, pos(3, 3));
            assert_eq!(after.snakes[1].status, SnakeStatus::Alive);
        }
    }
}
