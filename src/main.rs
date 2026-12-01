use macroquad::prelude::*;
use snake_evolution::{core::{Direction, GameConfig, GameState, InputCommand}, Game};
use std::time::Duration;

fn window_conf() -> Conf {
    Conf {
        window_title: "SNAKE: Evolution — core prototype".to_owned(),
        window_width: 1100,
        window_height: 760,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = match Game::new(GameConfig::default(), 0x5EED) {
        Ok(game) => game,
        Err(error) => {
            eprintln!("Не удалось создать игровую сессию: {error}");
            return;
        }
    };

    loop {
        if is_key_pressed(KeyCode::Escape) { break; }
        if is_key_pressed(KeyCode::Enter) { game.handle_command(InputCommand::Start); }
        if is_key_pressed(KeyCode::Space) { game.handle_command(InputCommand::TogglePause); }
        if is_key_pressed(KeyCode::R) { game.handle_command(InputCommand::Restart); }
        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            game.handle_command(InputCommand::ChangeDirection(Direction::Up));
        }
        if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            game.handle_command(InputCommand::ChangeDirection(Direction::Down));
        }
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
            game.handle_command(InputCommand::ChangeDirection(Direction::Left));
        }
        if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
            game.handle_command(InputCommand::ChangeDirection(Direction::Right));
        }

        let delta = Duration::from_secs_f32(get_frame_time().max(0.0));
        game.advance(delta);
        let snapshot = game.snapshot();
        clear_background(Color::from_rgba(12, 17, 25, 255));
        snake_evolution::render::draw(&snapshot);
        draw_sidebar(&snapshot);
        next_frame().await;
    }
}

fn draw_sidebar(snapshot: &snake_evolution::GameSnapshot) {
    let x = (screen_width() - 235.0).max(16.0);
    let mut y = 52.0;
    let line = 27.0;
    let state = match snapshot.state {
        GameState::Ready => "Ожидание",
        GameState::Running => "Игра идёт",
        GameState::Paused => "Пауза",
        GameState::GameOver => "Поражение",
        GameState::Victory => "Победа",
    };
    draw_text("SNAKE: Evolution", x, y, 26.0, WHITE);
    y += line * 1.6;
    draw_text(&format!("Состояние: {state}"), x, y, 20.0, WHITE);
    y += line;
    draw_text(&format!("Счёт: {}", snapshot.stats.score), x, y, 20.0, WHITE);
    y += line;
    draw_text(&format!("Длина: {}", snapshot.stats.snake_length), x, y, 20.0, WHITE);
    y += line;
    draw_text(&format!("Скорость: {:.1} кл/с", snapshot.speed_cells_per_second), x, y, 20.0, WHITE);
    y += line;
    draw_text(&format!("Еды: {}", snapshot.stats.food_eaten), x, y, 20.0, WHITE);
    y += line;
    draw_text(&format!("Время: {:.1} с", snapshot.stats.active_time.as_secs_f64()), x, y, 20.0, WHITE);
    y += line * 2.0;
    draw_text("Управление", x, y, 21.0, Color::from_rgba(123, 236, 168, 255));
    y += line;
    for hint in ["WASD / стрелки — движение", "Enter — начать", "Space — пауза", "R — перезапуск", "Esc — выход"] {
        draw_text(hint, x, y, 17.0, LIGHTGRAY);
        y += 23.0;
    }
}

