//! HTTP API самостоятельных тренировок.

use std::{
    cmp::Reverse,
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::view::{ArenaView, CellPosition};
use arena_core::{
    Arena, ArenaConfig, DeathReason, Direction, MatchEndReason, MatchState, Position, SnakeConfig,
    SnakeId, SnakeStatus, Standing, TrainingObjective,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use snake_dsl::{Diagnostic, ErrorKind, Features, Interpreter, Limits, Program, step_arena};
use uuid::Uuid;

mod practice_bots;

const SESSION_LIMIT: usize = 128;
const SESSION_TTL: Duration = Duration::from_secs(30 * 60);
const BODY_LIMIT: usize = 100 * 1024;
#[derive(Clone, Default)]
pub(super) struct Sessions(Arc<Mutex<BTreeMap<Uuid, Session>>>);
type ApiResult<T> = Result<T, ApiError>;

pub(super) fn router(sessions: Sessions) -> Router {
    Router::new()
        .route("/levels", get(levels))
        .route("/opponents", get(|| async { Json(practice_bots::SOURCES) }))
        .route("/levels/{id}", get(level_detail))
        .route("/levels/{id}/check", post(check))
        .route("/levels/{id}/sessions", post(create))
        .merge(session_routes(sessions.clone()))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(axum::middleware::map_response(
            |mut response: Response| async move {
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    "no-store".parse().expect("статический заголовок"),
                );
                response
            },
        ))
        .with_state(sessions)
}

pub(super) fn session_routes<S>(sessions: Sessions) -> Router<S> {
    Router::new()
        .route("/sessions/{id}", get(current).delete(finish))
        .route("/sessions/{id}/step", post(step))
        .route("/sessions/{id}/restart", post(restart))
        .with_state(sessions)
}

#[derive(Clone, Copy, Serialize)]
struct Level {
    id: &'static str,
    title: &'static str,
    difficulty: &'static str,
    description: &'static str,
    criterion: &'static str,
    max_steps: u64,
    solution: &'static str,
}

const LEVELS: [Level; 6] = [
    Level {
        id: "first",
        title: "Первые шаги",
        difficulty: "Начальный",
        description: "Доведи змейку до зелёной цели. Напиши по одной команде «вправо» на каждый ход.",
        criterion: "Достичь отмеченной клетки",
        max_steps: 8,
        solution: "вправо\nвправо\nвправо\nвправо",
    },
    Level {
        id: "route",
        title: "Маршрут по клеткам",
        difficulty: "Средний",
        description: "Пройди пять клеток вправо и три вниз. Запиши каждый отрезок циклом «повторить … раз».",
        criterion: "Достичь отмеченной клетки",
        max_steps: 12,
        solution: "повторить 5 раз\n    вправо\nконец\nповторить 3 раз\n    вниз\nконец",
    },
    Level {
        id: "food",
        title: "Обед с препятствием",
        difficulty: "Продвинутый",
        description: "Собери три ягоды. Если впереди справа препятствие, поверни вверх. Используй условия, чтобы проверять клетки.",
        criterion: "Собрать 3 ягоды",
        max_steps: 18,
        solution: "повторять всегда\n    если справа свободно\n        вправо\n    иначе\n        вверх\n    конец\nконец",
    },
    Level {
        id: "contest-food",
        title: "Охота за едой",
        difficulty: "Продвинутый",
        description: "Собирай общие ресурсы. После столкновения есть возможность возродиться.",
        criterion: "Собрать больше еды. При равенстве учитываются смерти и успешные шаги.",
        max_steps: 300,
        solution: "",
    },
    Level {
        id: "contest-survival",
        title: "Последний выживший",
        difficulty: "Продвинутый",
        description: "Ищи еду для восстановления энергии и избегай встречных столкновений.",
        criterion: "Остаться последней живой змейкой.",
        max_steps: 400,
        solution: "",
    },
    Level {
        id: "contest-territory",
        title: "Захват пространства",
        difficulty: "Продвинутый",
        description: "Расти каждый ход. Тела выбывших змей остаются на поле.",
        criterion: "Выжить и занять больше клеток.",
        max_steps: 400,
        solution: "",
    },
];

impl Level {
    fn features(self) -> Features {
        match self.id {
            "first" => Features::BEGINNER,
            "route" => Features::INTERMEDIATE,
            "contest-survival" => Features {
                energy: true,
                ..Features::ADVANCED
            },
            _ => Features::ADVANCED,
        }
    }

    fn goal(self) -> Option<Position> {
        match self.id {
            "first" => Some(Position::new(5, 2)),
            "route" => Some(Position::new(6, 4)),
            _ => None,
        }
    }

    fn lesson(self, opponents: usize) -> ApiResult<Lesson> {
        Ok(Lesson {
            level: LevelSummary {
                id: self.id.into(),
                title: self.title.into(),
                difficulty: self.difficulty.into(),
                description: self.description.into(),
                criterion: self.criterion.into(),
                max_steps: self.max_steps,
                starter: String::new(),
            },
            solution: (!self.solution.is_empty()).then(|| self.solution.to_owned()),
            scenario: self.scenario(opponents)?,
        })
    }

    fn scenario(self, opponents: usize) -> ApiResult<Scenario> {
        if let Some(scenario) = super::admin::competitive_practice(self.id, opponents) {
            return Ok(scenario);
        }
        let start = Position::new(1, if self.id == "route" { 1 } else { 2 });
        let snake = SnakeConfig::straight("Твоя змейка", start, 2, Direction::Right)
            .ok_or_else(ApiError::internal)?;
        let (initial_food, obstacles) = if self.id == "food" {
            (
                vec![
                    Position::new(3, 2),
                    Position::new(4, 1),
                    Position::new(6, 1),
                ],
                vec![
                    Position::new(4, 2),
                    Position::new(4, 3),
                    Position::new(4, 4),
                ],
            )
        } else {
            (vec![], vec![])
        };
        Ok(Scenario {
            config: ArenaConfig {
                width: 10,
                height: 7,
                max_steps: self.max_steps,
                max_snakes: 1,
                auto_spawn_food: false,
                initial_food,
                obstacles,
                starting_snakes: vec![snake],
                training_objective: Some(
                    self.goal()
                        .map_or(TrainingObjective::EatFood(3), TrainingObjective::Reach),
                ),
                ..ArenaConfig::default()
            },
            seed: 42,
            features: self.features(),
            rules: None,
            opponents: false,
        })
    }
}

#[derive(Clone, Copy, Serialize)]
pub(super) struct Command {
    category: &'static str,
    name: &'static str,
    description: &'static str,
    example: &'static str,
    fragment: bool,
}

pub(super) fn commands(features: Features) -> Vec<Command> {
    let command = |category, name, description, example| Command {
        category,
        name,
        description,
        example,
        fragment: false,
    };
    let mut list = vec![
        command(
            "Движение",
            "вверх",
            "Сделай один ход к верхнему краю поля.",
            "вверх",
        ),
        command(
            "Движение",
            "вправо",
            "Сделай один ход к правому краю поля.",
            "вправо",
        ),
        command(
            "Движение",
            "вниз",
            "Сделай один ход к нижнему краю поля.",
            "вниз",
        ),
        command(
            "Движение",
            "влево",
            "Сделай один ход к левому краю поля.",
            "влево",
        ),
    ];
    if features.loops {
        list.extend([
            command(
                "Циклы",
                "повторить … раз",
                "Выполни команды заданное число раз.",
                "повторить 3 раз\n    вправо\nконец",
            ),
            command(
                "Циклы",
                "повторять всегда",
                "Повторяй команды, пока идёт игра.",
                "повторять всегда\n    вправо\nконец",
            ),
        ]);
    }
    if features.loops && features.conditions {
        list.push(command(
            "Циклы",
            "пока",
            "Повторяй команды, пока верно условие.",
            "пока справа свободно\n    вправо\nконец",
        ));
    }
    if features.conditions {
        list.extend([
            command("Условия", "если", "Выполни команды, если проверка верна.", "если справа еда\n    вправо\nконец"),
            command("Условия", "иначе если / иначе", "Проверь следующую ветку или выбери запасной ход.", "если справа еда\n    вправо\nиначе если сверху свободно\n    вверх\nиначе\n    вниз\nконец"),
        ]);
        list.extend(
            [
                ("свободно", "Клетка доступна по текущему снимку."),
                ("стена", "Соседняя клетка за краем поля."),
                ("препятствие", "В клетке неподвижное препятствие."),
                ("еда", "В клетке есть ягода."),
                ("змейка", "Клетка занята частью змейки."),
            ]
            .map(|(name, description)| Command {
                category: "Проверка клеток",
                name,
                description,
                example: match name {
                    "свободно" => "справа свободно",
                    "стена" => "справа стена",
                    "препятствие" => "справа препятствие",
                    "еда" => "справа еда",
                    _ => "справа змейка",
                },
                fragment: true,
            }),
        );
    }
    if features.logic {
        list.extend([
            Command {
                category: "Логика",
                name: "не",
                description: "Проверь обратное условие.",
                example: "не справа стена",
                fragment: true,
            },
            Command {
                category: "Логика",
                name: "и",
                description: "Обе проверки должны быть верны.",
                example: "справа свободно и сверху стена",
                fragment: true,
            },
            Command {
                category: "Логика",
                name: "или",
                description: "Достаточно одной верной проверки.",
                example: "справа еда или сверху стена",
                fragment: true,
            },
        ]);
    }
    if features.conditions && features.advanced {
        for (name, description, example) in [
            (
                "ближайшая еда",
                "Направление к ближайшей еде.",
                "справа ближайшая еда",
            ),
            (
                "соперник",
                "В соседней клетке есть голова или тело соперника.",
                "сверху соперник",
            ),
            (
                "опасно",
                "Стена, занятая клетка или запрещённый разворот.",
                "слева опасно",
            ),
            ("движусь", "Текущее направление змейки.", "движусь вправо"),
        ] {
            list.push(Command {
                category: "Арена",
                name,
                description,
                example,
                fragment: true,
            });
        }
    }
    if features.conditions && features.energy {
        list.push(Command {
            category: "Арена",
            name: "энергия",
            description: "Проверка оставшегося запаса энергии.",
            example: "энергия меньше 30",
            fragment: true,
        });
    }
    list
}

// Краткое описание учебной карты не раскрывает административные данные.
#[derive(Serialize)]
pub(super) struct LevelSummary {
    pub id: String,
    pub title: String,
    pub difficulty: String,
    pub description: String,
    pub criterion: String,
    pub max_steps: u64,
    pub starter: String,
}

pub(super) struct Lesson {
    pub level: LevelSummary,
    pub solution: Option<String>,
    pub scenario: Scenario,
}

#[derive(Serialize)]
struct LevelDetail {
    #[serde(flatten)]
    level: LevelSummary,
    commands: Vec<Command>,
    goal: Option<CellPosition>,
    board: ArenaView,
    ticks_per_second: u16,
    score_mode: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    solution: Option<String>,
}

async fn levels() -> ApiResult<Json<Vec<LevelSummary>>> {
    // Старые самостоятельные задания сохраняют свои адреса и черновики.
    let mut list = LEVELS[..3]
        .iter()
        .map(|level| level.lesson(0).map(|lesson| lesson.level))
        .collect::<ApiResult<Vec<_>>>()?;
    let saved = super::admin::training_lessons().map_err(|_| ApiError::internal())?;
    // Первые шаги уже доступны по прежнему адресу /first.
    list.extend(
        saved
            .into_iter()
            .filter(|lesson| lesson.level.id != "first-steps")
            .map(|lesson| lesson.level),
    );
    // Последовательность изучения команд, циклов и условий.
    list.sort_by_key(|level| match level.difficulty.as_str() {
        "Начальный" => 0,
        "Средний" => 1,
        _ => 2,
    });
    Ok(Json(list))
}

fn find_lesson(id: &str, opponents: usize) -> ApiResult<Lesson> {
    if let Some(level) = LEVELS.into_iter().find(|level| level.id == id) {
        // Совместимость с прямым адресом изолированной тренировки с виртуальными соперниками.
        return level.lesson(opponents);
    }
    super::admin::training_lessons()
        .map_err(|_| ApiError::internal())?
        .into_iter()
        .find(|lesson| lesson.level.id == id)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Уровень не найден."))
}

async fn level_detail(Path(id): Path<String>) -> ApiResult<Json<LevelDetail>> {
    let lesson = find_lesson(&id, 0)?;
    let scenario = lesson.scenario;
    let goal = match &scenario.config.training_objective {
        Some(TrainingObjective::Reach(cell)) => Some(super::position(*cell)),
        _ => None,
    };
    Ok(Json(LevelDetail {
        level: lesson.level,
        commands: commands(scenario.features),
        goal,
        board: super::arena_view(&scenario.arena()?),
        ticks_per_second: scenario.config.ticks_per_second,
        score_mode: matches!(
            scenario.config.training_objective,
            None | Some(TrainingObjective::Steps(_))
        ),
        solution: lesson.solution,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    source: String,
    #[serde(default)]
    opponents: usize,
}

fn source(body: Result<Json<Source>, JsonRejection>) -> ApiResult<String> {
    body.map(|Json(body)| body.source).map_err(|error| {
        let message = if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            "Запрос слишком большой. Сократи программу."
        } else {
            "Ожидается исходный текст программы в JSON."
        };
        ApiError::new(error.status(), message)
    })
}

async fn check(
    Path(id): Path<String>,
    body: Result<Json<Source>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let lesson = find_lesson(&id, 0)?;
    Program::check(&source(body)?, lesson.scenario.features, Limits::default())
        .map_err(ApiError::diagnostic)?;
    Ok(Json(serde_json::json!({ "valid": true })))
}

#[derive(Clone)]
pub(super) struct Scenario {
    pub config: ArenaConfig,
    pub seed: u64,
    pub features: Features,
    pub rules: Option<arena_core::CompetitionRules>,
    pub opponents: bool,
}

impl Scenario {
    pub fn arena(&self) -> ApiResult<Arena> {
        let mut arena = match self.rules {
            Some(rules) => Arena::new_competition(self.config.clone(), self.seed, rules),
            None => Arena::new(self.config.clone(), self.seed),
        }
        .map_err(|_| ApiError::internal())?;
        arena.start().map_err(|_| ApiError::internal())?;
        Ok(arena)
    }
}

// Отдельная тренировочная арена со своими интерпретаторами и сроком хранения.
struct Session {
    scenario: Scenario,
    expires: Instant,
    arena: Arena,
    interpreters: BTreeMap<SnakeId, Interpreter>,
    diagnostic: Option<Diagnostic>,
    effect: Option<&'static str>,
}

impl Session {
    // Подготавливает программу пользователя и виртуальных соперников для выбранного сценария.
    fn new(scenario: Scenario, source: &str, expires: Instant) -> ApiResult<Self> {
        let program = Program::prepare(source, scenario.features, Limits::default())
            .map_err(ApiError::diagnostic)?;
        let arena = scenario.arena()?;
        let interpreters = arena
            .snakes()
            .iter()
            .enumerate()
            .map(|(index, snake)| {
                let interpreter = if scenario.opponents && index > 0 {
                    Program::prepare(
                        practice_bots::SOURCES[(index - 1) % practice_bots::SOURCES.len()].1,
                        Features::ADVANCED,
                        Limits::default(),
                    )
                    .map_err(ApiError::diagnostic)?
                    .instantiate()
                } else {
                    program.instantiate()
                };
                Ok((snake.id(), interpreter))
            })
            .collect::<ApiResult<_>>()?;
        Ok(Self {
            scenario,
            expires,
            arena,
            interpreters,
            diagnostic: None,
            effect: None,
        })
    }

    fn view(&self, id: Uuid) -> SessionView {
        let snapshot = self.arena.snapshot();
        let success = snapshot
            .result
            .as_ref()
            .is_some_and(|result| result.reason == MatchEndReason::ObjectiveCompleted);
        let collision = match &snapshot.snakes[0].status {
            SnakeStatus::Dead(DeathReason::Wall { .. }) => Some("Змейка столкнулась со стеной."),
            SnakeStatus::Dead(DeathReason::Obstacle { .. }) => {
                Some("Змейка столкнулась с препятствием.")
            }
            SnakeStatus::Dead(DeathReason::OwnBody { .. }) => {
                Some("Змейка столкнулась со своим телом.")
            }
            SnakeStatus::Dead(
                DeathReason::SnakeBody { .. }
                | DeathReason::HeadCollision { .. }
                | DeathReason::HeadSwap { .. },
            ) => Some("Змейки столкнулись."),
            _ => None,
        };
        SessionView {
            id: id.to_string(),
            finished: snapshot.state == MatchState::Finished,
            success,
            collision,
            move_line: self
                .interpreters
                .values()
                .next()
                .and_then(Interpreter::last_move)
                .map(|location| location.line),
            diagnostic: self.diagnostic.as_ref().map(DiagnosticView::from),
            effect: self.effect,
            placements: snapshot.result.as_ref().map_or_else(Vec::new, |result| {
                placements(&result.final_standings, result.winner)
            }),
            board: super::arena_view(&self.arena),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SessionView {
    id: String,
    board: ArenaView,
    finished: bool,
    success: bool,
    diagnostic: Option<DiagnosticView>,
    collision: Option<&'static str>,
    move_line: Option<usize>,
    effect: Option<&'static str>,
    placements: Vec<Placement>,
}

#[derive(Serialize)]
struct Placement {
    snake_id: u32,
    place: usize,
}

fn placements(standings: &[Standing], winner: Option<SnakeId>) -> Vec<Placement> {
    let order = |snake: &Standing| {
        (
            Some(snake.snake_id) == winner,
            snake.alive,
            snake.score,
            snake.length,
        )
    };
    let mut ranked: Vec<_> = standings.iter().collect();
    ranked.sort_by_key(|snake| (Reverse(order(snake)), snake.snake_id));
    let mut previous = None;
    let mut place = 0;
    ranked
        .into_iter()
        .enumerate()
        .map(|(index, snake)| {
            let score = order(snake);
            if previous != Some(score) {
                place = index + 1;
            }
            previous = Some(score);
            Placement {
                snake_id: snake.snake_id.0,
                place,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_share_ties_and_keep_the_core_winner_first() {
        let racer = |id, score, alive| Standing {
            snake_id: SnakeId(id),
            name: id.to_string(),
            score,
            length: 3,
            alive,
        };
        let standings = [
            racer(3, 5, true),
            racer(2, 5, true),
            racer(5, 9, false),
            racer(1, 0, true),
        ];
        let ranked = placements(&standings, Some(SnakeId(1)));
        assert_eq!(
            ranked
                .into_iter()
                .map(|row| (row.snake_id, row.place))
                .collect::<Vec<_>>(),
            [(1, 1), (2, 2), (3, 2), (5, 4)]
        );
    }
}

fn with_sessions<T>(
    sessions: &Sessions,
    operation: impl FnOnce(&mut BTreeMap<Uuid, Session>) -> ApiResult<T>,
) -> ApiResult<T> {
    let mut sessions = sessions.0.lock().map_err(|_| ApiError::internal())?;
    let now = Instant::now();
    sessions.retain(|_, session| session.expires > now);
    operation(&mut sessions)
}

fn missing() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "Тренировка завершена или срок её действия истёк. Запусти новую.",
    )
}

async fn create(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
    body: Result<Json<Source>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<SessionView>)> {
    let body = body
        .map_err(|error| source(Err(error)).expect_err("invalid request"))?
        .0;
    if body.opponents >= arena_core::config::MAX_SNAKES {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Можно добавить до 29 соперников.",
        ));
    }
    let lesson = find_lesson(&id, body.opponents)?;
    create_session(&sessions, lesson.scenario, &body.source)
}

pub(super) fn create_session(
    sessions: &Sessions,
    scenario: Scenario,
    source: &str,
) -> ApiResult<(StatusCode, Json<SessionView>)> {
    let session = Session::new(scenario, source, Instant::now() + SESSION_TTL)?;
    with_sessions(sessions, |sessions| {
        if sessions.len() >= SESSION_LIMIT {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "Слишком много тренировок. Попробуй позже.",
            ));
        }
        let id = Uuid::new_v4();
        let view = session.view(id);
        sessions.insert(id, session);
        Ok((StatusCode::CREATED, Json(view)))
    })
}

fn session_id(id: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(id).map_err(|_| missing())
}

async fn current(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
) -> ApiResult<Json<SessionView>> {
    let id = session_id(&id)?;
    with_sessions(&sessions, |sessions| {
        Ok(Json(sessions.get(&id).ok_or_else(missing)?.view(id)))
    })
}

// Один запрос выполняет один общий игровой шаг и возвращает обновлённый снимок.
async fn step(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
) -> ApiResult<Json<SessionView>> {
    let id = session_id(&id)?;
    with_sessions(&sessions, |sessions| {
        let session = sessions.get_mut(&id).ok_or_else(missing)?;
        if session.arena.state() != MatchState::Finished {
            let report = step_arena(&mut session.arena, &mut session.interpreters)
                .map_err(|_| ApiError::internal())?;
            session.diagnostic = report.failures.into_values().next();
            session.effect = if !report.step.ate_food.is_empty() {
                Some("food")
            } else if !report.step.died.is_empty() && session.diagnostic.is_none() {
                Some("collision")
            } else {
                None
            };
        }
        Ok(Json(session.view(id)))
    })
}

async fn restart(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
    body: Result<Json<Source>, JsonRejection>,
) -> ApiResult<Json<SessionView>> {
    let id = session_id(&id)?;
    let source = source(body)?;
    with_sessions(&sessions, |sessions| {
        let session = sessions.get_mut(&id).ok_or_else(missing)?;
        *session = Session::new(session.scenario.clone(), &source, session.expires)?;
        Ok(Json(session.view(id)))
    })
}

async fn finish(State(sessions): State<Sessions>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let id = session_id(&id)?;
    with_sessions(&sessions, |sessions| {
        sessions.remove(&id);
        Ok(StatusCode::NO_CONTENT)
    })
}

#[derive(Serialize)]
struct DiagnosticView {
    kind: &'static str,
    line: usize,
    column: usize,
    message: String,
}

impl From<&Diagnostic> for DiagnosticView {
    fn from(error: &Diagnostic) -> Self {
        let kind = match error.kind {
            ErrorKind::Syntax => "syntax",
            ErrorKind::ForbiddenConstruct => "forbidden_construct",
            ErrorKind::Limit => "limit",
            ErrorKind::ProgramEnded => "program_ended",
            ErrorKind::OperationBudget => "operation_budget",
            ErrorKind::MissingProgram => "missing_program",
        };
        Self {
            kind,
            line: error.location.line,
            column: error.location.column,
            message: error.message.clone(),
        }
    }
}

pub(super) struct ApiError {
    status: StatusCode,
    message: String,
    diagnostic: Option<DiagnosticView>,
}

impl ApiError {
    fn new(status: StatusCode, message: &str) -> Self {
        Self {
            status,
            message: message.to_owned(),
            diagnostic: None,
        }
    }

    pub(super) fn diagnostic(error: Diagnostic) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            message: error.to_string(),
            diagnostic: Some((&error).into()),
        }
    }

    fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Не удалось подготовить тренировку.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "message": self.message, "diagnostic": self.diagnostic })),
        )
            .into_response()
    }
}
