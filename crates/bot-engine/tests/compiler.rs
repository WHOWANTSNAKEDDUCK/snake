use arena_core::Direction;
use bot_engine::{BotCompiler, BotEngine, BotError, BotInput, BotLimits, CompilerConfig};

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
        Err(BotError::ExecutionBudgetExceeded(100_000))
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
            found: 2,
            expected: 1
        })
    ));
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
