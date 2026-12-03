use std::{collections::BTreeMap, time::Duration};

use arena_core::{
    training_scenario, Arena, ArenaConfig, BotAction, BotObservation, Direction, MatchState,
    Position, SnakeConfig, SnakeId, SnakeStatus, TrainingScenarioKind,
};
use bot_engine::{CompiledBot, WasmBot};

use crate::bots::{DemoBot, GreedyBot, RandomBot, SurvivalBot, WallFollowerBot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scenario {
    FreePractice,
    DirectPath,
    ObstacleDetour,
    SimpleMaze,
    NativeArena,
}

impl Scenario {
    pub const ALL: [Self; 5] = [
        Self::FreePractice,
        Self::DirectPath,
        Self::ObstacleDetour,
        Self::SimpleMaze,
        Self::NativeArena,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::FreePractice => "Свободная тренировка",
            Self::DirectPath => "Прямой путь к еде",
            Self::ObstacleDetour => "Обход препятствия",
            Self::SimpleMaze => "Простой лабиринт",
            Self::NativeArena => "Соревнование с Native-ботами",
        }
    }
}

enum BotController {
    User {
        bot: Box<WasmBot>,
        last_direction: Option<Direction>,
        error: Option<String>,
    },
    Native {
        bot: Box<dyn DemoBot>,
        calls: u64,
        last_direction: Option<Direction>,
    },
}

impl BotController {
    fn decide(&mut self, observation: &BotObservation) -> Result<Direction, String> {
        match self {
            Self::User {
                bot,
                last_direction,
                error,
            } => match bot.decide_observation(observation) {
                Ok(decision) => {
                    *last_direction = Some(decision.direction);
                    *error = None;
                    Ok(decision.direction)
                }
                Err(reason) => {
                    let message = reason.to_string();
                    *error = Some(message.clone());
                    Err(message)
                }
            },
            Self::Native {
                bot,
                calls,
                last_direction,
            } => {
                let direction = bot.decide(observation);
                *calls = calls.saturating_add(1);
                *last_direction = Some(direction);
                Ok(direction)
            }
        }
    }

    fn calls(&self) -> u64 {
        match self {
            Self::User { bot, .. } => bot.calls(),
            Self::Native { calls, .. } => *calls,
        }
    }

    fn last_direction(&self) -> Option<Direction> {
        match self {
            Self::User { last_direction, .. } | Self::Native { last_direction, .. } => {
                *last_direction
            }
        }
    }

    fn error(&self) -> Option<&str> {
        match self {
            Self::User { error, .. } => error.as_deref(),
            Self::Native { .. } => None,
        }
    }

    fn kind(&self) -> &'static str {
        if matches!(self, Self::User { .. }) {
            "WASM"
        } else {
            "Native"
        }
    }
}

pub(super) struct TrainingSession {
    pub arena: Arena,
    bots: BTreeMap<SnakeId, BotController>,
    program: CompiledBot,
    scenario: Scenario,
    opponents: usize,
    user_id: SnakeId,
    last_observation: Option<BotObservation>,
    last_message: Option<String>,
    custom_config: Option<ArenaConfig>,
}

impl TrainingSession {
    pub fn new(
        scenario: Scenario,
        seed: u64,
        program: CompiledBot,
        opponents: usize,
    ) -> Result<Self, String> {
        let opponents = opponents.min(4);
        let config = match scenario {
            Scenario::FreePractice => free_practice_config(),
            Scenario::DirectPath => {
                return Self::from_arena(
                    training_scenario(TrainingScenarioKind::DirectPath, seed)
                        .map_err(|error| error.to_string())?,
                    scenario,
                    seed,
                    opponents,
                    program,
                )
            }
            Scenario::ObstacleDetour => {
                return Self::from_arena(
                    training_scenario(TrainingScenarioKind::ObstacleDetour, seed)
                        .map_err(|error| error.to_string())?,
                    scenario,
                    seed,
                    opponents,
                    program,
                )
            }
            Scenario::SimpleMaze => {
                return Self::from_arena(
                    training_scenario(TrainingScenarioKind::SimpleMaze, seed)
                        .map_err(|error| error.to_string())?,
                    scenario,
                    seed,
                    opponents,
                    program,
                )
            }
            Scenario::NativeArena => native_arena_config(opponents),
        };
        let arena = Arena::new(config, seed).map_err(|error| error.to_string())?;
        Self::from_arena(arena, scenario, seed, opponents, program)
    }

    fn from_arena(
        mut arena: Arena,
        scenario: Scenario,
        seed: u64,
        opponents: usize,
        program: CompiledBot,
    ) -> Result<Self, String> {
        let ids = arena
            .snapshot()
            .snakes
            .into_iter()
            .map(|snake| snake.id)
            .collect::<Vec<_>>();
        let user_id = *ids
            .first()
            .ok_or_else(|| "Сценарий не создал змейку пользователя".to_owned())?;
        let mut bots = BTreeMap::new();
        bots.insert(
            user_id,
            BotController::User {
                bot: Box::new(program.instantiate().map_err(|error| error.to_string())?),
                last_direction: None,
                error: None,
            },
        );
        if scenario == Scenario::NativeArena {
            let native: [Box<dyn DemoBot>; 4] = [
                Box::new(GreedyBot),
                Box::new(SurvivalBot),
                Box::new(WallFollowerBot),
                Box::new(RandomBot::new(seed ^ 0xA11C_E001)),
            ];
            for (id, bot) in ids
                .into_iter()
                .skip(1)
                .zip(native.into_iter().take(opponents))
            {
                bots.insert(
                    id,
                    BotController::Native {
                        bot,
                        calls: 0,
                        last_direction: None,
                    },
                );
            }
        }
        arena.start().map_err(|error| error.to_string())?;
        let last_observation = arena.observe(user_id);
        Ok(Self {
            arena,
            bots,
            program,
            scenario,
            opponents,
            user_id,
            last_observation,
            last_message: None,
            custom_config: None,
        })
    }

    /// Создаёт тренировку из конфигурации учебного курса, сохраняя тот же игровой цикл.
    pub fn new_custom(
        config: ArenaConfig,
        seed: u64,
        program: CompiledBot,
    ) -> Result<Self, String> {
        let opponents = config.starting_snakes.len().saturating_sub(1);
        let arena = Arena::new(config.clone(), seed).map_err(|error| error.to_string())?;
        let mut session = Self::from_arena(arena, Scenario::NativeArena, seed, opponents, program)?;
        session.custom_config = Some(config);
        Ok(session)
    }

    pub fn restart(&mut self, seed: u64) -> Result<(), String> {
        let mut replacement = if let Some(config) = self.custom_config.clone() {
            Self::new_custom(config, seed, self.program.clone())?
        } else {
            Self::new(self.scenario, seed, self.program.clone(), self.opponents)?
        };
        replacement.custom_config = self.custom_config.clone();
        *self = replacement;
        Ok(())
    }

    pub fn pause_or_resume(&mut self) {
        if self.arena.state() == MatchState::Running {
            self.arena.pause();
        } else if self.arena.state() == MatchState::Paused {
            self.arena.resume();
        }
    }

    pub fn step_once(&mut self) -> Result<(), String> {
        if !matches!(self.arena.state(), MatchState::Paused | MatchState::Running) {
            return Err("Симуляция не готова к шагу".to_owned());
        }
        let active = self
            .arena
            .snapshot()
            .snakes
            .into_iter()
            .filter(|snake| matches!(snake.status, SnakeStatus::Alive))
            .map(|snake| snake.id)
            .collect::<Vec<_>>();
        let observations = active
            .iter()
            .filter_map(|id| {
                self.arena
                    .observe(*id)
                    .map(|observation| (*id, observation))
            })
            .collect::<Vec<_>>();
        let mut actions = Vec::new();
        let mut disqualified = Vec::new();
        for (id, observation) in observations {
            if id == self.user_id {
                self.last_observation = Some(observation.clone());
            }
            match self.bots.get_mut(&id).map(|bot| bot.decide(&observation)) {
                Some(Ok(direction)) => actions.push(BotAction {
                    snake_id: id,
                    direction,
                }),
                Some(Err(message)) => {
                    self.last_message = Some(message);
                    disqualified.push(id);
                }
                None => actions.push(BotAction {
                    snake_id: id,
                    direction: observation.own_snake.direction,
                }),
            }
        }
        self.arena
            .step_with_disqualified(&actions, &disqualified)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn advance(&mut self, delta: Duration) {
        if self.arena.state() != MatchState::Running {
            return;
        }
        let last_observation = &mut self.last_observation;
        let last_message = &mut self.last_message;
        let user_id = self.user_id;
        let (arena, bots) = (&mut self.arena, &mut self.bots);
        arena.advance_with_outcomes(delta, |id, observation| {
            if id == user_id {
                *last_observation = Some(observation.clone());
            }
            match bots.get_mut(&id).map(|bot| bot.decide(observation)) {
                Some(Ok(direction)) => Ok(direction),
                Some(Err(message)) => {
                    *last_message = Some(message.clone());
                    Err(message)
                }
                None => Ok(observation.own_snake.direction),
            }
        });
    }

    pub fn bot_summary(&self) -> (String, u64, Option<Direction>, Option<&str>) {
        let Some(bot) = self.bots.get(&self.user_id) else {
            return ("WASM".to_owned(), 0, None, None);
        };
        (
            bot.kind().to_owned(),
            bot.calls(),
            bot.last_direction(),
            bot.error(),
        )
    }

    pub fn last_observation(&self) -> Option<&BotObservation> {
        self.last_observation.as_ref()
    }
    pub fn last_message(&self) -> Option<&str> {
        self.last_message.as_deref()
    }
}

fn free_practice_config() -> ArenaConfig {
    ArenaConfig {
        width: 30,
        height: 20,
        max_snakes: 1,
        max_steps: 0,
        food_count: 5,
        auto_spawn_food: true,
        end_when_one_snake_remains: false,
        starting_snakes: vec![SnakeConfig::straight(
            "Мой алгоритм",
            Position::new(6, 10),
            4,
            Direction::Right,
        )
        .expect("fixed spawn is valid")],
        ..ArenaConfig::default()
    }
}

fn native_arena_config(opponents: usize) -> ArenaConfig {
    use Direction::{Left, Right};
    let mut starting_snakes = vec![
        SnakeConfig::straight("Мой алгоритм", Position::new(4, 5), 4, Right).expect("valid spawn"),
        SnakeConfig::straight("Greedy Bot", Position::new(27, 5), 4, Left).expect("valid spawn"),
        SnakeConfig::straight("Survival Bot", Position::new(4, 18), 4, Right).expect("valid spawn"),
        SnakeConfig::straight("Wall Follower Bot", Position::new(27, 18), 4, Left)
            .expect("valid spawn"),
        SnakeConfig::straight("Random Bot", Position::new(16, 3), 4, Direction::Up)
            .expect("valid spawn"),
    ];
    starting_snakes.truncate(1 + opponents.min(4));
    ArenaConfig {
        width: 32,
        height: 24,
        max_snakes: starting_snakes.len(),
        max_steps: 1800,
        food_count: 6,
        end_when_one_snake_remains: opponents > 0,
        starting_snakes,
        initial_food: vec![
            Position::new(11, 5),
            Position::new(20, 10),
            Position::new(11, 18),
        ],
        obstacles: (8..=14).map(|y| Position::new(16, y)).collect(),
        ..ArenaConfig::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_competition_has_the_user_and_configured_builtin_participants() {
        let arena =
            Arena::new(native_arena_config(4), 77).expect("fixed competition spawns are valid");
        let snapshot = arena.snapshot();
        assert_eq!(snapshot.snakes.len(), 5);
        assert_eq!(snapshot.snakes[0].name, "Мой алгоритм");
        assert_eq!(
            snapshot
                .snakes
                .iter()
                .map(|snake| snake.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            5
        );
    }

    #[test]
    fn native_competition_respects_opponent_count_from_zero_through_four() {
        for opponents in 0..=4 {
            let config = native_arena_config(opponents);
            assert_eq!(config.starting_snakes.len(), opponents + 1);
            assert_eq!(config.max_snakes, opponents + 1);
            assert_eq!(config.end_when_one_snake_remains, opponents > 0);
            config
                .validate()
                .expect("each opponent count has a valid setup");
        }
    }
}
