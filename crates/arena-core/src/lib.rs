//! Независимое от графики, сети и исполнения пользовательского кода ядро Rust Arena.
//!
//! Арена хранит неизменяемые для внешнего кода игровые данные, принимает набор действий
//! и разрешает их одновременно в одном детерминированном логическом шаге.

pub mod arena;
pub mod board;
pub mod competition;
pub mod config;
pub mod demo_starts;
pub mod direction;
pub mod events;
pub mod food;
pub mod observation;
pub mod position;
pub mod relative_observation;
pub mod scenarios;
pub mod snake;

pub use arena::{
    ActionError, Arena, ArenaError, ArenaSnapshot, BotAction, MatchState, SnakeSnapshot, StepReport,
};
pub use board::{Board, BoardError};
pub use competition::{CompetitionMode, CompetitionRules, FoodSchedule, RankingKey};
pub use config::{ArenaConfig, ConfigError, SnakeConfigError, SnakeConfigIndex, TrainingObjective};
pub use demo_starts::demo_starts;
pub use direction::Direction;
pub use events::{GameEvent, MatchEndReason, MatchResult, Standing};
pub use food::{spawn_food, Food, FoodKind, RandomSource, SeededRng};
pub use observation::{BotObservation, CellState};
pub use position::Position;
pub use relative_observation::{
    valid_vision_size, RelativeObservation, VisibleOpponent, DEFAULT_VISION_SIZE, MAX_VISION_SIZE,
    MIN_VISION_SIZE,
};
pub use scenarios::{training_scenario, TrainingScenarioKind};
pub use snake::{DeathReason, Snake, SnakeConfig, SnakeId, SnakeStatus};
