//! Независимая от графики логика игрового мира.

pub mod board;
pub mod collision;
pub mod config;
pub mod direction;
pub mod events;
pub mod food;
pub mod game;
pub mod input;
pub mod position;
pub mod snake;
pub mod state;

pub use board::{Board, BoardError};
pub use collision::{CollisionKind, CollisionReport};
pub use config::{ConfigError, GameConfig};
pub use direction::Direction;
pub use events::GameEvent;
pub use food::{spawn_food, Food, FoodKind, RandomSource, SeededRng};
pub use game::{Game, GameSnapshot, GameStats, MAX_STEPS_PER_FRAME};
pub use input::InputCommand;
pub use position::Position;
pub use snake::{Snake, SnakeError};
pub use state::GameState;

