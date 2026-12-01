# Rust Arena

Rust Arena — образовательная платформа, в которой алгоритмы на Rust управляют змейками на общей арене. Первый этап создаёт независимое игровое ядро и отладочный клиент с доверенными демонстрационными ботами. Компиляция пользовательских программ, Wasmtime, сетевые матчи, мастерская и академия пока не реализованы.

## Состав текущего этапа

- `crates/arena-core` — детерминированная симуляция, конфигурация поля, змейки, еда, препятствия, снимки, наблюдения, события, матч-результаты и три фиксированных учебных сценария.
- `crates/client` — временное Macroquad-приложение с четырьмя алгоритмами: Random, Greedy, Survival и Wall Follower.
- `docs/` — архитектура, правила, примеры фактически доступного API, план этапов, распределение команды и журнал разработки.

Ядро не зависит от Macroquad, UI, сети, файлового хранилища или механизма исполнения ботов. Клиент передаёт одинаковые по времени наблюдения алгоритмам, собирает `BotAction` и вызывает общий шаг арены.

## Требования и запуск

Установите Rust stable и Cargo через [rustup](https://rustup.rs/). Macroquad 0.4 используется только отладочным клиентом. В корне workspace выполните:

```powershell
cargo run -p rust-arena-client
```

Управление отладчиком:

- `Space` — пауза / продолжение.
- `N` — один шаг, пока включена пауза.
- `R` — перезапуск с тем же seed.
- `T` — новый детерминированный seed.
- `+` / `-` — скорость воспроизведения.
- `0` — общая арена; `1` — прямой путь; `2` — обход препятствия; `3` — лабиринт.
- `Escape` — выход.

Клавиатура не задаёт направление змейкам. Скорость меняет только число логических шагов за реальное время.

## Проверки

```powershell
cargo fmt --all
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Тесты `arena-core` и демонстрационных алгоритмов не создают графическое окно. На момент этой записи Rust, Cargo и Git не обнаружены в PATH или стандартных каталогах установки, поэтому форматирование, сборка, тесты, Clippy и запуск приложения ещё не подтверждены. `Cargo.lock` также не мог быть сформирован без Cargo; фактическое состояние зафиксировано в [`docs/development_log.md`](docs/development_log.md).

## Основной API

```rust,no_run
use arena_core::{Arena, ArenaConfig, BotAction, Direction, Position};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new(ArenaConfig::default(), 1234)?;
    let id = arena.add_default_snake("Example Bot", Position::new(8, 8), Direction::Right)?;
    arena.start()?;
    let observation = arena.observe(id).expect("active snake has an observation");
    let action = BotAction { snake_id: id, direction: observation.own_snake.direction };
    let _report = arena.step(&[action])?;
    Ok(())
}
```

Полный контракт и примеры автоматического шага описаны в [`docs/integration.md`](docs/integration.md), точная семантика столкновений — в [`docs/game-rules.md`](docs/game-rules.md).
