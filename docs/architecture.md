# Архитектура Rust Arena

## Реализовано в workspace

- `crates/arena-core` — детерминированная многопользовательская модель, столкновения, еда, события, fixed-step цикл и read-only наблюдения. Он не зависит от интерфейса и исполнительной среды.
- `crates/bot-engine` — вызов локального `rustc`, диагностики, временный ABI v1 и отдельный Wasmtime runtime для каждого алгоритма.
- `crates/client` — Macroquad-отрисовка, четыре доверенных Native-бота и выбор пользовательского WASM-файла через `--bot`.

Исходники и тесты этих crates созданы. Из-за отсутствия `rustc`, `cargo` и Git в рабочем окружении Stage 02 пока не прошёл фактическую проверку сборки или исполнения; см. `docs/development_log.md`.

```mermaid
flowchart LR
    Native[Доверенные Native-боты\ncrates/client] -->|Direction| Client[Клиент]
    User[Локальный Rust-файл] --> Compiler[bot-engine / rustc]
    Compiler -->|WASM + diagnostics| Runtime[bot-engine / Wasmtime]
    Core[arena-core] -->|BotObservation snapshot| Client
    Client -->|BotInput ABI v1| Runtime
    Runtime -->|Direction или typed error| Client
    Client -->|BotAction batch + failures| Core
    Core -->|ArenaSnapshot + events| Client
    Client --> Renderer[Macroquad renderer]
```

## Границы и зависимости

```mermaid
graph TD
    Core[arena-core]
    Engine[bot-engine]
    Client[client]
    Rustc[локальный rustc]
    Wasmtime[Wasmtime 51]
    Macroquad[Macroquad]
    Client --> Core
    Client --> Engine
    Engine --> Core
    Engine --> Rustc
    Engine --> Wasmtime
    Client --> Macroquad
```

`arena-core` остаётся самостоятельным: ему неизвестны Wasmtime и `bot-engine`. `bot-engine` использует `arena-core` только для преобразования копии `BotObservation` в компактный ввод ABI; игровая модель не вызывает исполнительный слой. `client` компилирует файл до игрового цикла, инстанцирует бота, собирает решения всех активных змеек из одного состояния, затем одним вызовом передаёт команды и дисквалифицированные ID ядру.

В workspace пока нет пустых заготовок серверного, сетевого, SDK- или академического пакетов.

## Жизненный цикл тика

```mermaid
sequenceDiagram
    participant Client as client
    participant Core as arena-core
    participant Native as Native bots
    participant Wasm as Wasmtime bot
    Client->>Core: observe(id) для каждого активного ID
    Core-->>Client: копии одного pre-step состояния
    Client->>Native: decide(observation)
    Client->>Wasm: decide(BotInput), один вызов на активного бота
    Native-->>Client: Direction
    Wasm-->>Client: Direction или runtime error
    Client->>Core: step_with_disqualified(actions, failed_ids)
    Core->>Core: проверка набора команд до мутации
    Core->>Core: одновременное разрешение движения/столкновений
    Core-->>Client: StepReport, events, ArenaSnapshot
```

Runtime-ошибка не прерывает вычисление остальных ботов. Клиент передаёт failed ID вместе с успешными действиями; ядро дисквалифицирует таких участников в начале фазы применения шага и продолжает обычное разрешение хода. Подробная ошибка остаётся в состоянии клиента, а ядро хранит типизированную причину `DeathReason::BotFailure`.

## Проверки пользовательского WASM

`BotCompiler` ограничивает исходный файл размером 64 КиБ, использует отдельный временный каталог, контролирует процесс rustc по таймауту 30 секунд и ограничивает сохраняемый вывод. Компиляция выполняется без Cargo и shell, с целью `wasm32-unknown-unknown`.

`BotEngine::load_module` ограничивает размер 2 МиБ, валидирует стандартные WASM-байты через Wasmtime, запрещает импорты и требует `abi_version() -> i32` и `decide(i32 × 6) -> i32`. `CompiledBot` создаёт отдельные `Store` и `Instance`. Fuel, память, таблица и стек ограничены `BotLimits`; WASI не предоставляется.

Локальная компиляция не изолирует `include_*` и другие возможности чтения доступных файлов. Эти меры не являются достаточной изоляцией для публичного сервера. Для сетевого запуска требуются отдельный процесс и системные лимиты.

## Запланированные компоненты

Полноценный Snake SDK должен скрыть низкоуровневый ABI и предоставить понятную Rust-модель состояния. Следующие этапы добавят редактор, проверку образовательных сценариев на пользовательском коде, сетевой протокол/сервер, полноценный интерфейс, аккаунты и прогресс. Ни одна из этих подсистем сейчас не входит в workspace.
