use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use arena_core::{Arena, BotAction, BotObservation, Direction, MatchState, SnakeId, SnakeStatus};
use bot_engine::CompiledBot;

use crate::{
    AssessmentReport, Lesson, NativeStrategy, ScenarioCatalog, ScenarioPosition, ScenarioResult,
};

/// Кооперативный токен отмены фоновой проверки урока.
#[derive(Clone, Debug, Default)]
pub struct AssessmentCancellation(Arc<AtomicBool>);

impl AssessmentCancellation {
    /// Запрашивает отмену между игровыми шагами.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Проверяет, поступала ли отмена.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Ошибка выполнения учебной проверки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssessmentError {
    Cancelled,
    InvalidScenario { scenario: String, message: String },
    Simulation(String),
}

impl std::fmt::Display for AssessmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "проверка отменена"),
            Self::InvalidScenario { scenario, message } => {
                write!(f, "сценарий {scenario}: {message}")
            }
            Self::Simulation(message) => write!(f, "ошибка симуляции: {message}"),
        }
    }
}

impl std::error::Error for AssessmentError {}

/// Исполняет эталонный/пользовательский модуль во всех сценариях урока.
///
/// Один `CompiledBot` повторно используется как compiled module, но для каждого
/// сценария создаётся новый `Store`/`Instance`. Callback сообщает индекс сценария
/// и текущий логический шаг для отображения прогресса в UI.
pub fn run_lesson_assessment(
    lesson: &Lesson,
    catalog: &ScenarioCatalog,
    program: &CompiledBot,
    cancellation: &AssessmentCancellation,
    mut progress: impl FnMut(&str, usize, usize, u64),
) -> Result<AssessmentReport, AssessmentError> {
    let total = lesson.scenarios.len();
    let mut results = Vec::with_capacity(total);
    let mut errors = Vec::new();
    for (index, reference) in lesson.scenarios.iter().enumerate() {
        if cancellation.is_cancelled() {
            return Err(AssessmentError::Cancelled);
        }
        let definition = catalog.get(&reference.scenario_id).ok_or_else(|| {
            AssessmentError::InvalidScenario {
                scenario: reference.scenario_id.clone(),
                message: "сценарий отсутствует в каталоге".to_owned(),
            }
        })?;
        let result = run_scenario(definition, program, cancellation, |step| {
            progress(&definition.id, index + 1, total, step);
        })?;
        if let Some(error) = &result.execution_error {
            errors.push(format!("{}: {error}", result.scenario_id));
        }
        results.push(result);
    }
    if cancellation.is_cancelled() {
        return Err(AssessmentError::Cancelled);
    }
    Ok(AssessmentReport::evaluate(
        &lesson.criteria,
        results,
        errors,
    ))
}

fn run_scenario(
    definition: &crate::ScenarioDefinition,
    program: &CompiledBot,
    cancellation: &AssessmentCancellation,
    mut progress: impl FnMut(u64),
) -> Result<ScenarioResult, AssessmentError> {
    let config = definition
        .arena_config()
        .map_err(|error| AssessmentError::InvalidScenario {
            scenario: definition.id.clone(),
            message: error.to_string(),
        })?;
    let mut arena = Arena::new(config, definition.seed)
        .map_err(|error| AssessmentError::Simulation(error.to_string()))?;
    arena
        .start()
        .map_err(|error| AssessmentError::Simulation(error.to_string()))?;
    let learner_id = SnakeId(1);
    let mut learner = program
        .instantiate()
        .map_err(|error| AssessmentError::Simulation(error.to_string()))?;
    let mut visited_cells = vec![definition.arena.learner_head];
    let strategies = definition.opponent_strategies();
    let mut execution_error = None;

    while arena.state() == MatchState::Running && arena.logical_step() < definition.max_steps {
        if cancellation.is_cancelled() {
            return Err(AssessmentError::Cancelled);
        }
        let snapshot = arena.snapshot();
        let observations = snapshot
            .snakes
            .iter()
            .filter(|snake| snake.status == SnakeStatus::Alive)
            .filter_map(|snake| {
                arena
                    .observe(snake.id)
                    .map(|observation| (snake.id, observation))
            })
            .collect::<Vec<_>>();
        let mut actions = Vec::with_capacity(observations.len());
        let mut disqualified = Vec::new();
        for (snake_id, observation) in observations {
            if snake_id == learner_id {
                match learner.decide_observation(&observation) {
                    Ok(decision) => actions.push(BotAction {
                        snake_id,
                        direction: decision.direction,
                    }),
                    Err(error) => {
                        execution_error = Some(error.to_string());
                        disqualified.push(snake_id);
                    }
                }
            } else {
                let strategy = strategies
                    .get(&(snake_id.0 as usize - 1))
                    .copied()
                    .unwrap_or(NativeStrategy::Survival);
                actions.push(BotAction {
                    snake_id,
                    direction: native_decision(strategy, &observation),
                });
            }
        }
        arena
            .step_with_disqualified(&actions, &disqualified)
            .map_err(|error| AssessmentError::Simulation(error.to_string()))?;
        progress(arena.logical_step());
        let post_step = arena.snapshot();
        if let Some(snake) = post_step.snakes.iter().find(|snake| snake.id == learner_id) {
            visited_cells.push(ScenarioPosition {
                x: snake.head.x,
                y: snake.head.y,
            });
        }
        let learner_alive = post_step
            .snakes
            .iter()
            .find(|snake| snake.id == learner_id)
            .is_some_and(|snake| snake.status == SnakeStatus::Alive);
        if !learner_alive {
            break;
        }
    }

    let snapshot = arena.snapshot();
    let learner_state = snapshot
        .snakes
        .iter()
        .find(|snake| snake.id == learner_id)
        .ok_or_else(|| {
            AssessmentError::Simulation("ядро не вернуло участника ученика".to_owned())
        })?;
    Ok(ScenarioResult {
        scenario_id: definition.id.clone(),
        steps: snapshot.logical_step,
        head: ScenarioPosition {
            x: learner_state.head.x,
            y: learner_state.head.y,
        },
        visited_cells,
        alive: learner_state.status == SnakeStatus::Alive,
        food_eaten: learner_state.food_eaten,
        score: learner_state.score,
        length: learner_state.length,
        execution_calls: learner.calls(),
        execution_error,
        match_result: snapshot.result.as_ref().map(Into::into),
    })
}

fn native_decision(strategy: NativeStrategy, observation: &BotObservation) -> Direction {
    let safe = observation.safe_directions();
    if safe.is_empty() {
        return observation.own_snake.direction;
    }
    let target = observation
        .food
        .iter()
        .map(|food| food.position)
        .min_by_key(|food| {
            (
                manhattan_distance(observation.own_snake.head, *food),
                food.x,
                food.y,
            )
        });
    match strategy {
        NativeStrategy::Greedy => target
            .and_then(|food| {
                safe.iter().copied().min_by_key(|direction| {
                    let next = observation
                        .own_snake
                        .head
                        .stepped(*direction)
                        .unwrap_or(observation.own_snake.head);
                    (manhattan_distance(next, food), direction_rank(*direction))
                })
            })
            .unwrap_or(safe[0]),
        NativeStrategy::Survival => {
            let preferred = [
                observation.own_snake.direction.right(),
                observation.own_snake.direction,
                observation.own_snake.direction.left(),
                observation.own_snake.direction.opposite(),
            ];
            preferred
                .into_iter()
                .find(|direction| safe.contains(direction))
                .unwrap_or(safe[0])
        }
    }
}

fn direction_rank(direction: Direction) -> u8 {
    match direction {
        Direction::Up => 0,
        Direction::Right => 1,
        Direction::Down => 2,
        Direction::Left => 3,
    }
}

fn manhattan_distance(left: arena_core::Position, right: arena_core::Position) -> i64 {
    i64::from(left.x).abs_diff(i64::from(right.x)) as i64
        + i64::from(left.y).abs_diff(i64::from(right.y)) as i64
}
