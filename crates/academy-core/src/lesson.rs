use serde::{Deserialize, Serialize};

use crate::{CriterionSpec, ScenarioDefinition};

/// Роль сценария в проверке конкретного урока.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioRole {
    /// Короткий наглядный пример для первого запуска.
    Demonstration,
    /// Основная проверка учебной цели.
    Primary,
    /// Дополнительная конфигурация против подгонки под одну карту.
    Additional,
}

/// Ссылка урока на сценарий из общего каталога.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonScenario {
    /// Стабильный идентификатор сценария.
    pub scenario_id: String,
    /// Как сценарий используется в уроке.
    pub role: ScenarioRole,
}

/// Четыре ступени подсказок: от направления мысли до объяснённого ответа.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hint {
    /// Номер подсказки от 1 до 4.
    pub level: u8,
    /// Текст подсказки на русском языке.
    pub text: String,
}

/// Полное учебное задание. Тексты и исходники хранятся во внешнем JSON контенте.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    /// Стабильный slug урока, например `rust-01-01-decide`.
    pub id: String,
    /// Порядковый номер урока в курсе, начиная с 1.
    pub order: u8,
    /// Идентификатор главы.
    pub chapter_id: String,
    /// Заголовок урока.
    pub title: String,
    /// Краткое описание темы.
    pub description: String,
    /// Наблюдаемая учебная цель.
    pub learning_goal: String,
    /// Краткая оригинальная теория для начинающего.
    pub theory: String,
    /// Небольшой иллюстративный пример Rust.
    pub example_code: String,
    /// Практическое задание.
    pub task: String,
    /// Исходник, который открывается в редакторе.
    pub starter_code: String,
    /// Сценарии, на которых исполняется решение.
    pub scenarios: Vec<LessonScenario>,
    /// Измеримые критерии приёмки.
    pub criteria: Vec<CriterionSpec>,
    /// Постепенно показываемые подсказки; уровень 4 раскрывает решение.
    pub hints: Vec<Hint>,
    /// Рабочий эталонный Rust-код.
    pub solution_code: String,
    /// Пошаговое объяснение эталона.
    pub solution_explanation: String,
    /// Конструкции Rust, изучаемые в задании.
    pub concepts: Vec<String>,
    /// Предыдущие уроки, которые должны быть завершены.
    #[serde(default)]
    pub prerequisites: Vec<String>,
    /// Ориентировочная продолжительность в минутах.
    pub estimated_minutes: u16,
}

impl Lesson {
    /// Возвращает сценарии урока в указанном каталоге.
    pub fn scenario_definitions<'a>(
        &'a self,
        catalog: &'a crate::ScenarioCatalog,
    ) -> impl Iterator<Item = &'a ScenarioDefinition> + 'a {
        self.scenarios
            .iter()
            .filter_map(|reference| catalog.get(&reference.scenario_id))
    }
}
