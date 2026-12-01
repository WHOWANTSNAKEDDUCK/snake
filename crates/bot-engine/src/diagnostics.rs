/// Диагностика, извлечённая из JSON-сообщений rustc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompilerDiagnostic {
    /// Уровень: error, warning, note, help или failure-note.
    pub level: String,
    /// Код rustc, например E0425, если он задан.
    pub code: Option<String>,
    /// Текст сообщения.
    pub message: String,
    /// Имя исходного файла.
    pub file: Option<String>,
    /// Первая и последняя строки основного диапазона.
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    /// Первый и последний столбцы основного диапазона.
    pub column_start: Option<usize>,
    pub column_end: Option<usize>,
    /// Подсказки rustc, собранные из дочерних note/help сообщений.
    pub suggestions: Vec<String>,
}
