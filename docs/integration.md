# Инструкция по интеграции подсистем

Всё ниже описывает текущие публичные интерфейсы ядра. Библиотека экспортируется как crate `snake_evolution`; читать и изменять внутренности `Game` напрямую нельзя.

## Участник №1 — архитектура и ядро

Владеет `src/core`, API `src/modes`, `src/lib.rs`, сборочным каркасом и документацией архитектуры. Публичные типы доступны из `snake_evolution::core` и частично из корня crate: `Game`, `GameConfig`, `GameState`, `GameSnapshot`, `GameEvent`, `InputCommand`.

Создание сессии и обновление:

```rust,ignore
use std::time::Duration;
use snake_evolution::{Game, GameConfig};
use snake_evolution::core::InputCommand;

let mut game = Game::new(GameConfig::default(), 1234)?;
game.handle_command(InputCommand::Start);
game.advance(Duration::from_millis(16));
let snapshot = game.snapshot();
let score = game.stats().score;
# Ok::<(), snake_evolution::core::ConfigError>(())
```

При расширении публичного API сохраняйте закрытые поля состояния и добавляйте тесты на новые контракты.

## Участник №2 — режимы и дополнительные механики

Владеет расширениями в `src/modes` и новыми тестами режимов. Точка интеграции — `Game::new_with_rules(config, seed, rules)` и trait `modes::GameRules`.

```rust,ignore
use snake_evolution::core::{Board, CollisionKind, GameStats, Position};
use snake_evolution::modes::{BoundaryResolution, GameRules};

struct WrapRules;
impl GameRules for WrapRules {
    fn resolve_boundary(&self, target: Position, board: &Board) -> BoundaryResolution {
        let x = target.x.rem_euclid(i32::from(board.width()));
        let y = target.y.rem_euclid(i32::from(board.height()));
        BoundaryResolution::MoveTo(Position::new(x, y))
    }
    fn score_for_food(&self, _food: &snake_evolution::core::Food, configured: u32) -> u32 {
        configured
    }
    fn collision_response(&self, _kind: CollisionKind) -> snake_evolution::modes::CollisionResponse {
        snake_evolution::modes::CollisionResponse::EndGame
    }
    fn movement_interval(&self, base: std::time::Duration, _stats: &GameStats) -> std::time::Duration {
        base
    }
}
```

Для препятствий конфигурация предоставляет `Vec<Position>`. Динамический режим может переопределить `additional_obstacles` и `collision_at`; в методе столкновений можно вызвать `core::collision::detect_collision` и дополнить результат. Новые условия завершения добавляйте через `additional_victory`, `additional_game_over` и `collision_response`. Сбрасывайте временные поля правил через `reset` при перезапуске. Новые виды еды добавляются как варианты `FoodKind` и выбираются через `food_kind`; согласуйте изменение enum с владельцем ядра.

## Участник №3 — графика, анимация и звук

Владеет `src/render`, `src/audio`, `assets/textures`, `assets/fonts`, `assets/audio`. Renderer вызывается с неизменяемым `GameSnapshot`; он не изменяет ядро.

```rust,ignore
let frame = game.snapshot();
draw_scene(&frame); // сетка, frame.snake_segments, frame.food, frame.obstacles
let events = game.drain_events(); // звуковые реакции: FoodEaten, GameOver, Victory и т. п.
```

`previous_snake_segments` соответствует `snake_segments` по индексу; при росте новый конец интерполируется от старого хвоста, после рестарта позиции совпадают. `interpolation_alpha` — доля следующего фиксированного шага. При телепортации renderer может выбрать скачок вместо линейного прохода через всё поле. `FoodKind` позволяет выбирать визуальный вариант. Макроквад используется только в адаптерах, не в `core`.

## Участник №4 — UI, настройки и сохранение

Владеет `src/ui`, `src/storage`, экранными настройками и файлами результатов. UI отправляет команды `InputCommand`, читает `GameSnapshot`/`GameStats`, события получает через `pop_event` или `drain_events`.

```rust,ignore
use snake_evolution::{Game, core::{Direction, GameConfig, InputCommand}};
let mut game = Game::new(GameConfig { points_per_food: 10, ..GameConfig::default() }, 99)?;
game.handle_command(InputCommand::Start);
game.handle_command(InputCommand::ChangeDirection(Direction::Up));
let session_view = game.snapshot();
let result = game.stats(); // score, food_eaten, snake_length, logical_steps, active_time
# Ok::<(), snake_evolution::core::ConfigError>(())
```

Для изменения настроек создавайте новую конфигурацию и новую сессию; поля активной игры закрыты. Диск и таблицы рекордов ядро не трогает.

## Общие ограничения интеграции

- Не изменяйте публичные типы без согласования, обновления документации и тестов.
- Не храните ссылки на внутреннее состояние; снимок является независимой копией.
- Очередь событий ограничена 256 событиями и отбрасывает старые при переполнении. Потребители должны читать её каждый кадр/цикл.
- Все обработчики логики работают без графического окна.
- Физические клавиши сопоставляются с `InputCommand` на уровне приложения.

