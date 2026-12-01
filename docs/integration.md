# Интеграция и публичный API

Workspace включает `arena-core`, `rust-arena-bot-engine` и `rust-arena-client`. Ядро не зависит от Macroquad или Wasmtime; клиент связывает `BotObservation`, runtime бота и атомарный игровой шаг.

## Создание арены и змейки

```rust,no_run
use arena_core::{Arena, ArenaConfig, Direction, Position};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new(ArenaConfig::default(), 1234)?;
    let snake_id = arena.add_default_snake(
        "Greedy Bot",
        Position::new(8, 8),
        Direction::Right,
    )?;
    arena.start()?;
    assert!(arena.observe(snake_id).is_some());
    Ok(())
}
```

`ArenaConfig::default()` задаёт поле 40 × 40, начальную длину 4, 10 логических шагов в секунду, лимит матча 1800 шагов, 10 объектов еды, 10 очков за еду и до 8 змеек. Для учебных полей передаются фиксированные `starting_snakes`, `obstacles` и `initial_food`.

## Компиляция и запуск одного пользовательского бота

```rust,no_run
use arena_core::{Arena, ArenaConfig, BotAction, Direction, Position};
use bot_engine::{BotCompiler, BotEngine, BotInput, BotLimits};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"
        #[unsafe(no_mangle)]
        pub extern "C" fn abi_version() -> i32 { 1 }
        #[unsafe(no_mangle)]
        pub extern "C" fn decide(
            _x: i32, _y: i32, _food_x: i32, _food_y: i32,
            _current: i32, allowed: i32,
        ) -> i32 {
            if allowed & (1 << 1) != 0 { 1 } else { 0 }
        }
    "#;
    let output = BotCompiler::default().compile_source("example.rs", source)?;
    let engine = BotEngine::new(BotLimits::default())?;
    let program = engine.load_module(&output.wasm)?;
    let mut bot = program.instantiate()?;

    let mut arena = Arena::new(ArenaConfig::default(), 99)?;
    let snake_id = arena.add_default_snake("WASM example", Position::new(8, 8), Direction::Right)?;
    arena.start()?;
    let observation = arena.observe(snake_id).expect("змейка активна");
    let decision = bot.decide(BotInput::from_observation(&observation))?;
    arena.step(&[BotAction { snake_id, direction: decision.direction }])?;
    let _snapshot = arena.snapshot();
    Ok(())
}
```

При запуске из файла используйте клиент:

```powershell
cargo run -p rust-arena-client -- --bot bots/examples/greedy.rs
```

`BotCompiler::compile_file` ограничивает размер чтения и вызывает локальный `rustc`. `CompilationResult` содержит байты WASM и `CompilerDiagnostic`. `BotEngine::load_module` проверяет лимит размера, импорты, экспорты и ABI. `CompiledBot::instantiate` создаёт отдельные `Store` и `Instance`. `WasmBot::decide` принимает `BotInput` и возвращает `BotDecision`; `decide_observation` строит этот ввод из `BotObservation` напрямую.

## Наблюдения, действия и ошибки

`BotObservation` — копия собственной змейки, соперников, еды, препятствий, размеров арены и номера шага. Пользовательский алгоритм не получает ссылку на изменяемое состояние. Клиент сначала создаёт наблюдения всем активным ботам; затем отправляет один набор `BotAction`.

```rust,no_run
use arena_core::{Arena, ArenaError, BotAction, SnakeId};

fn apply_decisions(
    arena: &mut Arena,
    actions: &[BotAction],
    failed_bots: &[SnakeId],
) -> Result<(), ArenaError> {
    arena.step_with_disqualified(actions, failed_bots)?;
    Ok(())
}
```

`step` принимает действия для одного логического шага. Неизвестный, неактивный или повторный ID возвращает `ArenaError` до мутации. Пропущенная команда и запрещённый разворот заменяются текущим направлением.

`step_with_disqualified` атомарно проверяет список отказавших алгоритмов. Дисквалифицированные змейки отмечаются как `Dead(BotFailure)` в начале фазы применения, а остальные команды проходят обычное одновременное разрешение столкновений. Тела выбывших по ошибке ботов не занимают клетки в этом шаге. Клиент сохраняет подробную runtime-ошибку вне игрового ядра.

`advance_with_outcomes(delta, callback)` использует тот же фиксированный цикл, что и `advance_with`. Callback вызывается один раз для каждого активного участника перед шагом; возвращённый `Err` приводит к дисквалификации только этого ID, а callback для остальных участников завершается. В паузе callback не вызывается. `step` и `step_with_disqualified` можно использовать для одного ручного тика в паузе.

## События, снимки и перезапуск

- `ArenaSnapshot` содержит копии всех змеек, еду, препятствия, состояние и результат матча.
- `SnakeSnapshot` содержит имя, ID, координаты, направление, длину, очки, съеденную еду, прожитые шаги и статус.
- `MatchResult` содержит причину завершения, победителя или ничью и итоговые строки.
- `drain_events()` извлекает события в порядке возникновения.
- `restart()` сохраняет seed; `restart_with_seed(seed)` задаёт новый seed.

Для сброса WASM-состояния клиент повторно вызывает `CompiledBot::instantiate`, а не переиспользует прежний `WasmBot`.

## Разделение готовности

Реализованы симуляция, встроенные боты, минимальная компиляция одного Rust-файла, ABI v1, локальный Wasmtime runtime и клиентский CLI `--bot`. Полноценный snake-sdk, редактор, компиляция на сервере и сетевые матчи запланированы на последующие этапы.
