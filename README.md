# Rust Arena

Rust Arena — образовательная платформа, в которой алгоритмы на настоящем Rust управляют змейками на общей арене. Workspace содержит детерминированное игровое ядро, отладочный клиент и локальный прототип компиляции Rust-кода в WebAssembly с исполнением через Wasmtime.

## Реализовано

- `crates/arena-core` — многопользовательская симуляция, события, учебные сценарии, наблюдения и одновременное разрешение тиков. Ядро не зависит от графики и механизма исполнения ботов.
- `crates/bot-engine` — локальный вызов `rustc` без Cargo-зависимостей, JSON-диагностики, минимальный ABI v1, проверка модулей Wasmtime и отдельный ограниченный экземпляр для каждого бота.
- `crates/client` — Macroquad-отладчик со встроенными Native-алгоритмами и режимом скомпилированного WASM-бота.
- `bots/examples` — рабочие и намеренно отрицательные алгоритмы для проверок.

Публичный WASM-сервис, редактор кода, полноценный Snake SDK, сеть и Академия не реализованы. Локальная компиляция не является безопасной средой для недоверенного исходного кода: макросы включения могут читать доступные компилятору файлы. Сетевой сервер не должен компилировать пользовательские файлы этим механизмом.

## Требования

- Rust stable **1.97 или новее** и Cargo. Это минимальная версия, заданная `rust-arena-bot-engine` для Wasmtime 51; локальная проверка этой версии в текущем окружении не выполнена.
- Установленная цель `wasm32-unknown-unknown`.
- Поддерживаемая Wasmtime платформа; в `bot-engine` закреплён Wasmtime 51.0.0.

### Настройка Windows

Установите Rust stable через rustup, затем выполните в PowerShell:

```powershell
rustup toolchain install stable
rustup default stable
rustup component add rustfmt clippy
rustup target add wasm32-unknown-unknown
rustc --version
cargo --version
```

### Сборка и проверки

Команды выполняются из корня workspace:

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

## Статус проверки

Локальная проверка выполнена 2026-12-02 на Windows MSVC: `rustc 1.100.1`, `cargo 1.100.1`, Wasmtime `51.0.0`, Macroquad `0.4.16`. Установлены `wasm32-unknown-unknown` и `x86_64-pc-windows-msvc`.

Успешно завершились `cargo fmt --all`, `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo build --workspace`, `cargo test --workspace` и `cargo clippy --workspace --all-targets -- -D warnings`. Все 61 автоматизированный тест прошёл; проваленных и проигнорированных тестов нет. `Cargo.lock` создан Cargo и не исключён Git.

Оба варианта `cargo run -p rust-arena-client` и `cargo run -p rust-arena-client -- --bot bots/examples/greedy.rs` открыли отвечающее окно клиента. В тестах подтверждена компиляция настоящего Rust-кода в WASM, исполнение через Wasmtime и передача решения в `Arena`. Ручная проверка изображения и клавиатурного управления в этой проверке не выполнялась.

`cargo audit` в окружении не установлен, поэтому полного автоматизированного аудита транзитивных зависимостей нет. Ручная сверка RustSec обнаружила [RUSTSEC-2025-0035](https://rustsec.org/advisories/RUSTSEC-2025-0035.html) для Macroquad 0.4.16: advisory указывает soundness-проблемы, исправленной версии пока нет. Это известный риск отладочного клиента; `arena-core` и `bot-engine` Macroquad не используют. Проверенные [записи Wasmtime](https://rustsec.org/packages/wasmtime.html) содержат исправленные диапазоны, включающие версии от 50.0.2, однако ручная сверка не заменяет полный аудит lockfile.
## Документы

- [Архитектура](docs/architecture.md)
- [Правила игры](docs/game-rules.md)
- [Интеграционный API](docs/integration.md)
- [ABI v1](docs/bot-abi.md)
- [Компиляция и runtime](docs/wasm-runtime.md)
- [План развития](docs/roadmap.md)
- [Журнал разработки](docs/development_log.md)
- [Проверка GitHub Actions](.github/workflows/ci.yml)
