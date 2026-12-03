use super::egui;
use egui::{
    text::{CCursor, CCursorRange},
    Color32, FontId, Id, Pos2, TextEdit, Vec2,
};
use egui_extras::syntax_highlighting::{highlight, CodeTheme};

use super::document::Document;

pub(super) fn show(
    ui: &mut egui::Ui,
    document: &mut Document,
    focus_line: &mut Option<usize>,
) -> bool {
    show_with_rows(ui, document, focus_line, 22)
}

pub(super) fn show_with_rows(
    ui: &mut egui::Ui,
    document: &mut Document,
    focus_line: &mut Option<usize>,
    rows: usize,
) -> bool {
    let before = document.text.clone();
    let id = Id::new("rust-arena-workshop-editor");
    let longest_line = document
        .text
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let min_content_width = (longest_line as f32 * 8.5 + 80.0).max(ui.available_width());
    egui::ScrollArea::both()
        .id_salt("workshop-code-scroll")
        .show(ui, |ui| {
            ui.set_min_width(min_content_width);
            let theme = CodeTheme::from_memory(ui.ctx(), ui.style());
            let mut layouter = |ui: &egui::Ui, source: &str, wrap_width: f32| {
                let mut job = highlight(ui.ctx(), ui.style(), &theme, source, "rs");
                job.wrap.max_width = wrap_width;
                ui.fonts(|fonts| fonts.layout_job(job))
            };
            let output = TextEdit::multiline(&mut document.text)
                .id(id)
                .code_editor()
                .desired_rows(rows)
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(52.0, 9.0))
                .frame(true)
                .layouter(&mut layouter)
                .show(ui);

            let current_line = output
                .cursor_range
                .map(|range| {
                    document
                        .text
                        .chars()
                        .take(range.primary.ccursor.index)
                        .filter(|character| *character == '\n')
                        .count()
                        + 1
                })
                .unwrap_or(1);
            let painter = ui.painter().with_clip_rect(output.text_clip_rect);
            let number_x = output.response.rect.left() + 11.0;
            let mut line_number = 1usize;
            let mut first_row_of_line = true;
            for row in &output.galley.rows {
                let row_rect = row.rect.translate(output.galley_pos.to_vec2());
                if line_number == current_line {
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            Pos2::new(output.response.rect.left(), row_rect.top()),
                            Vec2::new(output.response.rect.width(), row_rect.height()),
                        ),
                        0.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 7),
                    );
                }
                if first_row_of_line {
                    painter.text(
                        Pos2::new(number_x, row_rect.top()),
                        egui::Align2::LEFT_TOP,
                        line_number.to_string(),
                        FontId::new(13.0, egui::FontFamily::Monospace),
                        if line_number == current_line {
                            Color32::from_rgb(220, 133, 87)
                        } else {
                            Color32::from_rgb(115, 121, 130)
                        },
                    );
                }
                if row.ends_with_newline {
                    line_number += 1;
                }
                first_row_of_line = row.ends_with_newline;
            }

            if let Some(target_line) = focus_line.take() {
                let char_index = document
                    .text
                    .split('\n')
                    .take(target_line.saturating_sub(1))
                    .map(|line| line.chars().count() + 1)
                    .sum::<usize>();
                let mut state = output.state;
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(char_index))));
                state.store(ui.ctx(), id);
                output.response.request_focus();
            }
        });
    document.text != before
}
