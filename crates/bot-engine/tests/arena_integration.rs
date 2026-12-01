use std::collections::BTreeMap;

use arena_core::{
    Arena, ArenaConfig, BotAction, Direction, Position, SnakeConfig, SnakeId, SnakeStatus,
};
use bot_engine::{BotEngine, BotInput, BotLimits, WasmBot};

fn make_arena() -> Arena {
    let config = ArenaConfig {
        width: 20,
        height: 16,
        max_snakes: 2,
        food_count: 0,
        auto_spawn_food: false,
        starting_snakes: vec![
            SnakeConfig::straight("one", Position::new(4, 4), 3, Direction::Right).unwrap(),
            SnakeConfig::straight("two", Position::new(12, 8), 3, Direction::Left).unwrap(),
        ],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config, 51).unwrap();
    arena.start().unwrap();
    arena
}

fn constant_bot(direction: i32) -> WasmBot {
    let wat = format!(
        "(module
            (func (export \"abi_version\") (result i32) i32.const 1)
            (func (export \"decide\") (param i32 i32 i32 i32 i32 i32) (result i32)
                i32.const {direction}))"
    );
    BotEngine::new(BotLimits::default()).unwrap()
        .load_module(wat.as_bytes()).unwrap()
        .instantiate().unwrap()
}

fn one_step(reverse_order: bool) -> arena_core::ArenaSnapshot {
    let mut arena = make_arena();
    let mut bots = BTreeMap::from([
        (SnakeId(1), constant_bot(1)),
        (SnakeId(2), constant_bot(2)),
    ]);
    let mut ids = vec![SnakeId(1), SnakeId(2)];
    if reverse_order { ids.reverse(); }
    let mut actions = Vec::new();
    for id in ids {
        let observation = arena.observe(id).unwrap();
        let decision = bots.get_mut(&id).unwrap().decide_observation(&observation).unwrap();
        actions.push(BotAction { snake_id: id, direction: decision.direction });
    }
    arena.step(&actions).unwrap();
    arena.snapshot()
}

#[test]
fn wasm_direction_is_applied_by_the_existing_arena_core() {
    let mut arena = make_arena();
    let observation = arena.observe(SnakeId(1)).unwrap();
    let mut bot = constant_bot(1);
    let input = BotInput::from_observation(&observation);
    let decision = bot.decide(input).unwrap();
    arena.step(&[BotAction { snake_id: SnakeId(1), direction: decision.direction }]).unwrap();
    assert_eq!(arena.snapshot().snakes[0].head, Position::new(5, 4));
}

#[test]
fn computing_bot_actions_in_a_different_order_does_not_change_the_arena_step() {
    assert_eq!(one_step(false), one_step(true));
}

#[test]
fn wasm_failure_disqualifies_only_that_bot_and_other_actions_still_apply() {
    let mut arena = make_arena();
    let infinite = r#"(module
        (func (export "abi_version") (result i32) i32.const 1)
        (func (export "decide") (param i32 i32 i32 i32 i32 i32) (result i32)
            (loop $forever br $forever) i32.const 1))"#;
    let mut limits = BotLimits::default();
    limits.fuel_per_call = 1_000;
    let failed = BotEngine::new(limits).unwrap()
        .load_module(infinite.as_bytes()).unwrap().instantiate().unwrap();
    let mut bots = BTreeMap::from([
        (SnakeId(1), failed),
        (SnakeId(2), constant_bot(2)),
    ]);
    let mut actions = Vec::new();
    let mut failures = Vec::new();
    for id in [SnakeId(1), SnakeId(2)] {
        let observation = arena.observe(id).unwrap();
        match bots.get_mut(&id).unwrap().decide_observation(&observation) {
            Ok(decision) => actions.push(BotAction { snake_id: id, direction: decision.direction }),
            Err(_) => failures.push(id),
        }
    }
    arena.step_with_disqualified(&actions, &failures).unwrap();
    let snapshot = arena.snapshot();
    assert!(matches!(&snapshot.snakes[0].status, SnakeStatus::Dead(arena_core::DeathReason::BotFailure)));
    assert_eq!(snapshot.snakes[1].head, Position::new(12, 9));
}
