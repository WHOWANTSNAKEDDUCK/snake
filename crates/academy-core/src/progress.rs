use crate::{AssessmentReport, Course, Lesson};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

/// Версия локального JSON-прогресса.
pub const PROGRESS_SCHEMA_VERSION: u32 = 1;

/// Состояние, вычисляемое по попыткам и завершённым prerequisites.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatus {
    Locked,
    Available,
    Started,
    Completed,
}

/// Прогресс одного урока без учебного текста самого курса.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonProgress {
    pub status: Option<LessonStatus>,
    pub attempts: u32,
    pub source_code: Option<String>,
    pub hints_used: u8,
    pub solution_viewed: bool,
    pub last_assessment: Option<AssessmentReport>,
    #[serde(default)]
    pub last_check_error: Option<String>,
    pub completed_at_unix_ms: Option<u64>,
}

/// Версионируемый файл всего локального учебного прогресса.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressStore {
    pub schema_version: u32,
    pub lessons: BTreeMap<String, LessonProgress>,
    pub last_open_lesson: Option<String>,
    #[serde(skip)]
    preserve_corrupt_file: bool,
}

/// Предупреждение при восстановлении отсутствующего или повреждённого файла.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgressStoreWarning {
    CorruptFile(String),
    UnsupportedVersion(u32),
}

/// Результат загрузки с безопасным прогрессом по умолчанию и пояснением.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressLoad {
    pub store: ProgressStore,
    pub warning: Option<ProgressStoreWarning>,
}

/// Ошибки, мешающие сохранить progress.
#[derive(Debug)]
pub enum ProgressStoreError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for ProgressStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "ошибка файла прогресса: {error}"),
            Self::Json(error) => write!(f, "ошибка сериализации прогресса: {error}"),
        }
    }
}

impl std::error::Error for ProgressStoreError {}

/// Сводка прохождения курса для главного экрана.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressSummary {
    pub completed_lessons: usize,
    pub total_lessons: usize,
    pub percent: u8,
}

impl Default for ProgressStore {
    fn default() -> Self {
        Self {
            schema_version: PROGRESS_SCHEMA_VERSION,
            lessons: BTreeMap::new(),
            last_open_lesson: None,
            preserve_corrupt_file: false,
        }
    }
}

impl ProgressStore {
    /// Загружает JSON-прогресс. Отсутствующий и повреждённый файл не завершает приложение.
    pub fn load(path: impl AsRef<Path>) -> ProgressLoad {
        let path = path.as_ref();
        if !path.exists() {
            return ProgressLoad {
                store: Self::default(),
                warning: None,
            };
        }
        let loaded = fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|source| {
                serde_json::from_str::<Self>(&source).map_err(|error| error.to_string())
            });
        match loaded {
            Ok(store) if store.schema_version == PROGRESS_SCHEMA_VERSION => ProgressLoad {
                store,
                warning: None,
            },
            Ok(store) => ProgressLoad {
                warning: Some(ProgressStoreWarning::UnsupportedVersion(
                    store.schema_version,
                )),
                store: Self {
                    preserve_corrupt_file: true,
                    ..Self::default()
                },
            },
            Err(message) => ProgressLoad {
                warning: Some(ProgressStoreWarning::CorruptFile(message)),
                store: Self {
                    preserve_corrupt_file: true,
                    ..Self::default()
                },
            },
        }
    }

    /// Возвращает динамический статус: completed остаётся доступен, будущие уроки закрыты.
    pub fn status(&self, lesson: &Lesson) -> LessonStatus {
        if !lesson.prerequisites.iter().all(|id| {
            self.lessons.get(id).and_then(|record| record.status) == Some(LessonStatus::Completed)
        }) {
            return LessonStatus::Locked;
        }
        match self.lessons.get(&lesson.id) {
            Some(record) if record.status == Some(LessonStatus::Completed) => {
                LessonStatus::Completed
            }
            Some(record) if record.status == Some(LessonStatus::Started) => LessonStatus::Started,
            Some(record) if record.attempts > 0 => LessonStatus::Started,
            _ => LessonStatus::Available,
        }
    }

    /// Отмечает первое открытие урока и сохраняет локальный исходник.
    pub fn mark_started(&mut self, lesson_id: &str, source: String) {
        let record = self.lessons.entry(lesson_id.to_owned()).or_default();
        if record.status != Some(LessonStatus::Completed) {
            record.status = Some(LessonStatus::Started);
        }
        record.source_code = Some(source);
    }

    /// Сохраняет исходник при переходе между уроками или закрытии Академии.
    pub fn save_source(&mut self, lesson_id: &str, source: String) {
        self.lessons
            .entry(lesson_id.to_owned())
            .or_default()
            .source_code = Some(source);
    }

    /// Запоминает последний открытый урок.
    pub fn set_last_open_lesson(&mut self, lesson_id: impl Into<String>) {
        self.last_open_lesson = Some(lesson_id.into());
    }

    /// Обновляет попытку и засчитывает урок только при успешном отчёте.
    pub fn record_attempt(
        &mut self,
        lesson_id: &str,
        source: String,
        hints_used: u8,
        solution_viewed: bool,
        report: AssessmentReport,
    ) {
        let record = self.lessons.entry(lesson_id.to_owned()).or_default();
        record.attempts = record.attempts.saturating_add(1);
        record.source_code = Some(source);
        record.hints_used = record.hints_used.max(hints_used.min(4));
        record.solution_viewed |= solution_viewed;
        record.last_check_error = None;
        if report.passed {
            record.status = Some(LessonStatus::Completed);
            record.completed_at_unix_ms = Some(now_unix_ms());
        } else if record.status != Some(LessonStatus::Completed) {
            record.status = Some(LessonStatus::Started);
        }
        record.last_assessment = Some(report);
    }

    /// Учитывает проверку, остановившуюся на ошибке компиляции до запуска сценариев.
    pub fn record_compile_failure(
        &mut self,
        lesson_id: &str,
        source: String,
        hints_used: u8,
        solution_viewed: bool,
        error: String,
    ) {
        let record = self.lessons.entry(lesson_id.to_owned()).or_default();
        record.attempts = record.attempts.saturating_add(1);
        record.source_code = Some(source);
        record.hints_used = record.hints_used.max(hints_used.min(4));
        record.solution_viewed |= solution_viewed;
        record.last_assessment = None;
        record.last_check_error = Some(error);
        if record.status != Some(LessonStatus::Completed) {
            record.status = Some(LessonStatus::Started);
        }
    }

    /// Количество завершённых уроков и процент курса.
    pub fn summary(&self, course: &Course) -> ProgressSummary {
        let total_lessons = course.lessons().count();
        let completed_lessons = course
            .lessons()
            .filter(|lesson| self.status(lesson) == LessonStatus::Completed)
            .count();
        let percent = completed_lessons
            .saturating_mul(100)
            .checked_div(total_lessons)
            .unwrap_or_default()
            .min(100) as u8;
        ProgressSummary {
            completed_lessons,
            total_lessons,
            percent,
        }
    }

    /// Сериализует данные во временный файл рядом с целевым, затем атомарно заменяет цель.
    pub fn save_atomic(&mut self, path: impl AsRef<Path>) -> Result<(), ProgressStoreError> {
        self.schema_version = PROGRESS_SCHEMA_VERSION;
        let path = path.as_ref();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(ProgressStoreError::Io)?;

        if self.preserve_corrupt_file && path.exists() {
            preserve_corrupt_backup(path).map_err(ProgressStoreError::Io)?;
            self.preserve_corrupt_file = false;
        }

        let mut temporary = NamedTempFile::new_in(parent).map_err(ProgressStoreError::Io)?;
        serde_json::to_writer_pretty(&mut temporary, self).map_err(ProgressStoreError::Json)?;
        temporary.write_all(b"\n").map_err(ProgressStoreError::Io)?;
        temporary
            .as_file()
            .sync_all()
            .map_err(ProgressStoreError::Io)?;
        temporary
            .persist(path)
            .map_err(|error| ProgressStoreError::Io(error.error))?;
        Ok(())
    }
}

fn preserve_corrupt_backup(path: &Path) -> std::io::Result<()> {
    let timestamp = now_unix_ms();
    let backup = path.with_extension(format!("corrupt-{timestamp}.json"));
    fs::copy(path, backup).map(|_| ())
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AssessmentReport, Course};

    #[test]
    fn failed_attempt_preserves_code_and_does_not_unlock_next_lesson() {
        let course = Course::builtin().unwrap();
        let mut lessons = course.lessons();
        let first = lessons.next().unwrap();
        let second = lessons.next().unwrap();
        let mut store = ProgressStore::default();
        assert_eq!(store.status(first), LessonStatus::Available);
        assert_eq!(store.status(second), LessonStatus::Locked);

        let source = "fn decide(state: &GameState) -> Direction { state.direction() }".to_owned();
        store.mark_started(&first.id, source.clone());
        store.record_attempt(
            &first.id,
            source.clone(),
            2,
            false,
            AssessmentReport {
                passed: false,
                ..AssessmentReport::default()
            },
        );
        assert_eq!(store.status(first), LessonStatus::Started);
        assert_eq!(store.status(second), LessonStatus::Locked);
        assert_eq!(
            store.lessons[&first.id].source_code.as_deref(),
            Some(source.as_str())
        );
        assert_eq!(store.lessons[&first.id].attempts, 1);

        store.record_attempt(
            &first.id,
            source,
            2,
            false,
            AssessmentReport {
                passed: true,
                ..AssessmentReport::default()
            },
        );
        assert_eq!(store.status(first), LessonStatus::Completed);
        assert_eq!(store.status(second), LessonStatus::Available);
    }

    #[test]
    fn completed_record_cannot_unlock_a_lesson_with_unmet_prerequisite() {
        let course = Course::builtin().unwrap();
        let mut lessons = course.lessons();
        lessons.next().unwrap();
        let second = lessons.next().unwrap();
        let mut store = ProgressStore::default();
        store.lessons.insert(
            second.id.clone(),
            LessonProgress {
                status: Some(LessonStatus::Completed),
                ..LessonProgress::default()
            },
        );
        assert_eq!(store.status(second), LessonStatus::Locked);
    }

    #[test]
    fn source_and_last_lesson_survive_atomic_save_and_reload() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("progress.json");
        let mut store = ProgressStore::default();
        store.save_source("rust-01-start", "fn decide() {}".to_owned());
        store.set_last_open_lesson("rust-01-start");
        store.save_atomic(&path).unwrap();

        let loaded = ProgressStore::load(path);
        assert_eq!(loaded.warning, None);
        assert_eq!(
            loaded.store.last_open_lesson.as_deref(),
            Some("rust-01-start")
        );
        assert_eq!(
            loaded.store.lessons["rust-01-start"].source_code.as_deref(),
            Some("fn decide() {}")
        );
    }

    #[test]
    fn compiler_failure_counts_as_an_attempt_without_completing_lesson() {
        let course = Course::builtin().unwrap();
        let first = course.lessons().next().unwrap();
        let mut store = ProgressStore::default();
        store.record_compile_failure(
            &first.id,
            "fn decide( {".to_owned(),
            1,
            false,
            "unexpected delimiter".to_owned(),
        );
        let progress = &store.lessons[&first.id];
        assert_eq!(progress.attempts, 1);
        assert_eq!(
            progress.last_check_error.as_deref(),
            Some("unexpected delimiter")
        );
        assert_eq!(progress.last_assessment, None);
        assert_eq!(store.status(first), LessonStatus::Started);
    }

    #[test]
    fn absent_and_corrupt_progress_restore_safely() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("progress.json");
        assert!(ProgressStore::load(&path).warning.is_none());
        fs::write(&path, "{not-json").unwrap();
        let loaded = ProgressStore::load(&path);
        assert!(matches!(
            loaded.warning,
            Some(ProgressStoreWarning::CorruptFile(_))
        ));
        assert!(loaded.store.lessons.is_empty());
        let mut store = loaded.store;
        store.save_atomic(&path).unwrap();
        assert_eq!(
            ProgressStore::load(path).store.schema_version,
            PROGRESS_SCHEMA_VERSION
        );
        assert_eq!(
            fs::read_dir(root.path()).unwrap().count(),
            2,
            "bad data is backed up before replacement"
        );
    }
}
