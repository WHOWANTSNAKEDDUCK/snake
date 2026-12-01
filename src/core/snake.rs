use std::collections::VecDeque;

use super::{direction::Direction, position::Position};

/// Змейка: голова находится в начале очереди сегментов.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snake {
    segments: VecDeque<Position>,
    direction: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnakeError {
    /// Длина змейки должна быть положительной.
    Empty,
    /// Координата сегмента вышла за диапазон `i32`.
    CoordinateOverflow,
}

impl Snake {
    /// Создаёт прямую змейку. Сегменты тела располагаются позади головы.
    pub fn new(head: Position, length: usize, direction: Direction) -> Result<Self, SnakeError> {
        if length == 0 { return Err(SnakeError::Empty); }
        let mut segments = VecDeque::with_capacity(length);
        let behind = direction.opposite();
        let mut position = head;
        segments.push_back(position);
        for _ in 1..length {
            position = position.stepped(behind).ok_or(SnakeError::CoordinateOverflow)?;
            segments.push_back(position);
        }
        Ok(Self { segments, direction })
    }

    /// Координаты сегментов от головы к хвосту.
    pub fn segments(&self) -> &VecDeque<Position> { &self.segments }
    /// Координата головы.
    pub fn head(&self) -> Position { self.segments[0] }
    /// Координата хвоста.
    pub fn tail(&self) -> Position { self.segments[self.segments.len() - 1] }
    /// Текущее направление движения.
    pub const fn direction(&self) -> Direction { self.direction }
    /// Текущая длина змейки в сегментах.
    pub fn len(&self) -> usize { self.segments.len() }
    /// Проверяет, пуста ли змейка (валидная змейка всегда имеет голову).
    pub fn is_empty(&self) -> bool { self.segments.is_empty() }

    pub(crate) fn advance(&mut self, next_head: Position, direction: Direction, grow: bool) {
        self.direction = direction;
        self.segments.push_front(next_head);
        if !grow { self.segments.pop_back(); }
    }

    pub(crate) fn set_direction(&mut self, direction: Direction) {
        self.direction = direction;
    }

    #[cfg(test)]
    pub(crate) fn from_test_segments(segments: Vec<Position>, direction: Direction) -> Self {
        Self { segments: segments.into(), direction }
    }
}

