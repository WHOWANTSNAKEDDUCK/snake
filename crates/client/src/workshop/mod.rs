mod academy;
mod document;
mod editor;
mod examples;
mod online;
mod profile;
mod session;
mod ui;
mod worker;

use std::{collections::VecDeque, ffi::OsString, path::PathBuf, time::Duration};

use bot_engine::{CompiledBot, CompilerDiagnostic};
use document::{Document, Storage};
use egui_macroquad::egui;
use session::{Scenario, TrainingSession};
use worker::{CompilationWorker, CompileFailure, CompileSuccess};

const STARTER: &str = "fn decide(state: &GameState) -> Direction {\n    // Начните с простого решения и постепенно улучшайте алгоритм.\n    let _ = state;\n    Direction::Right\n}\n";
const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompileState {
    NotCompiled,
    Compiling,
    Ready,
    Failed,
    Cancelled,
}

struct VersionedProgram {
    revision: u64,
    program: CompiledBot,
}

pub(super) struct WorkshopApp {
    document: Document,
    storage: Storage,
    saved_files: Vec<PathBuf>,
    open_path: String,
    save_as_name: String,
    pending_document: Option<Document>,
    overwrite_path: Option<PathBuf>,
    focus_open_path: bool,
    focus_line: Option<usize>,
    scenario: Scenario,
    opponent_count: usize,
    seed: u64,
    speed_index: usize,
    session: Option<TrainingSession>,
    session_revision: Option<u64>,
    compiled: Option<VersionedProgram>,
    compile_state: CompileState,
    compile_error: Option<String>,
    diagnostics: Vec<CompilerDiagnostic>,
    worker: Option<CompilationWorker>,
    messages: VecDeque<String>,
    auto_start_after_compile: bool,
    file_list_error: Option<String>,
    rename_name: String,
    show_rename: bool,
    page: ui::Page,
    revision_clock: u64,
    academy: academy::AcademyApp,
    online: online::OnlineApp,
    profile: profile::ProfileApp,
}

pub async fn run(arguments: Vec<OsString>) {
    let mut app = match WorkshopApp::new(arguments) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Не удалось открыть Rust Arena: {error}");
            return;
        }
    };
    loop {
        if macroquad::prelude::is_key_pressed(macroquad::prelude::KeyCode::Escape) {
            break;
        }
        app.poll_compilation();
        app.online.poll();
        if app.compile_state == CompileState::NotCompiled && app.auto_start_after_compile {
            app.start_compile();
        }
        let frame_delta = Duration::from_secs_f64(
            f64::from(macroquad::prelude::get_frame_time().max(0.0)) * SPEEDS[app.speed_index],
        );
        if app.page == ui::Page::Academy {
            app.academy.advance(frame_delta);
        } else if let Some(session) = &mut app.session {
            session.advance(frame_delta);
        }
        macroquad::prelude::clear_background(macroquad::prelude::Color::from_rgba(16, 18, 22, 255));
        egui_macroquad::ui(|context| app.show(context));
        egui_macroquad::draw();
        macroquad::prelude::next_frame().await;
    }
    app.shutdown();
}

impl WorkshopApp {
    fn new(arguments: Vec<OsString>) -> Result<Self, String> {
        let initial_page = if arguments.is_empty() {
            ui::Page::Home
        } else {
            ui::Page::Workshop
        };
        let storage = Storage::new()
            .map_err(|error| format!("Не удалось создать каталог алгоритмов: {error}"))?;
        let mut document = Document::new("my_algorithm.rs", STARTER);
        let mut auto_start_after_compile = false;
        if let Some(flag) = arguments.first().and_then(|value| value.to_str()) {
            if flag == "--sdk-bot" {
                let path = arguments
                    .get(1)
                    .map(PathBuf::from)
                    .ok_or("после --sdk-bot укажите путь к файлу .rs")?;
                let text = Storage::read_user_file(&path)
                    .map_err(|error| format!("Не удалось открыть {}: {error}", path.display()))?;
                document = Document::new(
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("algorithm.rs"),
                    text,
                );
                auto_start_after_compile = true;
            } else if flag == "--open" {
                let path = arguments
                    .get(1)
                    .map(PathBuf::from)
                    .ok_or("после --open укажите путь к файлу .rs")?;
                let text = Storage::read_user_file(&path)
                    .map_err(|error| format!("Не удалось открыть {}: {error}", path.display()))?;
                document = Document::new(
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("algorithm.rs"),
                    text,
                );
            } else if flag != "--workshop" {
                return Err("Запуск: rust-arena-client [--workshop | --sdk-bot <file.rs> | --open <file.rs>]".to_owned());
            }
        }
        let saved_files = storage.list().unwrap_or_default();
        let academy = academy::AcademyApp::new()?;
        let profile = profile::ProfileApp::new()?;
        let save_as_name = document.name.clone();
        Ok(Self {
            document,
            storage,
            saved_files,
            open_path: String::new(),
            save_as_name,
            pending_document: None,
            overwrite_path: None,
            focus_open_path: false,
            focus_line: None,
            scenario: Scenario::FreePractice,
            opponent_count: 4,
            seed: 0x5EED,
            speed_index: 2,
            session: None,
            session_revision: None,
            compiled: None,
            compile_state: CompileState::NotCompiled,
            compile_error: None,
            diagnostics: Vec::new(),
            worker: None,
            messages: VecDeque::new(),
            auto_start_after_compile,
            file_list_error: None,
            rename_name: String::new(),
            show_rename: false,
            page: initial_page,
            revision_clock: 0,
            academy,
            online: online::OnlineApp::default(),
            profile,
        })
    }

    fn show(&mut self, context: &egui::Context) {
        self.style(context);
        self.handle_shortcuts(context);
        ui::show(self, context);
    }

    fn source_changed(&mut self) {
        self.revision_clock = self.revision_clock.wrapping_add(1);
        self.document.set_revision(self.revision_clock);
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        self.auto_start_after_compile = false;
        if let Some(session) = &mut self.session {
            if session.arena.state() == arena_core::MatchState::Running {
                session.arena.pause();
            }
        }
        self.push_message(
            "Исходник изменён: текущая симуляция приостановлена до новой компиляции.",
        );
    }

    fn is_current_compiled(&self) -> bool {
        self.compiled
            .as_ref()
            .is_some_and(|program| program.revision == self.document.revision)
    }

    fn style(&self, context: &egui::Context) {
        let mut style = (*context.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = egui::Color32::from_rgb(25, 27, 31);
        style.visuals.window_fill = egui::Color32::from_rgb(29, 31, 35);
        style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(43, 46, 52);
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(61, 64, 70);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(159, 78, 42);
        context.set_style(style);
    }

    fn handle_shortcuts(&mut self, context: &egui::Context) {
        let save =
            context.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S));
        let open =
            context.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::O));
        let compile =
            context.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
        if save {
            self.save_current();
        }
        if open {
            self.focus_open_path = true;
        }
        if compile {
            self.start_compile();
        }
    }

    fn poll_compilation(&mut self) {
        let completion = self.worker.as_mut().and_then(CompilationWorker::poll);
        let Some(completion) = completion else {
            return;
        };
        self.worker = None;
        if !worker::completion_is_current(completion.revision, self.document.revision) {
            self.compile_state = CompileState::NotCompiled;
            self.push_message(
                "Результат старой версии кода проигнорирован; скомпилируйте текущую версию.",
            );
            return;
        }
        match completion.result {
            Ok(success) => self.accept_compilation(success),
            Err(failure) => self.reject_compilation(failure),
        }
    }

    fn accept_compilation(&mut self, success: CompileSuccess) {
        self.diagnostics = success.diagnostics;
        self.compiled = Some(VersionedProgram {
            revision: self.document.revision,
            program: success.program,
        });
        self.compile_state = CompileState::Ready;
        self.compile_error = None;
        self.push_message("Компиляция и проверка WASM завершены. Алгоритм готов к запуску.");
        if self.auto_start_after_compile {
            self.auto_start_after_compile = false;
            self.start_session();
        }
    }

    fn reject_compilation(&mut self, failure: CompileFailure) {
        self.diagnostics = failure.diagnostics;
        self.compile_error = Some(failure.message.clone());
        self.compile_state = if failure.cancelled {
            CompileState::Cancelled
        } else {
            CompileState::Failed
        };
        self.push_message(failure.message);
        self.auto_start_after_compile = false;
    }

    fn start_compile(&mut self) {
        if self.worker.is_some() {
            self.push_message("Компиляция уже выполняется. Дождитесь результата или отмените её.");
            return;
        }
        self.compiled = self
            .compiled
            .take()
            .filter(|compiled| compiled.revision == self.document.revision);
        self.session_revision = None;
        if let Some(session) = &mut self.session {
            session.pause_or_resume_if_running();
        }
        self.compile_error = None;
        self.diagnostics.clear();
        self.compile_state = CompileState::Compiling;
        match CompilationWorker::start(
            self.document.name.clone(),
            self.document.text.clone(),
            self.document.revision,
        ) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => {
                self.compile_state = CompileState::Failed;
                self.compile_error = Some(error.clone());
                self.push_message(error);
            }
        }
    }

    fn cancel_compile(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel();
            self.push_message("Запрошена отмена компиляции. Дерево Cargo будет завершено.");
        }
    }

    fn start_session(&mut self) {
        let Some(compiled) = self
            .compiled
            .as_ref()
            .filter(|item| item.revision == self.document.revision)
        else {
            self.push_message("Сначала скомпилируйте текущую версию исходника.");
            return;
        };
        match TrainingSession::new(
            self.scenario,
            self.seed,
            compiled.program.clone(),
            self.opponent_count,
        ) {
            Ok(session) => {
                self.session = Some(session);
                self.session_revision = Some(self.document.revision);
                self.push_message(format!(
                    "Запущен сценарий «{}», seed {:016X}.",
                    self.scenario.title(),
                    self.seed
                ));
            }
            Err(error) => self.push_message(format!("Не удалось запустить сценарий: {error}")),
        }
    }

    fn restart_session(&mut self, new_seed: bool) {
        if new_seed {
            self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        }
        if self.session_revision == Some(self.document.revision) {
            if let Some(session) = &mut self.session {
                match session.restart(self.seed) {
                    Ok(()) => {
                        self.push_message(format!("Сессия перезапущена с seed {:016X}.", self.seed))
                    }
                    Err(error) => {
                        self.push_message(format!("Не удалось перезапустить сессию: {error}"))
                    }
                }
                return;
            }
        }
        self.start_session();
    }

    fn change_scenario(&mut self, scenario: Scenario) {
        if self.scenario == scenario {
            return;
        }
        self.scenario = scenario;
        self.start_session();
    }

    fn push_message(&mut self, message: impl Into<String>) {
        self.messages.push_back(message.into());
        while self.messages.len() > 100 {
            self.messages.pop_front();
        }
    }

    fn status_text(&self) -> &'static str {
        if self
            .compiled
            .as_ref()
            .is_some_and(|item| item.revision != self.document.revision)
        {
            return "Исходник изменён после компиляции";
        }
        match self.compile_state {
            CompileState::NotCompiled => "Не скомпилирован",
            CompileState::Compiling => "Компиляция…",
            CompileState::Ready => "Готов к запуску",
            CompileState::Failed => "Ошибка компиляции",
            CompileState::Cancelled => "Компиляция отменена",
        }
    }

    fn save_current(&mut self) {
        let target = self
            .document
            .path
            .clone()
            .unwrap_or_else(|| self.storage.path_for_name(&self.save_as_name));
        if target.exists() && self.document.path.as_deref() != Some(target.as_path()) {
            self.overwrite_path = Some(target);
            return;
        }
        self.save_to(target);
    }

    fn save_as(&mut self) {
        let target = self.storage.path_for_name(&self.save_as_name);
        if target.exists() && self.document.path.as_deref() != Some(target.as_path()) {
            self.overwrite_path = Some(target);
            return;
        }
        self.save_to(target);
    }

    fn save_to(&mut self, target: PathBuf) {
        match self.storage.save(&target, &self.document.text) {
            Ok(()) => {
                self.document.mark_saved(target.clone());
                self.save_as_name = self.document.name.clone();
                self.refresh_files();
                self.push_message(format!("Сохранено: {}", target.display()));
            }
            Err(error) => self.push_message(format!("Ошибка сохранения: {error}")),
        }
    }

    fn refresh_files(&mut self) {
        match self.storage.list() {
            Ok(files) => {
                self.saved_files = files;
                self.file_list_error = None;
            }
            Err(error) => self.file_list_error = Some(error.to_string()),
        }
    }

    fn open_path_from_field(&mut self) {
        let path_text = self.open_path.trim().trim_matches('"');
        let path = PathBuf::from(path_text);
        if path.as_os_str().is_empty() {
            return;
        }
        match Storage::read_user_file(&path) {
            Ok(text) => {
                let document = Document::new(
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("algorithm.rs"),
                    text,
                );
                self.request_document(document);
                self.open_path.clear();
            }
            Err(error) => self.push_message(format!("Не удалось открыть файл: {error}")),
        }
    }

    fn request_document(&mut self, document: Document) {
        if self.document.is_dirty() {
            self.pending_document = Some(document);
        } else {
            self.load_document(document);
        }
    }

    fn load_document(&mut self, document: Document) {
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        self.revision_clock = self.revision_clock.wrapping_add(1);
        self.document = document;
        self.document.set_revision(self.revision_clock);
        self.save_as_name = self.document.name.clone();
        self.compiled = None;
        self.compile_state = CompileState::NotCompiled;
        self.compile_error = None;
        self.diagnostics.clear();
        self.session = None;
        self.session_revision = None;
        self.push_message(format!("Открыт {}", self.document.name));
    }

    fn rename_current(&mut self) {
        let target = self.storage.path_for_name(&self.rename_name);
        if target.exists() {
            self.push_message("Файл с таким именем уже существует.");
            return;
        }
        if let Err(error) = self.storage.save(&target, &self.document.text) {
            self.push_message(format!("Не удалось сохранить копию: {error}"));
            return;
        }
        let old_path = self.document.path.clone();
        self.document.mark_saved(target.clone());
        if let Some(old_path) = old_path.filter(|old| old.parent() == Some(self.storage.root())) {
            let _ = std::fs::remove_file(old_path);
        }
        self.rename_name.clear();
        self.show_rename = false;
        self.refresh_files();
        self.push_message(format!("Алгоритм переименован: {}", target.display()));
    }

    fn shutdown(&mut self) {
        self.academy.shutdown();
        self.online.shutdown();
        self.profile.save_if_dirty();
        if let Some(worker) = &mut self.worker {
            worker.shutdown();
        }
        self.worker = None;
    }

    fn import_academy_copy(&mut self, name: String, source: String) {
        let document = Document::new(name, source);
        self.request_document(document);
        self.page = ui::Page::Workshop;
        self.push_message("Исходник урока перенесён в Мастерскую отдельной копией.");
    }
}

trait PauseRunning {
    fn pause_or_resume_if_running(&mut self);
}

impl PauseRunning for TrainingSession {
    fn pause_or_resume_if_running(&mut self) {
        if self.arena.state() == arena_core::MatchState::Running {
            self.arena.pause();
        }
    }
}
