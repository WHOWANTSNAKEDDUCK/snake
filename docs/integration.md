# Интеграция и публичный API

Workspace включает `arena-core`, `snake-sdk`, `rust-arena-bot-engine` и `rust-arena-client`. Ядро не зависит от SDK, Macroquad или Wasmtime; клиент связывает `BotObservation`, runtime бота и атомарный игровой шаг.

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

## Пользовательский алгоритм через Snake SDK

SDK-файл содержит обычную функцию без `main`, экспортов и числового ABI:

```rust,no_run
use snake_sdk::prelude::*;

fn decide(state: &GameState) -> Direction {
    state.safe_directions()
        .into_iter()
        .next()
        .unwrap_or(state.direction)
}
```

Для клиентского запуска:

```powershell
cargo run -p rust-arena-client -- --sdk-bot bots/sdk-examples/02_follow_food.rs
```

Или из хост-программы:

```rust,no_run
use arena_core::{Arena, ArenaConfig, BotAction, Direction, Position};
use bot_engine::{BotCompiler, BotEngine, BotLimits};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = BotCompiler::default().compile_sdk_file("my_bot.rs")?;
    let engine = BotEngine::new(BotLimits::default())?;
    let program = engine.load_module(&output.wasm)?;
    let mut bot = program.instantiate()?;

    let mut arena = Arena::new(ArenaConfig::default(), 99)?;
    let snake_id = arena.add_default_snake("SDK bot", Position::new(8, 8), Direction::Right)?;
    arena.start()?;
    let observation = arena.observe(snake_id).expect("змейка активна");
    let decision = bot.decide_observation(&observation)?;
    arena.step(&[BotAction { snake_id, direction: decision.direction }])?;
    Ok(())
}
```

`compile_sdk_file` использует фиксированный временный Cargo-проект с локальным `snake-sdk` и ABI v2. `decide_observation` передаёт независимую копию состояния и преобразует данные в `GameState`. SDK crate не зависит от Wasmtime и `arena-core`.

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

## Мастерская и клиентские команды

Обычная команда `cargo run -p rust-arena-client` открывает оболочку и Мастерскую. `--sdk-bot <file.rs>` загружает SDK-исходник в редактор, запускает фоновую компиляцию и после успеха автоматически начинает выбранную тренировку. `--open <file.rs>` открывает файл без компиляции. `--debug` открывает старый прототип с четырьмя встроенными ботами, а `--bot <file.rs>` сохраняет его Legacy ABI v1 режим.

Мастерская использует исходные `bots/sdk-examples/*.rs` через `include_str!`, а не хранит вторую копию алгоритмов. Изменяемые пользователем файлы сохраняются в каталоге профиля `RustArena/algorithms`, отдельно от репозитория. При открытии файла поддерживается ограничение 64 КиБ и расширение `.rs`; сохранение копии не изменяет исходные примеры.

Клиентский модуль `workshop` разделён на `editor`, `document`, `worker`, `session`, `examples` и `ui`. Worker выполняет `BotCompiler::compile_sdk_source_cancellable`, затем проверяет модуль через `BotEngine::load_module`. Результат несёт revision исходника; после редактирования старый матч приостанавливается, а устаревший результат не принимается. Только один worker может выполняться одновременно, отмена завершает дерево Cargo-процессов.

## Разделение готовности

Реализованы симуляция, Native-боты, Snake SDK, ABI v1/v2, локальная компиляция обоих видов файлов, ограниченный Wasmtime runtime и Мастерская с редактором, диагностикой, локальными файлами, тренировочными сценариями, паузой, одним шагом, сменой скорости и инспектором наблюдения. Академия, компиляция на сервере и сетевые матчи остаются отдельными этапами.


## Академия

Публичная независимая логика находится в crate academy-core:

```rust
use academy_core::{AssessmentCancellation, Course, run_lesson_assessment};
use bot_engine::{BotCompiler, BotEngine, BotLimits};

fn verify(source: &str) -> Result<(), Box<dyn std::error::Error>> {
    let course = Course::builtin()?;
    let lesson = course.lesson("rust-01-start").expect("known lesson");
    let wasm = BotCompiler::default()
        .compile_sdk_source("answer.rs", source)?
        .wasm;
    let program = BotEngine::new(BotLimits::default())?.load_module(&wasm)?;
    let report = run_lesson_assessment(
        lesson, &course.scenarios, &program,
        &AssessmentCancellation::default(),
        |scenario, index, total, step| println!("{index}/{total}: {scenario}, {step}"),
    )?;
    assert!(report.criteria.iter().all(|criterion| criterion.passed));
    Ok(())
}
```

В клиенте проверка выполняется фоновым worker-ом. Источник результата должен совпадать с текущей revision. Runner создаёт отдельные игровое состояние и WASM-инстанс на каждый сценарий; отчёт содержит фактические показатели и результат каждого критерия. Прогресс хранится через ProgressStore::load и save_atomic; локальный путь приложения — %APPDATA%\\RustArena\\academy-progress.json.

## Сетевой прототип

`network-protocol` предоставляет `ClientMessage`, `ServerMessage`, `RoomView`, `ArenaView`, `PROTOCOL_VERSION` и `decode_client`. Серверный маршрут `/ws` принимает ограниченные JSON-сообщения; `/health` отвечает `ok`. `arena-server::router(Arc<ServerState>)` пригоден для запуска на собственном `tokio::net::TcpListener`, в том числе в сетевых интеграционных тестах. Клиентские команды задают только состояние лобби; содержимое `ArenaView` рассчитывает сервер. Формат и ограничения описаны в `docs/network-protocol.md`.
