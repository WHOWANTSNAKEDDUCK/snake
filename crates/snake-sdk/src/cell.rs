use serde::{Deserialize, Serialize};

use crate::SnakeId;

/// Типизированное содержимое клетки из текущего наблюдения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cell {
    /// Клетка свободна.
    Empty,
    /// В клетке находится еда.
    Food,
    /// В клетке находится неподвижное препятствие.
    Obstacle,
    /// Голова змейки и её идентификатор.
    SnakeHead(SnakeId),
    /// Сегмент тела змейки и её идентификатор.
    SnakeBody(SnakeId),
}
