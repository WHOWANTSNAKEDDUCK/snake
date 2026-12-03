//! Понятные типы и безопасные помощники для алгоритмов Rust Arena.
//!
//! SDK содержит только копию наблюдения и не открывает доступ к игровому ядру.
//! Для обычного бота достаточно определить `fn decide(state: &GameState) -> Direction`;
//! `bot-engine` сам добавит wasm-обёртку и ABI v2.

mod abi;
mod cell;
mod direction;
mod game_state;
mod position;
mod snake;

pub mod prelude;

pub use cell::Cell;
pub use direction::Direction;
pub use game_state::GameState;
pub use position::Position;
pub use snake::{Snake, SnakeId};

/// Детали ABI доступны только для автоматически создаваемой хостом обёртки.
/// Этот модуль не входит в `prelude` и не является учебным API.
#[doc(hidden)]
pub mod __private {
    pub use crate::abi::{
        allocate_input_buffer, decode_state, decode_state_from_ptr, direction_to_abi,
        release_input_buffer,
    };
}
