mod bots;
mod render;

use std::{collections::BTreeMap, time::Duration};

use arena_core::{
    training_scenario, Arena, ArenaConfig, ArenaError, BotAction, Direction, MatchState,
    Position, SnakeConfig, SnakeId, SnakeStatus, TrainingScenarioKind,
};
use bots::{DemoBot, GreedyBot, RandomBot, SurvivalBot, WallFollowerBot};
use macroquad::prelude::*;

struct DebugApp {
    arena: Arena,
    bots: BTreeMap<SnakeId, Box<dyn DemoBot>>,
    mode: DemoMode,
    seed: u64,
    speed: f64,
}

#[derive(Clone, Copy)]
enum DemoMode {
    Arena,
    Training(TrainingScenarioKind),
}

impl DebugApp {
    fn new(mode: DemoMode, seed: u64) -> Result<Self, String> {
        let arena = match mode {
            DemoMode::Arena => Arena::new(debug_arena_config(), seed),
            DemoMode::Training(kind) => training_scenario(kind, seed),
        }.map_err(|error| error.to_string())?;
        let mut app = Self { arena, bots: BTreeMap::new(), mode, seed, speed: 1.0 };
        app.install_bots();
        app.arena.start().map_err(|error| error.to_string())?;
        Ok(app)
    }

    fn install_bots(&mut self) {
        self.bots.clear();
        match self.mode {
            DemoMode::Arena => {
                let bots: Vec<Box<dyn DemoBot>> = vec![
                    Box::new(GreedyBot) as Box<dyn DemoBot>,
                    Box::new(SurvivalBot),
                    Box::new(WallFollowerBot),
                    Box::new(RandomBot::new(self.seed ^ 0xA11C_E001)),
                ];
                let mappings: Vec<_> = self.arena.snakes().iter().zip(bots)
                    .map(|(snake, bot)| (snake.id(), bot))
                    .collect();
                self.bots.extend(mappings);
            }
            DemoMode::Training(_) => {
                for snake in self.arena.snakes() {
                    self.bots.insert(snake.id(), Box::new(GreedyBot));
                }
            }
        }
    }

    fn restart(&mut self, seed: u64) -> Result<(), String> {
        let replacement = Self::new(self.mode, seed)?;
        *self = replacement;
        Ok(())
    }

    fn set_mode(&mut self, mode: DemoMode) -> Result<(), String> {
        let replacement = Self::new(mode, self.seed)?;
        *self = replacement;
        Ok(())
    }

    fn step_once(&mut self) -> Result<(), ArenaError> {
        let active_ids: Vec<_> = self.arena.snakes().iter()
            .filter(|snake| matches!(snake.status(), SnakeStatus::Alive))
            .map(|snake| snake.id())
            .collect();
        let actions: Vec<_> = active_ids.into_iter().filter_map(|snake_id| {
            let observation = self.arena.observe(snake_id)?;
            let direction = self.bots.get_mut(&snake_id)
                .map(|bot| bot.decide(&observation))
                .unwrap_or(observation.own_snake.direction);
            Some(BotAction { snake_id, direction })
        }).collect();
        self.arena.step(&actions).map(|_| ())
    }
}

fn debug_arena_config() -> ArenaConfig {
    let starting_snakes = vec![
        SnakeConfig::straight("Greedy", Position::new(5, 8), 4, Direction::Right).expect("fixed spawn is valid"),
        SnakeConfig::straight("Survival", Position::new(34, 8), 4, Direction::Left).expect("fixed spawn is valid"),
        SnakeConfig::straight("Wall Follower", Position::new(5, 31), 4, Direction::Right).expect("fixed spawn is valid"),
        SnakeConfig::straight("Random", Position::new(34, 31), 4, Direction::Left).expect("fixed spawn is valid"),
    ];
    let obstacles = (12..=17).map(|y| Position::new(19, y))
        .chain((22..=27).map(|y| Position::new(20, y)))
        .collect();
    ArenaConfig {
        max_snakes: 4,
        starting_snakes,
        obstacles,
        initial_food: vec![Position::new(12, 8), Position::new(27, 12), Position::new(12, 29), Position::new(27, 31)],
        ..ArenaConfig::default()
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Rust Arena — algorithm debug client".to_owned(),
        window_width: 1280,
        window_height: 860,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = match DebugApp::new(DemoMode::Arena, 0x5EED) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Не удалось создать Rust Arena: {error}");
            return;
        }
    };
    let mut message = String::new();

    loop {
        if is_key_pressed(KeyCode::Escape) { break; }
        if is_key_pressed(KeyCode::Space) { app.arena.toggle_pause(); }
        if is_key_pressed(KeyCode::N) && app.arena.state() == MatchState::Paused {
            if let Err(error) = app.step_once() { message = error.to_string(); }
        }
        if is_key_pressed(KeyCode::R) {
            if let Err(error) = app.restart(app.seed) { message = error; }
        }
        if is_key_pressed(KeyCode::T) {
            let next_seed = app.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            if let Err(error) = app.restart(next_seed) { message = error; }
        }
        if is_key_pressed(KeyCode::Equal) {
            app.speed = (app.speed + 0.25).min(8.0);
        }
        if is_key_pressed(KeyCode::Minus) {
            app.speed = (app.speed - 0.25).max(0.25);
        }
        if is_key_pressed(KeyCode::Key1) {
            if let Err(error) = app.set_mode(DemoMode::Training(TrainingScenarioKind::DirectPath)) { message = error; }
        }
        if is_key_pressed(KeyCode::Key2) {
            if let Err(error) = app.set_mode(DemoMode::Training(TrainingScenarioKind::ObstacleDetour)) { message = error; }
        }
        if is_key_pressed(KeyCode::Key3) {
            if let Err(error) = app.set_mode(DemoMode::Training(TrainingScenarioKind::SimpleMaze)) { message = error; }
        }
        if is_key_pressed(KeyCode::Key0) {
            if let Err(error) = app.set_mode(DemoMode::Arena) { message = error; }
        }

        if app.arena.state() == MatchState::Running {
            let delta = Duration::from_secs_f64(f64::from(get_frame_time().max(0.0)) * app.speed);
            let (arena, bots) = (&mut app.arena, &mut app.bots);
            arena.advance_with(delta, |snake_id, observation| {
                bots.get_mut(&snake_id)
                    .map(|bot| bot.decide(observation))
                    .unwrap_or(observation.own_snake.direction)
            });
        }

        let snapshot = app.arena.snapshot();
        clear_background(Color::from_rgba(9, 14, 21, 255));
        render::draw(&snapshot, &app.bots, app.speed, app.seed, &message);
        next_frame().await;
    }
}
