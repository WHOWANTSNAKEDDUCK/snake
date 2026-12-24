//! HTTP API самостоятельных тренировок.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::view::{ArenaView, CellPosition};
use arena_core::{
    Arena, ArenaConfig, DeathReason, MatchEndReason, MatchState, RelativeObservation, SnakeId,
    SnakeStatus, Standing, TrainingObjective,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use snake_dsl::{
    Diagnostic, ErrorKind, Features, Interpreter, Limits, Program, step_arena_with_debug_frame,
    step_arena_with_vision,
};
use uuid::Uuid;

pub(crate) mod debugger;
mod practice_bots;
use debugger::{DecisionTrace, ObservationView};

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
        .route("/sessions/{id}/code-step", post(code_step))
        .route("/sessions/{id}/restart", post(restart))
        .with_state(sessions)
}

mod lessons;

#[derive(Clone, Copy, Serialize)]
pub(super) struct Command {
    category: &'static str,
    name: &'static str,
    description: &'static str,
    example: &'static str,
    fragment: bool,
}

pub(super) fn commands(features: Features) -> Vec<Command> {
    let mut list = Vec::new();
    let mut add = |category, name, description, example, fragment| {
        list.push(Command {
            category,
            name,
            description,
            example,
            fragment,
        })
    };
    for (name, description) in [
        (
            "вперед",
            "Сохраняет курс. Если команды нет, змейка тоже идёт прямо.",
        ),
        (
            "налево",
            "Поворот на 90° влево от текущего направления головы.",
        ),
        (
            "направо",
            "Поворот на 90° вправо от текущего направления головы.",
        ),
    ] {
        add("Движение", name, description, name, false);
    }
    add(
        "Данные",
        "Переменная",
        "Действует только в текущем тике. Координаты: +X вправо, +Y вперёд.",
        "впереди = клетка(0, 1)",
        false,
    );
    add(
        "Данные",
        "клетка(x, y)",
        "Тип клетки в поле зрения: свободно, стена, яблоко, своя_голова, тело_свое, голова_соперника, тело_соперника. За областью видимости: невидимо.",
        "клетка(0, 1)",
        true,
    );
    add(
        "Данные",
        "еда",
        "Массив относительных координат видимых яблок. Индексы начинаются с нуля; проверяй количество перед обращением.",
        "сколько = количество(еда)",
        false,
    );
    add(
        "Данные",
        "свое_тело",
        "Видимые сегменты своей змейки без головы.",
        "сегментов = количество(свое_тело)",
        false,
    );
    add(
        "Данные",
        "соперники",
        "Только видимые соперники: id, голова (если видна), тело (только видимые сегменты).",
        "соседей = количество(соперники)",
        false,
    );
    add(
        "Данные",
        "модуль",
        "Абсолютное значение числа.",
        "расстояние = модуль(-2) + модуль(3)",
        false,
    );
    if features.conditions {
        add(
            "Условия",
            "если / иначе",
            "Выполняется первая подходящая ветка. Первая команда поворота или движения завершает тик.",
            "если клетка(0, 1) = стена\n    направо\nиначе\n    вперед\nконец",
            false,
        );
        add(
            "Условия",
            "индекс и координаты",
            "Координаты первого видимого яблока. Пустой массив нельзя индексировать.",
            "если количество(еда) > 0\n    смещение = еда[0].x\nконец",
            false,
        );
    }
    if features.logic {
        add(
            "Условия",
            "и / или / не",
            "Объединяют или меняют смысл логических условий.",
            "если клетка(0, 1) = стена и клетка(-1, 0) = свободно\n    налево\nконец",
            false,
        );
    }
    if features.loops {
        add(
            "Циклы",
            "повторить",
            "Конечный цикл для вычислений внутри одного тика, а не для нескольких ходов.",
            "число = 0\nповторить 3 раз\n    число = число + 1\nконец",
            false,
        );
        add(
            "Циклы",
            "для каждого",
            "Обходит доступные элементы массива внутри одного тика.",
            "сумма = 0\nдля каждого плод из еда\n    сумма = сумма + модуль(плод.x) + модуль(плод.y)\nконец",
            false,
        );
    }
    if features.conditions && features.loops {
        add(
            "Стратегии",
            "Поиск яблока",
            "Самостоятельно выбираем ближайшее видимое яблоко по сумме смещений. Пример не учитывает стены.",
            "минимум = 999\nцель = 0\nдля каждого плод из еда\n    d = модуль(плод.x) + модуль(плод.y)\n    если d < минимум\n        минимум = d\n        цель = плод.x\n    конец\nконец\nесли цель > 0\n    направо\nиначе если цель < 0\n    налево\nконец\nвперед",
            false,
        );
        add(
            "Стратегии",
            "Видимые сегменты",
            "Различай видимую голову и видимые фрагменты тела.",
            "для каждого враг из соперники\n    если есть_голова(враг)\n        x_головы = враг.голова.x\n    конец\n    для каждого часть из враг.тело\n        x_тела = часть.x\n    конец\nконец",
            false,
        );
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
    observation: Option<ObservationView>,
    vision_size: u16,
    ticks_per_second: u16,
    score_mode: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    solution: Option<String>,
}

async fn levels() -> ApiResult<Json<Vec<LevelSummary>>> {
    Ok(Json(
        lessons::catalog()?
            .into_iter()
            .map(|lesson| lesson.level)
            .collect(),
    ))
}

fn find_lesson(id: &str, opponents: usize) -> ApiResult<Lesson> {
    let canonical_id = if id == "first-steps" { "first" } else { id };
    if canonical_id == "lab" {
        return lessons::lab();
    }
    if canonical_id == "contest-survival" {
        return lessons::competitive_practice(opponents);
    }
    lessons::catalog()?
        .into_iter()
        .find(|lesson| lesson.level.id == canonical_id)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Уровень не найден."))
}

async fn level_detail(Path(id): Path<String>) -> ApiResult<Json<LevelDetail>> {
    let lesson = find_lesson(&id, 0)?;
    let scenario = lesson.scenario;
    let goal = match &scenario.config.training_objective {
        Some(TrainingObjective::Reach(cell)) => Some(super::position(*cell)),
        _ => None,
    };
    let arena = scenario.arena()?;
    Ok(Json(LevelDetail {
        level: lesson.level,
        commands: commands(scenario.features),
        goal,
        board: super::arena_view(&arena),
        observation: ObservationView::capture(&arena, scenario.vision_size),
        vision_size: scenario.vision_size,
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
            "Размер запроса превышает допустимый предел."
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
    pub vision_size: u16,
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
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PracticeOwner {
    pub competition: i64,
    pub ordinal: i64,
    pub token: Uuid,
}

impl Sessions {
    pub(super) fn owner(&self, id: &str) -> ApiResult<PracticeOwner> {
        let id = session_id(id)?;
        with_sessions(self, |sessions| {
            sessions
                .get(&id)
                .and_then(|session| session.owner)
                .ok_or_else(missing)
        })
    }
    /// Called while the competition database lock is held, before a new practice
    /// session is created. Clean only obsolete owners; no visible data or official
    /// state changes, and independent public/admin/demo stores are unaffected.
    pub(super) fn prune_stale_practice(&self, active: &BTreeSet<PracticeOwner>) -> ApiResult<()> {
        with_sessions(self, |sessions| {
            if sessions.len() >= SESSION_LIMIT.saturating_sub(4) {
                sessions
                    .retain(|_, session| session.owner.is_none_or(|owner| active.contains(&owner)));
            }
            Ok(())
        })
    }
}

struct Session {
    scenario: Scenario,
    owner: Option<PracticeOwner>,
    cursor: usize,
    expires: Instant,
    arena: Arena,
    interpreters: BTreeMap<SnakeId, Interpreter>,
    trace: Option<DecisionTrace>,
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
            owner: None,
            cursor: 0,
            expires,
            arena,
            interpreters,
            trace: None,
            diagnostic: None,
            effect: None,
        })
    }

    fn view(&self, id: Uuid) -> SessionView {
        let snapshot = self.arena.snapshot();
        let success = snapshot.result.as_ref().is_some_and(|result| {
            if self.scenario.rules.is_some() {
                result.winner == Some(snapshot.snakes[0].id)
            } else {
                result.reason == MatchEndReason::ObjectiveCompleted
                    && (snapshot.snakes.len() == 1 || result.winner == Some(snapshot.snakes[0].id))
            }
        });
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
            observation: ObservationView::capture(&self.arena, self.scenario.vision_size),
            decision: self.trace.clone(),
            finished: snapshot.state == MatchState::Finished,
            success,
            collision,
            move_line: self.trace.as_ref().and_then(|trace| trace.line),
            diagnostic: self.diagnostic.as_ref().map(DiagnosticView::from),
            effect: self.effect,
            placements: snapshot.result.as_ref().map_or_else(Vec::new, |result| {
                if self.arena.rules().is_some() {
                    competitive_placements(&self.arena)
                } else {
                    placements(&result.final_standings, result.winner)
                }
            }),
            board: super::arena_view(&self.arena),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SessionView {
    id: String,
    observation: Option<ObservationView>,
    decision: Option<DecisionTrace>,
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

fn competitive_placements(arena: &Arena) -> Vec<Placement> {
    let Some(rules) = arena.rules() else {
        return Vec::new();
    };
    let mut ranked: Vec<_> = arena
        .snakes()
        .iter()
        .filter(|snake| !matches!(snake.status(), SnakeStatus::Dead(DeathReason::BotFailure)))
        .collect();
    ranked.sort_by_key(|snake| (Reverse(rules.ranking(snake)), snake.id()));
    let mut previous = None;
    let mut place = 0;
    ranked
        .into_iter()
        .enumerate()
        .map(|(index, snake)| {
            let key = rules.ranking(snake);
            if previous != Some(key) {
                place = index + 1;
                previous = Some(key);
            }
            Placement {
                snake_id: snake.id().0,
                place,
            }
        })
        .collect()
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
    #[test]
    fn practice_capacity_cleanup_preserves_active_owners_and_independent_sessions() {
        let sessions = Sessions::default();
        let scenario = find_lesson("first", 0).ok().unwrap().scenario;
        let old = PracticeOwner {
            competition: 1,
            ordinal: 0,
            token: Uuid::new_v4(),
        };
        let active = PracticeOwner {
            competition: 1,
            ordinal: 1,
            token: old.token,
        };
        let separate = PracticeOwner {
            competition: 2,
            ordinal: 0,
            token: Uuid::new_v4(),
        };
        let active_id = Uuid::new_v4();
        let separate_id = Uuid::new_v4();
        let public_id = Uuid::new_v4();
        with_sessions(&sessions, |store| {
            for n in 0..SESSION_LIMIT {
                let (id, owner) = match n {
                    0 => (active_id, Some(active)),
                    1 => (separate_id, Some(separate)),
                    2 => (public_id, None),
                    _ => (Uuid::new_v4(), Some(old)),
                };
                let mut session =
                    Session::new(scenario.clone(), "вперед", Instant::now() + SESSION_TTL)?;
                session.owner = owner;
                store.insert(id, session);
            }
            Ok(())
        })
        .ok()
        .unwrap();
        assert_eq!(sessions.0.lock().unwrap().len(), SESSION_LIMIT);
        sessions
            .prune_stale_practice(&BTreeSet::from([active, separate]))
            .ok()
            .unwrap();
        {
            let store = sessions.0.lock().unwrap();
            assert_eq!(store.len(), 3);
            assert!(store.contains_key(&active_id));
            assert!(store.contains_key(&separate_id));
            assert!(store.contains_key(&public_id));
        }
        assert!(create_owned_session(&sessions, scenario, "вперед", Some(active)).is_ok());
        // Expired sessions are reaped even below the pressure threshold.
        sessions
            .0
            .lock()
            .unwrap()
            .get_mut(&public_id)
            .unwrap()
            .expires = Instant::now();
        sessions
            .prune_stale_practice(&BTreeSet::from([active, separate]))
            .ok()
            .unwrap();
        assert!(!sessions.0.lock().unwrap().contains_key(&public_id));
    }

    #[test]
    fn survival_preview_ranks_longer_earlier_death_below_later_death() {
        use arena_core::{
            BotAction, CompetitionMode, CompetitionRules, Direction, FoodSchedule, Position,
            SnakeConfig,
        };
        let config = ArenaConfig {
            width: 10,
            height: 8,
            initial_snake_length: 2,
            max_snakes: 3,
            max_steps: 10,
            starting_snakes: [("Ранний", 2, 1), ("Поздний", 6, 4), ("Живой", 2, 6)]
                .into_iter()
                .map(|(name, x, y)| {
                    SnakeConfig::straight(name, Position::new(x, y), 2, Direction::Right).unwrap()
                })
                .collect(),
            initial_food: vec![Position::new(3, 1), Position::new(3, 0)],
            ..ArenaConfig::default()
        };
        let mut arena = Arena::new_competition(
            config,
            42,
            CompetitionRules {
                mode: CompetitionMode::Survival,
                length_advantage: false,
                food: FoodSchedule {
                    initial: 2,
                    minimum: 2,
                    maximum: 2,
                    period: 0,
                },
                energy: None,
                respawn_delay: None,
                food_goal: None,
            },
        )
        .unwrap();
        arena.start().unwrap();
        for tick in 1..=4 {
            let actions = arena
                .snakes()
                .iter()
                .filter(|snake| snake.status() == &SnakeStatus::Alive)
                .map(|snake| BotAction {
                    snake_id: snake.id(),
                    direction: if snake.id() == SnakeId(1) && tick > 1 {
                        Direction::Up
                    } else {
                        Direction::Right
                    },
                })
                .collect::<Vec<_>>();
            arena.step(&actions).unwrap();
        }
        assert_eq!(arena.state(), MatchState::Finished);
        assert!(
            arena.snakes()[0].len() > arena.snakes()[1].len(),
            "{:?}",
            arena.snapshot().snakes
        );
        assert!(arena.snakes()[0].steps_alive() < arena.snakes()[1].steps_alive());
        let ranked = competitive_placements(&arena);
        assert_eq!(
            ranked
                .into_iter()
                .map(|row| (row.snake_id, row.place))
                .collect::<Vec<_>>(),
            [(3, 1), (2, 2), (1, 3)]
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
    create_owned_session(sessions, scenario, source, None)
}

pub(super) fn create_owned_session(
    sessions: &Sessions,
    scenario: Scenario,
    source: &str,
    owner: Option<PracticeOwner>,
) -> ApiResult<(StatusCode, Json<SessionView>)> {
    let mut session = Session::new(scenario, source, Instant::now() + SESSION_TTL)?;
    session.owner = owner;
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

// Один запрос выполняет одну инструкцию из неизменного снимка или весь игровой тик.
async fn step(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
) -> ApiResult<Json<SessionView>> {
    advance(sessions, id, false)
}

async fn code_step(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
) -> ApiResult<Json<SessionView>> {
    advance(sessions, id, true)
}

fn advance(sessions: Sessions, id: String, instruction_only: bool) -> ApiResult<Json<SessionView>> {
    let id = session_id(&id)?;
    with_sessions(&sessions, |sessions| {
        let session = sessions.get_mut(&id).ok_or_else(missing)?;
        if session.arena.state() == MatchState::Finished {
            return Ok(Json(session.view(id)));
        }
        let player = session.arena.snakes()[0].id();
        let size = session.scenario.vision_size;
        let snapshot = session.arena.snapshot();
        // Между инструкциями арена, боты и генератор еды остаются неизменными.
        let observation = RelativeObservation::from_snapshot(
            &snapshot,
            player,
            size,
            session.arena.retains_bodies(),
        );
        let player_alive = observation.is_some();
        let report = if let Some(observation) = observation {
            let frame = session
                .interpreters
                .get(&player)
                .ok_or_else(ApiError::internal)?
                .debug_step(
                    &observation,
                    if instruction_only {
                        session.cursor.saturating_add(1)
                    } else {
                        usize::MAX
                    },
                );
            let before =
                ObservationView::capture(&session.arena, size).ok_or_else(ApiError::internal)?;
            session.trace = Some(DecisionTrace::from_frame(before, &frame));
            session.cursor = if frame.terminal { 0 } else { frame.cursor };
            step_arena_with_debug_frame(
                &mut session.arena,
                &mut session.interpreters,
                size,
                player,
                &frame,
            )
            .map_err(|_| ApiError::internal())?
        } else {
            // После гибели выбранной змейки пошаговое исполнение ЕЁ программы
            // невозможно; общий игровой ход может продолжать матч соперников.
            if instruction_only {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "Твоя змейка погибла. Сделай общий ход соперников или перезапусти тренировку.",
                ));
            }
            session.cursor = 0;
            Some(
                step_arena_with_vision(&mut session.arena, &mut session.interpreters, size)
                    .map_err(|_| ApiError::internal())?,
            )
        };
        session.effect = None;
        if player_alive {
            session.diagnostic = None;
        }
        if let Some(report) = report {
            if player_alive {
                session.diagnostic = report.failures.get(&player).cloned();
            }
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
        let mut restarted = Session::new(session.scenario.clone(), &source, session.expires)?;
        restarted.owner = session.owner;
        *session = restarted;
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
pub(crate) struct DiagnosticView {
    kind: &'static str,
    line: usize,
    column: usize,
    message: String,
}

impl From<&Diagnostic> for DiagnosticView {
    fn from(error: &Diagnostic) -> Self {
        let kind = match error.kind {
            ErrorKind::Syntax => "syntax",
            ErrorKind::Runtime => "runtime",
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
    pub(crate) fn new(status: StatusCode, message: &str) -> Self {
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

    pub(crate) fn internal() -> Self {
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
