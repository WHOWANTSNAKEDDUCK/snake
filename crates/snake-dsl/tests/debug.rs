use arena_core::{
    Arena, ArenaConfig, CellState, Direction, Position, RelativeObservation, SnakeConfig, SnakeId,
    VisibleOpponent,
};
use snake_dsl::{
    DebugFrame, DebugValue, ErrorKind, Features, Interpreter, Limits, Program,
    step_arena_with_debug_frame, step_arena_with_vision,
};
use std::{collections::BTreeMap, sync::Arc};
fn program(source: &str) -> Interpreter {
    Program::prepare(source, Features::ADVANCED, Limits::default())
        .unwrap()
        .instantiate()
}
fn view() -> RelativeObservation {
    RelativeObservation {
        size: 11,
        direction: Direction::Up,
        cells: vec![vec![CellState::Empty; 11]; 11],
        food: vec![Position::new(1, 2), Position::new(-2, 1)],
        own_body: vec![Position::new(0, -1)],
        opponents: vec![
            VisibleOpponent {
                id: SnakeId(4),
                head: None,
                body: vec![Position::new(5, 2)],
            },
            VisibleOpponent {
                id: SnakeId(7),
                head: Some(Position::new(-1, 2)),
                body: vec![Position::new(-1, 1)],
            },
        ],
    }
}
fn trace(vm: &Interpreter, v: &RelativeObservation) -> Vec<DebugFrame> {
    let mut frame = vm.debug_step(v, 0);
    let mut result = vec![frame.clone()];
    for _ in 0..10_010 {
        if frame.terminal {
            return result;
        }
        let requested = frame.cursor + 1;
        frame = vm.debug_step(v, requested);
        if !frame.terminal {
            assert_eq!(frame.cursor, requested);
        }
        result.push(frame.clone());
    }
    panic!("debug replay did not terminate")
}
#[test]
fn trace_checks_actual_conditions_and_iteration_bindings() {
    let v = view();
    let vm = program(
        "сумма = 0\nдля каждого плод из еда\n если плод.x > 0\n  сумма = сумма + плод.y\n иначе если плод.y > 0\n  сумма = сумма + плод.x\n конец\nконец\nповторить 2 раз\n сумма = сумма + 1\nконец\nнаправо\nсумма = 999",
    );
    let t = trace(&vm, &v);
    assert!(t[0].variables.is_empty() && !t[0].terminal && t[0].location.is_none());
    assert_eq!(t[1].location.unwrap().line, 1);
    assert_eq!(t[1].variables["сумма"], DebugValue::Number(0));
    let actual = t
        .iter()
        .skip(1)
        .map(|f| f.location.unwrap().line)
        .collect::<Vec<_>>();
    assert_eq!(actual, [1, 2, 3, 4, 2, 3, 5, 6, 9, 10, 9, 10, 12]);
    assert_eq!(
        t[2].variables["плод"],
        DebugValue::Point(Position::new(1, 2))
    );
    assert!(t[3].last_condition.unwrap().value);
    assert_eq!(
        t[5].variables["плод"],
        DebugValue::Point(Position::new(-2, 1))
    );
    assert!(!t[6].last_condition.unwrap().value);
    assert!(t[7].last_condition.unwrap().value);
    assert_eq!(t.last().unwrap().variables["сумма"], DebugValue::Number(2));
    let terminal = t.last().unwrap();
    let decision = terminal.decision.unwrap();
    assert!(terminal.terminal && !decision.defaulted);
    assert_eq!(decision.direction, Direction::Right);
    assert_eq!(*terminal, vm.debug_step(&v, usize::MAX));
}
#[test]
fn arrays_are_typed_shared_and_only_contain_visible_objects() {
    let v = view();
    let vm = program(
        "плоды = еда\nкопия = плоды\nчасть = соперники\nсоперник = часть[0]\nскрытая_голова = соперник.голова\nтело = соперник.тело\nпроверка = есть_голова(соперник)\nклеточка = клетка(100,100)\nсвои = свое_тело",
    );
    let f = vm.debug_step(&v, usize::MAX);
    assert!(f.terminal && f.decision.unwrap().defaulted);
    let DebugValue::Array(a) = &f.variables["плоды"] else {
        panic!()
    };
    let DebugValue::Array(b) = &f.variables["копия"] else {
        panic!()
    };
    assert!(Arc::ptr_eq(a, b));
    assert_eq!(
        a.as_ref(),
        [DebugValue::Point(v.food[0]), DebugValue::Point(v.food[1])]
    );
    let DebugValue::Array(opponents) = &f.variables["часть"] else {
        panic!()
    };
    assert_eq!(opponents.len(), 2);
    let DebugValue::Opponent { id, head, body } = &f.variables["соперник"] else {
        panic!()
    };
    assert_eq!(*id, SnakeId(4));
    assert_eq!(*head, None);
    let DebugValue::Array(segments) = &f.variables["тело"] else {
        panic!()
    };
    assert!(Arc::ptr_eq(body, segments));
    assert_eq!(body.as_ref(), [DebugValue::Point(Position::new(5, 2))]);
    assert_eq!(f.variables["скрытая_голова"], DebugValue::Null);
    assert_eq!(f.variables["проверка"], DebugValue::Bool(false));
    assert_eq!(f.variables["клеточка"], DebugValue::Cell("невидимо"));
}
#[test]
fn step_debug_default_and_reset_are_same_as_normal() {
    for src in [
        "",
        "a = 1",
        "для каждого плод из еда\n a = плод.x\nконец",
        "если количество(еда) > 0\n а = 2\nконец\nб = 3",
        "направо\nналево",
        "если ложь\nналево\nконец",
    ] {
        let mut vm = program(src);
        let mut v = view();
        for d in Direction::ALL {
            v.direction = d;
            let t = trace(&vm, &v);
            let f = t.last().unwrap();
            let dir = vm.decide(&v).unwrap();
            assert_eq!(f.decision.unwrap().direction, dir);
            let strings = f
                .variables
                .iter()
                .map(|(k, v)| (k.clone(), v.short_display()))
                .collect::<BTreeMap<_, _>>();
            assert_eq!(&strings, vm.variables());
            let last = vm.last_move();
            let state = vm.state().clone();
            let mut vm2 = program(src);
            vm2.apply_debug_frame(f);
            assert_eq!(vm2.variables(), vm.variables());
            assert_eq!(vm2.last_move(), last);
            assert_eq!(vm2.state(), &state);
            v.food.clear();
            assert!(vm.debug_step(&v, 0).variables.is_empty());
        }
    }
}
#[test]
fn errors_and_resource_limits_match_normal_execution() {
    for (src, l) in [
        ("a = 9\nb = 1/0\nнаправо", Limits::default()),
        (
            "a = 0\nповторить 1000 раз\n a = a + 1\nконец",
            Limits {
                operations_per_step: 32,
                ..Limits::default()
            },
        ),
        ("a = соперники[0].голова.x", Limits::default()),
    ] {
        let mut vm = Program::prepare(src, Features::ADVANCED, l)
            .unwrap()
            .instantiate();
        let v = view();
        let f = trace(&vm, &v).pop().unwrap();
        let whole = vm.debug_step(&v, usize::MAX);
        assert_eq!(f, whole);
        assert!(f.terminal && f.decision.is_none());
        let error = vm.decide(&v).unwrap_err();
        assert_eq!(f.error.as_ref(), Some(&error));
        assert_eq!(f.location, Some(error.location));
        assert_eq!(
            f.variables
                .iter()
                .map(|(k, v)| (k.clone(), v.short_display()))
                .collect::<BTreeMap<_, _>>(),
            *vm.variables()
        );
    }
}
#[test]
fn observation_is_frozen_until_terminal_and_other_bots_move_simultaneously() {
    let config = ArenaConfig {
        width: 9,
        height: 8,
        auto_spawn_food: false,
        initial_food: vec![Position::new(5, 2)],
        starting_snakes: vec![
            SnakeConfig::straight("a", Position::new(3, 3), 2, Direction::Right).unwrap(),
            SnakeConfig::straight("b", Position::new(5, 4), 2, Direction::Left).unwrap(),
        ],
        ..ArenaConfig::default()
    };
    let mut debug_arena = Arena::new(config.clone(), 1).unwrap();
    debug_arena.start().unwrap();
    let mut ordinary = Arena::new(config, 1).unwrap();
    ordinary.start().unwrap();
    let p = "цели = еда\nесли количество(цели) > 0\n налево\nиначе\n вперед\nконец";
    let create = || BTreeMap::from([(SnakeId(1), program(p)), (SnakeId(2), program("вперед"))]);
    let mut debug = create();
    let mut normal = create();
    let snapshot = debug_arena.snapshot();
    let obs = RelativeObservation::from_snapshot(&snapshot, SnakeId(1), 11, false).unwrap();
    let frame = debug[&SnakeId(1)].debug_step(&obs, 1);
    assert!(!frame.terminal);
    assert!(
        step_arena_with_debug_frame(&mut debug_arena, &mut debug, 11, SnakeId(1), &frame)
            .unwrap()
            .is_none()
    );
    assert_eq!(debug_arena.snapshot(), snapshot);
    assert!(debug[&SnakeId(1)].variables().is_empty());
    let f = debug[&SnakeId(1)].debug_step(&obs, usize::MAX);
    let a = step_arena_with_debug_frame(&mut debug_arena, &mut debug, 11, SnakeId(1), &f)
        .unwrap()
        .unwrap();
    let b = step_arena_with_vision(&mut ordinary, &mut normal, 11).unwrap();
    assert_eq!(a.failures, b.failures);
    assert_eq!(debug_arena.snapshot(), ordinary.snapshot());
    for id in [SnakeId(1), SnakeId(2)] {
        assert_eq!(debug[&id].variables(), normal[&id].variables());
        assert_eq!(debug[&id].last_move(), normal[&id].last_move());
    }
}
#[test]
fn debug_terminal_failure_disqualifies_only_selected_bot() {
    let mut arena = Arena::new(
        ArenaConfig {
            width: 10,
            height: 8,
            auto_spawn_food: false,
            starting_snakes: vec![
                SnakeConfig::straight("a", Position::new(2, 2), 1, Direction::Right).unwrap(),
                SnakeConfig::straight("b", Position::new(6, 5), 1, Direction::Left).unwrap(),
            ],
            ..ArenaConfig::default()
        },
        1,
    )
    .unwrap();
    arena.start().unwrap();
    let obs = RelativeObservation::from_snapshot(&arena.snapshot(), SnakeId(1), 11, false).unwrap();
    let mut bots = BTreeMap::from([
        (SnakeId(1), program("a = 5\n b = 1/0")),
        (SnakeId(2), program("вперед")),
    ]);
    let f = bots[&SnakeId(1)].debug_step(&obs, usize::MAX);
    assert!(f.terminal);
    let report = step_arena_with_debug_frame(&mut arena, &mut bots, 11, SnakeId(1), &f)
        .unwrap()
        .unwrap();
    assert_eq!(report.failures[&SnakeId(1)].kind, ErrorKind::Runtime);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(arena.snakes()[1].head(), Position::new(5, 5));
    assert_eq!(bots[&SnakeId(1)].variables()["a"], "5");
}

#[test]
fn multi_frame_rejects_partial_or_wrong_ids_before_mutating_and_runs_once_for_all() {
    use snake_dsl::step_arena_with_debug_frames;
    let config = ArenaConfig {
        width: 22,
        height: 20,
        auto_spawn_food: false,
        initial_food: vec![Position::new(6, 2)],
        max_snakes: 8,
        starting_snakes: (0..8)
            .map(|i| {
                SnakeConfig::straight(
                    format!("bot-{i}"),
                    Position::new(4, 2 + 2 * i),
                    2,
                    Direction::Right,
                )
                .unwrap()
            })
            .collect(),
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config.clone(), 1).unwrap();
    let mut normal = Arena::new(config, 1).unwrap();
    arena.start().unwrap();
    normal.start().unwrap();
    let sources = [
        "х = 1\nвперед",
        "х = 2\nналево",
        "х = 3\nнаправо",
        "х = 4",
        "х = 5\nвперед",
        "х = 6\nналево",
        "х = 7\nвперед",
        "х = 8\nа = 1/0",
    ];
    let create = || {
        sources
            .iter()
            .enumerate()
            .map(|(i, s)| (SnakeId(i as u32 + 1), program(s)))
            .collect::<BTreeMap<_, _>>()
    };
    let mut bots = create();
    let mut ordinary = create();
    let snapshot = arena.snapshot();
    let observer = |id| RelativeObservation::from_snapshot(&snapshot, id, 11, false).unwrap();
    let frames = bots
        .iter()
        .map(|(&id, vm)| (id, vm.debug_step(&observer(id), usize::MAX)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(frames.len(), 8);
    let unchanged = |a: &Arena, b: &BTreeMap<SnakeId, Interpreter>| {
        assert_eq!(a.snapshot(), snapshot);
        assert!(
            b.values()
                .all(|v| v.variables().is_empty() && v.last_move().is_none())
        );
    };
    let mut partial = frames.clone();
    partial.insert(
        SnakeId(1),
        bots[&SnakeId(1)].debug_step(&observer(SnakeId(1)), 1),
    );
    assert!(
        step_arena_with_debug_frames(&mut arena, &mut bots, 11, &partial)
            .unwrap()
            .is_none()
    );
    unchanged(&arena, &bots);
    let mut unknown = frames.clone();
    unknown.insert(SnakeId(99), frames[&SnakeId(1)].clone());
    assert!(matches!(
        step_arena_with_debug_frames(&mut arena, &mut bots, 11, &unknown),
        Err(arena_core::ArenaError::UnknownSnake(SnakeId(99)))
    ));
    unchanged(&arena, &bots);
    assert!(step_arena_with_debug_frames(&mut arena, &mut bots, 4, &frames).is_err());
    unchanged(&arena, &bots);
    let multi = step_arena_with_debug_frames(&mut arena, &mut bots, 11, &frames)
        .unwrap()
        .unwrap();
    let plain = step_arena_with_vision(&mut normal, &mut ordinary, 11).unwrap();
    assert_eq!(multi.failures, plain.failures);
    assert_eq!(multi.failures.len(), 1);
    assert!(multi.failures.contains_key(&SnakeId(8)));
    assert_eq!(arena.snapshot(), normal.snapshot());
    assert_eq!(arena.logical_step(), 1);
    for id in frames.keys() {
        assert_eq!(bots[id].variables(), ordinary[id].variables());
        assert_eq!(bots[id].state(), ordinary[id].state());
        assert_eq!(bots[id].last_move(), ordinary[id].last_move());
    }
    let after = arena.snapshot();
    let before_vars = bots
        .iter()
        .map(|(&id, vm)| (id, vm.variables().clone()))
        .collect::<BTreeMap<_, _>>();
    assert!(matches!(
        step_arena_with_debug_frames(&mut arena, &mut bots, 11, &frames),
        Err(arena_core::ArenaError::InactiveSnake(SnakeId(8)))
    ));
    assert_eq!(arena.snapshot(), after);
    for (id, vm) in bots {
        assert_eq!(vm.variables(), &before_vars[&id]);
    }
}

#[test]
fn provided_multiple_terminal_frames_are_not_reexecuted() {
    use snake_dsl::step_arena_with_debug_frames;
    let mut arena = Arena::new(
        ArenaConfig {
            width: 12,
            height: 10,
            auto_spawn_food: false,
            starting_snakes: vec![
                SnakeConfig::straight("a", Position::new(3, 3), 1, Direction::Right).unwrap(),
                SnakeConfig::straight("b", Position::new(7, 7), 1, Direction::Up).unwrap(),
            ],
            ..ArenaConfig::default()
        },
        1,
    )
    .unwrap();
    arena.start().unwrap();
    let snapshot = arena.snapshot();
    let mut bots = BTreeMap::new();
    let mut frames = BTreeMap::new();
    for (&id, src) in [
        (SnakeId(1), "х = 3\nналево"),
        (SnakeId(2), "х = 7\nнаправо"),
    ]
    .iter()
    .map(|(id, src)| (id, *src))
    {
        let v = RelativeObservation::from_snapshot(&snapshot, id, 11, false).unwrap();
        frames.insert(id, program(src).debug_step(&v, usize::MAX));
        // Тестовая заглушка: доказываем, что уже рассчитанные кадры не исполняются повторно.
        // В приложении эти кадры всегда привязаны к исходной программе.
        bots.insert(
            id,
            program("повторить 1000 раз\n повторить 1000 раз\n конец\nконец"),
        );
    }
    let report = step_arena_with_debug_frames(&mut arena, &mut bots, 11, &frames)
        .unwrap()
        .unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(arena.snakes()[0].head(), Position::new(3, 2));
    assert_eq!(arena.snakes()[1].head(), Position::new(8, 7));
    assert_eq!(bots[&SnakeId(1)].variables()["х"], "3");
    assert_eq!(bots[&SnakeId(2)].variables()["х"], "7");
}
