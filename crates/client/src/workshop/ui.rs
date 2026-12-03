use super::egui;
use arena_core::{MatchEndReason, MatchState, SnakeStatus};
use egui::{Color32, Id, RichText, Sense, Vec2};

use super::{
    document::Document,
    examples::EXAMPLES,
    session::{Scenario, TrainingSession},
    CompileState, WorkshopApp, SPEEDS, STARTER,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Academy,
    Workshop,
    Arena,
    Profile,
}

pub(super) fn show(app: &mut WorkshopApp, context: &egui::Context) {
    top_bar(app, context);
    if app.page != Page::Workshop {
        if app.page == Page::Academy {
            let transfer = egui::CentralPanel::default()
                .show(context, |ui| app.academy.show(ui))
                .inner;
            if let Some((name, source)) = transfer {
                app.import_academy_copy(name, source);
            }
        } else if app.page == Page::Arena {
            egui::CentralPanel::default().show(context, |ui| app.online.show(ui));
        } else if app.page == Page::Profile {
            let summary = app.academy.progress_summary();
            let saved_files = app.saved_files.len();
            egui::CentralPanel::default()
                .show(context, |ui| app.profile.show(ui, summary, saved_files));
        } else {
            egui::CentralPanel::default().show(context, |ui| home_panel(app, ui));
        }
        dialogs(app, context);
        return;
    }
    egui::TopBottomPanel::bottom("workshop-console")
        .resizable(true)
        .default_height(152.0)
        .min_height(85.0)
        .show(context, |ui| console_panel(app, ui));
    egui::SidePanel::left("workshop-library")
        .resizable(true)
        .default_width(220.0)
        .min_width(176.0)
        .max_width(280.0)
        .show(context, |ui| library_panel(app, ui));
    egui::SidePanel::right("workshop-arena")
        .resizable(true)
        .default_width(355.0)
        .min_width(285.0)
        .max_width(460.0)
        .show(context, |ui| arena_panel(app, ui));
    egui::CentralPanel::default().show(context, |ui| editor_panel(app, ui));
    dialogs(app, context);
}

fn top_bar(app: &mut WorkshopApp, context: &egui::Context) {
    egui::TopBottomPanel::top("app-navigation").show(context, |ui| {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("RUST ARENA")
                    .strong()
                    .size(17.0)
                    .color(Color32::from_rgb(229, 129, 79)),
            );
            ui.add_space(18.0);
            for (page, title) in [
                (Page::Home, "Главная"),
                (Page::Academy, "Академия"),
                (Page::Workshop, "Мастерская"),
                (Page::Arena, "Арена"),
                (Page::Profile, "Профиль"),
            ] {
                if ui.selectable_label(app.page == page, title).clicked() {
                    app.page = page;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(app.status_text()).color(status_color(app)));
                ui.label(RichText::new("Локальная мастерская").weak());
            });
        });
    });
}

fn library_panel(app: &mut WorkshopApp, ui: &mut egui::Ui) {
    ui.heading("Алгоритмы");
    if ui.button("＋  Новый алгоритм").clicked() {
        let document = Document::new("my_algorithm.rs", STARTER);
        app.request_document(document);
    }
    ui.label(RichText::new("МОИ ФАЙЛЫ").small().weak());
    if let Some(error) = &app.file_list_error {
        ui.colored_label(Color32::LIGHT_RED, error);
    }
    egui::ScrollArea::vertical()
        .id_salt("saved-algorithm-files")
        .max_height(150.0)
        .show(ui, |ui| {
            let files = app.saved_files.clone();
            for path in files {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("algorithm.rs");
                if ui
                    .selectable_label(app.document.path.as_deref() == Some(path.as_path()), name)
                    .clicked()
                {
                    match super::document::Storage::read_user_file(&path) {
                        Ok(text) => app.request_document(Document::from_saved(path, text)),
                        Err(error) => {
                            app.push_message(format!("Не удалось загрузить файл: {error}"))
                        }
                    }
                }
            }
        });
    ui.horizontal(|ui| {
        let path = ui.add(
            egui::TextEdit::singleline(&mut app.open_path)
                .hint_text("Путь к .rs")
                .desired_width(f32::INFINITY)
                .id(Id::new("workshop-open-path")),
        );
        if app.focus_open_path {
            path.request_focus();
            app.focus_open_path = false;
        }
        if ui.button("Открыть").clicked() {
            app.open_path_from_field();
        }
    });
    ui.separator();
    ui.label(RichText::new("ПРИМЕРЫ SDK").small().weak());
    egui::ScrollArea::vertical()
        .id_salt("sdk-example-catalog")
        .show(ui, |ui| {
            for example in EXAMPLES {
                egui::CollapsingHeader::new(example.title)
                    .id_salt(example.file)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(example.level).color(Color32::from_rgb(215, 136, 91)),
                        );
                        ui.label(example.description);
                        ui.label(
                            RichText::new(format!("Rust: {}", example.concepts))
                                .small()
                                .weak(),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Открыть пример").clicked() {
                                app.request_document(Document::new(example.file, example.source));
                            }
                            if ui.button("Копия").clicked() {
                                app.request_document(Document::new(example.file, example.source));
                                app.save_as_name = example.file.to_owned();
                            }
                        });
                    });
            }
        });
    ui.separator();
    ui.label(RichText::new("Алгоритмы сохраняются локально в каталоге пользователя. Исходные примеры остаются неизменными.").small().weak());
}

fn editor_panel(app: &mut WorkshopApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.heading(&app.document.name);
        if app.document.is_dirty() {
            ui.colored_label(Color32::from_rgb(224, 159, 102), "● Не сохранено");
        } else {
            ui.label(RichText::new("Сохранено").weak());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.worker.is_some() {
                if ui.button("Отменить компиляцию").clicked() {
                    app.cancel_compile();
                }
            } else if ui.button("▶  Компилировать  Ctrl+Enter").clicked() {
                app.start_compile();
            }
        });
    });
    ui.horizontal(|ui| {
        if ui.button("Сохранить  Ctrl+S").clicked() {
            app.save_current();
        }
        ui.add(
            egui::TextEdit::singleline(&mut app.save_as_name)
                .desired_width(150.0)
                .hint_text("имя алгоритма.rs"),
        );
        if ui.button("Сохранить как").clicked() {
            app.save_as();
        }
        if app.document.path.is_some() && ui.button("Переименовать").clicked() {
            app.rename_name = app.document.name.clone();
            app.show_rename = true;
        }
        ui.separator();
        ui.label(
            RichText::new(format!("{} строк", app.document.text.lines().count()))
                .small()
                .weak(),
        );
    });
    ui.add_space(5.0);
    let changed = super::editor::show(ui, &mut app.document, &mut app.focus_line);
    if changed {
        app.source_changed();
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Rust · Snake SDK · ABI скрыт компилятором")
                .small()
                .weak(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} · revision {}",
                    app.status_text(),
                    app.document.revision
                ))
                .small()
                .color(status_color(app)),
            );
        });
    });
}

fn arena_panel(app: &mut WorkshopApp, ui: &mut egui::Ui) {
    ui.heading("Тренировочная арена");
    let mut selected = app.scenario;
    egui::ComboBox::from_id_salt("workshop-scenario")
        .selected_text(app.scenario.title())
        .show_ui(ui, |ui| {
            for scenario in Scenario::ALL {
                ui.selectable_value(&mut selected, scenario, scenario.title());
            }
        });
    if selected != app.scenario {
        app.change_scenario(selected);
    }
    if app.scenario == Scenario::NativeArena {
        ui.horizontal(|ui| {
            ui.label("Native-противники");
            let changed = ui
                .add(egui::DragValue::new(&mut app.opponent_count).range(0..=4))
                .changed();
            if changed {
                app.start_session();
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("Seed");
        ui.add(egui::DragValue::new(&mut app.seed).speed(1));
        if ui.button("Новый seed").clicked() {
            app.seed = app.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            app.start_session();
        }
    });
    ui.horizontal(|ui| {
        if app.session.is_none() || app.session_revision != Some(app.document.revision) {
            if ui
                .add_enabled(app.is_current_compiled(), egui::Button::new("▶ Запуск"))
                .clicked()
            {
                app.start_session();
            }
        } else if let Some(session) = &mut app.session {
            let state = session.arena.state();
            match state {
                MatchState::Running => {
                    if ui.button("Ⅱ Пауза").clicked() {
                        session.pause_or_resume();
                    }
                }
                MatchState::Paused => {
                    if ui.button("▶ Продолжить").clicked() {
                        session.pause_or_resume();
                    }
                }
                MatchState::Ready | MatchState::Finished => {
                    if ui.button("▶ Запуск заново").clicked() {
                        app.start_session();
                    }
                }
            }
        }
        let can_step = app
            .session
            .as_ref()
            .is_some_and(|session| session.arena.state() == MatchState::Paused)
            && app.session_revision == Some(app.document.revision);
        if ui.add_enabled(can_step, egui::Button::new("Шаг")).clicked() {
            if let Some(session) = &mut app.session {
                if let Err(error) = session.step_once() {
                    app.push_message(error);
                }
            }
        }
        if ui
            .add_enabled(app.is_current_compiled(), egui::Button::new("↻ Перезапуск"))
            .clicked()
        {
            app.restart_session(false);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Скорость");
        egui::ComboBox::from_id_salt("workshop-speed")
            .selected_text(format!("{}x", SPEEDS[app.speed_index]))
            .show_ui(ui, |ui| {
                for (index, speed) in SPEEDS.iter().enumerate() {
                    ui.selectable_value(&mut app.speed_index, index, format!("{speed}x"));
                }
            });
    });
    if !app.is_current_compiled() {
        ui.label(
            RichText::new("Скомпилируйте текущий код, чтобы начать симуляцию.")
                .small()
                .weak(),
        );
    }
    ui.add_space(5.0);
    if let Some(session) = &app.session {
        draw_arena(ui, session);
    } else {
        empty_arena(ui);
    }
    if app.session_revision != Some(app.document.revision) && app.session.is_some() {
        ui.colored_label(
            Color32::from_rgb(225, 167, 104),
            "Код изменён. Старая симуляция приостановлена; после компиляции запустите новую.",
        );
    }
    if let Some(session) = &app.session {
        session_stats(ui, session);
    }
    state_inspector(ui, app);
}

pub(super) fn draw_arena(ui: &mut egui::Ui, session: &TrainingSession) {
    let snapshot = session.arena.snapshot();
    let width = ui.available_width().max(80.0);
    let height = (width * f32::from(snapshot.board_height) / f32::from(snapshot.board_width))
        .clamp(100.0, 245.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(17, 21, 25));
    let cell_w = rect.width() / f32::from(snapshot.board_width);
    let cell_h = rect.height() / f32::from(snapshot.board_height);
    let cell_rect = |x: i32, y: i32| {
        egui::Rect::from_min_size(
            egui::pos2(
                rect.left() + x as f32 * cell_w,
                rect.top() + y as f32 * cell_h,
            ),
            Vec2::new(cell_w, cell_h),
        )
        .shrink(0.65)
    };
    for x in 0..=snapshot.board_width {
        let px = rect.left() + f32::from(x) * cell_w;
        painter.line_segment(
            [egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())],
            (0.5, Color32::from_rgb(37, 43, 49)),
        );
    }
    for y in 0..=snapshot.board_height {
        let py = rect.top() + f32::from(y) * cell_h;
        painter.line_segment(
            [egui::pos2(rect.left(), py), egui::pos2(rect.right(), py)],
            (0.5, Color32::from_rgb(37, 43, 49)),
        );
    }
    for obstacle in &snapshot.obstacles {
        painter.rect_filled(
            cell_rect(obstacle.x, obstacle.y),
            1.0,
            Color32::from_rgb(88, 95, 103),
        );
    }
    for food in &snapshot.food {
        painter.circle_filled(
            cell_rect(food.position.x, food.position.y).center(),
            cell_w.min(cell_h) * 0.28,
            Color32::from_rgb(239, 97, 82),
        );
    }
    for snake in &snapshot.snakes {
        let color = snake_color(snake.id.0 as usize);
        for (index, position) in snake.segments.iter().enumerate() {
            let fill = if matches!(snake.status, SnakeStatus::Alive) {
                color
            } else {
                Color32::from_gray(76)
            };
            painter.rect_filled(
                cell_rect(position.x, position.y),
                2.0,
                if index == 0 {
                    fill
                } else {
                    fill.gamma_multiply(0.72)
                },
            );
        }
        if let Some(head) = snake.segments.first() {
            painter.circle_filled(
                cell_rect(head.x, head.y).center(),
                cell_w.min(cell_h) * 0.12,
                Color32::from_rgb(247, 244, 236),
            );
        }
    }
    ui.label(
        RichText::new(format!(
            "Шаг {} · {} · участников {}",
            snapshot.logical_step,
            match snapshot.state {
                MatchState::Ready => "готов",
                MatchState::Running => "идёт",
                MatchState::Paused => "пауза",
                MatchState::Finished => "завершён",
            },
            snapshot.survivors
        ))
        .small()
        .weak(),
    );
    if let Some(result) = &snapshot.result {
        if let Some(winner) = result.winner.and_then(|id| {
            result
                .final_standings
                .iter()
                .find(|standing| standing.snake_id == id)
        }) {
            ui.label(format!(
                "Победитель: {} · {} очков · длина {}",
                winner.name, winner.score, winner.length
            ));
        } else {
            let reason = match result.reason {
                MatchEndReason::OneSurvivor => "последний участник",
                MatchEndReason::AllEliminated => "не осталось выживших",
                MatchEndReason::StepLimit => "лимит шагов; ничья",
                MatchEndReason::ObjectiveCompleted => "учебное условие выполнено",
                MatchEndReason::Manual => "остановлен вручную",
            };
            ui.label(format!("Матч завершён: {reason}"));
        }
    }
}

fn empty_arena(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 170.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 5.0, Color32::from_rgb(17, 21, 25));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Скомпилируйте алгоритм,\nчтобы запустить тренировку",
        egui::FontId::proportional(14.0),
        Color32::from_rgb(151, 158, 167),
    );
}

fn session_stats(ui: &mut egui::Ui, session: &TrainingSession) {
    let snapshot = session.arena.snapshot();
    ui.label(RichText::new("УЧАСТНИКИ").small().weak());
    for snake in snapshot.snakes {
        ui.horizontal(|ui| {
            ui.colored_label(snake_color(snake.id.0 as usize), "●");
            ui.label(&snake.name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let status = if matches!(snake.status, SnakeStatus::Alive) {
                    "активна"
                } else {
                    "выбыла"
                };
                ui.label(status);
                ui.add_space(6.0);
                ui.label(format!("{} оч · {} кл", snake.score, snake.length));
            });
        });
    }
    let (kind, calls, direction, error) = session.bot_summary();
    ui.label(
        RichText::new(format!(
            "Алгоритм: {kind} · вызовов decide: {} · последнее решение: {}",
            calls,
            direction.map(direction_name).unwrap_or("—")
        ))
        .small(),
    );
    if let Some(error) = error {
        ui.colored_label(Color32::LIGHT_RED, format!("Ошибка исполнения: {error}"));
    } else if let Some(error) = session.last_message() {
        ui.colored_label(Color32::LIGHT_RED, error);
    }
}

fn state_inspector(ui: &mut egui::Ui, app: &WorkshopApp) {
    egui::CollapsingHeader::new("Инспектор наблюдения SDK").default_open(false).show(ui, |ui| {
        let Some(observation) = app.session.as_ref().and_then(TrainingSession::last_observation) else {
            ui.label(RichText::new("После запуска здесь появятся фактические данные, переданные decide.").weak());
            return;
        };
        ui.label(format!("Шаг: {} · поле: {} × {}", observation.logical_step, observation.board_width, observation.board_height));
        ui.label(format!("Голова: ({}, {}) · направление: {}", observation.own_snake.head.x, observation.own_snake.head.y, direction_name(observation.own_snake.direction)));
        ui.label(format!("Длина: {} · очки: {}", observation.own_snake.length, observation.own_snake.score));
        if let Some(food) = observation.food.iter().min_by_key(|food| {
            observation.own_snake.head.x.abs_diff(food.position.x).saturating_add(observation.own_snake.head.y.abs_diff(food.position.y))
        }) {
            ui.label(format!("Ближайшая еда: ({}, {})", food.position.x, food.position.y));
        } else { ui.label("Еды сейчас нет"); }
        let directions = observation.safe_directions().iter().map(|direction| direction_name(*direction)).collect::<Vec<_>>().join(", ");
        ui.label(format!("Допустимые по снимку ходы: {}", if directions.is_empty() { "нет" } else { &directions }));
        ui.label(format!("Противников: {} · препятствий: {}", observation.other_snakes.len(), observation.obstacles.len()));
        ui.label(RichText::new("Инспектор показывает входные данные decide, но не внутренние переменные пользовательской функции.").small().weak());
    });
}

fn console_panel(app: &mut WorkshopApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.heading("Вывод и диагностика");
        ui.label(
            RichText::new(
                app.compile_error
                    .as_deref()
                    .unwrap_or("rustc JSON diagnostics"),
            )
            .small()
            .weak(),
        );
    });
    egui::ScrollArea::vertical()
        .id_salt("workshop-diagnostics")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.diagnostics.is_empty() && app.messages.is_empty() && app.compile_error.is_none()
            {
                ui.label(
                    RichText::new("Сообщения компилятора, симуляции и исполнения появятся здесь.")
                        .weak(),
                );
            }
            let diagnostics = app.diagnostics.clone();
            for diagnostic in diagnostics {
                let icon = match diagnostic.level.as_str() {
                    "error" => "ОШИБКА",
                    "warning" => "ПРЕДУПРЕЖДЕНИЕ",
                    _ => "ИНФО",
                };
                let wrapper = diagnostic
                    .file
                    .as_deref()
                    .is_some_and(is_generated_wrapper_path);
                let location = match (
                    diagnostic.file.as_deref(),
                    diagnostic.line_start,
                    diagnostic.column_start,
                ) {
                    (_, _, _) if wrapper => format!(
                        "сгенерированная обёртка SDK:{}",
                        diagnostic
                            .line_start
                            .map(|line| format!("{line}"))
                            .unwrap_or_default()
                    ),
                    (Some(file), Some(line), Some(column)) => format!("{file}:{line}:{column}"),
                    (Some(file), Some(line), _) => format!("{file}:{line}"),
                    (Some(file), _, _) => file.to_owned(),
                    _ => "обёртка SDK".to_owned(),
                };
                let text = format!(
                    "{icon} {}  {}  {}",
                    diagnostic
                        .code
                        .as_deref()
                        .map(|code| format!("[{code}]"))
                        .unwrap_or_default(),
                    location,
                    diagnostic.message
                );
                let response = ui.add(
                    egui::Label::new(RichText::new(text).color(if diagnostic.level == "error" {
                        Color32::from_rgb(235, 119, 108)
                    } else if diagnostic.level == "warning" {
                        Color32::from_rgb(229, 174, 104)
                    } else {
                        Color32::LIGHT_GRAY
                    }))
                    .sense(Sense::click()),
                );
                if response.clicked() && !wrapper {
                    app.focus_line = diagnostic.line_start;
                }
                for suggestion in diagnostic.suggestions {
                    ui.label(
                        RichText::new(format!("  Подсказка: {suggestion}"))
                            .small()
                            .weak(),
                    );
                }
            }
            let messages = app.messages.iter().cloned().collect::<Vec<_>>();
            for message in messages {
                ui.label(message);
            }
        });
}

fn is_generated_wrapper_path(file: &str) -> bool {
    let path = std::path::Path::new(file);
    path.file_name().is_some_and(|name| name == "lib.rs")
        && path
            .parent()
            .and_then(std::path::Path::file_name)
            .is_some_and(|name| name == "src")
}

fn dialogs(app: &mut WorkshopApp, context: &egui::Context) {
    if app.pending_document.is_some() {
        egui::Window::new("Несохранённые изменения")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(context, |ui| {
                ui.label("В текущем алгоритме есть несохранённые изменения.");
                ui.horizontal(|ui| {
                    if ui.button("Сохранить и продолжить").clicked() {
                        app.save_current();
                        if !app.document.is_dirty() {
                            if let Some(document) = app.pending_document.take() {
                                app.load_document(document);
                            }
                        }
                    }
                    if ui.button("Отбросить").clicked() {
                        if let Some(document) = app.pending_document.take() {
                            app.load_document(document);
                        }
                    }
                    if ui.button("Остаться").clicked() {
                        app.pending_document = None;
                    }
                });
            });
    }
    if let Some(path) = app.overwrite_path.clone() {
        egui::Window::new("Подтвердите перезапись")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(context, |ui| {
                ui.label(format!(
                    "Файл {} уже существует. Перезаписать его?",
                    path.display()
                ));
                ui.horizontal(|ui| {
                    if ui.button("Перезаписать").clicked() {
                        app.overwrite_path = None;
                        app.save_to(path);
                    }
                    if ui.button("Отмена").clicked() {
                        app.overwrite_path = None;
                    }
                });
            });
    }
    if app.show_rename {
        egui::Window::new("Переименовать алгоритм")
            .collapsible(false)
            .resizable(false)
            .show(context, |ui| {
                ui.add(egui::TextEdit::singleline(&mut app.rename_name).hint_text("Новое имя.rs"));
                ui.horizontal(|ui| {
                    if ui.button("Переименовать").clicked() {
                        app.rename_current();
                    }
                    if ui.button("Отмена").clicked() {
                        app.show_rename = false;
                    }
                });
            });
    }
}

fn home_panel(app: &mut WorkshopApp, ui: &mut egui::Ui) {
    let progress = app.academy.progress_summary();
    ui.add_space(28.0);
    ui.label(
        RichText::new("RUST ARENA / ALPHA 0.1")
            .small()
            .color(Color32::from_rgb(229, 129, 79)),
    );
    ui.heading(
        RichText::new(format!("Добро пожаловать, {}", app.profile.display_name())).size(30.0),
    );
    ui.label("Изучайте Rust, пишите алгоритмы и наблюдайте за их решениями на арене.");
    ui.add_space(24.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if ui
            .add_sized(
                [222.0, 46.0],
                egui::Button::new(RichText::new("Продолжить обучение").size(17.0))
                    .fill(Color32::from_rgb(157, 73, 39)),
            )
            .clicked()
        {
            app.page = Page::Academy;
        }
        if ui
            .add_sized(
                [208.0, 46.0],
                egui::Button::new(RichText::new("Открыть Мастерскую").size(17.0)),
            )
            .clicked()
        {
            app.page = Page::Workshop;
        }
        if ui
            .add_sized(
                [170.0, 46.0],
                egui::Button::new(RichText::new("Сетевая арена").size(17.0)),
            )
            .clicked()
        {
            app.page = Page::Arena;
        }
    });
    ui.add_space(28.0);
    ui.separator();
    ui.add_space(12.0);
    ui.columns(2, |columns| {
        columns[0].heading("Обучение");
        columns[0].label(format!(
            "{} из {} уроков завершено",
            progress.completed_lessons, progress.total_lessons
        ));
        columns[0].add(
            egui::ProgressBar::new(f32::from(progress.percent) / 100.0)
                .desired_width(260.0)
                .text(format!("{}%", progress.percent)),
        );
        columns[0].add_space(12.0);
        columns[0].label(format!("Локальные алгоритмы: {}", app.saved_files.len()));
        columns[0].label(format!("Текущий файл: {}", app.document.name));

        columns[1].heading("Состояние");
        columns[1].label(if app.online.connected() {
            "Сервер: подключён"
        } else {
            "Сервер: не подключён"
        });
        columns[1].label("Сетевая игра использует доверенные Native-алгоритмы.");
        columns[1].label("Загрузка сетевого WASM отключена до проверки изоляции.");
        columns[1].add_space(12.0);
        if columns[1].button("Профиль и локальный прогресс").clicked() {
            app.page = Page::Profile;
        }
    });
    ui.add_space(24.0);
    ui.label(RichText::new("Локальная учебная версия. Для компиляции своих алгоритмов нужен установленный Rust toolchain.").small().weak());
}

fn status_color(app: &WorkshopApp) -> Color32 {
    match app.compile_state {
        CompileState::Ready if app.is_current_compiled() => Color32::from_rgb(118, 205, 157),
        CompileState::Failed => Color32::from_rgb(235, 119, 108),
        CompileState::Compiling => Color32::from_rgb(229, 174, 104),
        _ => Color32::from_rgb(155, 163, 173),
    }
}

fn snake_color(id: usize) -> Color32 {
    [
        Color32::from_rgb(89, 205, 154),
        Color32::from_rgb(96, 162, 228),
        Color32::from_rgb(235, 169, 90),
        Color32::from_rgb(215, 117, 153),
        Color32::from_rgb(165, 137, 224),
    ][id.saturating_sub(1) % 5]
}

fn direction_name(direction: arena_core::Direction) -> &'static str {
    match direction {
        arena_core::Direction::Up => "вверх",
        arena_core::Direction::Right => "вправо",
        arena_core::Direction::Down => "вниз",
        arena_core::Direction::Left => "влево",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workshop_speed_steps_are_fixed_and_bounded() {
        assert_eq!(SPEEDS, [0.25, 0.5, 1.0, 2.0, 4.0]);
    }
}
