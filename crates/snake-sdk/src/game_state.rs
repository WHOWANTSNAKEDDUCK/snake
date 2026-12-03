use serde::{Deserialize, Serialize};
use std::ops::Deref;

use crate::{Cell, Direction, Position, Snake, SnakeId};

/// Независимая read-only копия сведений, доступных одному алгоритму на шаге.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    /// Ширина поля в клетках.
    pub board_width: u16,
    /// Высота поля в клетках.
    pub board_height: u16,
    /// Собственная змейка алгоритма.
    pub own_snake: Snake,
    /// Все видимые объекты еды.
    pub food: Vec<Position>,
    /// Все видимые неподвижные препятствия.
    pub obstacles: Vec<Position>,
    /// Активные соперники в стабильном порядке ID.
    pub enemies: Vec<Snake>,
    /// Число полностью завершённых шагов арены.
    pub logical_step: u64,
}

impl GameState {
    /// Размер поля по X и Y.
    pub const fn board_size(&self) -> (u16, u16) {
        (self.board_width, self.board_height)
    }

    /// Идентификатор собственной змейки.
    pub const fn snake_id(&self) -> SnakeId {
        self.own_snake.id
    }

    /// Координата головы собственной змейки.
    pub const fn head(&self) -> Position {
        self.own_snake.head
    }

    /// Координаты тела без головы.
    pub fn body(&self) -> &[Position] {
        &self.own_snake.body
    }

    /// Текущее направление собственной змейки.
    pub const fn direction(&self) -> Direction {
        self.own_snake.direction
    }

    /// Текущий счёт собственной змейки.
    pub const fn score(&self) -> u32 {
        self.own_snake.score
    }

    /// Ссылка на собственную змейку.
    pub const fn own_snake(&self) -> &Snake {
        &self.own_snake
    }

    /// Активные соперники.
    pub fn enemies(&self) -> &[Snake] {
        &self.enemies
    }

    /// Ближайшая еда. При равном расстоянии выбирается меньшая координата `(x, y)`.
    pub fn nearest_food(&self) -> Option<Position> {
        let head = self.head();
        self.food
            .iter()
            .copied()
            .min_by_key(|food| (head.manhattan_distance(*food), food.x, food.y))
    }

    /// Проверяет, находится ли координата в прямоугольнике игрового поля.
    pub fn is_inside(&self, position: Position) -> bool {
        position.x >= 0
            && position.y >= 0
            && position.x < i32::from(self.board_width)
            && position.y < i32::from(self.board_height)
    }

    /// Возвращает клетку или `None`, если координата вне поля.
    pub fn get_cell(&self, position: Position) -> Option<Cell> {
        if !self.is_inside(position) {
            return None;
        }
        if self.obstacles.contains(&position) {
            return Some(Cell::Obstacle);
        }
        if self.food.contains(&position) {
            return Some(Cell::Food);
        }
        if let Some(cell) = cell_for_snake(&self.own_snake, position) {
            return Some(cell);
        }
        self.enemies
            .iter()
            .find_map(|snake| cell_for_snake(snake, position))
            .or(Some(Cell::Empty))
    }

    /// Проверяет, занята ли клетка объектом или змейкой.
    /// Координата за пределами поля считается занятой.
    pub fn is_occupied(&self, position: Position) -> bool {
        !matches!(self.get_cell(position), Some(Cell::Empty))
    }

    /// Направления, разрешённые правилом запрета разворота на 180 градусов.
    /// Они могут вести в стену или к другой змейке; для эвристики используйте `is_safe`.
    pub fn legal_directions(&self) -> Vec<Direction> {
        Direction::all()
            .into_iter()
            .filter(|direction| {
                self.own_snake.length() <= 1 || *direction != self.direction().opposite()
            })
            .collect()
    }

    /// Оценивает безопасность одного следующего хода по текущему снимку.
    ///
    /// Хвост собственной змейки считается освобождаемым, если ход не съедает еду.
    /// Сегменты соперников считаются занятыми. Метод не моделирует их одновременные
    /// решения, поэтому не гарантирует безопасность при движении других змей.
    pub fn is_safe(&self, direction: Direction) -> bool {
        if !self.legal_directions().contains(&direction) {
            return false;
        }
        let Some(target) = self.head().stepped(direction) else {
            return false;
        };
        match self.get_cell(target) {
            Some(Cell::Empty) => true,
            Some(Cell::Food) => self.own_snake.tail() != Some(target),
            Some(Cell::SnakeBody(id))
                if id == self.own_snake.id
                    && self.own_snake.tail() == Some(target)
                    && !self.food.contains(&target) =>
            {
                true
            }
            _ => false,
        }
    }

    /// Все направления, которые `is_safe` считает безопасными по видимому состоянию.
    pub fn safe_directions(&self) -> Vec<Direction> {
        Direction::all()
            .into_iter()
            .filter(|direction| self.is_safe(*direction))
            .collect()
    }
}

/// Позволяет читать поля собственной змейки напрямую, например `state.direction`.
/// Изменяемый доступ намеренно не реализован.
impl Deref for GameState {
    type Target = Snake;

    fn deref(&self) -> &Self::Target {
        &self.own_snake
    }
}

fn cell_for_snake(snake: &Snake, position: Position) -> Option<Cell> {
    if snake.head == position {
        Some(Cell::SnakeHead(snake.id))
    } else if snake.body.contains(&position) {
        Some(Cell::SnakeBody(snake.id))
    } else {
        None
    }
}
