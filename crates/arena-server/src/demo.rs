//! An isolated, anonymous sandbox. Never uses the competition store or its sessions.
use crate::{
    training::{
        self, ApiError, DiagnosticView,
        debugger::{DecisionTrace, ObservationView},
    },
    view::{ArenaView, arena_view},
};
use arena_core::{
    Arena, ArenaConfig, CompetitionMode, CompetitionRules, DeathReason, FoodSchedule, MatchState,
    RelativeObservation, SnakeId, SnakeStatus, demo_starts, valid_vision_size,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::Response,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use snake_dsl::{DebugFrame, Features, Interpreter, Limits, Program, step_arena_with_debug_frames};
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, ApiError>;
const SESSION_LIMIT: usize = 16;
const TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Default)]
struct Sessions(Arc<Mutex<BTreeMap<Uuid, Session>>>);

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    width: u16,
    height: u16,
    food_count: usize,
    vision_size: u16,
    max_steps: u64,
    seed: u64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            width: 40,
            height: 40,
            food_count: 10,
            vision_size: 11,
            max_steps: 500,
            seed: 42,
        }
    }
}
const SOURCES: [&str; 8] = [
    include_str!("../../../bots/dsl-examples/09-competitive-food.snake"),
    "если клетка(0, 1) = свободно или клетка(0, 1) = яблоко\n    вперед\nконец\nнаправо",
    "если клетка(0, 1) = свободно или клетка(0, 1) = яблоко\n    вперед\nконец\nналево",
    "если клетка(1, 0) = свободно или клетка(1, 0) = яблоко\n    направо\nконец\nвперед",
    "если клетка(-1, 0) = свободно или клетка(-1, 0) = яблоко\n    налево\nконец\nвперед",
    "если клетка(1, 0) = яблоко\n    направо\nиначе если клетка(-1, 0) = яблоко\n    налево\nконец\nвперед",
    "вперед",
    "для каждого враг из соперники\n    если есть_голова(враг)\n        если враг.голова.y = 2 и враг.голова.x = 0 и клетка(1, 0) = свободно\n            направо\n        конец\n    конец\nконец\nесли клетка(0, 1) = стена\n    налево\nконец\nвперед",
];

pub(super) fn router() -> Router {
    Router::new()
        .route("/defaults", get(defaults))
        .route("/sessions", post(create))
        .route("/sessions/{id}", get(current).delete(finish))
        .route("/sessions/{id}/step", post(step))
        .route("/sessions/{id}/code-step", post(code_step))
        .route("/sessions/{id}/programs/{snake_id}", put(edit))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(axum::middleware::map_response(
            |mut response: Response| async move {
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("no-store"),
                );
                response
            },
        ))
        .with_state(Sessions::default())
}
async fn defaults() -> Json<serde_json::Value> {
    Json(
        serde_json::json!({"config":Config::default(),"sources":SOURCES,"commands":training::commands(Features::ADVANCED)}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    config: Config,
    sources: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Select {
    snake_id: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Focus {
    snake_id: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    source: String,
}
fn body<T>(value: std::result::Result<Json<T>, JsonRejection>) -> Result<T> {
    value
        .map(|Json(v)| v)
        .map_err(|error| ApiError::new(error.status(), "Проверь формат запроса демонстрации."))
}
fn invalid(message: &str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, message)
}
fn parse_id(id: &str) -> Result<Uuid> {
    Uuid::parse_str(id).map_err(|_| missing())
}
fn missing() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "Демонстрация не найдена или истёк срок её хранения.",
    )
}
fn conflicted(message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, message)
}
fn with_sessions<T>(
    sessions: &Sessions,
    f: impl FnOnce(&mut BTreeMap<Uuid, Session>) -> Result<T>,
) -> Result<T> {
    let mut store = sessions.0.lock().map_err(|_| ApiError::internal())?;
    let now = Instant::now();
    store.retain(|_, s| s.expires > now);
    f(&mut store)
}
fn lookup(store: &mut BTreeMap<Uuid, Session>, id: Uuid) -> Result<&mut Session> {
    let session = store.get_mut(&id).ok_or_else(missing)?;
    session.expires = Instant::now() + TTL;
    Ok(session)
}
type Frame = (ObservationView, DebugFrame);
struct Session {
    config: Config,
    sources: Vec<String>,
    arena: Arena,
    interpreters: BTreeMap<SnakeId, Interpreter>,
    selected: SnakeId,
    pending: Option<Frame>,
    last: BTreeMap<SnakeId, Frame>,
    effect: Option<&'static str>,
    expires: Instant,
    requests: (Instant, usize),
}
#[derive(Serialize)]
struct Placement {
    snake_id: u32,
    place: usize,
}
#[derive(Serialize)]
struct DemoView {
    id: String,
    config: Config,
    sources: Vec<String>,
    selected_id: u32,
    observation: Option<ObservationView>,
    decision: Option<DecisionTrace>,
    board: ArenaView,
    finished: bool,
    diagnostic: Option<DiagnosticView>,
    effect: Option<&'static str>,
    placements: Vec<Placement>,
}
impl Session {
    fn new(config: Config, sources: Vec<String>) -> Result<Self> {
        let n = sources.len();
        if !(1..=8).contains(&n) {
            return Err(invalid("Добавь от одной до восьми змеек."));
        }
        if !(4..=40).contains(&config.width) || !(4..=40).contains(&config.height) {
            return Err(invalid(
                "Размер поля должен быть от 4 до 40 клеток по каждой стороне.",
            ));
        }
        if !valid_vision_size(config.vision_size) {
            return Err(invalid("Обзор должен быть нечётного размера от 3 до 41."));
        }
        if !(1..=5000).contains(&config.max_steps) {
            return Err(invalid("Число ходов должно быть от 1 до 5000."));
        }
        if config.seed > 9_007_199_254_740_991 {
            return Err(invalid("Начальное число генератора слишком велико."));
        }
        let starts=demo_starts(config.width,config.height,n,3)
            .map_err(|_|invalid("На таком поле не удаётся разместить всех змеек с безопасными стартами. Увеличь поле или уменьши число змеек."))?;
        let free = usize::from(config.width) * usize::from(config.height) - n * 3;
        if config.food_count > 100.min(free) {
            return Err(invalid(
                "Количество яблок должно быть от 0 до 100 и не превышать число свободных клеток.",
            ));
        }
        let rules = CompetitionRules {
            mode: CompetitionMode::Survival,
            length_advantage: false,
            food: FoodSchedule {
                initial: config.food_count,
                minimum: config.food_count,
                maximum: config.food_count,
                period: 0,
            },
            energy: None,
            respawn_delay: None,
            food_goal: None,
        };
        let mut arena = Arena::new_competition(
            ArenaConfig {
                width: config.width,
                height: config.height,
                max_steps: config.max_steps,
                initial_snake_length: 3,
                max_snakes: n,
                ticks_per_second: 4,
                starting_snakes: starts,
                end_when_one_snake_remains: n > 1,
                auto_spawn_food: false,
                ..ArenaConfig::default()
            },
            config.seed,
            rules,
        )
        .map_err(|_| invalid("Не удалось создать игровое поле из этих настроек."))?;
        arena.start().map_err(|_| ApiError::internal())?;
        let mut interpreters = BTreeMap::new();
        for (snake, source) in arena.snakes().iter().zip(&sources) {
            let vm = Program::prepare(source, Features::ADVANCED, Limits::default())
                .map_err(ApiError::diagnostic)?;
            interpreters.insert(snake.id(), vm.instantiate());
        }
        let now = Instant::now();
        Ok(Self {
            config,
            sources,
            arena,
            interpreters,
            selected: SnakeId(1),
            pending: None,
            last: BTreeMap::new(),
            effect: None,
            expires: now + TTL,
            requests: (now, 0),
        })
    }
    fn focus(&mut self, actor: SnakeId) -> Result<()> {
        if !self.interpreters.contains_key(&actor) {
            return Err(invalid("Выбранная змейка отсутствует."));
        }
        if self.selected != actor {
            self.pending = None;
            self.selected = actor;
        }
        Ok(())
    }
    fn rate_limit(&mut self) -> Result<()> {
        if self.requests.0.elapsed() >= Duration::from_secs(1) {
            self.requests = (Instant::now(), 0);
        }
        if self.requests.1 >= 30 {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много запросов. Повтори через секунду.",
            ));
        }
        self.requests.1 += 1;
        Ok(())
    }
    fn view(&self, id: Uuid) -> DemoView {
        let snapshot = self.arena.snapshot();
        let trace = self
            .pending
            .as_ref()
            .or_else(|| self.last.get(&self.selected));
        let placements = if self.arena.state() == MatchState::Finished {
            let rules = self.arena.rules().expect("demo canonical rules");
            let mut rows: Vec<_> = self
                .arena
                .snakes()
                .iter()
                .filter(|snake| {
                    !matches!(snake.status(), SnakeStatus::Dead(DeathReason::BotFailure))
                })
                .collect();
            rows.sort_by_key(|snake| (Reverse(rules.ranking(snake)), snake.id()));
            let mut previous = None;
            let mut place = 0;
            rows.into_iter()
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
        } else {
            Vec::new()
        };
        DemoView {
            id: id.to_string(),
            config: self.config,
            sources: self.sources.clone(),
            selected_id: self.selected.0,
            observation: ObservationView::capture_for(
                &snapshot,
                self.selected,
                self.config.vision_size,
                self.arena.retains_bodies(),
            ),
            decision: trace
                .map(|(observation, frame)| DecisionTrace::from_frame(observation.clone(), frame)),
            board: arena_view(&self.arena),
            finished: self.arena.state() == MatchState::Finished,
            diagnostic: trace.and_then(|(_, frame)| frame.error.as_ref().map(DiagnosticView::from)),
            effect: self.effect,
            placements,
        }
    }
    fn move_once(&mut self, actor: SnakeId, code: bool) -> Result<()> {
        self.rate_limit()?;
        self.focus(actor)?;
        if self.arena.state() == MatchState::Finished {
            return Ok(());
        }
        let snapshot = self.arena.snapshot();
        let size = self.config.vision_size;
        let retains = self.arena.retains_bodies();
        let selected_obs = RelativeObservation::from_snapshot(&snapshot, actor, size, retains);
        let mut ready = BTreeMap::new();
        let mut observations = BTreeMap::new();
        if let Some(obs) = selected_obs {
            let next = if code {
                self.pending
                    .as_ref()
                    .map_or(1, |(_, frame)| frame.cursor.saturating_add(1))
            } else {
                usize::MAX
            };
            let frame = self
                .interpreters
                .get(&actor)
                .ok_or_else(ApiError::internal)?
                .debug_step(&obs, next);
            let visible = ObservationView::from_relative(&snapshot, actor, obs)
                .ok_or_else(ApiError::internal)?;
            if !frame.terminal {
                self.pending = Some((visible, frame));
                self.effect = None;
                return Ok(());
            }
            ready.insert(actor, frame);
            observations.insert(actor, visible);
        } else if code {
            return Err(conflicted(
                "Эта змейка погибла. Выбери живую змейку или сделай общий игровой ход.",
            ));
        }
        // Все остальные змейки видят тот же снимок. Ни одной части их кадров
        // не передаём в официальный матч, и ни один алгоритм не запускается повторно.
        for snake in &snapshot.snakes {
            if snake.status != SnakeStatus::Alive || ready.contains_key(&snake.id) {
                continue;
            }
            let obs = RelativeObservation::from_snapshot(&snapshot, snake.id, size, retains)
                .ok_or_else(ApiError::internal)?;
            let frame = self
                .interpreters
                .get(&snake.id)
                .ok_or_else(ApiError::internal)?
                .debug_step(&obs, usize::MAX);
            observations.insert(
                snake.id,
                ObservationView::from_relative(&snapshot, snake.id, obs)
                    .ok_or_else(ApiError::internal)?,
            );
            ready.insert(snake.id, frame);
        }
        let report =
            step_arena_with_debug_frames(&mut self.arena, &mut self.interpreters, size, &ready)
                .map_err(|_| ApiError::internal())?
                .ok_or_else(ApiError::internal)?;
        self.pending = None;
        // Preserve the last decision of eliminated actors for inspection.
        self.last.extend(
            ready
                .into_iter()
                .map(|(id, frame)| (id, (observations.remove(&id).expect("same actor"), frame))),
        );
        self.effect = if !report.step.ate_food.is_empty() {
            Some("food")
        } else if !report.step.died.is_empty() {
            Some("collision")
        } else {
            None
        };
        Ok(())
    }
    fn edit(&mut self, actor: SnakeId, source: String) -> Result<()> {
        self.rate_limit()?;
        if !self.interpreters.contains_key(&actor) {
            return Err(invalid("Выбранная змейка отсутствует."));
        }
        let program = Program::prepare(&source, Features::ADVANCED, Limits::default())
            .map_err(ApiError::diagnostic)?;
        self.focus(actor)?;
        self.pending = None;
        self.last.remove(&actor);
        self.interpreters.insert(actor, program.instantiate());
        self.sources[(actor.0 - 1) as usize] = source;
        self.effect = None;
        Ok(())
    }
}
async fn create(
    State(sessions): State<Sessions>,
    data: std::result::Result<Json<Create>, JsonRejection>,
) -> Result<(StatusCode, Json<DemoView>)> {
    let data = body(data)?;
    with_sessions(&sessions, |store| {
        if store.len() >= SESSION_LIMIT {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "Слишком много демонстраций. Закрой старую или попробуй позже.",
            ));
        }
        let session = Session::new(data.config, data.sources)?;
        let id = Uuid::new_v4();
        let view = session.view(id);
        store.insert(id, session);
        Ok((StatusCode::CREATED, Json(view)))
    })
}
async fn current(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
    Query(query): Query<Focus>,
) -> Result<Json<DemoView>> {
    let id = parse_id(&id)?;
    with_sessions(&sessions, |store| {
        let session = lookup(store, id)?;
        session.rate_limit()?;
        if let Some(actor) = query.snake_id {
            session.focus(SnakeId(actor))?;
        }
        Ok(Json(session.view(id)))
    })
}
async fn step(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
    data: std::result::Result<Json<Select>, JsonRejection>,
) -> Result<Json<DemoView>> {
    advance(sessions, id, body(data)?.snake_id, false)
}
async fn code_step(
    State(sessions): State<Sessions>,
    Path(id): Path<String>,
    data: std::result::Result<Json<Select>, JsonRejection>,
) -> Result<Json<DemoView>> {
    advance(sessions, id, body(data)?.snake_id, true)
}
fn advance(sessions: Sessions, id: String, actor: u32, code: bool) -> Result<Json<DemoView>> {
    let id = parse_id(&id)?;
    with_sessions(&sessions, |store| {
        let session = lookup(store, id)?;
        session.move_once(SnakeId(actor), code)?;
        Ok(Json(session.view(id)))
    })
}
async fn edit(
    State(sessions): State<Sessions>,
    Path((id, actor)): Path<(String, u32)>,
    data: std::result::Result<Json<Source>, JsonRejection>,
) -> Result<Json<DemoView>> {
    let data = body(data)?;
    let id = parse_id(&id)?;
    with_sessions(&sessions, |store| {
        let session = lookup(store, id)?;
        session.edit(SnakeId(actor), data.source)?;
        Ok(Json(session.view(id)))
    })
}
async fn finish(State(sessions): State<Sessions>, Path(id): Path<String>) -> Result<StatusCode> {
    let id = parse_id(&id)?;
    with_sessions(&sessions, |store| {
        store.remove(&id);
        Ok(StatusCode::NO_CONTENT)
    })
}
