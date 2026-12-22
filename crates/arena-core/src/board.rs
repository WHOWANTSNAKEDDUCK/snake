//! Границы поля и хранение клеток с препятствиями.

use std::collections::HashSet;

use super::position::Position;

const MAX_BOARD_SIDE: u16 = 200;

/// Сетка поля и размещённые на ней неподвижные препятствия.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    width: u16,
    height: u16,
    obstacles: HashSet<Position>,
}

/// Ошибки независимого создания игрового поля.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardError {
    /// Размеры поля равны нулю или превышают лимит.
    InvalidDimensions,
    /// Препятствие расположено вне поля.
    ObstacleOutOfBounds(Position),
    /// Координата препятствия повторяется.
    DuplicateObstacle(Position),
}

impl Board {
    /// Создаёт поле с заданными размерами и препятствиями.
    pub fn new(width: u16, height: u16, obstacles: &[Position]) -> Result<Self, BoardError> {
        if width == 0 || height == 0 || width > MAX_BOARD_SIDE || height > MAX_BOARD_SIDE {
            return Err(BoardError::InvalidDimensions);
        }
        let mut stored = HashSet::with_capacity(obstacles.len());
        for &position in obstacles {
            if !Self::contains_dimensions(width, height, position) {
                return Err(BoardError::ObstacleOutOfBounds(position));
            }
            if !stored.insert(position) {
                return Err(BoardError::DuplicateObstacle(position));
            }
        }
        Ok(Self {
            width,
            height,
            obstacles: stored,
        })
    }

    /// Ширина поля в клетках.
    pub const fn width(&self) -> u16 {
        self.width
    }
    /// Высота поля в клетках.
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// Проверяет принадлежность координаты игровому полю.
    pub fn contains(&self, position: Position) -> bool {
        Self::contains_dimensions(self.width, self.height, position)
    }

    /// Проверяет наличие препятствия в клетке.
    pub fn has_obstacle(&self, position: Position) -> bool {
        self.obstacles.contains(&position)
    }

    /// Проверяет, занята ли клетка препятствием поля или переданным объектом.
    pub fn is_occupied(&self, position: Position, occupied: &HashSet<Position>) -> bool {
        self.has_obstacle(position) || occupied.contains(&position)
    }

    /// Проверяет, что клетка находится внутри поля и свободна от объектов.
    pub fn is_free(&self, position: Position, occupied: &HashSet<Position>) -> bool {
        self.contains(position) && !self.is_occupied(position, occupied)
    }

    /// Возвращает препятствия в стабильном порядке для снимка и отрисовки.
    pub fn obstacles(&self) -> Vec<Position> {
        let mut result: Vec<_> = self.obstacles.iter().copied().collect();
        result.sort_unstable();
        result
    }

    /// Число клеток поля, занятых препятствиями.
    pub fn obstacle_count(&self) -> usize {
        self.obstacles.len()
    }

    pub(crate) fn all_positions(&self) -> impl Iterator<Item = Position> + '_ {
        (0..self.height as i32)
            .flat_map(move |y| (0..self.width as i32).map(move |x| Position::new(x, y)))
    }

    fn contains_dimensions(width: u16, height: u16, position: Position) -> bool {
        position.x >= 0
            && position.y >= 0
            && position.x < i32::from(width)
            && position.y < i32::from(height)
    }
}
