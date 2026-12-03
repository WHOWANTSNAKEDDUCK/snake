use arena_core::Direction;
use bot_engine::{BotEngine, BotError, BotInput, BotLimits, direction_from_abi};
use snake_sdk::prelude::{Direction as SdkDirection, GameState, Position, Snake, SnakeId};

fn engine() -> BotEngine {
    BotEngine::new(BotLimits::default()).unwrap()
}

fn module_with(decide_body: &str, abi_version: i32) -> String {
    format!(
        "(module
            (func (export \"abi_version\") (result i32) i32.const {abi_version})
            (func (export \"decide\") (param i32 i32 i32 i32 i32 i32) (result i32)
                {decide_body})
        )"
    )
}

fn input(allowed_moves: i32) -> BotInput {
    BotInput {
        head_x: 3,
        head_y: 4,
        food_x: 8,
        food_y: 4,
        current_direction: 1,
        allowed_moves,
    }
}

fn sdk_state() -> GameState {
    GameState {
        board_width: 8,
        board_height: 8,
        own_snake: Snake {
            id: SnakeId(1),
            name: "Learner".to_owned(),
            head: Position::new(3, 3),
            body: vec![Position::new(2, 3)],
            direction: SdkDirection::Right,
            score: 4,
            active: true,
        },
        food: vec![Position::new(6, 3), Position::new(3, 6)],
        obstacles: vec![Position::new(5, 5)],
        enemies: vec![Snake {
            id: SnakeId(2),
            name: "Rival".to_owned(),
            head: Position::new(6, 6),
            body: Vec::new(),
            direction: SdkDirection::Up,
            score: 2,
            active: true,
        }],
        logical_step: 12,
    }
}

fn sdk_module(allocate_body: &str, decide_body: &str, abi_version: i32) -> String {
    format!(
        "(module
            (memory (export \"memory\") 1 1)
            (func (export \"abi_version\") (result i32) i32.const {abi_version})
            (func (export \"alloc\") (param i32) (result i32) {allocate_body})
            (func (export \"dealloc\") (param i32 i32))
            (func (export \"decide\") (param i32 i32) (result i32) {decide_body})
        )"
    )
}

#[test]
fn accepts_a_valid_module_and_runs_the_exported_algorithm() {
    let compiled = engine()
        .load_module(module_with("i32.const 1", 1).as_bytes())
        .unwrap();
    let mut bot = compiled.instantiate().unwrap();
    let decision = bot.decide(input(1 << 1)).unwrap();
    assert_eq!(decision.direction, Direction::Right);
    assert_eq!(decision.successful_calls, 1);
    assert_eq!(bot.abi_version(), 1);
}

#[test]
fn sdk_abi_v2_writes_a_full_observation_and_returns_a_direction() {
    let compiled = engine()
        .load_module(sdk_module("i32.const 1024", "i32.const 1", 2).as_bytes())
        .unwrap();
    assert_eq!(compiled.abi_version(), 2);
    let mut bot = compiled.instantiate().unwrap();
    let decision = bot.decide_state(&sdk_state()).unwrap();
    assert_eq!(decision.direction, Direction::Right);
    assert_eq!(decision.successful_calls, 1);
    assert_eq!(bot.calls(), 1);
}

#[test]
fn sdk_abi_v2_rejects_bad_exports_signatures_and_version() {
    let missing_allocator = r#"(module
        (memory (export "memory") 1 1)
        (func (export "abi_version") (result i32) i32.const 2)
        (func (export "decide") (param i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(missing_allocator.as_bytes()),
        Err(BotError::MissingExport("alloc"))
    ));

    let wrong_allocator_signature = r#"(module
        (memory (export "memory") 1 1)
        (func (export "abi_version") (result i32) i32.const 2)
        (func (export "alloc") (result i32) i32.const 1024)
        (func (export "dealloc") (param i32 i32))
        (func (export "decide") (param i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(wrong_allocator_signature.as_bytes()),
        Err(BotError::InvalidFunctionSignature { name: "alloc" })
    ));

    let missing_memory = r#"(module
        (func (export "abi_version") (result i32) i32.const 2)
        (func (export "alloc") (param i32) (result i32) i32.const 1024)
        (func (export "dealloc") (param i32 i32))
        (func (export "decide") (param i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(missing_memory.as_bytes()),
        Err(BotError::InvalidMemoryExport("memory"))
    ));

    let import = r#"(module
        (import "host" "callback" (func $callback))
        (memory (export "memory") 1 1)
        (func (export "abi_version") (result i32) i32.const 2)
        (func (export "alloc") (param i32) (result i32) i32.const 1024)
        (func (export "dealloc") (param i32 i32))
        (func (export "decide") (param i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(import.as_bytes()),
        Err(BotError::UnsupportedImport { module, name })
            if module == "host" && name == "callback"
    ));

    let wrong_version = engine()
        .load_module(sdk_module("i32.const 1024", "i32.const 1", 77).as_bytes())
        .unwrap();
    assert!(matches!(
        wrong_version.instantiate(),
        Err(BotError::UnsupportedAbiVersion {
            found: 77,
            expected: 2
        })
    ));
}

#[test]
fn sdk_abi_v2_checks_wasm_pointer_ranges_and_direction_results() {
    let outside_memory = engine()
        .load_module(sdk_module("i32.const 65530", "i32.const 1", 2).as_bytes())
        .unwrap();
    let mut bot = outside_memory.instantiate().unwrap();
    assert!(matches!(
        bot.decide_state(&sdk_state()),
        Err(BotError::InvalidInputBufferRange)
    ));
    assert!(matches!(
        bot.decide_state(&sdk_state()),
        Err(BotError::PoisonedInstance(_))
    ));

    let invalid_direction = engine()
        .load_module(sdk_module("i32.const 1024", "i32.const 9", 2).as_bytes())
        .unwrap();
    assert!(matches!(
        invalid_direction
            .instantiate()
            .unwrap()
            .decide_state(&sdk_state()),
        Err(BotError::InvalidDirection(9))
    ));
}

#[test]
fn sdk_abi_v2_bounds_observation_size_and_fuel() {
    let module = sdk_module("i32.const 1024", "i32.const 1", 2);
    let tiny_input_engine = BotEngine::new(BotLimits {
        max_observation_bytes: 8,
        ..BotLimits::default()
    })
    .unwrap();
    let mut bot = tiny_input_engine
        .load_module(module.as_bytes())
        .unwrap()
        .instantiate()
        .unwrap();
    assert!(matches!(
        bot.decide_state(&sdk_state()),
        Err(BotError::ObservationTooLarge { maximum: 8 })
    ));
    assert_eq!(bot.calls(), 0);

    let infinite = sdk_module(
        "i32.const 1024",
        "(loop $forever br $forever) i32.const 1",
        2,
    );
    let limited_engine = BotEngine::new(BotLimits {
        fuel_per_call: 1_000,
        ..BotLimits::default()
    })
    .unwrap();
    let mut bot = limited_engine
        .load_module(infinite.as_bytes())
        .unwrap()
        .instantiate()
        .unwrap();
    assert!(matches!(
        bot.decide_state(&sdk_state()),
        Err(BotError::ExecutionBudgetExceeded(1_000))
    ));
}

#[test]
fn rejects_corrupt_wasm_and_missing_or_wrong_signature_exports() {
    assert!(matches!(
        engine().load_module(b"not wasm"),
        Err(BotError::InvalidWasm(_))
    ));

    let missing_version = r#"(module
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(missing_version.as_bytes()),
        Err(BotError::MissingExport("abi_version"))
    ));

    let missing = r#"(module (func (export "abi_version") (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(missing.as_bytes()),
        Err(BotError::MissingExport("decide"))
    ));

    let wrong_version_signature = r#"(module
        (func (export "abi_version") (param i32) (result i32) local.get 0)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(wrong_version_signature.as_bytes()),
        Err(BotError::InvalidFunctionSignature {
            name: "abi_version"
        })
    ));

    let wrong_signature = r#"(module
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(wrong_signature.as_bytes()),
        Err(BotError::InvalidFunctionSignature { name: "decide" })
    ));
}

#[test]
fn rejects_imports_and_unsupported_abi_versions() {
    let imported = r#"(module
        (import "host" "clock" (func $clock (result i32)))
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    assert!(matches!(
        engine().load_module(imported.as_bytes()),
        Err(BotError::UnsupportedImport { module, name }) if module == "host" && name == "clock"
    ));

    let compiled = engine()
        .load_module(module_with("i32.const 1", 77).as_bytes())
        .unwrap();
    assert!(matches!(
        compiled.instantiate(),
        Err(BotError::UnsupportedAbiVersion {
            found: 77,
            expected: 1
        })
    ));
}

#[test]
fn direction_values_and_allowed_move_mask_are_enforced() {
    assert_eq!(direction_from_abi(0), Some(Direction::Up));
    assert_eq!(direction_from_abi(1), Some(Direction::Right));
    assert_eq!(direction_from_abi(2), Some(Direction::Down));
    assert_eq!(direction_from_abi(3), Some(Direction::Left));
    assert_eq!(direction_from_abi(4), None);

    let compiled = engine()
        .load_module(module_with("i32.const 4", 1).as_bytes())
        .unwrap();
    assert!(matches!(
        compiled.instantiate().unwrap().decide(input(0b1111)),
        Err(BotError::InvalidDirection(4))
    ));

    let compiled = engine()
        .load_module(module_with("i32.const 0", 1).as_bytes())
        .unwrap();
    assert!(matches!(
        compiled.instantiate().unwrap().decide(input(1 << 1)),
        Err(BotError::DisallowedDirection { .. })
    ));
}

#[test]
fn host_rejects_malformed_abi_inputs_before_calling_wasm() {
    let compiled = engine()
        .load_module(module_with("i32.const 1", 1).as_bytes())
        .unwrap();
    let mut bot = compiled.instantiate().unwrap();
    let invalid = BotInput {
        food_x: -1,
        food_y: 4,
        ..input(0b1111)
    };
    assert!(matches!(
        bot.decide(invalid),
        Err(BotError::InvalidBotInput(_))
    ));
    assert_eq!(bot.calls(), 0);
}

#[test]
fn one_module_can_create_independent_stateful_instances() {
    let wat = r#"(module
        (global $counter (mut i32) (i32.const 0))
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32)
            global.get $counter
            i32.const 1
            i32.add
            global.set $counter
            global.get $counter))"#;
    let compiled = engine().load_module(wat.as_bytes()).unwrap();
    let mut first = compiled.instantiate().unwrap();
    assert_eq!(
        first.decide(input(0b1111)).unwrap().direction,
        Direction::Right
    );
    assert_eq!(
        first.decide(input(0b1111)).unwrap().direction,
        Direction::Down
    );

    let mut second = compiled.instantiate().unwrap();
    assert_eq!(
        second.decide(input(0b1111)).unwrap().direction,
        Direction::Right
    );
}

#[test]
fn fuel_interrupts_infinite_decision_and_poisons_the_instance() {
    let wat = module_with("(loop $forever br $forever) i32.const 1", 1);
    let limits = BotLimits {
        fuel_per_call: 1_000,
        ..BotLimits::default()
    };
    let compiled = BotEngine::new(limits)
        .unwrap()
        .load_module(wat.as_bytes())
        .unwrap();
    let mut bot = compiled.instantiate().unwrap();
    assert!(matches!(
        bot.decide(input(0b1111)),
        Err(BotError::ExecutionBudgetExceeded(1_000))
    ));
    assert!(matches!(
        bot.decide(input(0b1111)),
        Err(BotError::PoisonedInstance(_))
    ));
}

#[test]
fn abi_version_call_is_also_bounded_by_fuel() {
    let wat = r#"(module
        (func (export "abi_version") (result i32) (loop $forever br $forever) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    let limits = BotLimits {
        fuel_per_call: 1_000,
        ..BotLimits::default()
    };
    let compiled = BotEngine::new(limits)
        .unwrap()
        .load_module(wat.as_bytes())
        .unwrap();
    assert!(matches!(
        compiled.instantiate(),
        Err(BotError::ExecutionBudgetExceeded(1_000))
    ));
}

#[test]
fn linear_memory_limit_is_enforced_during_instantiation() {
    let wat = r#"(module
        (memory 257 257)
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    let compiled = engine().load_module(wat.as_bytes()).unwrap();
    assert!(matches!(
        compiled.instantiate(),
        Err(BotError::MemoryLimitExceeded(_))
    ));
}

#[test]
fn table_element_and_table_count_limits_are_enforced() {
    let too_many_elements = r#"(module
        (table 1025 funcref)
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    let compiled = engine().load_module(too_many_elements.as_bytes()).unwrap();
    assert!(matches!(
        compiled.instantiate(),
        Err(BotError::TableLimitExceeded(_))
    ));

    let multiple_tables = r#"(module
        (table 1 funcref)
        (table 1 funcref)
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32) i32.const 1))"#;
    let compiled = engine().load_module(multiple_tables.as_bytes()).unwrap();
    assert!(matches!(
        compiled.instantiate(),
        Err(BotError::TableLimitExceeded(_))
    ));
}

#[test]
fn wasm_traps_are_reported_and_do_not_allow_repeated_calls() {
    let compiled = engine()
        .load_module(module_with("unreachable", 1).as_bytes())
        .unwrap();
    let mut bot = compiled.instantiate().unwrap();
    assert!(matches!(
        bot.decide(input(0b1111)),
        Err(BotError::RuntimeTrap(_))
    ));
    assert!(matches!(
        bot.decide(input(0b1111)),
        Err(BotError::PoisonedInstance(_))
    ));
}
