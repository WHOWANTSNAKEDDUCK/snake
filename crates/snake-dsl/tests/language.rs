use std::collections::BTreeMap;

use arena_core::{
    Arena, ArenaConfig, BotObservation, Direction, Food, FoodKind, Position, SnakeConfig,
};
use snake_dsl::{ErrorKind, ExecutionState, Features, Limits, Location, Program, step_arena};

fn program(source: &str) -> Program {
    Program::prepare(source, Features::ADVANCED, Limits::default()).unwrap()
}

fn game(right_x: i32) -> Arena {
    let mut arena = Arena::new(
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
    arena.start().unwrap();
    arena
}

fn view() -> BotObservation {
    let arena = game(3);
    arena.observe(arena.snakes()[0].id()).unwrap()
}

#[test]
fn cyrillic_commands_windows_newlines_comments_and_indentation() {
    use Direction::*;
    let mut vm = program(" # Привет\r\n\tвверх # Ход\r\n\r\n    вправо\nвниз\nвлево").instantiate();
    for expected in [Up, Right, Down, Left] {
        assert_eq!(vm.decide(&view()).unwrap(), expected);
        assert_eq!(vm.state(), &ExecutionState::Suspended);
    }
    assert_eq!(
        vm.decide(&view()).unwrap_err().kind,
        ErrorKind::ProgramEnded
    );
    assert_eq!(vm.state(), &ExecutionState::Finished);
}

#[test]
fn nested_loops_resume_independently_and_restart() {
    use Direction::*;
    let source = program(
        "повторить 2 раз\n повторить 2 раз\n если сверху еда\n вверх\n конец\n конец\n вправо\nконец\nповторить 0 раз\n вниз\nконец\nвлево",
    );
    let mut first = source.instantiate();
    let mut second = source.instantiate();
    let observation = view();
    for expected in [Up, Up, Right, Up, Up, Right, Left] {
        assert_eq!(first.decide(&observation).unwrap(), expected);
    }
    assert_eq!(second.state(), &ExecutionState::Ready);
    assert_eq!(second.decide(&observation).unwrap(), Up);
    first.restart();
    assert_eq!(first.location(), Location { line: 1, column: 1 });
    assert_eq!(first.decide(&observation).unwrap(), Up);
}

#[test]
fn conditional_loop_reads_new_snapshot_and_uses_else_if() {
    let mut vm = program("пока справа свободно\n вправо\nконец\nесли справа еда\n вверх\nиначе если справа змейка\n вниз\nиначе\n влево\nконец").instantiate();
    let mut observation = view();
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Right);
    observation.own_snake.head = Position::new(2, 1);
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Down);
    observation.other_snakes.clear();
    observation.obstacles.push(Position::new(3, 1));
    vm.restart();
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Left);
    vm.restart();
    observation.obstacles.pop();
    observation.food.push(Food {
        position: Position::new(3, 1),
        kind: FoodKind::Normal,
    });
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Right);
}

#[test]
fn predicates_and_logical_precedence() {
    let mut observation = view();
    observation.own_snake.head = Position::new(1, 0);
    let mut vm = program("если сверху стена или слева препятствие и не справа свободно\n вверх\nиначе\n вниз\nконец\nесли слева препятствие и не не справа свободно\n вправо\nиначе\n влево\nконец").instantiate();
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Up);
    assert_eq!(vm.decide(&observation).unwrap(), Direction::Right);
}

#[test]
fn syntax_diagnostics_have_character_columns_and_russian_hints() {
    let err = |source| Program::check(source, Features::ADVANCED, Limits::default()).unwrap_err();
    let typo = err("\n# текст\n  впрво");
    assert_eq!(typo.location, Location { line: 3, column: 3 });
    assert_eq!(typo.kind, ErrorKind::Syntax);
    assert!(typo.message.contains("«вправо»"));
    let count = err("повторить пять раз\nконец");
    assert_eq!(count.location.column, 11);
    assert!(count.message.contains("количество повторений"));
    assert!(err("повторять всегда\n вправо").message.contains("«конец»"));
    for source in [
        "конец",
        "иначе",
        "вверх вниз",
        "если справа\nконец",
        "# пусто",
        "повторять раз\nконец",
    ] {
        assert_eq!(err(source).kind, ErrorKind::Syntax);
    }
}

#[test]
fn levels_and_custom_features_are_enforced_at_preparation() {
    for (features, source) in [
        (Features::BEGINNER, "повторить 2 раз\n вверх\nконец"),
        (Features::INTERMEDIATE, "если сверху еда\n вверх\nконец"),
        (Features::INTERMEDIATE, "пока сверху еда\n вверх\nконец"),
        (
            Features {
                logic: false,
                energy: false,
                ..Features::ADVANCED
            },
            "если не сверху еда\n вверх\nконец",
        ),
    ] {
        assert_eq!(
            Program::prepare(source, features, Limits::default())
                .unwrap_err()
                .kind,
            ErrorKind::ForbiddenConstruct
        );
    }
}

#[test]
fn limits_and_nonmoving_infinite_loops() {
    let defaults = Limits::default();
    for (source, limits) in [
        (
            "вправо",
            Limits {
                source_bytes: 11,
                ..defaults
            },
        ),
        (
            "вправо\nвлево",
            Limits {
                instructions: 1,
                ..defaults
            },
        ),
        (
            "повторять всегда\n повторять всегда\n конец\nконец",
            Limits {
                nesting: 1,
                ..defaults
            },
        ),
        (
            "повторить 2 раз\n вправо\nконец",
            Limits {
                repetitions: 1,
                ..defaults
            },
        ),
    ] {
        assert_eq!(
            Program::check(source, Features::ADVANCED, limits)
                .unwrap_err()
                .kind,
            ErrorKind::Limit
        );
    }
    let limits = Limits {
        operations_per_step: 4,
        ..defaults
    };
    for source in [
        "повторять всегда\nконец",
        "пока сверху еда\nконец",
        "повторять всегда\n если справа еда\n вправо\n конец\nконец",
    ] {
        let mut vm = Program::prepare(source, Features::ADVANCED, limits)
            .unwrap()
            .instantiate();
        let error = vm.decide(&view()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::OperationBudget);
        assert_eq!(vm.decide(&view()).unwrap_err(), error);
        assert_eq!(vm.state(), &ExecutionState::Failed(error));
    }
}

#[test]
fn both_bots_see_the_same_free_cell_and_collide_deterministically() {
    let run = || {
        let mut arena = game(3);
        let mut interpreters = arena
            .snakes()
            .iter()
            .zip([
                "если справа свободно\n вправо\nиначе\n вниз\nконец",
                "если слева свободно\n влево\nиначе\n вниз\nконец",
            ])
            .map(|(snake, source)| (snake.id(), program(source).instantiate()))
            .collect();
        let report = step_arena(&mut arena, &mut interpreters).unwrap();
        assert!(report.failures.is_empty());
        let snapshot = arena.snapshot();
        assert_eq!(snapshot.snakes.iter().filter(|snake| matches!(snake.status, arena_core::SnakeStatus::Dead(arena_core::DeathReason::HeadCollision { position }) if position == Position::new(2, 1))).count(), 2);
        snapshot
    };
    assert_eq!(run(), run());
}

#[test]
fn failure_does_not_stop_the_other_bot() {
    let mut arena = game(4);
    let first = arena.snakes()[0].id();
    let second = arena.snakes()[1].id();
    let mut interpreters = BTreeMap::from([
        (first, program("повторять всегда\nконец").instantiate()),
        (second, program("влево").instantiate()),
    ]);
    let report = step_arena(&mut arena, &mut interpreters).unwrap();
    assert_eq!(report.failures[&first].kind, ErrorKind::OperationBudget);
    assert!(arena.observe(first).is_none());
    assert_eq!(
        arena.observe(second).unwrap().own_snake.head,
        Position::new(3, 1)
    );
}

#[test]
fn core_ignores_reverse_then_disqualifies_program_that_ends() {
    let mut arena = Arena::new(
        ArenaConfig {
            auto_spawn_food: false,
            starting_snakes: vec![
                SnakeConfig::straight("Первая", Position::new(3, 2), 2, Direction::Right).unwrap(),
            ],
            ..ArenaConfig::default()
        },
        17,
    )
    .unwrap();
    arena.start().unwrap();
    let id = arena.snakes()[0].id();
    let mut interpreters = BTreeMap::from([(id, program("влево").instantiate())]);
    assert!(
        step_arena(&mut arena, &mut interpreters)
            .unwrap()
            .failures
            .is_empty()
    );
    assert_eq!(
        arena.observe(id).unwrap().own_snake.head,
        Position::new(4, 2)
    );
    let report = step_arena(&mut arena, &mut interpreters).unwrap();
    assert_eq!(report.failures[&id].kind, ErrorKind::ProgramEnded);
    assert!(arena.observe(id).is_none());
}

#[test]
fn examples_prepare_at_the_intended_levels_and_yield_a_move() {
    for (level, source) in [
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
            Features::INTERMEDIATE,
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
    ] {
        assert!(
            Program::prepare(source, level, Limits::default())
                .unwrap()
                .instantiate()
                .decide(&view())
                .is_ok()
        );
    }
}
