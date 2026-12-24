//! Проверка размеров поля, начальных тел змей и расположения объектов.

use std::{collections::HashSet, fmt};

use crate::{Board, BoardError, Position, SnakeConfig};

/// Верхний предел числа змей в одном матче общего игрового ядра.
pub const MAX_SNAKES: usize = 30;

/// Условие завершения учебного сценария.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrainingObjective {
    /// Завершить сценарий после указанного числа тиков.
    Steps(u64),
    /// Завершить, когда участник наберёт указанное число очков.
    ScoreAtLeast(u32),
    /// Завершить после указанного количества съеденной еды.
    EatFood(u32),
    /// Завершить, когда участник достигнет клетки.
    Reach(Position),
}

/// Параметры арены и начальная расстановка объектов.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaConfig {
    /// Ширина поля в клетках, от 1 до 200.
    pub width: u16,
    /// Высота поля в клетках, от 1 до 200.
    pub height: u16,
    /// Длина, используемая `add_default_snake`.
    pub initial_snake_length: usize,
    /// Число логических шагов в секунду, от 1 до 60.
    pub ticks_per_second: u16,
    /// Лимит шагов; ноль отключает ограничение.
    pub max_steps: u64,
    /// Целевое число объектов еды при автоматическом появлении.
    pub food_count: usize,
    /// Очки за один объект еды.
    pub points_per_food: u32,
    /// Максимальное число участников, до MAX_SNAKES.
    pub max_snakes: usize,
    /// Включает автоматическое восстановление еды после создания и поедания.
    pub auto_spawn_food: bool,
    /// Завершает соревнование, когда из нескольких участников остаётся один.
    pub end_when_one_snake_remains: bool,
    /// Фиксированные координаты препятствий.
    pub obstacles: Vec<Position>,
    /// Фиксированные координаты еды при создании/перезапуске.
    pub initial_food: Vec<Position>,
    /// Фиксированная расстановка участников при создании/перезапуске.
    pub starting_snakes: Vec<SnakeConfig>,
    /// Необязательное условие учебного сценария.
    pub training_objective: Option<TrainingObjective>,
}

impl Default for ArenaConfig {
    fn default() -> Self {
        Self {
            width: 40,
            height: 40,
            initial_snake_length: 4,
            ticks_per_second: 10,
            max_steps: 1_800,
            food_count: 10,
            points_per_food: 10,
            max_snakes: 8,
            auto_spawn_food: true,
            end_when_one_snake_remains: true,
            obstacles: Vec::new(),
            initial_food: Vec::new(),
            starting_snakes: Vec::new(),
            training_objective: None,
        }
    }
}

/// Ошибки проверки конфигурации и стартовой расстановки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// Нулевой размер или размер стороны выше допустимого предела.
    InvalidDimensions,
    /// The local vision square must have an odd side between 3 and 41 cells.
    InvalidVisionSize(u16),
    /// On a demo field all requested snakes must have disjoint starts and first steps.
    InvalidDemoPlacement,
    /// Частота тиков вне диапазона 1..=60.
    InvalidTicksPerSecond,
    /// Лимит участников вне диапазона 1..=MAX_SNAKES.
    InvalidSnakeLimit,
    /// Начальная длина равна нулю или превышает число клеток.
    InvalidInitialLength,
    /// В стартовую расстановку добавлено больше участников, чем разрешено.
    TooManyStartingSnakes,
    /// Препятствие находится за полем.
    ObstacleOutOfBounds(Position),
    /// Координата препятствия повторяется.
    DuplicateObstacle(Position),
    /// Фиксированная еда находится за полем.
    FoodOutOfBounds(Position),
    /// Координата фиксированной еды повторяется.
    DuplicateFood(Position),
    /// Фиксированная еда перекрывает препятствие.
    FoodOnObstacle(Position),
    /// Фиксированная еда перекрывает сегмент змейки.
    FoodOnSnake(Position),
    /// Стартовые сегменты змейки заданы некорректно.
    InvalidSnake(String),
    /// Сегмент змейки находится за полем.
    SnakeOutOfBounds(Position),
    /// Сегмент змейки перекрывает препятствие.
    SnakeOnObstacle(Position),
    /// Две змейки занимают одну стартовую клетку.
    OverlappingSnakes(Position),
    /// Исходное направление приводит к неизбежному конфликту на первом тике.
    UnsafeFirstStep(SnakeConfigError),
}

/// Ошибка, указывающая, почему стартовый первый шаг неизбежно конфликтует.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnakeConfigError {
    /// Первый ход выходит за границу поля.
    Wall(SnakeConfigIndex),
    /// Первый ход попадает на препятствие.
    Obstacle(SnakeConfigIndex),
    /// Первый ход попадает в тело змейки.
    Body(SnakeConfigIndex),
    /// Стартовые головы планируют одну клетку.
    SharedHeadTarget(SnakeConfigIndex, SnakeConfigIndex),
    /// Стартовые головы сразу обмениваются клетками.
    HeadSwap(SnakeConfigIndex, SnakeConfigIndex),
}

/// Индекс стартовой змейки в `starting_snakes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnakeConfigIndex(
    /// Нулевой индекс змейки в `starting_snakes`.
    pub usize,
);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ошибка конфигурации арены: {self:?}")
    }
}

impl std::error::Error for ConfigError {}

impl ArenaConfig {
    /// Проверяет размеры поля, препятствия, еду и все стартовые змейки.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let board =
            Board::new(self.width, self.height, &self.obstacles).map_err(|error| match error {
                BoardError::InvalidDimensions => ConfigError::InvalidDimensions,
                BoardError::ObstacleOutOfBounds(position) => {
                    ConfigError::ObstacleOutOfBounds(position)
                }
                BoardError::DuplicateObstacle(position) => ConfigError::DuplicateObstacle(position),
            })?;
        if !(1..=60).contains(&self.ticks_per_second) {
            return Err(ConfigError::InvalidTicksPerSecond);
        }
        if !(1..=MAX_SNAKES).contains(&self.max_snakes) {
            return Err(ConfigError::InvalidSnakeLimit);
        }
        if self.initial_snake_length == 0
            || self.initial_snake_length > usize::from(self.width) * usize::from(self.height)
        {
            return Err(ConfigError::InvalidInitialLength);
        }
        if self.starting_snakes.len() > self.max_snakes {
            return Err(ConfigError::TooManyStartingSnakes);
        }

        let mut food_positions = HashSet::new();
        for &position in &self.initial_food {
            if !board.contains(position) {
                return Err(ConfigError::FoodOutOfBounds(position));
            }
            if board.has_obstacle(position) {
                return Err(ConfigError::FoodOnObstacle(position));
            }
            if !food_positions.insert(position) {
                return Err(ConfigError::DuplicateFood(position));
            }
        }

        let mut occupied = HashSet::new();
        for snake in &self.starting_snakes {
            validate_snake(snake, &board)?;
            for &segment in &snake.segments {
                if !occupied.insert(segment) {
                    return Err(ConfigError::OverlappingSnakes(segment));
                }
                if board.has_obstacle(segment) {
                    return Err(ConfigError::SnakeOnObstacle(segment));
                }
                if food_positions.contains(&segment) {
                    return Err(ConfigError::FoodOnSnake(segment));
                }
            }
        }
        validate_first_moves(self, &board)?;
        Ok(())
    }
}

pub(crate) fn validate_snake(config: &SnakeConfig, board: &Board) -> Result<(), ConfigError> {
    if config.name.trim().is_empty() || config.segments.is_empty() {
        return Err(ConfigError::InvalidSnake(config.name.clone()));
    }
    for (index, &position) in config.segments.iter().enumerate() {
        if !board.contains(position) {
            return Err(ConfigError::SnakeOutOfBounds(position));
        }
        if index > 0 {
            let previous = config.segments[index - 1];
            let distance = (previous.x - position.x).abs() + (previous.y - position.y).abs();
            if distance != 1 {
                return Err(ConfigError::InvalidSnake(config.name.clone()));
            }
        }
    }
    if config.segments.len() > 1 {
        let expected_neck = config.segments[0].stepped(config.direction.opposite());
        if expected_neck != Some(config.segments[1]) {
            return Err(ConfigError::InvalidSnake(config.name.clone()));
        }
    }
    Ok(())
}

fn validate_first_moves(config: &ArenaConfig, board: &Board) -> Result<(), ConfigError> {
    let mut targets = Vec::with_capacity(config.starting_snakes.len());
    for (index, snake) in config.starting_snakes.iter().enumerate() {
        let head = snake.segments[0];
        let target = head
            .stepped(snake.direction)
            .ok_or(ConfigError::UnsafeFirstStep(SnakeConfigError::Wall(
                SnakeConfigIndex(index),
            )))?;
        if !board.contains(target) {
            return Err(ConfigError::UnsafeFirstStep(SnakeConfigError::Wall(
                SnakeConfigIndex(index),
            )));
        }
        if board.has_obstacle(target) {
            return Err(ConfigError::UnsafeFirstStep(SnakeConfigError::Obstacle(
                SnakeConfigIndex(index),
            )));
        }
        let grows = config.initial_food.contains(&target);
        let body_hit = snake
            .segments
            .iter()
            .enumerate()
            .skip(1)
            .any(|(part, position)| {
                *position == target && (grows || part + 1 != snake.segments.len())
            });
        if body_hit {
            return Err(ConfigError::UnsafeFirstStep(SnakeConfigError::Body(
                SnakeConfigIndex(index),
            )));
        }
        for (other_index, other) in config.starting_snakes.iter().enumerate() {
            if other_index == index {
                continue;
            }
            let other_grows = other.segments[0]
                .stepped(other.direction)
                .is_some_and(|position| config.initial_food.contains(&position));
            let other_body_hit =
                other
                    .segments
                    .iter()
                    .enumerate()
                    .skip(1)
                    .any(|(part, position)| {
                        *position == target && (other_grows || part + 1 != other.segments.len())
                    });
            if other_body_hit {
                return Err(ConfigError::UnsafeFirstStep(SnakeConfigError::Body(
                    SnakeConfigIndex(index),
                )));
            }
        }
        targets.push(target);
    }

    for (left, (a, left_target)) in config.starting_snakes.iter().zip(&targets).enumerate() {
        for (right, (b, right_target)) in config
            .starting_snakes
            .iter()
            .zip(&targets)
            .enumerate()
            .skip(left + 1)
        {
            if left_target == right_target {
                return Err(ConfigError::UnsafeFirstStep(
                    SnakeConfigError::SharedHeadTarget(
                        SnakeConfigIndex(left),
                        SnakeConfigIndex(right),
                    ),
                ));
            }
            if *left_target == b.segments[0] && *right_target == a.segments[0] {
                return Err(ConfigError::UnsafeFirstStep(SnakeConfigError::HeadSwap(
                    SnakeConfigIndex(left),
                    SnakeConfigIndex(right),
                )));
            }
        }
    }
    Ok(())
}
