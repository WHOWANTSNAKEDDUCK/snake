use crate::{Arena, ArenaConfig, ConfigError, Position, SnakeConfig, TrainingObjective};

/// Один из трёх встроенных фиксированных учебных сценариев.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingScenarioKind {
    /// Еда расположена прямо перед змейкой.
    DirectPath,
    /// Между змейкой и едой стоит фиксированное препятствие.
    ObstacleDetour,
    /// Два ряда препятствий образуют простой маршрут-лабиринт.
    SimpleMaze,
}

/// Создаёт учебную арену с фиксированными объектами и воспроизводимым seed.
pub fn training_scenario(kind: TrainingScenarioKind, seed: u64) -> Result<Arena, ConfigError> {
    let (width, height, obstacles, food, snake) = match kind {
        TrainingScenarioKind::DirectPath => (
            12,
            9,
            Vec::new(),
            vec![Position::new(8, 4)],
            SnakeConfig::straight("Ученик", Position::new(3, 4), 4, crate::Direction::Right)
                .expect("valid fixed scenario"),
        ),
        TrainingScenarioKind::ObstacleDetour => (
            14,
            11,
            vec![
                Position::new(5, 5),
                Position::new(5, 4),
                Position::new(5, 6),
            ],
            vec![Position::new(10, 5)],
            SnakeConfig::straight("Ученик", Position::new(3, 5), 3, crate::Direction::Right)
                .expect("valid fixed scenario"),
        ),
        TrainingScenarioKind::SimpleMaze => (
            16,
            12,
            (1..11)
                .filter(|y| *y != 9)
                .map(|y| Position::new(5, y))
                .chain((1..11).filter(|y| *y != 2).map(|y| Position::new(10, y)))
                .collect(),
            vec![Position::new(13, 5)],
            SnakeConfig::straight("Ученик", Position::new(2, 5), 3, crate::Direction::Right)
                .expect("valid fixed scenario"),
        ),
    };
    let config = ArenaConfig {
        width,
        height,
        max_snakes: 1,
        max_steps: 300,
        food_count: 1,
        auto_spawn_food: false,
        end_when_one_snake_remains: false,
        obstacles,
        initial_food: food,
        starting_snakes: vec![snake],
        training_objective: Some(TrainingObjective::EatFood(1)),
        ..ArenaConfig::default()
    };
    Arena::new(config, seed)
}
