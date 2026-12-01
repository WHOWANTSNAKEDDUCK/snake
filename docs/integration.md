# Интеграция и публичный API

Текущая библиотека называется `arena-core`, имя импорта Rust — `arena_core`. Модули ядра не зависят от Macroquad. Полный состав доступных типов экспортируется из корня crate.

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
    Ok(())
}
```

`ArenaConfig::default()` задаёт поле 40 × 40, начальную длину 4, 10 логических шагов в секунду, лимит матча 1800 шагов, 10 объектов еды, 10 очков за еду и до 8 змеек. Новая арена по умолчанию пуста; участники добавляются через `add_snake`/`add_default_snake` до старта либо перечисляются в `starting_snakes`.

Для фиксированной расстановки передайте `SnakeConfig`, список `obstacles` и `initial_food` в `ArenaConfig`. `auto_spawn_food = false` отключает дальнейшее заполнение еды. Проверяются размеры, границы, пересечения змей, препятствий и еды, последовательность тела и конфликт стартовых ходов.

## Наблюдение и одновременные действия

```rust,no_run
use arena_core::{Arena, ArenaConfig, BotAction, Direction, Position};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new(ArenaConfig::default(), 99)?;
    let id = arena.add_default_snake("Example", Position::new(8, 8), Direction::Right)?;
    arena.start()?;
    let observation = arena.observe(id).expect("активная змейка получает наблюдение");
    let decision = if observation.is_safe(observation.own_snake.direction) {
        observation.own_snake.direction
    } else {
        observation.safe_directions().first().copied().unwrap_or(observation.own_snake.direction)
    };
    let _report = arena.step(&[BotAction { snake_id: id, direction: decision }])?;
    let _snapshot = arena.snapshot();
    Ok(())
}
```

`BotObservation` содержит копии собственной змейки, соперников, еды и препятствий, размеры поля, номер шага и `cell_at(Position)`. Вызов `observe` для другой змейки создаёт её индивидуальную точку зрения. Внешний алгоритм не получает ссылку на изменяемое состояние арены.

`step` принимает одно действие на ID. Неизвестный, неактивный или повторный ID возвращает `ArenaError` до любого изменения. Пропущенная команда и запрещённый разворот на 180° при длине больше одного сегмента заменяются текущим направлением.

## Автоматический и пошаговый режимы

```rust,no_run
use std::time::Duration;
use arena_core::{Arena, ArenaConfig, Direction, Position};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new(ArenaConfig::default(), 7)?;
    let id = arena.add_default_snake("Bot", Position::new(8, 8), Direction::Right)?;
    arena.start()?;
    let _executed = arena.advance_with(Duration::from_millis(100), |snake_id, observation| {
        assert_eq!(snake_id, id);
        observation.own_snake.direction
    });
    arena.pause();
    let observation = arena.observe(id).expect("змейка ещё активна");
    arena.step(&[arena_core::BotAction { snake_id: id, direction: observation.own_snake.direction }])?;
    let _view = arena.snapshot();
    Ok(())
}
```

`advance_with` вызывает callback один раз для каждого активного ID перед каждым фиксированным тиком; все наблюдения этого тика сформированы до мутации арены. `step` работает при `Running` и `Paused`, поэтому клиент может выполнить один шаг во время паузы. `restart()` сохраняет seed, `restart_with_seed(seed)` использует новый.

## Снимки, результат и события

- `ArenaSnapshot` содержит размеры, все записи змеек, еду, препятствия, шаг, статус матча, число выживших и `MatchResult`.
- `SnakeSnapshot` содержит имя, ID, координаты головы/сегментов, направление, длину, очки, съеденную еду, прожитые шаги, статус и причину гибели.
- `MatchResult` содержит `MatchEndReason`, опционального победителя и итоговые строки участников.
- `GameEvent` сообщает о запуске/паузе, движениях, поедании/появлении еды, гибели, завершённом шаге и результате матча.
- События доступны через `pop_event` и `drain_events`; очередь хранит не более 256 последних записей.

## Учебные сценарии

`training_scenario(TrainingScenarioKind::{DirectPath, ObstacleDetour, SimpleMaze}, seed)` создаёт одиночную арену с фиксированными стартом, препятствиями и едой. Эти сценарии используют `TrainingObjective::EatFood(1)` и отключают завершение матча по правилу «осталась одна змейка».

Учебные условия в текущем API: заданное число шагов, набор очков, число поглощённых объектов еды или достижение координаты. Полный редактор и проверка пользовательского кода не входят в этот этап.

## Границы ответственности

Ядро не читает клавиатуру, не рисует, не хранит результаты на диске и не запускает код бота. Клиент отвечает за получение команд, ботов и Macroquad renderer. Новые публичные поля и варианты enum требуют обновления этого документа и контрактных тестов.
