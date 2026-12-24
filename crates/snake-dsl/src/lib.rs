//! Русскоязычный язык управления змейкой для школьных соревнований.
#![forbid(unsafe_code)]

mod parser;
mod runtime;

use std::{fmt, sync::Arc};

pub use runtime::{
    DebugCondition, DebugDecision, DebugFrame, DebugValue, ExecutionState, Interpreter, TickReport,
    step_arena, step_arena_with_debug_frame, step_arena_with_debug_frames, step_arena_with_vision,
};

/// Позиция в исходнике. Строки и столбцы начинаются с 1, столбцы считаются в символах.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Syntax,
    Runtime,
    ForbiddenConstruct,
    Limit,
    ProgramEnded,
    OperationBudget,
    MissingProgram,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub kind: ErrorKind,
    pub location: Location,
    pub message: String,
}

impl Diagnostic {
    fn new(kind: ErrorKind, location: Location, message: impl Into<String>) -> Self {
        Self {
            kind,
            location,
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Строка {}, столбец {}: {}",
            self.location.line, self.location.column, self.message
        )
    }
}

impl std::error::Error for Diagnostic {}

/// Администратор может выбрать готовый уровень или настроить разрешения по отдельности.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    pub loops: bool,
    pub conditions: bool,
    pub logic: bool,
    pub energy: bool,
    pub advanced: bool,
}

impl Features {
    pub const BEGINNER: Self = Self {
        loops: false,
        conditions: false,
        logic: false,
        energy: false,
        advanced: false,
    };
    pub const INTERMEDIATE: Self = Self {
        loops: true,
        conditions: false,
        logic: false,
        energy: false,
        advanced: false,
    };
    pub const ADVANCED: Self = Self {
        loops: true,
        conditions: true,
        logic: true,
        energy: false,
        advanced: true,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub source_bytes: usize,
    pub instructions: usize,
    /// Предельная глубина блоков. Реализация поддерживает не более 32 даже при большем лимите.
    pub nesting: usize,
    pub repetitions: u32,
    pub operations_per_step: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 16 * 1024,
            instructions: 1024,
            nesting: 32,
            repetitions: 1000,
            operations_per_step: 10_000,
        }
    }
}

/// Проверенная программа. Её инструкции можно разделять между независимыми исполнителями.
#[derive(Debug, Clone)]
pub struct Program {
    code: Arc<[parser::Instruction]>,
    end: Location,
    budget: usize,
    repetitions: u32,
}

impl Program {
    /// Проверяет исходник и подготавливает инструкции. Возвращает первую найденную ошибку.
    pub fn prepare(source: &str, features: Features, limits: Limits) -> Result<Self, Diagnostic> {
        parser::prepare(source, features, limits)
    }

    /// Проверяет тот же контракт, который применяется при подготовке программы.
    pub fn check(source: &str, features: Features, limits: Limits) -> Result<(), Diagnostic> {
        Self::prepare(source, features, limits).map(|_| ())
    }

    /// Создаёт исполнителя с независимым отладочным состоянием. Переменные заново создаются в каждом тике.
    pub fn instantiate(&self) -> Interpreter {
        Interpreter::new(self.clone())
    }
}
