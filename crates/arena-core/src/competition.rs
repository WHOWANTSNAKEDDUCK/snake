//! Настройки соревновательных режимов и критерии сравнения участников.

use crate::{Snake, SnakeStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompetitionMode {
    FoodHunt,
    Survival,
    Territory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoodSchedule {
    pub initial: usize,
    pub minimum: usize,
    pub maximum: usize,
    pub period: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompetitionRules {
    pub mode: CompetitionMode,
    pub length_advantage: bool,
    pub food: FoodSchedule,
    pub energy: Option<u32>,
    pub respawn_delay: Option<u64>,
    pub food_goal: Option<u32>,
}

pub type RankingKey = (bool, u64, u64, u64);

impl CompetitionRules {
    /// Формирует составной ключ: чем он больше, тем выше место по правилам выбранного режима.
    pub fn ranking(self, snake: &Snake) -> RankingKey {
        let alive = snake.status() == &SnakeStatus::Alive;
        let food = u64::from(snake.food_eaten());
        let length = snake.len() as u64;
        match self.mode {
            CompetitionMode::FoodHunt => (
                false,
                food,
                u64::from(u32::MAX - snake.deaths()),
                snake.successful_steps(),
            ),
            CompetitionMode::Survival if alive => (true, food, length, 0),
            CompetitionMode::Survival => (false, snake.steps_alive(), food, length),
            CompetitionMode::Territory if alive => (true, length, 0, 0),
            CompetitionMode::Territory => (false, snake.steps_alive(), 0, 0),
        }
    }
}
