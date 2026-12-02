use std::collections::BTreeMap;

use arena_core::{ArenaSnapshot, Direction, MatchState, SnakeId, SnakeSnapshot, SnakeStatus};
use macroquad::prelude::*;

const GRID: Color = Color::new(0.13, 0.17, 0.22, 1.0);
const PANEL: Color = Color::new(0.065, 0.09, 0.125, 1.0);
const PALETTE: [Color; 8] = [
    Color::new(0.28, 0.88, 0.63, 1.0),
    Color::new(0.35, 0.68, 1.0, 1.0),
    Color::new(1.0, 0.72, 0.32, 1.0),
    Color::new(0.9, 0.43, 0.66, 1.0),
    Color::new(0.7, 0.59, 1.0, 1.0),
    Color::new(0.38, 0.85, 0.9, 1.0),
    Color::new(0.95, 0.53, 0.33, 1.0),
    Color::new(0.76, 0.82, 0.44, 1.0),
];

/// Копия сведений о вызываемом алгоритме для отладочной панели.
#[derive(Clone, Debug)]
pub struct BotDisplayInfo {
    /// Отображаемое имя алгоритма.
    pub name: String,
    /// Native или WASM.
    pub kind: &'static str,
    /// Статус компиляции или пометка встроенного бота.
    pub compilation_status: &'static str,
    /// Состояние исполнения.
    pub execution_status: &'static str,
    /// Последнее успешно выбранное направление.
    pub last_direction: Option<Direction>,
    /// Количество успешных решений.
    pub calls: u64,
    /// Последняя ошибка, если она возникла.
    pub error: Option<String>,
}

pub fn draw(
    snapshot: &ArenaSnapshot,
    bots: &BTreeMap<SnakeId, BotDisplayInfo>,
    speed: f64,
    seed: u64,
    message: &str,
) {
    let panel_width = 300.0_f32.min(screen_width() * 0.34);
    let available_width = (screen_width() - panel_width - 44.0).max(100.0);
    let available_height = (screen_height() - 112.0).max(100.0);
    let cell = (available_width / f32::from(snapshot.board_width))
        .min(available_height / f32::from(snapshot.board_height))
        .max(1.0);
    let board_width = cell * f32::from(snapshot.board_width);
    let board_height = cell * f32::from(snapshot.board_height);
    let board_x = 24.0 + ((available_width - board_width) * 0.5).max(0.0);
    let board_y = 68.0 + ((available_height - board_height) * 0.5).max(0.0);

    draw_text(
        "RUST ARENA",
        24.0,
        34.0,
        24.0,
        Color::new(0.47, 0.93, 0.72, 1.0),
    );
    draw_text("SIMULATION / DEBUG", 182.0, 33.0, 15.0, GRAY);
    draw_rectangle(
        board_x,
        board_y,
        board_width,
        board_height,
        Color::new(0.055, 0.075, 0.10, 1.0),
    );
    for column in 0..=snapshot.board_width {
        let x = board_x + f32::from(column) * cell;
        draw_line(x, board_y, x, board_y + board_height, 1.0, GRID);
    }
    for row in 0..=snapshot.board_height {
        let y = board_y + f32::from(row) * cell;
        draw_line(board_x, y, board_x + board_width, y, 1.0, GRID);
    }

    for obstacle in &snapshot.obstacles {
        draw_cell(
            board_x,
            board_y,
            cell,
            *obstacle,
            Color::new(0.31, 0.36, 0.43, 1.0),
            0.08,
        );
    }
    for food in &snapshot.food {
        let center_x = board_x + (food.position.x as f32 + 0.5) * cell;
        let center_y = board_y + (food.position.y as f32 + 0.5) * cell;
        draw_circle(
            center_x,
            center_y,
            cell * 0.29,
            Color::new(1.0, 0.36, 0.34, 1.0),
        );
    }
    for snake in &snapshot.snakes {
        let mut color = color_for(snake.id);
        if matches!(&snake.status, SnakeStatus::Dead(_)) {
            color.a = 0.34;
        }
        for (index, segment) in snake.segments.iter().enumerate().rev() {
            let shade = if index == 0 {
                color
            } else {
                Color::new(color.r * 0.72, color.g * 0.72, color.b * 0.72, color.a)
            };
            draw_cell(
                board_x,
                board_y,
                cell,
                *segment,
                shade,
                if index == 0 { 0.04 } else { 0.11 },
            );
        }
        if snake.length > 0 {
            let head = snake.head;
            let cx = board_x + (head.x as f32 + 0.5) * cell;
            let cy = board_y + (head.y as f32 + 0.5) * cell;
            draw_circle(cx, cy, cell * 0.12, Color::new(0.92, 0.97, 0.98, 0.95));
        }
    }

    let panel_x = screen_width() - panel_width;
    draw_rectangle(panel_x, 0.0, panel_width, screen_height(), PANEL);
    draw_line(panel_x, 0.0, panel_x, screen_height(), 1.0, GRID);
    draw_sidebar(
        snapshot,
        bots,
        panel_x + 20.0,
        panel_width - 36.0,
        speed,
        seed,
        message,
    );
    draw_text(
        "Space pause   N step   R reset   T new seed   +/- speed",
        24.0,
        screen_height() - 20.0,
        15.0,
        LIGHTGRAY,
    );
}

fn draw_sidebar(
    snapshot: &ArenaSnapshot,
    bots: &BTreeMap<SnakeId, BotDisplayInfo>,
    x: f32,
    width: f32,
    speed: f64,
    seed: u64,
    message: &str,
) {
    let mut y = 42.0;
    draw_text("MATCH", x, y, 15.0, Color::new(0.45, 0.57, 0.68, 1.0));
    y += 30.0;
    draw_text(state_name(snapshot.state), x, y, 23.0, WHITE);
    y += 30.0;
    draw_text(
        format!(
            "Step {:>6}     Alive {}",
            snapshot.logical_step, snapshot.survivors
        ),
        x,
        y,
        17.0,
        LIGHTGRAY,
    );
    y += 26.0;
    draw_text(
        format!("Speed {:.2}x    Seed {:016X}", speed, seed),
        x,
        y,
        15.0,
        GRAY,
    );
    y += 31.0;
    draw_line(x, y, x + width, y, 1.0, GRID);
    y += 24.0;
    draw_text("ALGORITHMS", x, y, 15.0, Color::new(0.45, 0.57, 0.68, 1.0));
    y += 22.0;

    for snake in &snapshot.snakes {
        draw_rectangle(x, y - 14.0, 5.0, 48.0, color_for(snake.id));
        let bot = bots.get(&snake.id);
        let name = bot
            .map(|bot| bot.name.clone())
            .unwrap_or_else(|| snake.name.clone());
        draw_text(&name, x + 14.0, y, 18.0, WHITE);
        y += 22.0;
        draw_text(
            format!("Score {:>4}    Length {:>3}", snake.score, snake.length),
            x + 14.0,
            y,
            15.0,
            LIGHTGRAY,
        );
        y += 20.0;
        draw_text(status_name(snake), x + 14.0, y, 14.0, status_color(snake));
        y += 19.0;
        if let Some(bot) = bot {
            let last = bot.last_direction.map(direction_name).unwrap_or("—");
            draw_text(
                format!(
                    "{} · {} · {} · calls {} · {}",
                    bot.kind, bot.compilation_status, bot.execution_status, bot.calls, last
                ),
                x + 14.0,
                y,
                12.0,
                GRAY,
            );
            y += 17.0;
            if let Some(error) = &bot.error {
                let short = error.chars().take(42).collect::<String>();
                draw_text(
                    format!("Error: {short}"),
                    x + 14.0,
                    y,
                    12.0,
                    Color::new(1.0, 0.53, 0.42, 1.0),
                );
                y += 16.0;
            }
        }
        y += 14.0;
    }

    if let Some(result) = &snapshot.result {
        y += 2.0;
        draw_line(x, y, x + width, y, 1.0, GRID);
        y += 24.0;
        draw_text("RESULT", x, y, 15.0, Color::new(0.45, 0.57, 0.68, 1.0));
        y += 26.0;
        let winner = result
            .winner
            .and_then(|id| snapshot.snakes.iter().find(|snake| snake.id == id));
        draw_text(
            winner
                .map(|snake| format!("Winner: {}", snake.name))
                .unwrap_or_else(|| "Draw / no survivor".to_owned())
                .as_str(),
            x,
            y,
            18.0,
            Color::new(0.48, 0.93, 0.72, 1.0),
        );
    }

    let help_y = screen_height() - 220.0;
    draw_line(x, help_y, x + width, help_y, 1.0, GRID);
    draw_text(
        "Training scenarios",
        x,
        help_y + 25.0,
        15.0,
        Color::new(0.45, 0.57, 0.68, 1.0),
    );
    draw_text(
        "0 Arena    1 Direct path",
        x,
        help_y + 49.0,
        15.0,
        LIGHTGRAY,
    );
    draw_text("2 Obstacle detour", x, help_y + 70.0, 15.0, LIGHTGRAY);
    draw_text("3 Simple maze", x, help_y + 91.0, 15.0, LIGHTGRAY);
    if !message.is_empty() {
        draw_text(
            message,
            x,
            screen_height() - 20.0,
            14.0,
            Color::new(1.0, 0.58, 0.43, 1.0),
        );
    }
}

fn draw_cell(
    x: f32,
    y: f32,
    cell: f32,
    position: arena_core::Position,
    color: Color,
    inset_fraction: f32,
) {
    let inset = cell * inset_fraction;
    draw_rectangle(
        x + position.x as f32 * cell + inset,
        y + position.y as f32 * cell + inset,
        (cell - inset * 2.0).max(0.5),
        (cell - inset * 2.0).max(0.5),
        color,
    );
}

fn color_for(id: SnakeId) -> Color {
    PALETTE[id.0.saturating_sub(1) as usize % PALETTE.len()]
}

fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Up => "Up",
        Direction::Right => "Right",
        Direction::Down => "Down",
        Direction::Left => "Left",
    }
}

fn state_name(state: MatchState) -> &'static str {
    match state {
        MatchState::Ready => "READY",
        MatchState::Running => "RUNNING",
        MatchState::Paused => "PAUSED",
        MatchState::Finished => "FINISHED",
    }
}

fn status_name(snake: &SnakeSnapshot) -> String {
    match &snake.status {
        SnakeStatus::Alive => format!("Active · {} steps", snake.steps_alive),
        SnakeStatus::Dead(reason) => format!("Eliminated · {reason:?}"),
    }
}

fn status_color(snake: &SnakeSnapshot) -> Color {
    if matches!(&snake.status, SnakeStatus::Alive) {
        Color::new(0.45, 0.86, 0.66, 1.0)
    } else {
        Color::new(0.95, 0.49, 0.43, 1.0)
    }
}
