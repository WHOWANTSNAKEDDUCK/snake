use arena_core::{ArenaConfig, Direction, Position, SnakeConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Каталог воспроизводимых учебных сценариев.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioCatalog {
    /// Версия формата файла сценариев.
    pub version: u32,
    /// Все зарегистрированные сценарии в стабильном порядке.
    pub scenarios: Vec<ScenarioDefinition>,
}

/// Координаты в учебных файлах, независимые от сериализации arena-core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioPosition {
    pub x: i32,
    pub y: i32,
}

impl From<ScenarioPosition> for Position {
    fn from(value: ScenarioPosition) -> Self {
        Self::new(value.x, value.y)
    }
}

/// Сериализуемое направление для JSON-файлов сценариев.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioDirection {
    Up,
    Right,
    Down,
    Left,
}

impl From<ScenarioDirection> for Direction {
    fn from(value: ScenarioDirection) -> Self {
        match value {
            ScenarioDirection::Up => Self::Up,
            ScenarioDirection::Right => Self::Right,
            ScenarioDirection::Down => Self::Down,
            ScenarioDirection::Left => Self::Left,
        }
    }
}

impl ScenarioCatalog {
    /// Находит сценарий по стабильному ID.
    pub fn get(&self, id: &str) -> Option<&ScenarioDefinition> {
        self.scenarios.iter().find(|scenario| scenario.id == id)
    }
}

/// Полное описание одного фиксированного поля и начального состояния.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioDefinition {
    /// Стабильный ID сценария.
    pub id: String,
    /// Читаемое название.
    pub title: String,
    /// Пояснение к учебному полю.
    pub description: String,
    /// Детерминированный seed для генератора ядра.
    pub seed: u64,
    /// Лимит шагов в одной проверке.
    pub max_steps: u64,
    /// Параметры поля и участников.
    pub arena: ArenaScenario,
}

/// Игровые параметры, сериализуемые отдельно от типа ядра.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaScenario {
    /// Ширина поля.
    pub width: u16,
    /// Высота поля.
    pub height: u16,
    /// Положение головы ученика.
    pub learner_head: ScenarioPosition,
    /// Начальное направление.
    pub learner_direction: ScenarioDirection,
    /// Начальная длина змейки ученика.
    pub learner_length: usize,
    /// Еда, фиксированная для воспроизводимой задачи.
    #[serde(default)]
    pub food: Vec<ScenarioPosition>,
    /// Неподвижные препятствия.
    #[serde(default)]
    pub obstacles: Vec<ScenarioPosition>,
    /// Native-участники итогового испытания.
    #[serde(default)]
    pub opponents: Vec<NativeOpponent>,
}

/// Фиксированная расстановка доверенного Native-противника.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeOpponent {
    /// Отображаемое имя.
    pub name: String,
    /// Координата головы.
    pub head: ScenarioPosition,
    /// Направление движения на старте.
    pub direction: ScenarioDirection,
    /// Начальная длина.
    pub length: usize,
    /// Простая доверенная политика оценки следующего хода.
    pub strategy: NativeStrategy,
}

/// Детерминированная политика встроенного участника.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeStrategy {
    /// Среди безопасных ходов выбирает ближайший к еде.
    Greedy,
    /// Предпочитает безопасные повороты и затем свободное направление.
    Survival,
}

/// Ошибка преобразования учебного описания в конфигурацию ядра.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    /// Параметры поля не удовлетворяют правилам `ArenaConfig`.
    InvalidArena(String),
    /// Не удалось собрать начальную змейку.
    InvalidSnake(String),
}

impl std::fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidArena(message) => write!(f, "некорректный сценарий: {message}"),
            Self::InvalidSnake(message) => write!(f, "некорректная стартовая змейка: {message}"),
        }
    }
}

impl std::error::Error for ScenarioError {}

impl ScenarioDefinition {
    /// Создаёт проверенную конфигурацию существующего игрового ядра.
    pub fn arena_config(&self) -> Result<ArenaConfig, ScenarioError> {
        if self.max_steps == 0 {
            return Err(ScenarioError::InvalidArena(
                "лимит игровых шагов должен быть положительным".to_owned(),
            ));
        }
        let mut starting_snakes = vec![
            SnakeConfig::straight(
                "Мой алгоритм",
                self.arena.learner_head.into(),
                self.arena.learner_length,
                self.arena.learner_direction.into(),
            )
            .ok_or_else(|| {
                ScenarioError::InvalidSnake("некорректная стартовая позиция".to_owned())
            })?,
        ];
        for opponent in &self.arena.opponents {
            starting_snakes.push(
                SnakeConfig::straight(
                    opponent.name.clone(),
                    opponent.head.into(),
                    opponent.length,
                    opponent.direction.into(),
                )
                .ok_or_else(|| {
                    ScenarioError::InvalidSnake(
                        "некорректная стартовая позиция соперника".to_owned(),
                    )
                })?,
            );
        }
        let mut config = ArenaConfig {
            width: self.arena.width,
            height: self.arena.height,
            max_steps: self.max_steps,
            max_snakes: starting_snakes.len(),
            food_count: self.arena.food.len(),
            auto_spawn_food: false,
            end_when_one_snake_remains: !self.arena.opponents.is_empty(),
            initial_food: self.arena.food.iter().copied().map(Into::into).collect(),
            obstacles: self
                .arena
                .obstacles
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
            starting_snakes,
            ..ArenaConfig::default()
        };
        config.training_objective = None;
        config
            .validate()
            .map_err(|error| ScenarioError::InvalidArena(error.to_string()))?;
        Ok(config)
    }

    /// Назначает стабильные ID оппонентам в порядке описания.
    pub fn opponent_strategies(&self) -> BTreeMap<usize, NativeStrategy> {
        self.arena
            .opponents
            .iter()
            .enumerate()
            .map(|(index, opponent)| (index + 1, opponent.strategy))
            .collect()
    }

    /// Направление, используемое для безопасного fallback в учебном runner.
    pub const fn fallback_direction(&self) -> Direction {
        match self.arena.learner_direction {
            ScenarioDirection::Up => Direction::Up,
            ScenarioDirection::Right => Direction::Right,
            ScenarioDirection::Down => Direction::Down,
            ScenarioDirection::Left => Direction::Left,
        }
    }
}
