# Архитектура Rust Arena

## Реализовано

- `arena-core` — детерминированная модель арены, состояния и действия, одновременные шаги, еда, столкновения, события, учебные сценарии и копии `BotObservation`.
- `snake-sdk` — самостоятельные неизменяемые типы и методы для пользовательских алгоритмов. Не зависит от `arena-core`, Wasmtime или Macroquad.
- `bot-engine` — локальная компиляция Legacy ABI v1 или Snake SDK ABI v2, типизированные диагностики, проверка модулей и ограниченный Wasmtime runtime.
- `client` — Macroquad renderer, оболочка egui, редактор, пользовательские файлы, worker компиляции, тренировочная сессия и связь наблюдений с Native/WASM экземплярами.

Реализованная Мастерская — локальная среда. Академия, WASI, прогресс, сетевое взаимодействие и сервер не входят в текущую реализацию.

## Зависимости и границы

```mermaid
graph TD
    Core[arena-core]
    SDK[snake-sdk]
    Engine[bot-engine]
    Client[client]
    Workshop[workshop modules]
    Editor[editor / document storage]
    Worker[compile worker]
    Session[training session]
    Egui[egui-macroquad 0.17.3 / egui 0.31.1]
    Rustc[локальные rustc и Cargo]
    Wasmtime[Wasmtime 51]
    Macroquad[Macroquad]
    Client --> Core
    Client --> Engine
    Client --> Macroquad
    Client --> Workshop
    Workshop --> Editor
    Workshop --> Worker
    Workshop --> Session
    Workshop --> Egui
    Engine --> Core
    Engine --> SDK
    Engine --> Rustc
    Engine --> Wasmtime
    SDK --> Serde[Serde / JSON]
```

`arena-core` не зависит от SDK, графики или исполнения ботов. `snake-sdk` описывает копию состояния и эвристические запросы, но не содержит симуляцию. `bot-engine` адаптирует `BotObservation` к `GameState`, сериализует ABI v2 и запускает модуль. Клиент координирует всех участников и передаёт ядру единый набор решений.

## Цикл логического шага

```mermaid
sequenceDiagram
    participant Client as client
    participant Core as arena-core
    participant Native as Native bots
    participant Engine as bot-engine
    participant Guest as WASM bot
    Client->>Core: observe(id) для каждого активного участника
    Core-->>Client: read-only копии одного pre-step состояния
    Client->>Native: decide(BotObservation)
    Client->>Engine: decide_observation(BotObservation)
    Engine->>Engine: ABI v1: BotInput / ABI v2: GameState JSON
    Engine->>Guest: alloc, записать память, decide, dealloc
    Guest-->>Engine: код направления
    Engine-->>Client: Direction или типизированная ошибка
    Client->>Core: step_with_disqualified(успешные действия, ошибки)
    Core->>Core: одновременно разрешить перемещения и столкновения
    Core-->>Client: события и ArenaSnapshot
```

В клиенте редактор хранит revision документа; worker возвращает revision вместе с результатом компиляции. UI принимает только актуальный результат. Изменение кода приостанавливает тренировочную сессию и отменяет компиляцию предыдущего исходника. Сборка SDK выполняется в отдельном потоке; сам игровой тик остаётся синхронным и детерминированным.

Все решения строятся до изменения арены. Runtime-ошибка не прерывает другие боты: клиент отмечает отказавшие ID, а ядро применяет дисквалификацию в фазе одного шага. Подробность runtime-ошибки остаётся в клиенте; ядро записывает `DeathReason::BotFailure`.

## ABI и ограничения исполнения

ABI v1 принимает шесть `i32` и возвращает числовое направление. Он сохранён для ранее написанных модулей и запускается через `--bot`.

ABI v2 передаёт JSON-копию SDK `GameState` через линейную память; `bot-engine` проверяет версию, сигнатуры, память, указатель и длину. Исполняется через `--sdk-bot`. Оба ABI имеют запрет импорта, WASI не подключается. Каждый участник получает отдельные `Store` и `Instance`; перезапуск создаёт новый экземпляр.

Лимиты исполнения включают размер модуля и наблюдения, fuel, память, таблицы и стек. Компиляция SDK использует временный фиксированный Cargo-проект только с path-зависимостью `snake-sdk` и `--offline`. Локальная компиляция не изолирует `include_*` и другие возможности чтения доступных файлов. Wasmtime limits не заменяют процессную изоляцию и ограничения ОС, а compile-time работа и внутреннее компилирование модуля Wasmtime имеют собственные системные затраты.

## Реализовано в Мастерской

Клиент показывает навигационную оболочку, каталог сохранённых файлов и шести SDK-примеров, синтаксически подсвечиваемый многострочный редактор с нумерацией строк, диагностики, консоль, арену и инспектор наблюдения. Компиляция работает в отменяемом worker. Повторный запуск создаёт новые Wasmtime instances. Несуществующие разделы обозначаются как «В разработке» и не подменяют функциональность.

## Следующие компоненты

Следующий этап — Академия, которая сможет переиспользовать редактор, компилятор, события и фиксированные сценарии. Сетевой сервер, профиль и синхронизация остаются отдельными этапами; пустые crates под них не создаются.


## Академия Rust (этап 05)

Реализован academy-core, зависящий от arena-core, bot-engine, Serde и JSON-контента, но не от графики. Он валидирует manifest/главы/сценарии, вычисляет типизированные критерии, запускает независимые учебные матчи и сериализует локальный прогресс. Экран в client/workshop/academy.rs повторно использует редактор, compilation worker, TrainingSession и arena renderer. Фоновые compile/assessment операции привязаны к revision исходника, отменяемы и завершаются при закрытии приложения.

```mermaid
flowchart LR
  Content[Версионированный JSON курса] --> AcademyCore[academy-core]
  AcademyCore --> AcademyUI[Экран Академии]
  AcademyUI --> ExistingEditor[Редактор Мастерской]
  AcademyUI --> ExistingWorker[CompilationWorker]
  ExistingWorker --> BotEngine[SDK компиляция и Wasmtime]
  BotEngine --> Runner[academy-core runner]
  Runner --> Arena[arena-core: обычные игровые шаги]
  Runner --> Assessment[Измерения и критерии]
  Assessment --> Progress[Локальный progress JSON]
```

Одна проверка компилирует конкретную ревизию один раз и переиспользует проверенный модуль; каждый сценарий получает новый Store/Instance и новую Arena. Отмена проверяется между тиками, Wasmtime fuel ограничивает отдельные вызовы. Серверное хранение и защищённая оценка не реализованы.

## Локальный сетевой прототип

Добавлены `network-protocol` и `arena-server`. Сервер владеет гостевыми комнатами, запускает `arena-core` с выбранной до старта доверенной стратегией Greedy, Survival или Wall Follower для каждого участника и рассылает полные снимки. Клиентская вкладка «Арена» отправляет команды лобби и отображает полученные данные. Пользовательские сетевые WASM-модули сервер отвергает; отдельного worker-процесса и устойчивых сессий пока нет. Локальный профиль хранится только на клиенте и не удостоверяет сетевую личность. Схема и ограничения описаны в `docs/network-architecture.md` и `docs/server-security.md`.
