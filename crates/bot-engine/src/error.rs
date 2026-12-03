use std::{io, path::PathBuf};

use crate::CompilerDiagnostic;

/// Ошибки компиляции, проверки ABI и исполнения пользовательского модуля.
#[derive(Debug, thiserror::Error)]
pub enum BotError {
    /// Неверные лимиты хоста.
    #[error("лимиты bot-engine должны быть положительными")]
    InvalidLimits,
    /// rustc отсутствует или не запускается.
    #[error("компилятор Rust не найден: {path}: {message}")]
    RustCompilerNotFound { path: PathBuf, message: String },
    /// Cargo отсутствует или не запускается для компиляции через Snake SDK.
    #[error("Cargo не найден: {path}: {message}")]
    CargoNotFound { path: PathBuf, message: String },
    /// Найденный rustc использует beta/nightly канал вместо stable.
    #[error("для пользовательских ботов нужен stable rustc, найден `{0}`")]
    UnsupportedRustChannel(String),
    /// В установленном rustc отсутствует std для wasm32-unknown-unknown.
    #[error("цель wasm32-unknown-unknown не установлена для rustc `{rustc}`")]
    WasmTargetMissing { rustc: PathBuf },
    /// Исходный файл превышает ограничение размера.
    #[error("исходник занимает {actual} байт, максимум {maximum}")]
    SourceTooLarge { actual: usize, maximum: usize },
    /// Исходный файл не является корректным UTF-8.
    #[error("исходный файл не является UTF-8: {message}")]
    InvalidSourceEncoding { message: String },
    /// rustc завершился ошибкой.
    #[error("компиляция Rust завершилась с ошибкой ({diagnostic_count} диагностик): {stderr}")]
    CompilationFailed {
        diagnostic_count: usize,
        diagnostics: Vec<CompilerDiagnostic>,
        stdout: String,
        stderr: String,
    },
    /// Компиляция превысила временной лимит.
    #[error("компиляция превысила лимит времени {timeout:?}")]
    CompilationTimeout { timeout: std::time::Duration },
    /// Пользователь отменил текущую компиляцию.
    #[error("компиляция отменена")]
    CompilationCancelled,
    /// Ошибка взаимодействия с файловой системой или процессом.
    #[error("ошибка {operation}: {source}")]
    Io {
        operation: &'static str,
        #[source]
        source: io::Error,
    },
    /// Созданный wasm-файл превышает лимит размера.
    #[error("WASM-модуль занимает {actual} байт, максимум {maximum}")]
    WasmTooLarge { actual: usize, maximum: usize },
    /// Бинарный модуль некорректен или не поддерживается Wasmtime.
    #[error("некорректный WASM-модуль: {0}")]
    InvalidWasm(String),
    /// Модуль просит импорт из окружения хоста.
    #[error("импорт WASM `{module}::{name}` запрещён")]
    UnsupportedImport { module: String, name: String },
    /// В модуле отсутствует требуемый экспорт.
    #[error("в WASM-модуле отсутствует функция `{0}`")]
    MissingExport(&'static str),
    /// Сигнатура экспорта не соответствует поддерживаемым ABI.
    #[error("сигнатура функции `{name}` не соответствует поддерживаемым ABI")]
    InvalidFunctionSignature { name: &'static str },
    /// Модуль не экспортирует ожидаемую линейную память ABI v2.
    #[error("экспорт `{0}` отсутствует или имеет неверный тип")]
    InvalidMemoryExport(&'static str),
    /// Модуль сообщает неподдерживаемую версию ABI.
    #[error("версия ABI {found} не поддерживается (ожидается {expected})")]
    UnsupportedAbiVersion { found: i32, expected: i32 },
    /// Направление не входит в диапазон 0..=3.
    #[error("алгоритм возвратил недопустимое направление {0}")]
    InvalidDirection(i32),
    /// Направление не установлено в маске разрешённых решений.
    #[error("алгоритм выбрал направление {direction}, отсутствующее в маске {allowed_moves:#06b}")]
    DisallowedDirection { direction: i32, allowed_moves: i32 },
    /// Хост передал координаты, направление или маску вне допустимого диапазона ABI.
    #[error("входные данные не соответствуют ABI v1: {0}")]
    InvalidBotInput(&'static str),
    /// Для ABI v2 требуется полное наблюдение, а передан только компактный ABI v1-ввод.
    #[error("для ABI v2 требуется полное GameState-наблюдение")]
    ObservationRequired,
    /// Сериализованное наблюдение превышает установленный размер.
    #[error("наблюдение занимает более {maximum} байт")]
    ObservationTooLarge { maximum: usize },
    /// Ошибка кодирования JSON ABI v2.
    #[error("не удалось сериализовать наблюдение ABI v2: {0}")]
    ObservationSerialization(#[from] serde_json::Error),
    /// Экспорт аллокатора не смог выделить область линейной памяти.
    #[error("WASM не смог выделить буфер входного наблюдения")]
    InputBufferAllocationFailed,
    /// Возвращённый WASM указатель и длина выходят за пределы линейной памяти.
    #[error("WASM вернул недопустимый диапазон входного буфера")]
    InvalidInputBufferRange,
    /// WASM исчерпал заданный вычислительный бюджет.
    #[error("WASM исчерпал бюджет fuel в {0} единиц")]
    ExecutionBudgetExceeded(u64),
    /// Ограничение линейной памяти WASM.
    #[error("WASM превысил лимит линейной памяти: {0}")]
    MemoryLimitExceeded(String),
    /// WASM превысил лимит элементов или числа таблиц.
    #[error("WASM превысил лимит таблиц: {0}")]
    TableLimitExceeded(String),
    /// WASM trap или ошибка создания экземпляра.
    #[error("ошибка WASM runtime: {0}")]
    RuntimeTrap(String),
    /// После runtime-ошибки экземпляр больше не вызывается.
    #[error("экземпляр отключён после предыдущей ошибки: {0}")]
    PoisonedInstance(String),
}

impl BotError {
    pub(crate) fn compilation_failed(
        diagnostics: Vec<CompilerDiagnostic>,
        stdout: String,
        stderr: String,
    ) -> Self {
        let diagnostic_count = diagnostics.len();
        Self::CompilationFailed {
            diagnostic_count,
            diagnostics,
            stdout,
            stderr,
        }
    }
}
