# Rust Arena

Rust Arena — образовательная платформа, в которой алгоритмы на настоящем Rust управляют змейками на общей арене. Проект разделяет детерминированную симуляцию, понятный пользовательский SDK, локальную компиляцию в WebAssembly и клиентскую визуализацию.

## Реализовано

- `crates/arena-core` — многопользовательское ядро, одновременные шаги, столкновения, еда, результаты матчей, учебные сценарии и read-only наблюдения.
- `crates/snake-sdk` — типы `Position`, `Direction`, `Snake`, `Cell`, `GameState` и методы для проверки поля и безопасных ходов.
- `crates/bot-engine` — локальная компиляция Legacy ABI v1 и SDK ABI v2, диагностики, проверка модулей и ограниченное исполнение через Wasmtime 51.0.0.
- `crates/academy-core` — курс, сценарии, оценка решений и локальный прогресс.
- `crates/network-protocol` — типизированный JSON-протокол гостевых комнат.
- `crates/arena-server` — WebSocket-сервер и авторитетные матчи на `arena-core`.
- `crates/client` — оболочка приложения на Macroquad + egui, редактор Rust, фоновая SDK-компиляция, файловая библиотека, тренировочная арена и совместимый отладочный клиент.
- `bots/examples` и `bots/sdk-examples` — рабочие и отрицательные исходники для демонстрации и тестов.

SDK-пользователь пишет обычную функцию `fn decide(state: &GameState) -> Direction`; автоматически создаваемая обёртка скрывает WASM-экспорты и ABI. Подробности описаны в [руководстве Snake SDK](docs/snake-sdk.md).

Мастерская включает редактор Rust, диагностики, локальные файлы, шесть примеров и тренировочные сценарии. Академия содержит 32 урока и локальный прогресс. Локальный сервер поддерживает гостевые комнаты и матчи доверенных Native-алгоритмов; сетевые WASM-загрузки и публичный рейтинг отключены до проверки изоляции и идентификации. Пользовательские файлы компилируются только локально. Эта компиляция не изолирует `include_*` и другие возможности `rustc`, а Wasmtime без системной процессной изоляции не является гарантией безопасности для публичного сервера.

## Требования

- Rust stable, версия 1.97 или новее, и Cargo.
- Цель `wasm32-unknown-unknown`.
- На Windows — MSVC Build Tools для целевого MSVC toolchain.
- Wasmtime закреплён в `bot-engine` на версии 51.0.0.
- UI: `egui-macroquad 0.17.3`, `egui/egui_extras 0.31.1`, Macroquad 0.4.x.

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

## Сборка и проверки

Из корня workspace:

```powershell
cargo fmt --all
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check -p snake-sdk --target wasm32-unknown-unknown
```

Тесты ядра и Wasmtime не открывают графическое окно. Интеграционные тесты `bot-engine` отдельно компилируют настоящий Rust-код в WASM, если доступны `rustc` и target wasm32.

## Запуск

Обычный запуск открывает Мастерскую:

```powershell
cargo run -p rust-arena-client
```

В ней можно редактировать исходник, компилировать через кнопку или `Ctrl+Enter`, запускать алгоритм, ставить симуляцию на паузу, выполнять один шаг, менять скорость и просматривать наблюдение SDK. `Ctrl+S` сохраняет файл; `Ctrl+O` переводит фокус на поле пути к `.rs`. Файлы мастерской находятся в `%APPDATA%\RustArena\algorithms` на Windows. В библиотеке доступны шесть копий исходных примеров из `bots/sdk-examples`.

Загрузить SDK-алгоритм в редактор, скомпилировать его и автоматически начать тренировку:

```powershell
cargo run -p rust-arena-client -- --sdk-bot bots/sdk-examples/02_follow_food.rs
```

Открыть файл без автоматического запуска:

```powershell
cargo run -p rust-arena-client -- --open C:\path\to\algorithm.rs
```

Старый отладочный клиент с Native-ботами:

```powershell
cargo run -p rust-arena-client -- --debug
```

Legacy ABI v1 остаётся доступен через прежний режим:

```powershell
cargo run -p rust-arena-client -- --bot bots/examples/greedy.rs
```

В режиме Мастерской симуляцией управляют кнопки справа; скорость меняет только воспроизведение, а не правила арены. `Escape` закрывает приложение. Флаги `--bot` и `--debug` запускают старый Macroquad отладочный экран, `--sdk-bot` открывает новый экран Мастерской.

Пользовательские файлы не входят в Cargo workspace. Намеренно ошибочные примеры предназначены только для тестов обработки ошибок.

## Проверенное состояние

Проверено 2026-12-02 на Windows MSVC: `rustc 1.100.1`, `cargo 1.100.1`, `git 2.56.1`, target `wasm32-unknown-unknown`, Wasmtime `51.0.0`, Macroquad `0.4.16`, `egui-macroquad 0.17.3` и egui/egui_extras `0.31.1`. `Cargo.lock` существует, отслеживается Git, не исключён `.gitignore` и обновляется Cargo.

Этап 03 на этой машине ранее прошёл форматирование и его проверку, workspace check/build/test, Clippy с `-D warnings` и сборку `snake-sdk` под `wasm32-unknown-unknown`: 77 тестов, 0 провалено. На этапе 04 повторно прошли все workspace проверки, target check и `cargo test --workspace`: 87 тестов, 0 провалено, 0 пропущено. Проверены открытие окна Мастерской и запуск SDK/Legacy/debug CLI; интерактивная ручная проверка всех клавиш, сохранения, ошибок компиляции и переключения сценариев ещё не завершена. Подробности и снимок окна — в [журнале разработки](docs/development_log.md) и [документации Мастерской](docs/workshop.md).

Macroquad имеет известный advisory [RUSTSEC-2025-0035](https://rustsec.org/advisories/RUSTSEC-2025-0035.html); UI остаётся локальным учебным прототипом и не готов к публичному распространению. Полный аудит транзитивных зависимостей нужно выполнять отдельно. Визуальная проверка действий пользователя фиксируется в журнале разработки.

## Документация

- [Архитектура](docs/architecture.md)
- [Правила игры](docs/game-rules.md)
- [Интеграция и публичное API](docs/integration.md)
- [Snake SDK для алгоритмов](docs/snake-sdk.md)
- [Legacy ABI v1](docs/bot-abi.md)
- [SDK ABI v2](docs/bot-abi-v2.md)
- [Компилятор ботов](docs/bot-compiler.md)
- [Мастерская алгоритмов](docs/workshop.md) ([снимок интерфейса](docs/workshop-preview.png))
- [Академия](docs/academy.md)
- [Сетевая архитектура](docs/network-architecture.md)
- [Протокол](docs/network-protocol.md)
- [Сервер](docs/server.md)
- [Безопасность сервера](docs/server-security.md)
- [Wasmtime runtime и ограничения](docs/wasm-runtime.md)
- [План развития](docs/roadmap.md)
- [Журнал разработки](docs/development_log.md)

`Cargo.lock` отслеживается Git и создаётся Cargo. GitHub Actions проверяет форматирование, сборку, тесты и Clippy на Windows stable.


## Академия Rust

Запустите cargo run -p rust-arena-client и откройте раздел «Академия». Курс содержит 8 глав и 32 практических урока. Измените стартовый Rust-исходник, нажмите «Компилировать» или «Проверить решение»; последнее действие запускает фиксированные независимые игровые сценарии и показывает каждый критерий. Подсказки раскрываются по уровням, просмотр эталона не завершает урок.

Учебный прогресс и исходники сохраняются локально в профиле пользователя; формат и правила описаны в docs/academy.md. Формат контента и добавление урока описаны в docs/lesson-format.md. Проверки основаны на поведении алгоритма, а не на совпадении текста с эталоном. Карты и ответы доступны локально и не являются защищёнными серверными тестами.

cargo test --workspace запускает end-to-end проверку настоящей компиляции и исполнения эталонов всех уроков. Ручная проверка навигации и управления графическим окном учитывается отдельно.

## Локальная сетевая арена

В отдельном терминале запустите `cargo run -p arena-server`. Сервер по умолчанию слушает только `127.0.0.1:3000`. Откройте два клиента командой `cargo run -p rust-arena-client` и перейдите на вкладку «Арена». У обоих клиентов адрес `ws://127.0.0.1:3000/ws`; один создаёт комнату, другой вводит ID, каждый выбирает доверенный алгоритм и подтверждает готовность, владелец начинает матч. Доступны Greedy, Survival и Wall Follower. Сетевой пользовательский WASM пока отключён.

Для локальной сети сервер запускается явно: `cargo run -p arena-server -- --bind 192.168.1.10:3000`; клиенты указывают `ws://192.168.1.10:3000/ws`. Адрес замените адресом компьютера с сервером. Приложение не изменяет firewall. Протокол v2 позволяет восстановить гостевую сессию в течение пяти минут после разрыва, пока сервер работает; это не постоянный аккаунт. Подробности и ограничения — в [документации сервера](docs/server.md), [протокола](docs/network-protocol.md) и [безопасности](docs/server-security.md). Состояние большого цикла — в [alpha-development-progress.md](docs/alpha-development-progress.md).

## Локальный профиль

Вкладка «Профиль» сохраняет локальный ID и имя и показывает фактический прогресс Академии и число сохранённых файлов алгоритмов. Эти данные не являются серверной статистикой. Подробности — в [docs/profile.md](docs/profile.md).

Реальные снимки текущего интерфейса: [Главная](docs/screenshots/home.png), [Академия](docs/screenshots/academy.png), [Мастерская](docs/screenshots/workshop.png), [Профиль](docs/screenshots/profile.png). Снимки не заменяют полный ручной сценарий приёмки.
