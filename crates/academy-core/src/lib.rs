//! Независимая от интерфейса модель курса Rust Arena.
//!
//! Crate загружает версионируемый контент, проверяет его структуру, оценивает
//! результаты симуляции и сохраняет локальный учебный прогресс.

mod assessment;
mod course;
mod lesson;
mod objective;
mod progress;
mod runner;
mod scenario;

pub use assessment::{AssessmentReport, CriterionResult, ScenarioResult};
pub use course::{Chapter, Course, CourseError, CourseManifest, CourseValidationError};
pub use lesson::{Hint, Lesson, LessonScenario, ScenarioRole};
pub use objective::{CriterionRule, CriterionSpec};
pub use progress::{
    LessonProgress, LessonStatus, PROGRESS_SCHEMA_VERSION, ProgressLoad, ProgressStore,
    ProgressStoreError, ProgressStoreWarning, ProgressSummary,
};
pub use runner::{AssessmentCancellation, run_lesson_assessment};
pub use scenario::{
    ArenaScenario, NativeOpponent, NativeStrategy, ScenarioCatalog, ScenarioDefinition,
    ScenarioDirection, ScenarioError, ScenarioPosition,
};

/// Версия формата файла курса, независимо версионируемая от прогресса игрока.
pub const COURSE_FORMAT_VERSION: u32 = 1;
