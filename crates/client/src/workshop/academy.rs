use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use academy_core::{
    run_lesson_assessment, AssessmentCancellation, AssessmentReport, Course, Lesson, LessonStatus,
    ProgressStore, ProgressStoreWarning,
};
use bot_engine::CompiledBot;

use super::egui;
use super::{
    document::Document,
    editor,
    session::TrainingSession,
    worker::{CompilationWorker, CompileCompletion, CompileFailure, CompileSuccess},
    CompileState, SPEEDS,
};

struct VersionedProgram {
    revision: u64,
    program: CompiledBot,
}

struct AssessmentWorker {
    revision: u64,
    cancellation: AssessmentCancellation,
    receiver: Receiver<AssessmentMessage>,
    thread: Option<JoinHandle<()>>,
}

enum AssessmentMessage {
    Progress {
        scenario: String,
        index: usize,
        total: usize,
        step: u64,
    },
    Finished(Result<AssessmentReport, String>),
}

impl AssessmentWorker {
    fn start(
        lesson: Lesson,
        course: Course,
        program: CompiledBot,
        revision: u64,
    ) -> Result<Self, String> {
        let cancellation = AssessmentCancellation::default();
        let task_cancellation = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("rust-arena-lesson-check".to_owned())
            .spawn(move || {
                let result = run_lesson_assessment(
                    &lesson,
                    &course.scenarios,
                    &program,
                    &task_cancellation,
                    |scenario, index, total, step| {
                        let _ = sender.send(AssessmentMessage::Progress {
                            scenario: scenario.to_owned(),
                            index,
                            total,
                            step,
                        });
                    },
                )
                .map_err(|error| error.to_string());
                let _ = sender.send(AssessmentMessage::Finished(result));
            })
            .map_err(|error| format!("Не удалось запустить проверку урока: {error}"))?;
        Ok(Self {
            revision,
            cancellation,
            receiver,
            thread: Some(thread),
        })
    }

    fn cancel(&self) {
        self.cancellation.cancel();
    }

    fn poll(&mut self) -> Vec<AssessmentMessage> {
        let mut messages = Vec::new();
        loop {
            match self.receiver.try_recv() {
                Ok(message) => {
                    let done = matches!(message, AssessmentMessage::Finished(_));
                    messages.push(message);
                    if done {
                        if let Some(thread) = self.thread.take() {
                            let _ = thread.join();
                        }
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if let Some(thread) = self.thread.take() {
                        let _ = thread.join();
                    }
                    messages.push(AssessmentMessage::Finished(Err(
                        "Поток проверки завершился без результата".to_owned(),
                    )));
                    break;
                }
            }
        }
        messages
    }

    fn shutdown(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) struct AcademyApp {
    course: Course,
    progress: ProgressStore,
    progress_path: PathBuf,
    lesson_id: String,
    document: Document,
    revision: u64,
    compile_state: CompileState,
    compile_worker: Option<CompilationWorker>,
    compiled: Option<VersionedProgram>,
    diagnostics: Vec<bot_engine::CompilerDiagnostic>,
    compile_error: Option<String>,
    check_after_compile: bool,
    assessment_worker: Option<AssessmentWorker>,
    assessment_revision: Option<u64>,
    assessment_progress: String,
    report: Option<AssessmentReport>,
    session: Option<TrainingSession>,
    selected_scenario: String,
    seed: u64,
    speed_index: usize,
    hints_used: u8,
    solution_viewed: bool,
    show_solution: bool,
    confirm_reset: bool,
    focus_line: Option<usize>,
    message: String,
    last_edit: Option<Instant>,
}

impl AcademyApp {
    pub(super) fn progress_summary(&self) -> academy_core::ProgressSummary {
        self.progress.summary(&self.course)
    }

    pub fn new() -> Result<Self, String> {
        let course = Course::builtin().map_err(|error| error.to_string())?;
        let progress_path = progress_path();
        let loaded = ProgressStore::load(&progress_path);
        let progress = loaded.store;
        let first = course
            .lessons()
            .find(|lesson| progress.status(lesson) != LessonStatus::Locked)
            .ok_or_else(|| "В курсе нет доступного первого урока".to_owned())?;
        let stored_lesson = progress
            .last_open_lesson
            .as_deref()
            .and_then(|id| course.lesson(id))
            .filter(|lesson| progress.status(lesson) != LessonStatus::Locked)
            .unwrap_or(first);
        let lesson_id = stored_lesson.id.clone();
        let source = progress
            .lessons
            .get(&lesson_id)
            .and_then(|record| record.source_code.clone())
            .unwrap_or_else(|| stored_lesson.starter_code.clone());
        let mut app = Self {
            course,
            progress,
            progress_path,
            lesson_id: lesson_id.clone(),
            document: Document::new(format!("{lesson_id}.rs"), source),
            revision: 1,
            compile_state: CompileState::NotCompiled,
            compile_worker: None,
            compiled: None,
            diagnostics: Vec::new(),
            compile_error: None,
            check_after_compile: false,
            assessment_worker: None,
            assessment_revision: None,
            assessment_progress: String::new(),
            report: None,
            session: None,
            selected_scenario: "open-main".to_owned(),
            seed: 201,
            speed_index: 2,
            hints_used: 0,
            solution_viewed: false,
            show_solution: false,
            confirm_reset: false,
            focus_line: None,
            message: String::new(),
            last_edit: None,
        };
        app.restore_lesson_metadata();
        if let Some(warning) = loaded.warning {
            app.message = match warning {
                ProgressStoreWarning::CorruptFile(reason) => {
                    format!(
                        "Файл прогресса повреждён; начато восстановление. Подробность: {reason}"
                    )
                }
                ProgressStoreWarning::UnsupportedVersion(version) => {
                    format!("Формат сохранения прогресса {version} не поддерживается; создан новый профиль курса.")
                }
            };
        }
        app.progress
            .mark_started(&lesson_id, app.document.text.clone());
        app.persist_progress();
        Ok(app)
    }

    fn restore_lesson_metadata(&mut self) {
        if let Some(record) = self.progress.lessons.get(&self.lesson_id) {
            self.hints_used = record.hints_used;
            self.solution_viewed = record.solution_viewed;
            self.report = record.last_assessment.clone();
            if let Some(error) = &record.last_check_error {
                self.compile_error = Some(error.clone());
                self.compile_state = CompileState::Failed;
            }
        }
    }

    pub fn advance(&mut self, delta: Duration) {
        self.poll_background();
        if let Some(session) = &mut self.session {
            session.advance(delta.mul_f64(SPEEDS[self.speed_index]));
        }
    }

    fn poll_background(&mut self) {
        if let Some(worker) = &mut self.compile_worker {
            if let Some(completion) = worker.poll() {
                self.compile_worker = None;
                self.finish_compilation(completion);
            }
        }
        let mut finished_assessment = false;
        if let Some(worker) = &mut self.assessment_worker {
            let worker_revision = worker.revision;
            for message in worker.poll() {
                match message {
                    AssessmentMessage::Progress {
                        scenario,
                        index,
                        total,
                        step,
                    } => {
                        self.assessment_progress =
                            format!("Сценарий {index}/{total}: {scenario}, шаг {step}");
                    }
                    AssessmentMessage::Finished(result) => {
                        finished_assessment = true;
                        if worker_revision == self.revision {
                            self.finish_assessment(result);
                        } else {
                            self.message =
                                "Результат устаревшей версии кода проигнорирован.".to_owned();
                        }
                    }
                }
            }
        }
        if finished_assessment {
            self.assessment_worker = None;
        }
        if self
            .last_edit
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(450))
        {
            self.last_edit = None;
            self.persist_progress();
        }
    }

    fn source_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.document.set_revision(self.revision);
        self.compiled = None;
        self.compile_state = CompileState::NotCompiled;
        self.compile_error = None;
        self.diagnostics.clear();
        self.report = None;
        self.check_after_compile = false;
        if let Some(worker) = &self.compile_worker {
            worker.cancel();
        }
        if let Some(worker) = &self.assessment_worker {
            worker.cancel();
        }
        if let Some(session) = &mut self.session {
            if session.arena.state() == arena_core::MatchState::Running {
                session.arena.pause();
            }
        }
        self.last_edit = Some(Instant::now());
        self.message = "Код изменён: старая сборка больше не запускается.".to_owned();
    }

    fn current_lesson(&self) -> &Lesson {
        self.course
            .lesson(&self.lesson_id)
            .expect("selected lesson belongs to validated course")
    }

    fn choose_lesson(&mut self, lesson_id: &str) {
        let Some(next) = self.course.lesson(lesson_id) else {
            return;
        };
        if self.progress.status(next) == LessonStatus::Locked || self.lesson_id == lesson_id {
            return;
        }
        let starter_code = next.starter_code.clone();
        let primary_scenario = next
            .scenarios
            .iter()
            .find(|item| item.role == academy_core::ScenarioRole::Primary)
            .map(|item| item.scenario_id.clone())
            .unwrap_or_else(|| "open-main".to_owned());
        let seed = next
            .scenario_definitions(&self.course.scenarios)
            .find(|scenario| scenario.id == primary_scenario)
            .map(|scenario| scenario.seed)
            .unwrap_or(201);
        self.persist_progress();
        if let Some(worker) = &self.compile_worker {
            worker.cancel();
        }
        if let Some(worker) = &self.assessment_worker {
            worker.cancel();
        }
        self.session = None;
        self.compile_worker = None;
        self.assessment_worker = None;
        self.compiled = None;
        self.compile_state = CompileState::NotCompiled;
        self.report = None;
        self.diagnostics.clear();
        self.compile_error = None;
        self.lesson_id = lesson_id.to_owned();
        let source = self
            .progress
            .lessons
            .get(lesson_id)
            .and_then(|record| record.source_code.clone())
            .unwrap_or(starter_code);
        self.document = Document::new(format!("{lesson_id}.rs"), source);
        self.revision = self.revision.wrapping_add(1);
        self.document.set_revision(self.revision);
        self.selected_scenario = primary_scenario;
        self.seed = seed;
        self.hints_used = 0;
        self.solution_viewed = false;
        self.show_solution = false;
        self.restore_lesson_metadata();
        self.progress
            .mark_started(lesson_id, self.document.text.clone());
        self.progress.set_last_open_lesson(lesson_id);
        self.persist_progress();
    }

    fn continue_course(&mut self) {
        let target = self
            .course
            .lessons()
            .find(|lesson| {
                self.progress.status(lesson) != LessonStatus::Completed
                    && self.progress.status(lesson) != LessonStatus::Locked
            })
            .map(|lesson| lesson.id.clone());
        if let Some(id) = target {
            self.choose_lesson(&id);
        }
    }

    fn start_compile(&mut self, for_check: bool) {
        if self.compile_worker.is_some() || self.assessment_worker.is_some() {
            self.message = "Дождитесь завершения текущей операции или отмените её.".to_owned();
            return;
        }
        self.persist_progress();
        self.compiled = None;
        self.compile_state = CompileState::Compiling;
        self.compile_error = None;
        self.diagnostics.clear();
        self.check_after_compile = for_check;
        match CompilationWorker::start(
            self.document.name.clone(),
            self.document.text.clone(),
            self.revision,
        ) {
            Ok(worker) => {
                self.compile_worker = Some(worker);
                self.message = "Компиляция Rust в WebAssembly выполняется в фоне…".to_owned();
            }
            Err(error) => {
                self.compile_state = CompileState::Failed;
                self.compile_error = Some(error.clone());
                self.message = error;
                if for_check {
                    self.progress.record_compile_failure(
                        &self.lesson_id,
                        self.document.text.clone(),
                        self.hints_used,
                        self.solution_viewed,
                        self.compile_error.clone().unwrap_or_default(),
                    );
                    self.persist_progress();
                }
            }
        }
    }

    fn finish_compilation(&mut self, completion: CompileCompletion) {
        if completion.revision != self.revision {
            self.compile_state = CompileState::NotCompiled;
            self.message = "Результат старой версии кода проигнорирован.".to_owned();
            self.check_after_compile = false;
            return;
        }
        let is_assessment = self.check_after_compile;
        match completion.result {
            Ok(CompileSuccess {
                program,
                diagnostics,
            }) => {
                self.compiled = Some(VersionedProgram {
                    revision: self.revision,
                    program,
                });
                self.diagnostics = diagnostics;
                self.compile_state = CompileState::Ready;
                self.message = "Компиляция успешна. Алгоритм готов к запуску.".to_owned();
                if self.check_after_compile {
                    self.check_after_compile = false;
                    self.start_assessment();
                }
            }
            Err(CompileFailure {
                message,
                diagnostics,
                cancelled,
            }) => {
                self.compile_state = if cancelled {
                    CompileState::Cancelled
                } else {
                    CompileState::Failed
                };
                self.compile_error = Some(message.clone());
                self.diagnostics = diagnostics;
                self.message = message;
                self.check_after_compile = false;
                if is_assessment && !cancelled {
                    self.progress.record_compile_failure(
                        &self.lesson_id,
                        self.document.text.clone(),
                        self.hints_used,
                        self.solution_viewed,
                        self.compile_error.clone().unwrap_or_default(),
                    );
                    self.persist_progress();
                }
            }
        }
    }

    fn start_assessment(&mut self) {
        let Some(compiled) = self
            .compiled
            .as_ref()
            .filter(|value| value.revision == self.revision)
        else {
            self.check_after_compile = true;
            self.start_compile(true);
            return;
        };
        if self.assessment_worker.is_some() {
            self.message = "Проверка уже выполняется.".to_owned();
            return;
        }
        let lesson = self.current_lesson().clone();
        let source_revision = self.revision;
        match AssessmentWorker::start(
            lesson,
            self.course.clone(),
            compiled.program.clone(),
            source_revision,
        ) {
            Ok(worker) => {
                self.assessment_revision = Some(source_revision);
                self.assessment_progress = "Подготовка независимых сценариев проверки…".to_owned();
                self.assessment_worker = Some(worker);
                self.message = "Проверка поведения запущена на чистых игровых сессиях.".to_owned();
            }
            Err(error) => self.message = error,
        }
    }

    fn finish_assessment(&mut self, result: Result<AssessmentReport, String>) {
        match result {
            Ok(report) => {
                let passed = report.passed;
                let source = self.document.text.clone();
                self.progress.record_attempt(
                    &self.lesson_id,
                    source,
                    self.hints_used,
                    self.solution_viewed,
                    report.clone(),
                );
                self.report = Some(report);
                self.persist_progress();
                self.message = if passed {
                    "Все критерии выполнены. Урок завершён; открыт следующий.".to_owned()
                } else {
                    "Проверка завершена: часть критериев пока не выполнена.".to_owned()
                };
            }
            Err(error) => self.message = format!("Проверка не завершена: {error}"),
        }
    }

    fn launch_preview(&mut self) {
        let Some(program) = self
            .compiled
            .as_ref()
            .filter(|value| value.revision == self.revision)
        else {
            self.message = "Сначала скомпилируйте текущую версию урока.".to_owned();
            return;
        };
        let Some(scenario) = self.course.scenarios.get(&self.selected_scenario) else {
            self.message = "Сценарий отсутствует в курсе.".to_owned();
            return;
        };
        match scenario.arena_config().and_then(|config| {
            TrainingSession::new_custom(config, self.seed, program.program.clone())
                .map_err(academy_core::ScenarioError::InvalidArena)
        }) {
            Ok(session) => {
                self.session = Some(session);
                self.message = format!("Запущен сценарий «{}».", scenario.title);
            }
            Err(error) => self.message = format!("Не удалось запустить сценарий: {error}"),
        }
    }

    fn reset_to_starter(&mut self) {
        let starter = self.current_lesson().starter_code.clone();
        self.document.text = starter;
        self.source_changed();
        self.persist_progress();
        self.confirm_reset = false;
        self.session = None;
    }

    fn persist_progress(&mut self) {
        self.progress
            .mark_started(&self.lesson_id, self.document.text.clone());
        self.progress.set_last_open_lesson(self.lesson_id.clone());
        if let Err(error) = self.progress.save_atomic(&self.progress_path) {
            self.message = format!("Не удалось сохранить прогресс локально: {error}");
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(worker) = &mut self.compile_worker {
            worker.shutdown();
        }
        if let Some(worker) = &mut self.assessment_worker {
            worker.shutdown();
        }
        self.persist_progress();
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<(String, String)> {
        self.poll_background();
        let summary = self.progress.summary(&self.course);
        ui.horizontal(|ui| {
            ui.heading("Академия Rust");
            ui.label("Учитесь через реальные алгоритмы и движение змейки");
        });
        ui.horizontal(|ui| {
            ui.label(format!(
                "Пройдено: {} из {} уроков",
                summary.completed_lessons, summary.total_lessons
            ));
            ui.add(
                egui::ProgressBar::new(f32::from(summary.percent) / 100.0)
                    .desired_width(240.0)
                    .text(format!("{}%", summary.percent)),
            );
            if ui.button("Продолжить обучение").clicked() {
                self.continue_course();
            }
        });
        ui.separator();

        let mut transfer = None;
        let available = ui.available_width();
        let gap = ui.spacing().item_spacing.x * 2.0;
        let usable = (available - gap).max(700.0);
        let navigation_width = (usable * 0.21).clamp(210.0, 280.0);
        let arena_width = (usable * 0.26).clamp(280.0, 380.0);
        let editor_width = usable - navigation_width - arena_width;
        let panel_height = (ui.available_height() - 150.0).max(360.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(navigation_width, panel_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.show_course_navigation(ui),
            );
            ui.allocate_ui_with_layout(
                egui::vec2(editor_width, panel_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.show_lesson_editor(ui),
            );
            ui.allocate_ui_with_layout(
                egui::vec2(arena_width, panel_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.show_practice(ui),
            );
        });
        ui.separator();
        self.show_bottom_panel(ui, &mut transfer);
        self.show_dialogs(ui);
        transfer
    }

    fn show_course_navigation(&mut self, ui: &mut egui::Ui) {
        ui.heading("Курс");
        egui::ScrollArea::vertical()
            .id_salt("academy-course-tree")
            .show(ui, |ui| {
                for chapter_index in 0..self.course.chapters.len() {
                    let chapter = self.course.chapters[chapter_index].clone();
                    ui.collapsing(
                        format!("Глава {:02} · {}", chapter.order, chapter.title),
                        |ui| {
                            ui.label(chapter.description.as_str());
                            for lesson in &chapter.lessons {
                                let status = self.progress.status(lesson);
                                let marker = match status {
                                    LessonStatus::Locked => "🔒",
                                    LessonStatus::Available => "○",
                                    LessonStatus::Started => "◐",
                                    LessonStatus::Completed
                                        if self
                                            .progress
                                            .lessons
                                            .get(&lesson.id)
                                            .is_some_and(|record| record.solution_viewed) =>
                                    {
                                        "✓·"
                                    }
                                    LessonStatus::Completed => "✓",
                                };
                                let label =
                                    format!("{marker} {:02}. {}", lesson.order, lesson.title);
                                if ui
                                    .add_enabled(
                                        status != LessonStatus::Locked,
                                        egui::Button::new(label)
                                            .selected(lesson.id == self.lesson_id),
                                    )
                                    .clicked()
                                {
                                    let id = lesson.id.clone();
                                    self.choose_lesson(&id);
                                }
                            }
                        },
                    );
                }
            });
        ui.separator();
        ui.label("Открытые уроки доступны для повторения. Следующий урок открывается после успешной проверки текущего.");
    }

    fn show_lesson_editor(&mut self, ui: &mut egui::Ui) {
        let lesson = self.current_lesson().clone();
        ui.heading(format!("{:02}. {}", lesson.order, lesson.title));
        ui.label(lesson.learning_goal.as_str());
        ui.horizontal(|ui| {
            ui.label(format!("Урок ~{} мин", lesson.estimated_minutes));
            ui.label(format!("Rust: {}", lesson.concepts.join(", ")));
            if self.last_edit.is_some() {
                ui.label(
                    egui::RichText::new("● Есть изменения")
                        .color(egui::Color32::from_rgb(224, 145, 88)),
                );
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("academy-theory")
            .max_height(if ui.ctx().screen_rect().height() < 800.0 {
                110.0
            } else {
                190.0
            })
            .show(ui, |ui| {
                ui.label(lesson.description.as_str());
                ui.label(lesson.theory.as_str());
                ui.strong("Пример Rust");
                ui.code(lesson.example_code.as_str());
                ui.separator();
                ui.strong("Практическое задание");
                ui.label(lesson.task.as_str());
                ui.strong("Что будет проверено");
                for criterion in &lesson.criteria {
                    ui.label(format!("• {}", criterion.description));
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Компилировать").clicked() {
                self.start_compile(false);
            }
            if ui.button("Проверить решение").clicked() {
                self.start_assessment();
            }
            if (self.compile_worker.is_some() || self.assessment_worker.is_some())
                && ui.button("Отменить операцию").clicked()
            {
                if let Some(worker) = &self.compile_worker {
                    worker.cancel();
                }
                if let Some(worker) = &self.assessment_worker {
                    worker.cancel();
                }
                self.check_after_compile = false;
                self.message = "Запрошена отмена текущей операции.".to_owned();
            }
            if ui.button("Восстановить стартовый код").clicked() {
                if self.document.text == lesson.starter_code {
                    self.message = "Редактор уже содержит стартовый код.".to_owned();
                } else {
                    self.confirm_reset = true;
                }
            }
        });
        let rows = if ui.ctx().screen_rect().height() < 800.0 {
            11
        } else {
            18
        };
        let changed = editor::show_with_rows(ui, &mut self.document, &mut self.focus_line, rows);
        if changed {
            self.source_changed();
        }
        ui.label(format!(
            "Компиляция: {}",
            compile_state_text(self.compile_state)
        ));
    }

    fn show_practice(&mut self, ui: &mut egui::Ui) {
        let lesson = self.current_lesson().clone();
        ui.heading("Учебная арена");
        let choices = lesson
            .scenario_definitions(&self.course.scenarios)
            .map(|scenario| (scenario.id.clone(), scenario.title.clone()))
            .collect::<Vec<_>>();
        egui::ComboBox::from_id_salt("academy-scenario")
            .selected_text(
                choices
                    .iter()
                    .find(|(id, _)| id == &self.selected_scenario)
                    .map(|(_, title)| title.as_str())
                    .unwrap_or("Выберите сценарий"),
            )
            .show_ui(ui, |ui| {
                for (id, title) in &choices {
                    if ui
                        .selectable_value(&mut self.selected_scenario, id.clone(), title)
                        .changed()
                    {
                        if let Some(scenario) = self.course.scenarios.get(id) {
                            self.seed = scenario.seed;
                        }
                        self.session = None;
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Seed: {:016X}", self.seed));
            if ui.button("Новый seed").clicked() {
                self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                self.session = None;
            }
            egui::ComboBox::from_id_salt("academy-speed")
                .selected_text(format!("{}×", SPEEDS[self.speed_index]))
                .show_ui(ui, |ui| {
                    for (index, speed) in SPEEDS.iter().enumerate() {
                        ui.selectable_value(&mut self.speed_index, index, format!("{speed}×"));
                    }
                });
        });
        if let Some(session) = &self.session {
            super::ui::draw_arena(ui, session);
            self.show_session_controls(ui);
            self.show_state_inspector(ui);
        } else {
            let available = ui.available_width().max(80.0);
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(available, 185.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 5.0, egui::Color32::from_rgb(17, 21, 25));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Скомпилируйте алгоритм и нажмите «Запуск»",
                egui::FontId::proportional(14.0),
                egui::Color32::LIGHT_GRAY,
            );
            if ui.button("Запуск").clicked() {
                self.launch_preview();
            }
        }
    }

    fn show_session_controls(&mut self, ui: &mut egui::Ui) {
        let state = self.session.as_ref().map(|session| session.arena.state());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if state == Some(arena_core::MatchState::Running) {
                    "Пауза"
                } else {
                    "Продолжить"
                })
                .clicked()
            {
                if let Some(session) = &mut self.session {
                    session.pause_or_resume();
                }
            }
            if ui.button("Один шаг").clicked() {
                if let Some(session) = &mut self.session {
                    if session.arena.state() == arena_core::MatchState::Running {
                        session.pause_or_resume();
                    }
                    if let Err(error) = session.step_once() {
                        self.message = error;
                    }
                }
            }
            if ui.button("Перезапуск").clicked() {
                if let Some(session) = &mut self.session {
                    if let Err(error) = session.restart(self.seed) {
                        self.message = error;
                    }
                }
            }
            if ui.button("Новый seed").clicked() {
                self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                if let Some(session) = &mut self.session {
                    if let Err(error) = session.restart(self.seed) {
                        self.message = error;
                    }
                }
            }
        });
    }

    fn show_state_inspector(&self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let snapshot = session.arena.snapshot();
        ui.label(format!(
            "Шаг {} · {:?}",
            snapshot.logical_step, snapshot.state
        ));
        if let Some(snake) = snapshot.snakes.iter().find(|snake| snake.id.0 == 1) {
            ui.label(format!(
                "Голова ({}, {}) · {:?} · длина {} · очки {} · съедено {}",
                snake.head.x,
                snake.head.y,
                snake.direction,
                snake.length,
                snake.score,
                snake.food_eaten
            ));
        }
        let (_, calls, direction, error) = session.bot_summary();
        ui.label(format!(
            "WASM · вызовов {calls} · последнее направление: {}",
            direction
                .map(|value| format!("{value:?}"))
                .unwrap_or_else(|| "—".to_owned())
        ));
        if let Some(observation) = session.last_observation() {
            let nearest_food = observation
                .food
                .iter()
                .min_by_key(|food| {
                    (
                        observation.own_snake.head.x.abs_diff(food.position.x)
                            + observation.own_snake.head.y.abs_diff(food.position.y),
                        food.position.x,
                        food.position.y,
                    )
                })
                .map(|food| food.position);
            ui.label(format!(
                "Ближайшая еда: {:?} · допустимые ходы: {:?}",
                nearest_food,
                observation.safe_directions()
            ));
        }
        if let Some(error) = error.or_else(|| session.last_message()) {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                format!("Ошибка исполнения: {error}"),
            );
        }
    }

    fn show_bottom_panel(&mut self, ui: &mut egui::Ui, transfer: &mut Option<(String, String)>) {
        ui.horizontal(|ui| {
            ui.heading("Результаты и подсказки");
            if !self.assessment_progress.is_empty() {
                ui.label(self.assessment_progress.as_str());
            }
        });
        if !self.message.is_empty() {
            ui.label(self.message.as_str());
        }
        if let Some(error) = &self.compile_error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        egui::ScrollArea::vertical()
            .max_height(125.0)
            .show(ui, |ui| {
                for diagnostic in &self.diagnostics {
                    let color = match diagnostic.level.as_str() {
                        "error" => egui::Color32::LIGHT_RED,
                        "warning" => egui::Color32::YELLOW,
                        _ => egui::Color32::LIGHT_BLUE,
                    };
                    let label = format!(
                        "{} {}{}:{} — {}",
                        diagnostic.level,
                        diagnostic.code.as_deref().unwrap_or(""),
                        diagnostic
                            .file
                            .as_deref()
                            .map(|file| format!(" · {file}"))
                            .unwrap_or_default(),
                        diagnostic
                            .line_start
                            .map(|line| line.to_string())
                            .unwrap_or_else(|| "?".to_owned()),
                        diagnostic.message
                    );
                    if ui.colored_label(color, label).clicked() {
                        self.focus_line = diagnostic.line_start;
                    }
                    for suggestion in &diagnostic.suggestions {
                        ui.label(format!("Подсказка rustc: {suggestion}"));
                    }
                }
                if let Some(report) = &self.report {
                    ui.strong(if report.passed {
                        "Проверка пройдена"
                    } else {
                        "Проверка пока не пройдена"
                    });
                    for criterion in &report.criteria {
                        let marker = if criterion.passed { "✓" } else { "×" };
                        let color = if criterion.passed {
                            egui::Color32::LIGHT_GREEN
                        } else {
                            egui::Color32::LIGHT_RED
                        };
                        ui.colored_label(
                            color,
                            format!("{marker} {} — {}", criterion.description, criterion.detail),
                        );
                    }
                    for error in &report.execution_errors {
                        ui.colored_label(egui::Color32::LIGHT_RED, error);
                    }
                }
                let next_hint = self
                    .current_lesson()
                    .hints
                    .get(usize::from(self.hints_used))
                    .map(|hint| (hint.level, hint.text.clone()));
                if let Some((hint_level, _hint_text)) = next_hint {
                    if ui.button(format!("Подсказка {hint_level}")).clicked() {
                        self.hints_used = hint_level;
                        if hint_level == 4 {
                            self.solution_viewed = true;
                            self.show_solution = true;
                        }
                        self.persist_progress();
                    }
                } else if self.hints_used >= 4 {
                    ui.label("Все подсказки раскрыты.");
                }
                if self.hints_used > 0 {
                    for hint in self
                        .current_lesson()
                        .hints
                        .iter()
                        .take(usize::from(self.hints_used.min(3)))
                    {
                        ui.label(format!("Подсказка {}: {}", hint.level, hint.text));
                    }
                }
                let lesson_order = self.current_lesson().order;
                let lesson_completed =
                    self.progress.status(self.current_lesson()) == LessonStatus::Completed;
                if lesson_order < 32 && lesson_completed && ui.button("Следующий урок →").clicked()
                {
                    let next = self
                        .course
                        .lessons()
                        .find(|lesson| lesson.order == lesson_order + 1)
                        .map(|lesson| lesson.id.clone());
                    if let Some(id) = next {
                        self.choose_lesson(&id);
                    }
                }
                if lesson_order == 32
                    && lesson_completed
                    && ui
                        .button("Скопировать итоговый алгоритм в Мастерскую")
                        .clicked()
                {
                    *transfer = Some((
                        format!("rust_arena_final_{}.rs", self.lesson_id),
                        self.document.text.clone(),
                    ));
                }
            });
    }

    fn show_dialogs(&mut self, ui: &mut egui::Ui) {
        if self.confirm_reset {
            egui::Window::new("Восстановить стартовый код?").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                ui.label("Текущая версия останется в сохранённом прогрессе, но редактор будет сброшен к исходнику урока.");
                ui.horizontal(|ui| {
                    if ui.button("Восстановить").clicked() { self.reset_to_starter(); }
                    if ui.button("Отмена").clicked() { self.confirm_reset = false; }
                });
            });
        }
        if self.show_solution {
            let mut solution = self.current_lesson().solution_code.clone();
            egui::Window::new("Эталонное решение · просмотр отмечается в прогрессе")
                .default_width(620.0)
                .show(ui.ctx(), |ui| {
                    ui.label(self.current_lesson().solution_explanation.as_str());
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut solution)
                                    .code_editor()
                                    .interactive(false)
                                    .desired_rows(16),
                            );
                        });
                    if ui.button("Вставить в редактор").clicked() {
                        self.document.text = solution;
                        self.source_changed();
                        self.persist_progress();
                    }
                    if ui.button("Закрыть").clicked() {
                        self.show_solution = false;
                    }
                });
        }
    }
}

fn progress_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("RustArena").join("academy-progress.json")
}

fn compile_state_text(state: CompileState) -> &'static str {
    match state {
        CompileState::NotCompiled => "не скомпилирован",
        CompileState::Compiling => "компиляция…",
        CompileState::Ready => "готов к запуску",
        CompileState::Failed => "ошибка компиляции",
        CompileState::Cancelled => "компиляция отменена",
    }
}
