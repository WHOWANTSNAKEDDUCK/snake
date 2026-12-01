# Rust Arena

Rust Arena — образовательная платформа, в которой алгоритмы на настоящем Rust управляют змейками на общей арене. Workspace содержит детерминированное игровое ядро, отладочный клиент и локальный прототип компиляции Rust-кода в WebAssembly с исполнением через Wasmtime.

## Реализовано

- `crates/arena-core` — многопользовательская симуляция, события, учебные сценарии, наблюдения и одновременное разрешение тиков. Ядро не зависит от графики и механизма исполнения ботов.
- `crates/bot-engine` — локальный вызов `rustc` без Cargo-зависимостей, JSON-диагностики, минимальный ABI v1, проверка модулей Wasmtime и отдельный ограниченный экземпляр для каждого бота.
- `crates/client` — Macroquad-отладчик со встроенными Native-алгоритмами и режимом скомпилированного WASM-бота.
- `bots/examples` — рабочие и намеренно отрицательные алгоритмы для проверок.

Публичный WASM-сервис, редактор кода, полноценный Snake SDK, сеть и Академия не реализованы. Локальная компиляция не является безопасной средой для недоверенного исходного кода: макросы включения могут читать доступные компилятору файлы. Сетевой сервер не должен компилировать пользовательские файлы этим механизмом.

## Требования

- Rust stable **1.97 или новее** и Cargo.
- Установленная цель `wasm32-unknown-unknown`.
- Поддерживаемая Wasmtime платформа; в `bot-engine` закреплён Wasmtime 51.0.0.

Установите компонент цели:

```powershell
rustup target add wasm32-unknown-unknown
```

Основные команды в корне workspace:

```powershell
cargo fmt --all
cargo check --workspace --all-targets
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Запуск

Четыре встроенных алгоритма:

```powershell
cargo run -p rust-arena-client
```

Компиляция и запуск пользовательского Rust-файла перед игровым циклом:

```powershell
cargo run -p rust-arena-client -- --bot bots/examples/greedy.rs
```

В окне клиента `Space` ставит матч на паузу, `N` делает один шаг в паузе, `R` перезапускает тот же seed, `T` создаёт матч с новым seed, `+`/`-` меняют скорость, `Escape` закрывает окно.

Примеры `infinite_loop.rs`, `invalid_direction.rs`, `runtime_panic.rs`, `compile_error.rs` и `wrong_abi.rs` предназначены только для ручных проверок обработки ошибок. Они не входят в Cargo workspace.

## Документы

- [Архитектура](docs/architecture.md)
- [Правила игры](docs/game-rules.md)
- [Интеграционный API](docs/integration.md)
- [ABI v1](docs/bot-abi.md)
- [Компиляция и runtime](docs/wasm-runtime.md)
- [План развития](docs/roadmap.md)
- [Журнал разработки](docs/development_log.md)
