//! Локальная компиляция пользовательских Rust-файлов и исполнение их WASM-модулей.
//!
//! Ядро арены не зависит от этого crate. Хост передаёт боту только компактный ABI v1,
//! а каждая змейка получает отдельный экземпляр Wasmtime с собственными ресурсами.

mod abi;
mod compiler;
mod diagnostics;
mod error;
mod limits;
mod runtime;

pub use abi::{
    ABI_VERSION, BotDecision, BotInput, SDK_ABI_VERSION, direction_from_abi, direction_to_abi,
};
pub use compiler::{BotCompiler, CompilationCancellation, CompilationResult, CompilerConfig};
pub use diagnostics::CompilerDiagnostic;
pub use error::BotError;
pub use limits::BotLimits;
pub use runtime::{BotEngine, CompiledBot, WasmBot};
