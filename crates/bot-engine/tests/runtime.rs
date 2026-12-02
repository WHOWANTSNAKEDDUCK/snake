use arena_core::Direction;
use bot_engine::{BotEngine, BotError, BotInput, BotLimits, direction_from_abi};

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
