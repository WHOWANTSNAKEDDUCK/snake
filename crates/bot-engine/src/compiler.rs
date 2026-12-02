use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;

use crate::{BotError, BotLimits, CompilerDiagnostic};

/// Настройки локального запуска rustc. Вводится ровно один файл без Cargo-зависимостей.
#[derive(Clone, Debug)]
pub struct CompilerConfig {
    /// Путь к исполняемому rustc; по умолчанию используется `rustc` из PATH.
    pub rustc: PathBuf,
    /// Лимиты исходника, времени, результата и вывода компилятора.
    pub limits: BotLimits,
}

impl Default for CompilerConfig {
    fn default() -> Self {
        Self {
            rustc: PathBuf::from("rustc"),
            limits: BotLimits::default(),
        }
    }
}

/// Результат успешной компиляции и JSON-диагностики rustc, включая предупреждения.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompilationResult {
    /// Исходное имя, переданное клиентом для показа диагностик.
    pub source_name: String,
    /// Готовые байты модуля WASM.
    pub wasm: Vec<u8>,
    /// Диагностики компилятора в исходном порядке.
    pub diagnostics: Vec<CompilerDiagnostic>,
    /// Ограниченно сохранённый stdout rustc.
    pub compiler_stdout: String,
}

/// Компилятор одного пользовательского Rust-файла в `wasm32-unknown-unknown`.
#[derive(Clone, Debug)]
pub struct BotCompiler {
    config: CompilerConfig,
}

impl Default for BotCompiler {
    fn default() -> Self {
        Self::new(CompilerConfig::default())
    }
}

impl BotCompiler {
    /// Создаёт компилятор с явно заданными лимитами и путём rustc.
    pub fn new(config: CompilerConfig) -> Self {
        Self { config }
    }

    /// Возвращает конфигурацию, чтобы клиент мог показать действующие ограничения.
    pub fn config(&self) -> &CompilerConfig {
        &self.config
    }

    /// Проверяет доступность rustc и установленной wasm-цели до открытия клиента.
    pub fn check_environment(&self) -> Result<(), BotError> {
        if !self.config.limits.validate() {
            return Err(BotError::InvalidLimits);
        }
        self.check_rustc_and_target()
    }

    /// Компилирует файл, предварительно ограничивая объём его чтения.
    pub fn compile_file(&self, path: impl AsRef<Path>) -> Result<CompilationResult, BotError> {
        if !self.config.limits.validate() {
            return Err(BotError::InvalidLimits);
        }
        let path = path.as_ref();
        let file = File::open(path).map_err(|source| BotError::Io {
            operation: "открытие исходного файла",
            source,
        })?;
        let limit = self.config.limits.max_source_bytes.saturating_add(1) as u64;
        let mut source = Vec::new();
        file.take(limit)
            .read_to_end(&mut source)
            .map_err(|source| BotError::Io {
                operation: "чтение исходного файла",
                source,
            })?;
        if source.len() > self.config.limits.max_source_bytes {
            return Err(BotError::SourceTooLarge {
                actual: source.len(),
                maximum: self.config.limits.max_source_bytes,
            });
        }
        let source =
            String::from_utf8(source).map_err(|error| BotError::InvalidSourceEncoding {
                message: error.to_string(),
            })?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("bot.rs");
        self.compile_source(name, &source)
    }

    /// Компилирует UTF-8 исходник через `Command` без запуска shell.
    pub fn compile_source(
        &self,
        source_name: &str,
        source: &str,
    ) -> Result<CompilationResult, BotError> {
        if !self.config.limits.validate() {
            return Err(BotError::InvalidLimits);
        }
        if source.len() > self.config.limits.max_source_bytes {
            return Err(BotError::SourceTooLarge {
                actual: source.len(),
                maximum: self.config.limits.max_source_bytes,
            });
        }
        self.check_environment()?;

        let temp_dir = tempfile::Builder::new()
            .prefix("rust-arena-bot-")
            .tempdir()
            .map_err(|source| BotError::Io {
                operation: "создание временного каталога",
                source,
            })?;
        let source_path = temp_dir.path().join("bot.rs");
        let output_path = temp_dir.path().join("bot.wasm");
        fs::write(&source_path, source).map_err(|source| BotError::Io {
            operation: "запись временного исходника",
            source,
        })?;

        let mut command = Command::new(&self.config.rustc);
        command
            .arg("--edition=2024")
            .arg("--crate-type=cdylib")
            .arg("--target=wasm32-unknown-unknown")
            .arg("--error-format=json")
            .arg("-C")
            .arg("opt-level=2")
            .arg("-C")
            .arg("panic=abort")
            .arg(&source_path)
            .arg("-o")
            .arg(&output_path)
            .current_dir(temp_dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|source| BotError::RustCompilerNotFound {
                path: self.config.rustc.clone(),
                message: source.to_string(),
            })?;
        let max_output = self.config.limits.max_compiler_output_bytes;
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        let (sender, receiver) = mpsc::channel();
        let stdout_sender = sender.clone();
        let stdout_reader = thread::spawn(move || {
            let _ = stdout_sender.send((true, read_capped(stdout, max_output)));
        });
        let stderr_reader = thread::spawn(move || {
            let _ = sender.send((false, read_capped(stderr, max_output)));
        });

        let started_at = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started_at.elapsed() < self.config.limits.compilation_timeout => {
                    thread::sleep(Duration::from_millis(10));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Err(source) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(BotError::Io {
                        operation: "ожидание rustc",
                        source,
                    });
                }
            }
        };
        stdout_reader.join().map_err(|_| BotError::Io {
            operation: "чтение stdout rustc",
            source: io::Error::other("поток чтения завершился аварийно"),
        })?;
        stderr_reader.join().map_err(|_| BotError::Io {
            operation: "чтение stderr rustc",
            source: io::Error::other("поток чтения завершился аварийно"),
        })?;

        let mut stdout_bytes = Vec::new();
        let mut stderr_bytes = Vec::new();
        for (is_stdout, result) in receiver.try_iter() {
            let bytes = result.map_err(|source| BotError::Io {
                operation: "чтение вывода rustc",
                source,
            })?;
            if is_stdout {
                stdout_bytes = bytes;
            } else {
                stderr_bytes = bytes;
            }
        }
        let stdout_text = String::from_utf8_lossy(&stdout_bytes).into_owned();
        let stderr_text = String::from_utf8_lossy(&stderr_bytes).into_owned();
        let mut diagnostics = parse_diagnostics(&stderr_text);
        for diagnostic in &mut diagnostics {
            let is_temp_source = diagnostic
                .file
                .as_deref()
                .and_then(|file| Path::new(file).file_name())
                .and_then(|name| name.to_str())
                == Some("bot.rs");
            if is_temp_source {
                diagnostic.file = Some(source_name.to_owned());
            }
        }

        let Some(status) = status else {
            return Err(BotError::CompilationTimeout {
                timeout: self.config.limits.compilation_timeout,
            });
        };
        if !status.success() {
            return Err(BotError::compilation_failed(
                diagnostics,
                stdout_text,
                stderr_text,
            ));
        }

        let metadata = fs::metadata(&output_path).map_err(|source| BotError::Io {
            operation: "чтение результата rustc",
            source,
        })?;
        let wasm_size = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
        if wasm_size > self.config.limits.max_wasm_bytes {
            return Err(BotError::WasmTooLarge {
                actual: wasm_size,
                maximum: self.config.limits.max_wasm_bytes,
            });
        }
        let wasm = fs::read(&output_path).map_err(|source| BotError::Io {
            operation: "загрузка WASM-модуля",
            source,
        })?;
        Ok(CompilationResult {
            source_name: source_name.to_owned(),
            wasm,
            diagnostics,
            compiler_stdout: stdout_text,
        })
    }

    fn check_rustc_and_target(&self) -> Result<(), BotError> {
        let version = Command::new(&self.config.rustc)
            .arg("--version")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|source| BotError::RustCompilerNotFound {
                path: self.config.rustc.clone(),
                message: source.to_string(),
            })?;
        if !version.status.success() {
            return Err(BotError::RustCompilerNotFound {
                path: self.config.rustc.clone(),
                message: format!("rustc завершился с кодом {}", version.status),
            });
        }
        let version_text = String::from_utf8_lossy(&version.stdout).trim().to_owned();
        if version_text.contains("-nightly")
            || version_text.contains("-beta")
            || version_text.contains(" nightly")
            || version_text.contains(" beta")
        {
            return Err(BotError::UnsupportedRustChannel(version_text));
        }

        let target_libdir = Command::new(&self.config.rustc)
            .arg("--print")
            .arg("target-libdir")
            .arg("--target=wasm32-unknown-unknown")
            .output()
            .map_err(|source| BotError::RustCompilerNotFound {
                path: self.config.rustc.clone(),
                message: source.to_string(),
            })?;
        let libdir = String::from_utf8_lossy(&target_libdir.stdout)
            .trim()
            .to_owned();
        if !target_libdir.status.success() || libdir.is_empty() || !Path::new(&libdir).is_dir() {
            return Err(BotError::WasmTargetMissing {
                rustc: self.config.rustc.clone(),
            });
        }
        Ok(())
    }
}

fn read_capped(mut reader: impl Read, maximum: usize) -> io::Result<Vec<u8>> {
    let mut retained = Vec::with_capacity(maximum.min(16 * 1024));
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let remaining = maximum.saturating_sub(retained.len());
        retained.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok(retained)
}

fn parse_diagnostics(stderr: &str) -> Vec<CompilerDiagnostic> {
    stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<RustcDiagnostic>(line).ok())
        .filter(|message| message.level.is_some() && message.message.is_some())
        .map(|message| {
            let span = message
                .spans
                .iter()
                .find(|span| span.is_primary)
                .or_else(|| message.spans.first());
            let suggestions = message
                .children
                .iter()
                .filter(|child| matches!(child.level.as_deref(), Some("help" | "note")))
                .filter_map(|child| child.message.clone())
                .collect();
            CompilerDiagnostic {
                level: message.level.unwrap_or_default(),
                code: message.code.and_then(|code| code.code),
                message: message.message.unwrap_or_default(),
                file: span.map(|span| span.file_name.clone()),
                line_start: span.map(|span| span.line_start),
                line_end: span.map(|span| span.line_end),
                column_start: span.map(|span| span.column_start),
                column_end: span.map(|span| span.column_end),
                suggestions,
            }
        })
        .collect()
}

#[derive(Deserialize)]
struct RustcDiagnostic {
    message: Option<String>,
    level: Option<String>,
    code: Option<RustcCode>,
    #[serde(default)]
    spans: Vec<RustcSpan>,
    #[serde(default)]
    children: Vec<RustcChild>,
}

#[derive(Deserialize)]
struct RustcCode {
    code: Option<String>,
}

#[derive(Deserialize)]
struct RustcSpan {
    file_name: String,
    line_start: usize,
    line_end: usize,
    column_start: usize,
    column_end: usize,
    is_primary: bool,
}

#[derive(Deserialize)]
struct RustcChild {
    message: Option<String>,
    level: Option<String>,
}
