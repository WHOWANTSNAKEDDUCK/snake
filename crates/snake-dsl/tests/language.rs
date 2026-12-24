use arena_core::{
    Arena, ArenaConfig, CellState, DeathReason, Direction, Position, RelativeObservation,
    SnakeConfig, SnakeId, SnakeStatus, VisibleOpponent,
};
use snake_dsl::{
    ErrorKind, ExecutionState, Features, Limits, Location, Program, step_arena,
    step_arena_with_vision,
};
use std::collections::BTreeMap;
fn program(s: &str) -> Program {
    Program::prepare(s, Features::ADVANCED, Limits::default()).unwrap()
}
fn game(right_x: i32) -> Arena {
    let mut a = Arena::new(
        ArenaConfig {
            width: 8,
            height: 6,
            auto_spawn_food: false,
            initial_food: vec![Position::new(1, 0)],
            obstacles: vec![Position::new(0, 0)],
            starting_snakes: vec![
                SnakeConfig::straight("Первая", Position::new(1, 1), 1, Direction::Right).unwrap(),
                SnakeConfig::straight("Вторая", Position::new(right_x, 1), 1, Direction::Down)
                    .unwrap(),
            ],
            ..ArenaConfig::default()
        },
        17,
    )
    .unwrap();
    a.start().unwrap();
    a
}
fn view() -> RelativeObservation {
    RelativeObservation::from_snapshot(&game(3).snapshot(), SnakeId(1), 11, false).unwrap()
}
fn blank() -> RelativeObservation {
    let mut cells = vec![vec![CellState::Empty; 11]; 11];
    cells[5][5] = CellState::OwnHead;
    RelativeObservation {
        size: 11,
        direction: Direction::Up,
        cells,
        food: vec![],
        opponents: vec![],
        own_body: vec![],
    }
}
#[test]
fn cyrillic_commands_windows_newlines_comments_and_indentation() {
    let src = "# первая строка\r\n  Если   истина # выбор\r\n    ВПЕРЁД\r\n  иначе\r\n    налево\r\n  конец\r\n";
    let mut v = view();
    let mut vm = program(src).instantiate();
    for d in Direction::ALL {
        v.direction = d;
        assert_eq!(vm.decide(&v).unwrap(), d);
        assert_eq!(vm.last_move(), Some(Location { line: 3, column: 5 }));
    }
}
#[test]
fn resets_variables_each_tick_first_direction_only_and_default_forward() {
    let mut vm = program("если количество(еда) > 0\n x = 1\n налево\nконец\nу = 2").instantiate();
    let mut v = blank();
    v.food.push(Position::new(1, 0));
    for d in Direction::ALL {
        v.direction = d;
        assert_eq!(vm.decide(&v).unwrap(), d.left());
        assert_eq!(vm.variables()["x"], "1");
        assert!(!vm.variables().contains_key("у"));
    }
    v.food.clear();
    assert_eq!(vm.decide(&v).unwrap(), v.direction);
    assert!(!vm.variables().contains_key("x"));
    assert_eq!(vm.variables()["у"], "2");
    assert_eq!(vm.last_move(), None);
    assert_eq!(vm.state(), &ExecutionState::Finished);
    vm.restart();
    assert_eq!(vm.state(), &ExecutionState::Ready);
    assert!(vm.variables().is_empty());
    assert_eq!(program("").instantiate().decide(&v).unwrap(), v.direction);
}
#[test]
fn loops_conditionals_and_logic() {
    let src = "счет = 0\nповторить 3 раз\n повторить 2 раз\n счет = счет + 1\n конец\nконец\nесли ложь\n налево\nиначе если не счет < 3 и 2 * (1 + 2) = 6 или ложь\n направо\nиначе\n вперед\nконец";
    let mut vm = program(src).instantiate();
    for _ in 0..3 {
        assert_eq!(vm.decide(&blank()).unwrap(), Direction::Right);
        assert_eq!(vm.variables()["счет"], "6");
    }
}
#[test]
fn index_collection_properties_and_hidden_head() {
    let mut v = blank();
    v.own_body = vec![Position::new(0, -1)];
    v.opponents = vec![VisibleOpponent {
        id: SnakeId(8),
        head: None,
        body: vec![Position::new(1, 2), Position::new(2, 3)],
    }];
    let mut vm=program("сумма = 0\nдля каждого с из соперники\n для каждого п из с.тело\n сумма = сумма + п.x\n конец\nконец\nесли соперники[0].id = 8 и соперники[0].голова = нет и не есть_голова(соперники[0]) и количество(соперники[0].тело) = 2 и свое_тело[0].y = -1 и сумма = 3\n налево\nконец").instantiate();
    assert_eq!(vm.decide(&v).unwrap(), Direction::Left);
    assert!(
        program("x = соперники[0].голова.x")
            .instantiate()
            .decide(&v)
            .unwrap_err()
            .message
            .contains("не видна")
    );
    assert!(
        program("x = соперники[0].тело[2]")
            .instantiate()
            .decide(&v)
            .unwrap_err()
            .message
            .contains("Индекс")
    );
    assert_eq!(
        program("если ложь и соперники[0].голова.x = 1\nналево\nконец")
            .instantiate()
            .decide(&v)
            .unwrap(),
        Direction::Up
    );
}
#[test]
fn precise_cells_bounds_and_checked_arithmetic() {
    let mut v = blank();
    v.cells[8][7] = CellState::Obstacle;
    let mut vm=program("если клетка(2,3) = стена и клетка(9223372036854775807,0) = невидимо и клетка(-6,0) = невидимо и модуль(-7) % 4 = 3 и -9 / 2 = -4\nнаправо\nконец").instantiate();
    assert_eq!(vm.decide(&v).unwrap(), Direction::Right);
    for s in [
        "а = 1/0",
        "а = 1%0",
        "а = 9223372036854775807 + 1",
        "а = еда[-1]",
    ] {
        assert!(program(s).instantiate().decide(&v).is_err());
    }
}
#[test]
fn syntax_diagnostics_have_character_columns_and_russian_hints() {
    let bad = |s| Program::check(s, Features::ADVANCED, Limits::default()).unwrap_err();
    assert_eq!(
        bad("а = 1\n    тест = а @ 2").location,
        Location {
            line: 2,
            column: 14
        }
    );
    for (s, hint) in [
        ("если истина\nвперед", "конец"),
        ("x = еда.z", "свойства"),
        ("если 7\nконец", "условие"),
        ("x = верх", "имя"),
        ("x = количество(9)", "массив"),
        (" x = еда[истина]", "Индекс"),
    ] {
        assert!(bad(s).message.contains(hint), "{s}");
    }
    for s in [
        "конец",
        "иначе",
        "вверх",
        "вниз",
        "влево",
        "вправо",
        "разворот",
        "повторять всегда\nконец",
        "пока истина\nконец",
        "x = ближайшая_еда()",
        "x = 5 *",
        "если истина\nиначе\nиначе\nконец",
    ] {
        assert!(
            Program::check(s, Features::ADVANCED, Limits::default()).is_err(),
            "{s}"
        )
    }
}
#[test]
fn levels_and_custom_features_enforced() {
    for (f, s) in [
        (Features::BEGINNER, "повторить 2 раз\nвперед\nконец"),
        (Features::INTERMEDIATE, "если истина\nналево\nконец"),
        (
            Features {
                logic: false,
                ..Features::ADVANCED
            },
            "если не ложь\nвперед\nконец",
        ),
    ] {
        assert_eq!(
            Program::prepare(s, f, Limits::default()).unwrap_err().kind,
            ErrorKind::ForbiddenConstruct
        );
    }
}
#[test]
fn resource_limits_cover_empty_loops_and_expressions() {
    let d = Limits::default();
    for (s, l) in [
        (
            "вперед",
            Limits {
                source_bytes: 5,
                ..d
            },
        ),
        (
            "вперед\nналево",
            Limits {
                instructions: 1,
                ..d
            },
        ),
        (
            "повторить 2 раз\n повторить 2 раз\n вперед\n конец\nконец",
            Limits { nesting: 1, ..d },
        ),
        (
            "повторить 2 раз\nконец",
            Limits {
                repetitions: 1,
                ..d
            },
        ),
    ] {
        assert_eq!(
            Program::prepare(s, Features::ADVANCED, l).unwrap_err().kind,
            ErrorKind::Limit
        );
    }
    for s in [
        "повторить 300 раз\nконец",
        "x = 1 + 2 * 3 + 4",
        "повторить 300 раз\nповторить 300 раз\nконец\nконец",
    ] {
        let mut vm = Program::prepare(
            s,
            Features::ADVANCED,
            Limits {
                operations_per_step: 4,
                ..d
            },
        )
        .unwrap()
        .instantiate();
        let err = vm.decide(&blank()).unwrap_err();
        assert_eq!(err.kind, ErrorKind::OperationBudget);
        assert_eq!(vm.state(), &ExecutionState::Failed(err));
    }
    assert!(
        Program::check(
            &format!("x = {}1{}", "(".repeat(60), ")".repeat(60)),
            Features::ADVANCED,
            d
        )
        .is_err()
    );
}
#[test]
fn same_snapshot_bots_collide_deterministically() {
    let run = || {
        let mut a = game(3);
        let mut bots = BTreeMap::from([
            (
                SnakeId(1),
                program("если клетка(0,1) = свободно\nвперед\nконец").instantiate(),
            ),
            (
                SnakeId(2),
                program("если клетка(1,0) = свободно\nнаправо\nконец").instantiate(),
            ),
        ]);
        assert!(step_arena(&mut a, &mut bots).unwrap().failures.is_empty());
        let snap = a.snapshot();
        assert_eq!(snap.snakes.iter().filter(|s|matches!(s.status,SnakeStatus::Dead(DeathReason::HeadCollision{position}) if position==Position::new(2,1))).count(),2);
        snap
    };
    assert_eq!(run(), run());
}
#[test]
fn runtime_error_does_not_stop_other_bot() {
    let mut a = game(4);
    let mut bots = BTreeMap::from([
        (SnakeId(1), program("x = 1/0").instantiate()),
        (SnakeId(2), program("направо").instantiate()),
    ]);
    let report = step_arena_with_vision(&mut a, &mut bots, 3).unwrap();
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures.contains_key(&SnakeId(1)));
    assert_eq!(
        a.observe(SnakeId(2)).unwrap().own_snake.head,
        Position::new(3, 1)
    );
}
#[test]
fn accepted_strategy_distances_vs_heads_safety_and_nearest_food() {
    let mut v = blank();
    v.food = vec![Position::new(0, 2), Position::new(-3, 0)];
    for p in &v.food {
        v.cells[(p.y + 5) as usize][(p.x + 5) as usize] = CellState::Food
    }
    let mut vm = program(include_str!(
        "../../../bots/dsl-examples/09-competitive-food.snake"
    ))
    .instantiate();
    assert_eq!(vm.decide(&v).unwrap(), Direction::Up);
    v.opponents.push(VisibleOpponent {
        id: SnakeId(2),
        head: Some(Position::new(0, 3)),
        body: vec![],
    });
    v.cells[8][5] = CellState::OtherSnakeHead(SnakeId(2));
    assert_eq!(vm.decide(&v).unwrap(), Direction::Left);
    assert_eq!(vm.variables()["цель_х"], "-3");
    v.cells[5][4] = CellState::Obstacle;
    assert_ne!(vm.decide(&v).unwrap(), Direction::Left);
    v.opponents[0].head = None;
    v.cells[5][4] = CellState::Empty;
    assert_eq!(vm.decide(&v).unwrap(), Direction::Up);
}
#[test]
fn examples_prepare_at_the_intended_levels_and_yield_a_move() {
    for (f, s) in [
        (
            Features::BEGINNER,
            include_str!("../../../bots/dsl-examples/01-right.snake"),
        ),
        (
            Features::BEGINNER,
            include_str!("../../../bots/dsl-examples/02-corners.snake"),
        ),
        (
            Features::INTERMEDIATE,
            include_str!("../../../bots/dsl-examples/03-count.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/04-square.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/05-wall.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/06-food.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/07-obstacles.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/08-neighbors.snake"),
        ),
        (
            Features::ADVANCED,
            include_str!("../../../bots/dsl-examples/09-competitive-food.snake"),
        ),
    ] {
        Program::prepare(s, f, Limits::default())
            .unwrap()
            .instantiate()
            .decide(&view())
            .unwrap();
    }
}

#[test]
fn invalid_vision_size_is_configuration_error_not_disqualification() {
    let mut a = game(4);
    let before = a.snapshot();
    let mut bots = BTreeMap::from([(SnakeId(1), program("вперед").instantiate())]);
    assert!(matches!(
        step_arena_with_vision(&mut a, &mut bots, 4),
        Err(arena_core::ArenaError::Config(
            arena_core::ConfigError::InvalidVisionSize(4)
        ))
    ));
    assert_eq!(before, a.snapshot());
    assert_eq!(bots[&SnakeId(1)].state(), &ExecutionState::Ready);
}
#[test]
fn empty_foreach_does_not_replace_missing_local_with_cell_constant() {
    let mut vm = program("для каждого яблоко из еда\nконец\nплод = яблоко").instantiate();
    let e = vm.decide(&blank()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Runtime);
    assert!(e.message.contains("не присвоено"));
}

#[test]
fn every_shipped_demo_and_example_prepares_and_runs_on_advanced() {
    let bots = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bots");
    for (dir, min_count) in [("demo", 6), ("dsl-examples", 9)] {
        let files = std::fs::read_dir(bots.join(dir))
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("snake"))
            .collect::<Vec<_>>();
        assert!(files.len() >= min_count);
        for file in files {
            let src = std::fs::read_to_string(&file).unwrap();
            let mut vm = Program::prepare(&src, Features::ADVANCED, Limits::default())
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
                .instantiate();
            for v in [blank(), view()] {
                vm.decide(&v)
                    .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            }
        }
    }
}

#[test]
fn short_tutorial_snippets_parse_and_run_on_empty_or_visible_objects() {
    let v = view();
    let mut objects = blank();
    objects.food.push(Position::new(1, 2));
    objects.opponents.push(VisibleOpponent {
        id: SnakeId(4),
        head: Some(Position::new(2, 1)),
        body: vec![Position::new(3, 1)],
    });
    objects.opponents.push(VisibleOpponent {
        id: SnakeId(5),
        head: None,
        body: vec![Position::new(4, 4)],
    });
    let sources = [
        "вперед",
        "если клетка(0,1) = стена\n направо\nиначе\n вперед\nконец",
        "сумма = 0\nповторить 3 раз\n сумма = сумма + 1\nконец\nвперед",
        "если количество(еда) > 0\n цель = еда[0]\n x = цель.x\nконец\nвперед",
        "минимум = 9999\nдля каждого плод из еда\n расстояние = модуль(плод.x) + модуль(плод.y)\n если расстояние < минимум\n минимум = расстояние\n конец\nконец\nвперед",
        "для каждого с из соперники\n если есть_голова(с)\n x = с.голова.x\n конец\n для каждого п из с.тело\n y = п.y\n конец\nконец\nвперед",
        "если клетка(0,1) = свободно или клетка(0,1) = пища\n вперед\nиначе если клетка(1,0) = свободно или клетка(1,0) = пища\n направо\nиначе\n налево\nконец",
    ];
    for source in sources {
        let mut vm = program(source).instantiate();
        for observation in [&v, &objects, &blank()] {
            vm.decide(observation)
                .unwrap_or_else(|e| panic!("{source}: {e}"));
        }
    }
}
