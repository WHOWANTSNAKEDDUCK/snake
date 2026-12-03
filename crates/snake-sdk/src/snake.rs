use serde::{Deserialize, Serialize};

use crate::{Direction, Position};

/// Идентификатор змейки, уникальный в пределах матча.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SnakeId(pub u32);

/// Неизменяемая копия доступных алгоритму данных о змейке.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snake {
    /// Идентификатор участника.
    pub id: SnakeId,
    /// Отображаемое имя участника или алгоритма.
    pub name: String,
    /// Координата головы.
    pub head: Position,
    /// Сегменты тела без головы, от шеи к хвосту.
    pub body: Vec<Position>,
    /// Последнее принятое направление.
    pub direction: Direction,
    /// Набранные очки.
    pub score: u32,
    /// Участвует ли змейка в матче.
    pub active: bool,
}

impl Snake {
    /// Длина змейки в клетках.
    pub fn length(&self) -> usize {
        self.body.len() + 1
    }

    /// Координата последнего сегмента, если он есть.
    pub fn tail(&self) -> Option<Position> {
        self.body.last().copied().or(Some(self.head))
    }
}
