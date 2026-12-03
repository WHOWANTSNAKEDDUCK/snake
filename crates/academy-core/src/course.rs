use crate::{COURSE_FORMAT_VERSION, Lesson, ScenarioCatalog, ScenarioRole};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
};

const EMBEDDED_MANIFEST: &str = include_str!("../../../content/academy/course.json");
const EMBEDDED_SCENARIOS: &str = include_str!("../../../content/academy/scenarios.json");
const EMBEDDED_CHAPTERS: &[(&str, &str)] = &[
    (
        "chapters/chapter-01.json",
        include_str!("../../../content/academy/chapters/chapter-01.json"),
    ),
    (
        "chapters/chapter-02.json",
        include_str!("../../../content/academy/chapters/chapter-02.json"),
    ),
    (
        "chapters/chapter-03.json",
        include_str!("../../../content/academy/chapters/chapter-03.json"),
    ),
    (
        "chapters/chapter-04.json",
        include_str!("../../../content/academy/chapters/chapter-04.json"),
    ),
    (
        "chapters/chapter-05.json",
        include_str!("../../../content/academy/chapters/chapter-05.json"),
    ),
    (
        "chapters/chapter-06.json",
        include_str!("../../../content/academy/chapters/chapter-06.json"),
    ),
    (
        "chapters/chapter-07.json",
        include_str!("../../../content/academy/chapters/chapter-07.json"),
    ),
    (
        "chapters/chapter-08.json",
        include_str!("../../../content/academy/chapters/chapter-08.json"),
    ),
];

/// Метаданные курса. Содержимое глав хранится в отдельных JSON-файлах.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseManifest {
    /// Версия формата курса.
    pub version: u32,
    /// Уникальный идентификатор курса.
    pub id: String,
    /// Название курса.
    pub title: String,
    /// Вводное описание курса.
    pub description: String,
    /// Путь к отдельному каталогу сценариев.
    pub scenarios_file: String,
    /// Главы в порядке прохождения.
    pub chapters: Vec<ChapterReference>,
}

/// Ссылка manifest на JSON-файл одной главы.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterReference {
    /// Стабильный ID главы.
    pub id: String,
    /// Относительный путь от корня контента.
    pub file: String,
}

/// Глава курса с несколькими полноценными уроками.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    /// Стабильный ID главы.
    pub id: String,
    /// Порядковый номер главы от 1 до 8.
    pub order: u8,
    /// Название главы.
    pub title: String,
    /// Краткое описание учебного блока.
    pub description: String,
    /// Результат после завершения четырёх уроков.
    pub outcome: String,
    /// Уроки в последовательном порядке.
    pub lessons: Vec<Lesson>,
}

/// Загруженный, проверенный курс и каталог сценариев.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Course {
    pub manifest: CourseManifest,
    pub chapters: Vec<Chapter>,
    pub scenarios: ScenarioCatalog,
}

/// Ошибки чтения, разбора и проверки курса.
#[derive(Debug)]
pub enum CourseError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    Validation(CourseValidationError),
}

impl std::fmt::Display for CourseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "не удалось прочитать {}: {source}", path.display())
            }
            Self::Json { path, source } => write!(f, "ошибка JSON {}: {source}", path.display()),
            Self::Validation(error) => write!(f, "ошибка структуры курса: {error}"),
        }
    }
}

impl std::error::Error for CourseError {}

/// Конкретная ошибка ссылочной или содержательной проверки курса.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CourseValidationError {
    UnsupportedVersion(u32),
    EmptyRequiredField(String),
    InvalidChapterCount(usize),
    InvalidLessonCount {
        chapter: String,
        count: usize,
    },
    DuplicateId(String),
    InvalidOrder(String),
    ChapterIdMismatch {
        lesson: String,
        chapter: String,
    },
    UnknownPrerequisite {
        lesson: String,
        prerequisite: String,
    },
    ForwardPrerequisite {
        lesson: String,
        prerequisite: String,
    },
    UnknownScenario {
        lesson: String,
        scenario: String,
    },
    MissingScenarioRole {
        lesson: String,
        role: String,
    },
    InvalidHintCount {
        lesson: String,
        count: usize,
    },
    InvalidHintOrder(String),
    MissingCriterion {
        lesson: String,
    },
    InvalidScenario {
        scenario: String,
        message: String,
    },
    DuplicateCriterion {
        lesson: String,
        criterion: String,
    },
    CriterionScenarioNotUsed {
        lesson: String,
        scenario: String,
    },
}

impl std::fmt::Display for CourseValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl Course {
    /// Загружает и проверяет встроенные JSON-файлы курса.
    pub fn builtin() -> Result<Self, CourseError> {
        let manifest: CourseManifest =
            parse_json("content/academy/course.json", EMBEDDED_MANIFEST)?;
        let scenarios = parse_json("content/academy/scenarios.json", EMBEDDED_SCENARIOS)?;
        let embedded = EMBEDDED_CHAPTERS
            .iter()
            .copied()
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut chapters = Vec::with_capacity(manifest.chapters.len());
        for reference in &manifest.chapters {
            let source = embedded.get(reference.file.as_str()).ok_or_else(|| {
                CourseError::Validation(CourseValidationError::EmptyRequiredField(format!(
                    "не встроен файл главы {}",
                    reference.file
                )))
            })?;
            let chapter: Chapter = parse_json(reference.file.clone(), source)?;
            chapters.push(chapter);
        }
        Self::new(manifest, chapters, scenarios).map_err(CourseError::Validation)
    }

    /// Загружает manifest, сценарии и каждую главу из заданного каталога.
    pub fn load_from_dir(root: impl AsRef<Path>) -> Result<Self, CourseError> {
        let root = root.as_ref();
        let manifest_path = root.join("course.json");
        let manifest: CourseManifest = read_json(&manifest_path)?;
        let scenarios_path = safe_content_path(root, &manifest.scenarios_file)?;
        let scenarios: ScenarioCatalog = read_json(&scenarios_path)?;
        let mut chapters = Vec::with_capacity(manifest.chapters.len());
        for reference in &manifest.chapters {
            let path = safe_content_path(root, &reference.file)?;
            chapters.push(read_json(&path)?);
        }
        Self::new(manifest, chapters, scenarios).map_err(CourseError::Validation)
    }

    /// Создаёт курс из уже разобранных данных и проверяет все внутренние ссылки.
    pub fn new(
        manifest: CourseManifest,
        chapters: Vec<Chapter>,
        scenarios: ScenarioCatalog,
    ) -> Result<Self, CourseValidationError> {
        let course = Self {
            manifest,
            chapters,
            scenarios,
        };
        course.validate()?;
        Ok(course)
    }

    /// Находит урок по стабильному ID.
    pub fn lesson(&self, id: &str) -> Option<&Lesson> {
        self.chapters
            .iter()
            .flat_map(|chapter| &chapter.lessons)
            .find(|lesson| lesson.id == id)
    }

    /// Уроки по общему порядковому номеру.
    pub fn lessons(&self) -> impl Iterator<Item = &Lesson> {
        self.chapters.iter().flat_map(|chapter| &chapter.lessons)
    }

    /// Полная ссылочная проверка контента до показа в интерфейсе.
    pub fn validate(&self) -> Result<(), CourseValidationError> {
        if self.manifest.version != COURSE_FORMAT_VERSION {
            return Err(CourseValidationError::UnsupportedVersion(
                self.manifest.version,
            ));
        }
        for (name, value) in [
            ("course.id", self.manifest.id.as_str()),
            ("course.title", self.manifest.title.as_str()),
            ("course.description", self.manifest.description.as_str()),
            (
                "course.scenarios_file",
                self.manifest.scenarios_file.as_str(),
            ),
        ] {
            if value.trim().is_empty() {
                return Err(CourseValidationError::EmptyRequiredField(name.to_owned()));
            }
        }
        if self.manifest.chapters.len() != 8 || self.chapters.len() != 8 {
            return Err(CourseValidationError::InvalidChapterCount(
                self.chapters.len(),
            ));
        }
        if self.scenarios.version != 1 {
            return Err(CourseValidationError::UnsupportedVersion(
                self.scenarios.version,
            ));
        }

        let mut ids = BTreeSet::new();
        let mut scenario_ids = BTreeSet::new();
        for scenario in &self.scenarios.scenarios {
            if !ids.insert(scenario.id.clone()) {
                return Err(CourseValidationError::DuplicateId(scenario.id.clone()));
            }
            scenario_ids.insert(scenario.id.clone());
            scenario
                .arena_config()
                .map_err(|error| CourseValidationError::InvalidScenario {
                    scenario: scenario.id.clone(),
                    message: error.to_string(),
                })?;
        }

        let mut previous_lesson_ids = BTreeSet::new();
        let mut expected_lesson_order = 1u8;
        for (index, (reference, chapter)) in self
            .manifest
            .chapters
            .iter()
            .zip(&self.chapters)
            .enumerate()
        {
            let order = (index + 1) as u8;
            if reference.id != chapter.id || chapter.order != order {
                return Err(CourseValidationError::InvalidOrder(chapter.id.clone()));
            }
            if chapter.lessons.len() != 4 {
                return Err(CourseValidationError::InvalidLessonCount {
                    chapter: chapter.id.clone(),
                    count: chapter.lessons.len(),
                });
            }
            for lesson in &chapter.lessons {
                if lesson.chapter_id != chapter.id {
                    return Err(CourseValidationError::ChapterIdMismatch {
                        lesson: lesson.id.clone(),
                        chapter: chapter.id.clone(),
                    });
                }
                if lesson.order != expected_lesson_order {
                    return Err(CourseValidationError::InvalidOrder(lesson.id.clone()));
                }
                for prerequisite in &lesson.prerequisites {
                    if !ids.contains(prerequisite) {
                        return Err(CourseValidationError::UnknownPrerequisite {
                            lesson: lesson.id.clone(),
                            prerequisite: prerequisite.clone(),
                        });
                    }
                    if !previous_lesson_ids.contains(prerequisite) {
                        return Err(CourseValidationError::ForwardPrerequisite {
                            lesson: lesson.id.clone(),
                            prerequisite: prerequisite.clone(),
                        });
                    }
                }
                if lesson.title.trim().is_empty()
                    || lesson.description.trim().is_empty()
                    || lesson.learning_goal.trim().is_empty()
                    || lesson.theory.trim().is_empty()
                    || lesson.example_code.trim().is_empty()
                    || lesson.task.trim().is_empty()
                    || lesson.starter_code.trim().is_empty()
                    || lesson.solution_code.trim().is_empty()
                    || lesson.solution_explanation.trim().is_empty()
                    || lesson.concepts.is_empty()
                    || lesson.estimated_minutes == 0
                {
                    return Err(CourseValidationError::EmptyRequiredField(lesson.id.clone()));
                }
                if lesson.hints.len() != 4 {
                    return Err(CourseValidationError::InvalidHintCount {
                        lesson: lesson.id.clone(),
                        count: lesson.hints.len(),
                    });
                }
                for (hint_index, hint) in lesson.hints.iter().enumerate() {
                    if hint.level as usize != hint_index + 1 || hint.text.trim().is_empty() {
                        return Err(CourseValidationError::InvalidHintOrder(lesson.id.clone()));
                    }
                }
                if lesson.criteria.is_empty() {
                    return Err(CourseValidationError::MissingCriterion {
                        lesson: lesson.id.clone(),
                    });
                }
                let mut lesson_scenarios = BTreeSet::new();
                let mut has_demonstration = false;
                let mut has_primary = false;
                for reference in &lesson.scenarios {
                    if !scenario_ids.contains(&reference.scenario_id) {
                        return Err(CourseValidationError::UnknownScenario {
                            lesson: lesson.id.clone(),
                            scenario: reference.scenario_id.clone(),
                        });
                    }
                    lesson_scenarios.insert(reference.scenario_id.as_str());
                    has_demonstration |= reference.role == ScenarioRole::Demonstration;
                    has_primary |= reference.role == ScenarioRole::Primary;
                }
                for (role, valid) in [
                    ("demonstration", has_demonstration),
                    ("primary", has_primary),
                ] {
                    if !valid {
                        return Err(CourseValidationError::MissingScenarioRole {
                            lesson: lesson.id.clone(),
                            role: role.to_owned(),
                        });
                    }
                }
                let mut criterion_ids = BTreeSet::new();
                for criterion in &lesson.criteria {
                    if !criterion_ids.insert(criterion.id.as_str()) {
                        return Err(CourseValidationError::DuplicateCriterion {
                            lesson: lesson.id.clone(),
                            criterion: criterion.id.clone(),
                        });
                    }
                    if !lesson_scenarios.contains(criterion.scenario_id.as_str()) {
                        return Err(CourseValidationError::CriterionScenarioNotUsed {
                            lesson: lesson.id.clone(),
                            scenario: criterion.scenario_id.clone(),
                        });
                    }
                }
                if !ids.insert(lesson.id.clone()) {
                    return Err(CourseValidationError::DuplicateId(lesson.id.clone()));
                }
                previous_lesson_ids.insert(lesson.id.clone());
                expected_lesson_order = expected_lesson_order.saturating_add(1);
            }
        }
        Ok(())
    }
}

fn safe_content_path(root: &Path, relative: &str) -> Result<PathBuf, CourseError> {
    let path = Path::new(relative);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(CourseError::Validation(
            CourseValidationError::EmptyRequiredField(format!(
                "путь контента не является относительным: {relative}"
            )),
        ));
    }
    Ok(root.join(path))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, CourseError> {
    let content = fs::read_to_string(path).map_err(|source| CourseError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse_json(path.to_owned(), &content)
}

fn parse_json<T: serde::de::DeserializeOwned>(
    path: impl Into<PathBuf>,
    input: &str,
) -> Result<T, CourseError> {
    let path = path.into();
    serde_json::from_str(input).map_err(|source| CourseError::Json { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_course_loads_eight_chapters_and_thirty_two_complete_lessons() {
        let course = Course::builtin().expect("embedded course is valid");
        assert_eq!(course.chapters.len(), 8);
        assert_eq!(course.lessons().count(), 32);
        for (index, lesson) in course.lessons().enumerate() {
            assert_eq!(lesson.order as usize, index + 1);
            assert!(!lesson.starter_code.is_empty());
            assert!(!lesson.task.is_empty());
            assert!(!lesson.solution_code.is_empty());
            assert_eq!(lesson.hints.len(), 4);
            for scenario in lesson.scenario_definitions(&course.scenarios) {
                scenario
                    .arena_config()
                    .expect("all referenced teaching scenarios are valid");
            }
        }
    }
}
