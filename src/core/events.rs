use super::{collision::CollisionKind, direction::Direction, position::Position, state::GameState};

/// Типизированное сообщение для графики, звука, UI и аналитики сессии.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameEvent {
    /// Игровая сессия началась.
    GameStarted,
    /// Игровая сессия приостановлена.
    GamePaused,
    /// Игровая сессия возобновлена.
    GameResumed,
    /// Змейка совершила один логический шаг.
    SnakeMoved { from: Position, to: Position, direction: Direction, grew: bool },
    /// Еда поглощена; указаны позиция, начисление, суммарный счёт и число еды.
    FoodEaten { position: Position, points: u32, total_score: u32, food_count: u32 },
    /// На поле размещён новый объект еды.
    FoodSpawned { position: Position },
    /// Изменился общий счёт.
    ScoreChanged { old_score: u32, new_score: u32 },
    /// Обнаружено столкновение.
    CollisionOccurred { kind: CollisionKind, position: Position },
    /// Сессия завершилась столкновением.
    GameOver { reason: Option<CollisionKind> },
    /// Выполнен сброс сессии.
    GameRestarted,
    /// Условия победы выполнены.
    Victory,
    /// Изменилось состояние конечного автомата.
    StateChanged { from: GameState, to: GameState },
}

