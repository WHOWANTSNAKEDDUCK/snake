mod bots;
mod render;
mod workshop;

use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use arena_core::{
    training_scenario, Arena, ArenaConfig, ArenaError, BotAction, Direction, MatchState, Position,
    SnakeConfig, SnakeId, SnakeStatus, TrainingScenarioKind,
};
use bot_engine::{BotCompiler, BotEngine, BotError, BotLimits, CompiledBot, WasmBot};
use bots::{DemoBot, GreedyBot, RandomBot, SurvivalBot, WallFollowerBot};
use macroquad::prelude::*;

use crate::render::BotDisplayInfo;

struct DebugApp {
    arena: Arena,
    bots: BTreeMap<SnakeId, BotController>,
    user_program: Option<CompiledBot>,
    mode: DemoMode,
    seed: u64,
    speed: f64,
}

enum BotController {
    Native {
        bot: Box<dyn DemoBot>,
        calls: u64,
        last_direction: Option<Direction>,
    },
    Wasm {
        bot: Box<WasmBot>,
        name: String,
        last_direction: Option<Direction>,
        error: Option<String>,
    },
}

impl BotController {
    fn decide(&mut self, observation: &arena_core::BotObservation) -> Result<Direction, String> {
        match self {
            Self::Native {
                bot,
                calls,
                last_direction,
            } => {
                let direction = bot.decide(observation);
                *calls = calls.saturating_add(1);
                *last_direction = Some(direction);
                Ok(direction)
            }
            Self::Wasm {
                bot,
                last_direction,
                error,
                ..
            } => match bot.decide_observation(observation) {
                Ok(decision) => {
                    *last_direction = Some(decision.direction);
                    Ok(decision.direction)
                }
                Err(failure) => {
                    let message = failure.to_string();
                    *error = Some(message.clone());
                    Err(message)
                }
            },
        }
    }

    fn display(&self) -> BotDisplayInfo {
        match self {
            Self::Native {
                bot,
                calls,
                last_direction,
            } => BotDisplayInfo {
                name: bot.name().to_owned(),
                kind: "Native",
                compilation_status: "built-in",
                execution_status: "ready",
                last_direction: *last_direction,
                calls: *calls,
                error: None,
            },
            Self::Wasm {
                bot,
                name,
                last_direction,
                error,
            } => BotDisplayInfo {
                name: name.clone(),
                kind: "WASM",
                compilation_status: "compiled",
                execution_status: if error.is_some() { "failed" } else { "ready" },
                last_direction: *last_direction,
                calls: bot.calls(),
                error: error.clone(),
            },
        }
    }
}

#[derive(Clone, Copy)]
enum DemoMode {
    Arena,
    Training(TrainingScenarioKind),
}

impl DebugApp {
    fn new(mode: DemoMode, seed: u64, user_program: Option<CompiledBot>) -> Result<Self, String> {
        let arena = match mode {
            DemoMode::Arena => Arena::new(debug_arena_config(), seed),
            DemoMode::Training(kind) => training_scenario(kind, seed),
        }
        .map_err(|error| error.to_string())?;
        let mut app = Self {
            arena,
            bots: BTreeMap::new(),
            user_program,
            mode,
            seed,
            speed: 1.0,
        };
        app.install_bots()?;
        app.arena.start().map_err(|error| error.to_string())?;
        Ok(app)
    }

    fn install_bots(&mut self) -> Result<(), String> {
        self.bots.clear();
        let snake_ids: Vec<_> = self.arena.snakes().iter().map(|snake| snake.id()).collect();
        if let Some(program) = &self.user_program {
            if let Some(snake_id) = snake_ids.first().copied() {
                let name = self
                    .arena
                    .snakes()
                    .iter()
                    .find(|snake| snake.id() == snake_id)
                    .map(|snake| snake.name().to_owned())
                    .unwrap_or_else(|| "Rust Bot".to_owned());
                let bot = program.instantiate().map_err(|error| error.to_string())?;
                self.bots.insert(
                    snake_id,
                    BotController::Wasm {
                        bot: Box::new(bot),
                        name: format!("WASM · {name}"),
                        last_direction: None,
                        error: None,
                    },
                );
            }
            let native: Vec<Box<dyn DemoBot>> = vec![
                Box::new(SurvivalBot),
                Box::new(WallFollowerBot),
                Box::new(RandomBot::new(self.seed ^ 0xA11C_E001)),
                Box::new(GreedyBot),
            ];
            for (snake_id, bot) in snake_ids.iter().copied().skip(1).zip(native) {
                self.bots.insert(
                    snake_id,
                    BotController::Native {
                        bot,
                        calls: 0,
                        last_direction: None,
                    },
                );
            }
            return Ok(());
        }
        match self.mode {
            DemoMode::Arena => {
                let bots: Vec<Box<dyn DemoBot>> = vec![
                    Box::new(GreedyBot) as Box<dyn DemoBot>,
                    Box::new(SurvivalBot),
                    Box::new(WallFollowerBot),
                    Box::new(RandomBot::new(self.seed ^ 0xA11C_E001)),
                ];
                let mappings: Vec<_> = self
                    .arena
                    .snakes()
                    .iter()
                    .zip(bots)
                    .map(|(snake, bot)| (snake.id(), bot))
                    .collect();
                self.bots.extend(mappings.into_iter().map(|(id, bot)| {
                    (
                        id,
                        BotController::Native {
                            bot,
                            calls: 0,
                            last_direction: None,
                        },
                    )
                }));
            }
            DemoMode::Training(_) => {
                for snake in self.arena.snakes() {
                    self.bots.insert(
                        snake.id(),
                        BotController::Native {
                            bot: Box::new(GreedyBot),
                            calls: 0,
                            last_direction: None,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn restart(&mut self, seed: u64) -> Result<(), String> {
        let replacement = Self::new(self.mode, seed, self.user_program.clone())?;
        *self = replacement;
        Ok(())
    }

    fn set_mode(&mut self, mode: DemoMode) -> Result<(), String> {
        let replacement = Self::new(mode, self.seed, self.user_program.clone())?;
        *self = replacement;
        Ok(())
    }

    fn step_once(&mut self) -> Result<(), ArenaError> {
        let active_ids: Vec<_> = self
            .arena
            .snakes()
            .iter()
            .filter(|snake| matches!(snake.status(), SnakeStatus::Alive))
            .map(|snake| snake.id())
            .collect();
        let mut actions = Vec::new();
        let mut disqualified = Vec::new();
        for snake_id in active_ids {
            let Some(observation) = self.arena.observe(snake_id) else {
                continue;
            };
            let decision = self
                .bots
                .get_mut(&snake_id)
                .map(|bot| bot.decide(&observation))
                .unwrap_or(Ok(observation.own_snake.direction));
            match decision {
                Ok(direction) => actions.push(BotAction {
                    snake_id,
                    direction,
                }),
                Err(_) => disqualified.push(snake_id),
            }
        }
        self.arena
            .step_with_disqualified(&actions, &disqualified)
            .map(|_| ())
    }

    fn bot_display(&self) -> BTreeMap<SnakeId, BotDisplayInfo> {
        self.bots
            .iter()
            .map(|(id, bot)| (*id, bot.display()))
            .collect()
    }
}

fn debug_arena_config() -> ArenaConfig {
    let starting_snakes = vec![
        SnakeConfig::straight("Greedy", Position::new(5, 8), 4, Direction::Right)
            .expect("fixed spawn is valid"),
        SnakeConfig::straight("Survival", Position::new(34, 8), 4, Direction::Left)
            .expect("fixed spawn is valid"),
        SnakeConfig::straight("Wall Follower", Position::new(5, 31), 4, Direction::Right)
            .expect("fixed spawn is valid"),
        SnakeConfig::straight("Random", Position::new(34, 31), 4, Direction::Left)
            .expect("fixed spawn is valid"),
    ];
    let obstacles = (12..=17)
        .map(|y| Position::new(19, y))
        .chain((22..=27).map(|y| Position::new(20, y)))
        .collect();
    ArenaConfig {
        max_snakes: 4,
        starting_snakes,
        obstacles,
        initial_food: vec![
            Position::new(12, 8),
            Position::new(27, 12),
            Position::new(12, 29),
            Position::new(27, 31),
        ],
        ..ArenaConfig::default()
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Rust Arena — мастерская алгоритмов".to_owned(),
        window_width: 1280,
        window_height: 860,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let first = arguments
        .first()
        .and_then(|argument| argument.to_str())
        .unwrap_or_default();
    if first == "--debug" || first == "--bot" || first == "--legacy-debug" {
        run_debug_client().await;
    } else {
        workshop::run(arguments).await;
    }
}

async fn run_debug_client() {
    let user_program = match load_user_program() {
        Ok(program) => program,
        Err(error) => {
            eprintln!("Не удалось загрузить WASM-бота: {error}");
            return;
        }
    };
    let mut app = match DebugApp::new(DemoMode::Arena, 0x5EED, user_program) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Не удалось создать Rust Arena: {error}");
            return;
        }
    };
    let mut message = String::new();

    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }
        if is_key_pressed(KeyCode::Space) {
            app.arena.toggle_pause();
        }
        if is_key_pressed(KeyCode::N) && app.arena.state() == MatchState::Paused {
            if let Err(error) = app.step_once() {
                message = error.to_string();
            }
        }
        if is_key_pressed(KeyCode::R) {
            if let Err(error) = app.restart(app.seed) {
                message = error;
            }
        }
        if is_key_pressed(KeyCode::T) {
            let next_seed = app.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            if let Err(error) = app.restart(next_seed) {
                message = error;
            }
        }
        if is_key_pressed(KeyCode::Equal) {
            app.speed = (app.speed + 0.25).min(8.0);
        }
        if is_key_pressed(KeyCode::Minus) {
            app.speed = (app.speed - 0.25).max(0.25);
        }
        if is_key_pressed(KeyCode::Key1) {
            if let Err(error) = app.set_mode(DemoMode::Training(TrainingScenarioKind::DirectPath)) {
                message = error;
            }
        }
        if is_key_pressed(KeyCode::Key2) {
            if let Err(error) =
                app.set_mode(DemoMode::Training(TrainingScenarioKind::ObstacleDetour))
            {
                message = error;
            }
        }
        if is_key_pressed(KeyCode::Key3) {
            if let Err(error) = app.set_mode(DemoMode::Training(TrainingScenarioKind::SimpleMaze)) {
                message = error;
            }
        }
        if is_key_pressed(KeyCode::Key0) {
            if let Err(error) = app.set_mode(DemoMode::Arena) {
                message = error;
            }
        }

        if app.arena.state() == MatchState::Running {
            let delta = Duration::from_secs_f64(f64::from(get_frame_time().max(0.0)) * app.speed);
            let (arena, bots) = (&mut app.arena, &mut app.bots);
            arena.advance_with_outcomes(delta, |snake_id, observation| {
                bots.get_mut(&snake_id)
                    .map(|bot| bot.decide(observation))
                    .unwrap_or(Ok(observation.own_snake.direction))
            });
        }

        let snapshot = app.arena.snapshot();
        let bot_display = app.bot_display();
        clear_background(Color::from_rgba(9, 14, 21, 255));
        render::draw(&snapshot, &bot_display, app.speed, app.seed, &message);
        next_frame().await;
    }
}

fn load_user_program() -> Result<Option<CompiledBot>, String> {
    let mut arguments = std::env::args_os().skip(1);
    let Some(mut argument) = arguments.next() else {
        return Ok(None);
    };
    if argument == "--debug" || argument == "--legacy-debug" {
        let Some(next) = arguments.next() else {
            return Ok(None);
        };
        argument = next;
    }
    let (flag, compile_sdk) = match argument.to_str() {
        Some("--bot") => ("--bot", false),
        Some("--sdk-bot") => ("--sdk-bot", true),
        _ => {
            return Err("использование: cargo run -p rust-arena-client -- [--bot путь/к/legacy.rs | --sdk-bot путь/к/алгоритму.rs]".to_owned());
        }
    };
    let path = arguments
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| format!("после {flag} укажите путь к исходному файлу Rust"))?;
    if arguments.next().is_some() {
        return Err(format!("поддерживается только один аргумент {flag} <путь>"));
    }

    let compiler = BotCompiler::default();
    let result = if compile_sdk {
        compiler.compile_sdk_file(&path)
    } else {
        compiler.compile_file(&path)
    };
    let compilation = match result {
        Ok(result) => result,
        Err(error) => {
            if let BotError::CompilationFailed { diagnostics, .. } = &error {
                for diagnostic in diagnostics {
                    let position = match (diagnostic.line_start, diagnostic.column_start) {
                        (Some(line), Some(column)) => format!(
                            "{}:{line}:{column}",
                            diagnostic.file.as_deref().unwrap_or("bot.rs")
                        ),
                        _ => diagnostic
                            .file
                            .clone()
                            .unwrap_or_else(|| "bot.rs".to_owned()),
                    };
                    eprintln!(
                        "{position}: {}{}: {}",
                        diagnostic.level,
                        diagnostic
                            .code
                            .as_ref()
                            .map(|code| format!("[{code}]"))
                            .unwrap_or_default(),
                        diagnostic.message
                    );
                    for suggestion in &diagnostic.suggestions {
                        eprintln!("  {suggestion}");
                    }
                }
            }
            return Err(error.to_string());
        }
    };
    for diagnostic in &compilation.diagnostics {
        if diagnostic.level == "warning" {
            eprintln!("rustc warning: {}", diagnostic.message);
        }
    }

    let engine = BotEngine::new(BotLimits::default()).map_err(|error| error.to_string())?;
    engine
        .load_module(&compilation.wasm)
        .map(Some)
        .map_err(|error| error.to_string())
}
