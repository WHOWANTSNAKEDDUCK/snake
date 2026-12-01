//! Библиотека игрового ядра SNAKE: Evolution.
//!
//! Модули `core` и `modes` не зависят от Macroquad и могут использоваться
//! отдельно от отладочного приложения.

pub mod audio;
pub mod core;
pub mod modes;
pub mod render;
pub mod storage;
pub mod ui;

pub use core::{Game, GameConfig, GameEvent, GameSnapshot, GameState, InputCommand};

