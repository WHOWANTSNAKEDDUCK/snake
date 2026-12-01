use std::fmt;

use super::{board::{Board, BoardError}, position::Position, snake::{Snake, SnakeError}, Direction};

/// Централизованные параметры игровой сессии.
#[derive(Clone, Debug, PartialEq)]
pub struct GameConfig {
    /// Ширина сетки в клетках (1–200).
    pub width: u16,
    /// Высота сетки в клетках (1–200).
    pub height: u16,
    /// Число сегментов в начальной змейке.
    pub initial_snake_length: usize,
    /// Начальная скорость логики в клетках в секунду (0,1–60).
    pub speed_cells_per_second: f64,
    /// Очки за обычную еду.
    pub points_per_food: u32,
    /// Максимальное число ожидающих команд направления (1–16).
    pub max_direction_buffer: usize,
    /// Неподвижные препятствия начальной раскладки.
    pub obstacles: Vec<Position>,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            width: 30,
            height: 20,
            initial_snake_length: 4,
            speed_cells_per_second: 7.0,
            points_per_food: 10,
            max_direction_buffer: 2,
            obstacles: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigError {
    /// Размеры поля недопустимы.
    InvalidDimensions,
    /// Начальная змейка не может быть размещена на поле.
    InvalidSnakeLength,
    /// Начальная скорость вне допустимого диапазона.
    InvalidSpeed,
    /// Размер буфера направлений вне допустимого диапазона.
    InvalidDirectionBuffer,
    /// Препятствие находится за пределами поля.
    ObstacleOutOfBounds(Position),
    /// Конфигурация содержит повтор препятствия.
    DuplicateObstacle(Position),
    /// Препятствие перекрывает начальный сегмент.
    ObstacleOnSnake(Position),
    /// После размещения змейки и препятствий не осталось клетки для еды.
    NoFreeCell,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => write!(f, "размер поля должен быть в диапазоне 1..=200"),
            Self::InvalidSnakeLength => write!(f, "начальная змейка не помещается на поле"),
            Self::InvalidSpeed => write!(f, "скорость должна быть в диапазоне 0,1..=60 клеток/с"),
            Self::InvalidDirectionBuffer => write!(f, "размер буфера команд должен быть в диапазоне 1..=16"),
            Self::ObstacleOutOfBounds(p) => write!(f, "препятствие вне поля: ({}, {})", p.x, p.y),
            Self::DuplicateObstacle(p) => write!(f, "повторное препятствие: ({}, {})", p.x, p.y),
            Self::ObstacleOnSnake(p) => write!(f, "препятствие перекрывает начальную змейку: ({}, {})", p.x, p.y),
            Self::NoFreeCell => write!(f, "для еды не осталось свободной клетки"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl GameConfig {
    /// Проверяет размеры, скорость, препятствия и начальную раскладку.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.width == 0 || self.height == 0 || self.width > 200 || self.height > 200 {
            return Err(ConfigError::InvalidDimensions);
        }
        if !self.speed_cells_per_second.is_finite()
            || !(0.1..=60.0).contains(&self.speed_cells_per_second)
        {
            return Err(ConfigError::InvalidSpeed);
        }
        if !(1..=16).contains(&self.max_direction_buffer) {
            return Err(ConfigError::InvalidDirectionBuffer);
        }
        if self.initial_snake_length == 0
            || self.initial_snake_length > self.width as usize
            || self.initial_snake_length >= self.width as usize * self.height as usize
        {
            return Err(ConfigError::InvalidSnakeLength);
        }
        let board = Board::new(self.width, self.height, &self.obstacles).map_err(|error| match error {
            BoardError::InvalidDimensions => ConfigError::InvalidDimensions,
            BoardError::ObstacleOutOfBounds(position) => ConfigError::ObstacleOutOfBounds(position),
            BoardError::DuplicateObstacle(position) => ConfigError::DuplicateObstacle(position),
        })?;
        let head_x = (i32::from(self.width) + self.initial_snake_length as i32 - 2) / 2;
        let head = Position::new(head_x, i32::from(self.height) / 2);
        let snake = Snake::new(head, self.initial_snake_length, Direction::Right)
            .map_err(|_| ConfigError::InvalidSnakeLength)?;
        for &segment in snake.segments() {
            if board.has_obstacle(segment) { return Err(ConfigError::ObstacleOnSnake(segment)); }
        }
        if board.width() as usize * board.height() as usize
            <= snake.len() + board.obstacle_count()
        {
            return Err(ConfigError::NoFreeCell);
        }
        Ok(())
    }
}

