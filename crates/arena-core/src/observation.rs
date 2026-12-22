//! Данные текущего поля, доступные алгоритму для выбора следующего хода.

use crate::{Direction, Food, Position, SnakeId, SnakeSnapshot};

/// Содержимое клетки в представлении, доступном игровому алгоритму.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellState {
    /// Координата за пределами поля.
    OutOfBounds,
    /// Свободная клетка.
    Empty,
    /// Неподвижное препятствие.
    Obstacle,
    /// Объект еды.
    Food,
    /// Голова наблюдающей змейки.
    OwnHead,
    /// Тело наблюдающей змейки.
    OwnBody,
    /// Голова соперника и его ID.
    OtherSnakeHead(SnakeId),
    /// Тело соперника и его ID.
    OtherSnakeBody(SnakeId),
}

/// Копия доступной одной змейке информации об арене.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotObservation {
    /// Ширина арены в клетках.
    pub board_width: u16,
    /// Высота арены в клетках.
    pub board_height: u16,
    /// Копия собственной змейки.
    pub own_snake: SnakeSnapshot,
    /// Копии живых соперников в порядке ID.
    pub other_snakes: Vec<SnakeSnapshot>,
    /// Копии объектов еды в стабильном порядке координат.
    pub food: Vec<Food>,
    /// Копии препятствий в стабильном порядке координат.
    pub obstacles: Vec<Position>,
    /// Номер завершённого логического шага.
    pub logical_step: u64,
    pub energy: Option<u32>,
}

impl BotObservation {
    /// Возвращает тип клетки, не раскрывая изменяемое состояние арены.
    pub fn cell_at(&self, position: Position) -> CellState {
        if position.x < 0
            || position.y < 0
            || position.x >= i32::from(self.board_width)
            || position.y >= i32::from(self.board_height)
        {
            return CellState::OutOfBounds;
        }
        if self.obstacles.contains(&position) {
            return CellState::Obstacle;
        }
        if self.food.iter().any(|food| food.position == position) {
            return CellState::Food;
        }
        if self.own_snake.segments.first() == Some(&position) {
            return CellState::OwnHead;
        }
        if self
            .own_snake
            .segments
            .iter()
            .skip(1)
            .any(|segment| *segment == position)
        {
            return CellState::OwnBody;
        }
        for snake in &self.other_snakes {
            if snake.segments.first() == Some(&position) {
                return CellState::OtherSnakeHead(snake.id);
            }
            if snake
                .segments
                .iter()
                .skip(1)
                .any(|segment| *segment == position)
            {
                return CellState::OtherSnakeBody(snake.id);
            }
        }
        CellState::Empty
    }

    /// Проверяет очевидную безопасность следующего шага по текущему снимку.
    /// Хвосты считаются занятыми, поэтому алгоритм получает консервативный ответ.
    pub fn is_safe(&self, direction: Direction) -> bool {
        if self.own_snake.length > 1 && direction == self.own_snake.direction.opposite() {
            return false;
        }
        let Some(target) = self.own_snake.head.stepped(direction) else {
            return false;
        };
        matches!(self.cell_at(target), CellState::Empty | CellState::Food)
    }

    /// Возвращает направления, безопасные по текущему видимому состоянию.
    pub fn safe_directions(&self) -> Vec<Direction> {
        Direction::ALL
            .into_iter()
            .filter(|direction| self.is_safe(*direction))
            .collect()
    }
}
