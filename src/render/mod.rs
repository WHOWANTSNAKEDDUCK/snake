//! Временный Macroquad-рендерер. Ядро передаёт ему только копию GameSnapshot.

use macroquad::prelude::*;

use crate::core::{GameSnapshot, Position};

/// Рисует сетку, препятствия, еду и интерполированные сегменты змейки.
pub fn draw(snapshot: &GameSnapshot) {
    let window_width = screen_width();
    let window_height = screen_height();
    let panel_width = 250.0_f32.min(window_width * 0.35);
    let available_width = (window_width - panel_width - 56.0).max(120.0);
    let available_height = (window_height - 90.0).max(120.0);
    let cell_size = (available_width / f32::from(snapshot.board_width))
        .min(available_height / f32::from(snapshot.board_height))
        .max(1.0);
    let board_width = cell_size * f32::from(snapshot.board_width);
    let board_height = cell_size * f32::from(snapshot.board_height);
    let board_x = 24.0 + ((available_width - board_width) * 0.5).max(0.0);
    let board_y = 56.0 + ((available_height - board_height) * 0.5).max(0.0);

    draw_rectangle(board_x, board_y, board_width, board_height, Color::from_rgba(19, 27, 38, 255));
    for column in 0..=snapshot.board_width {
        let x = board_x + f32::from(column) * cell_size;
        draw_line(x, board_y, x, board_y + board_height, 1.0, Color::from_rgba(43, 55, 69, 255));
    }
    for row in 0..=snapshot.board_height {
        let y = board_y + f32::from(row) * cell_size;
        draw_line(board_x, y, board_x + board_width, y, 1.0, Color::from_rgba(43, 55, 69, 255));
    }

    for position in &snapshot.obstacles {
        draw_cell(board_x, board_y, cell_size, *position, Color::from_rgba(103, 113, 127, 255));
    }
    if let Some(food) = snapshot.food {
        let inset = cell_size * 0.2;
        draw_rectangle(
            board_x + food.position.x as f32 * cell_size + inset,
            board_y + food.position.y as f32 * cell_size + inset,
            cell_size - inset * 2.0,
            cell_size - inset * 2.0,
            Color::from_rgba(246, 93, 93, 255),
        );
    }
    for (index, current) in snapshot.snake_segments.iter().enumerate() {
        let previous = snapshot.previous_snake_segments.get(index).copied().unwrap_or(*current);
        let x = previous.x as f32 + (current.x - previous.x) as f32 * snapshot.interpolation_alpha;
        let y = previous.y as f32 + (current.y - previous.y) as f32 * snapshot.interpolation_alpha;
        let inset = cell_size * 0.08;
        let color = if index == 0 {
            Color::from_rgba(123, 236, 168, 255)
        } else {
            Color::from_rgba(62, 190, 123, 255)
        };
        draw_rectangle(
            board_x + x * cell_size + inset,
            board_y + y * cell_size + inset,
            cell_size - inset * 2.0,
            cell_size - inset * 2.0,
            color,
        );
    }
}

fn draw_cell(origin_x: f32, origin_y: f32, cell_size: f32, position: Position, color: Color) {
    let inset = cell_size * 0.08;
    draw_rectangle(
        origin_x + position.x as f32 * cell_size + inset,
        origin_y + position.y as f32 * cell_size + inset,
        cell_size - inset * 2.0,
        cell_size - inset * 2.0,
        color,
    );
}

