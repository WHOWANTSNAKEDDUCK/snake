# Компиляция и исполнение алгоритмов

В workspace используются `bot-engine`, локальный stable Rust, WASM target `wasm32-unknown-unknown` и Wasmtime 51.0.0. `arena-core` не зависит от компилятора, SDK, Macroquad или Wasmtime.

## Поток исполнения

```mermaid
sequenceDiagram
    participant User as Исходник пользователя
    participant Compiler as BotCompiler
    participant Engine as BotEngine / Wasmtime
    participant Client as Клиент
    participant Core as arena-core
    User->>Compiler: Legacy Rust или decide(GameState)
    Compiler->>Compiler: rustc или Cargo --offline + фиксированная SDK-обёртка
    Compiler-->>Client: WASM + диагностики
    Client->>Engine: проверить модуль и создать Instance
    Client->>Core: получить pre-step BotObservation
    Client->>Engine: передать BotInput v1 или GameState JSON v2
    Engine-->>Client: Direction или типизированная ошибка
    Client->>Core: один набор действий + дисквалификации
    Core-->>Client: StepReport / ArenaSnapshot
```

Перед шагом клиент получает копии наблюдений для всех активных змей. Runtime-ошибка отключает неисправный экземпляр и передаётся в `step_with_disqualified`; остальные решения разрешаются тем же одновременным шагом.

## Компиляция

Legacy ABI v1 передаёт один Rust-файл напрямую `rustc` через `Command` с аргументами без shell. Для Snake SDK `BotCompiler` создаёт временный Cargo-проект с фиксированным manifest, одной локальной path-зависимостью `snake-sdk`, скопированным `user_bot.rs` и фиксированной ABI v2-обёрткой. Cargo запускается с `--offline`; пользовательский manifest, зависимости и `build.rs` не используются. Смотрите [компилятор ботов](bot-compiler.md).

Лимиты исходника, времени, вывода, WASM и наблюдения задаются в `BotLimits`. Timeout вызывает попытку остановить дерево rustc/Cargo и временный каталог удаляется. Ограничения не превращают компиляцию недоверенного исходника в безопасную песочницу: compile-time код может читать файлы, доступные текущему пользователю, и расходовать системные ресурсы.

## ABI

- **v1:** `abi_version() -> i32` возвращает 1; `decide` принимает шесть `i32` и возвращает код направления.
- **v2:** `abi_version` возвращает 2; обязательны `alloc`, `dealloc`, `decide(ptr, len)` и экспортируемая линейная память. JSON содержит копию `snake_sdk::GameState`; хост проверяет смещение и диапазон перед `Memory::write`. Подробности — [документ ABI v2](bot-abi-v2.md).

Импорты запрещены, WASI не подключается. `Module::new` синхронно валидирует и компилирует WASM до создания Store. Размер файла 2 МиБ не является отдельным CPU-timeout для внутренней компиляции Wasmtime; fuel и StoreLimits начинают ограничивать гостевое исполнение после компиляции. Для недоверенных сетевых модулей нужна внешняя изоляция процесса и лимиты ОС.

## Ограничения Wasmtime по умолчанию

| Ресурс | Лимит |
| --- | ---: |
| Линейная память экземпляра | 16 МиБ |
| Таблицы | одна, максимум 1024 элемента |
| Экземпляры в Store | один |
| Стек WASM | 512 КиБ |
| Fuel | 100 000 на вызов/ограничиваемый runtime этап |
| Размер наблюдения ABI v2 | 256 КиБ |

Для ABI v2 один guest-fuel budget покрывает выделение буфера, `decide` (включая guest JSON decode и код пользователя) и освобождение буфера. Вызов `abi_version` и инициализация также ограничиваются fuel. Host-side JSON serialization ограничена максимальным размером байтов, но не измеряется Wasmtime fuel.

После trap, fuel exhaustion, недопустимого результата или некорректного ABI экземпляр помечается неисправным и не вызывается повторно. Клиент хранит текст runtime-ошибки; ядро получает только ID участника, подлежащего дисквалификации.

Эти меры предназначены для локального прототипа. Они не ограничивают все затраты процесса и не заменяют процессную sandbox/контейнер, системные CPU/memory/time limits и защиту от отказа в обслуживании на сервере.

## Тестирование

`bot-engine` содержит WAT-тесты проверки ABI и ограничений и интеграционные тесты настоящих Rust-исходников. SDK end-to-end тесты используют Cargo wrapper, WASM и Wasmtime без запуска графического окна. Полный набор команд описан в [README](../README.md).
