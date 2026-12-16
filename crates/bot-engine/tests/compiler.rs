use arena_core::{
    BotObservation, Direction, Food, FoodKind, Position, SnakeId, SnakeSnapshot, SnakeStatus,
};
use bot_engine::{
    BotCompiler, BotEngine, BotError, BotInput, BotLimits, CompilationCancellation, CompilerConfig,
    SDK_ABI_VERSION,
};
use snake_sdk::{GameState, Snake};

fn compiler() -> BotCompiler {
    BotCompiler::default()
}

fn skip_if_rust_target_is_unavailable(compiler: &BotCompiler) -> bool {
    match compiler.check_environment() {
        Ok(()) => false,
        Err(BotError::RustCompilerNotFound { .. } | BotError::WasmTargetMissing { .. }) => {
            eprintln!(
                "SKIP: rustc или wasm32-unknown-unknown недоступны; проверка настоящей компиляции пропущена"
            );
            true
        }
        Err(error) => panic!("неожиданная ошибка проверки компилятора: {error}"),
    }
}

#[test]
fn rustc_compiles_and_wasmtime_runs_a_real_rust_bot() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let result = compiler
        .compile_source(
            "greedy.rs",
            include_str!("../../../bots/examples/greedy.rs"),
        )
        .unwrap();
    let engine = BotEngine::new(BotLimits::default()).unwrap();
    let mut bot = engine
        .load_module(&result.wasm)
        .unwrap()
        .instantiate()
        .unwrap();
    let decision = bot
        .decide(BotInput {
            head_x: 4,
            head_y: 4,
            food_x: 7,
            food_y: 4,
            current_direction: 1,
            allowed_moves: 1 << 1,
        })
        .unwrap();
    assert_eq!(decision.direction, Direction::Right);
}

#[test]
fn always_right_example_compiles_and_returns_its_direction() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let result = compiler
        .compile_source(
            "always_right.rs",
            include_str!("../../../bots/examples/always_right.rs"),
        )
        .unwrap();
    let engine = BotEngine::new(BotLimits::default()).unwrap();
    let mut bot = engine
        .load_module(&result.wasm)
        .unwrap()
        .instantiate()
        .unwrap();
    let decision = bot
        .decide(BotInput {
            head_x: 4,
            head_y: 4,
            food_x: -1,
            food_y: -1,
            current_direction: 1,
            allowed_moves: 1 << 1,
        })
        .unwrap();
    assert_eq!(decision.direction, Direction::Right);
}

#[test]
fn rustc_json_errors_are_available_as_structured_diagnostics() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let error = compiler
        .compile_source(
            "compile_error.rs",
            include_str!("../../../bots/examples/compile_error.rs"),
        )
        .unwrap_err();
    let BotError::CompilationFailed {
        diagnostics,
        stderr,
        ..
    } = error
    else {
        panic!("ожидалась ошибка компиляции Rust");
    };
    assert!(!stderr.is_empty());
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.level == "error")
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.file.is_some() && diagnostic.line_start.is_some())
    );
}

#[test]
fn real_rust_negative_examples_are_bounded_or_rejected() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let engine = BotEngine::new(BotLimits::default()).unwrap();

    let infinite = compiler
        .compile_source(
            "infinite_loop.rs",
            include_str!("../../../bots/examples/infinite_loop.rs"),
        )
        .unwrap();
    let mut bot = engine
        .load_module(&infinite.wasm)
        .unwrap()
        .instantiate()
        .unwrap();
    let input = BotInput {
        head_x: 1,
        head_y: 1,
        food_x: 2,
        food_y: 1,
        current_direction: 1,
        allowed_moves: 0b1111,
    };
    assert!(matches!(
        bot.decide(input),
        Err(BotError::ExecutionBudgetExceeded(1_000_000))
    ));

    let invalid = compiler
        .compile_source(
            "invalid_direction.rs",
            include_str!("../../../bots/examples/invalid_direction.rs"),
        )
        .unwrap();
    let mut bot = engine
        .load_module(&invalid.wasm)
        .unwrap()
        .instantiate()
        .unwrap();
    assert!(matches!(
        bot.decide(input),
        Err(BotError::InvalidDirection(9))
    ));

    let panic = compiler
        .compile_source(
            "runtime_panic.rs",
            include_str!("../../../bots/examples/runtime_panic.rs"),
        )
        .unwrap();
    let mut bot = engine
        .load_module(&panic.wasm)
        .unwrap()
        .instantiate()
        .unwrap();
    assert!(matches!(bot.decide(input), Err(BotError::RuntimeTrap(_))));

    let wrong_abi = compiler
        .compile_source(
            "wrong_abi.rs",
            include_str!("../../../bots/examples/wrong_abi.rs"),
        )
        .unwrap();
    assert!(matches!(
        engine.load_module(&wrong_abi.wasm).unwrap().instantiate(),
        Err(BotError::UnsupportedAbiVersion {
            found: 99,
            expected: 1
        })
    ));
}

fn sdk_state() -> GameState {
    GameState {
        board_width: 40,
        board_height: 40,
        own_snake: Snake {
            id: snake_sdk::SnakeId(4),
            name: "SDK bot".to_owned(),
            head: snake_sdk::Position::new(3, 3),
            body: vec![snake_sdk::Position::new(2, 3)],
            direction: snake_sdk::Direction::Right,
            score: 12,
            active: true,
        },
        food: vec![snake_sdk::Position::new(6, 3)],
        obstacles: vec![snake_sdk::Position::new(5, 5)],
        enemies: vec![Snake {
            id: snake_sdk::SnakeId(9),
            name: "Rival".to_owned(),
            head: snake_sdk::Position::new(6, 6),
            body: Vec::new(),
            direction: snake_sdk::Direction::Up,
            score: 2,
            active: true,
        }],
        logical_step: 23,
        energy: None,
    }
}

fn arena_observation() -> BotObservation {
    BotObservation {
        board_width: 8,
        board_height: 8,
        own_snake: SnakeSnapshot {
            id: SnakeId(4),
            name: "SDK bot".to_owned(),
            head: Position::new(3, 3),
            segments: vec![Position::new(3, 3), Position::new(2, 3)],
            direction: Direction::Right,
            length: 2,
            score: 12,
            food_eaten: 1,
            steps_alive: 23,
            status: SnakeStatus::Alive,
        },
        other_snakes: vec![SnakeSnapshot {
            id: SnakeId(9),
            name: "Rival".to_owned(),
            head: Position::new(6, 6),
            segments: vec![Position::new(6, 6)],
            direction: Direction::Up,
            length: 1,
            score: 2,
            food_eaten: 0,
            steps_alive: 10,
            status: SnakeStatus::Alive,
        }],
        food: vec![Food {
            position: Position::new(6, 3),
            kind: FoodKind::Normal,
        }],
        obstacles: vec![Position::new(5, 5)],
        logical_step: 23,
    }
}

#[test]
fn sdk_user_function_compiles_to_abi_v2_and_controls_the_arena() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let result = compiler
        .compile_sdk_source(
            "follow_food.rs",
            include_str!("../../../bots/sdk-examples/02_follow_food.rs"),
        )
        .unwrap();
    let engine = BotEngine::new(BotLimits::default()).unwrap();
    let program = engine.load_module(&result.wasm).unwrap();
    assert_eq!(program.abi_version(), SDK_ABI_VERSION);
    let mut bot = program.instantiate().unwrap();
    let decision = bot.decide_observation(&arena_observation()).unwrap();
    assert_eq!(decision.direction, Direction::Right);
    assert_eq!(decision.successful_calls, 1);
}

#[test]
fn all_six_standalone_sdk_examples_compile_and_return_a_direction() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let examples = [
        (
            "01_first_move.rs",
            include_str!("../../../bots/sdk-examples/01_first_move.rs"),
        ),
        (
            "02_follow_food.rs",
            include_str!("../../../bots/sdk-examples/02_follow_food.rs"),
        ),
        (
            "03_avoid_walls.rs",
            include_str!("../../../bots/sdk-examples/03_avoid_walls.rs"),
        ),
        (
            "04_safe_moves.rs",
            include_str!("../../../bots/sdk-examples/04_safe_moves.rs"),
        ),
        (
            "05_survival.rs",
            include_str!("../../../bots/sdk-examples/05_survival.rs"),
        ),
        (
            "06_pathfinder.rs",
            include_str!("../../../bots/sdk-examples/06_pathfinder.rs"),
        ),
    ];
    let engine = BotEngine::new(BotLimits::default()).unwrap();

    for (name, source) in examples {
        let compiled = compiler.compile_sdk_source(name, source).unwrap();
        let mut bot = engine
            .load_module(&compiled.wasm)
            .unwrap()
            .instantiate()
            .unwrap();
        let decision = bot.decide_state(&sdk_state());
        assert!(decision.is_ok(), "example {name}: {decision:?}");
    }
}

#[test]
fn sdk_compile_errors_point_to_the_original_user_file_and_line() {
    let compiler = compiler();
    if skip_if_rust_target_is_unavailable(&compiler) {
        return;
    }
    let error = compiler
        .compile_sdk_source(
            "student_answer.rs",
            "fn decide(state: &GameState) -> Direction {\n    missing_name\n}\n",
        )
        .unwrap_err();
    let BotError::CompilationFailed { diagnostics, .. } = error else {
        panic!("ожидалась диагностика компилятора Cargo");
    };
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.level == "error"
            && diagnostic.file.as_deref() == Some("student_answer.rs")
            && diagnostic.line_start == Some(2)
    }));
}

#[test]
fn compiler_rejects_source_larger_than_configured_limit_before_launching_rustc() {
    let limits = BotLimits {
        max_source_bytes: 4,
        ..BotLimits::default()
    };
    let compiler = BotCompiler::new(CompilerConfig {
        rustc: "missing-rustc".into(),
        limits,
    });
    assert!(matches!(
        compiler.compile_source("large.rs", "12345"),
        Err(BotError::SourceTooLarge {
            actual: 5,
            maximum: 4
        })
    ));
}

#[test]
fn cancelled_sdk_compilation_returns_a_typed_cancellation_error() {
    let cancellation = CompilationCancellation::default();
    cancellation.cancel();
    let error = compiler()
        .compile_sdk_source_cancellable(
            "cancelled.rs",
            "fn decide(_: &GameState) -> Direction { Direction::Up }",
            &cancellation,
        )
        .unwrap_err();
    assert!(matches!(error, BotError::CompilationCancelled));
}

#[test]
fn compile_file_uses_a_bounded_local_source_file() {
    let limits = BotLimits {
        max_source_bytes: 4,
        ..BotLimits::default()
    };
    let compiler = BotCompiler::new(CompilerConfig {
        rustc: "missing-rustc".into(),
        limits,
    });
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("source.rs");
    std::fs::write(&path, "12345").unwrap();
    assert!(matches!(
        compiler.compile_file(&path),
        Err(BotError::SourceTooLarge { .. })
    ));
}
