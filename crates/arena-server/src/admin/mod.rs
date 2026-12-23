//! Административный API школьной арены.

mod levels;
pub(crate) mod live;
mod store;

use std::{
    collections::{BTreeMap, VecDeque},
    fmt,
    path::Path as FilePath,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use argon2::{Argon2, PasswordVerifier, password_hash::phc::PasswordHash};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Request, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::Connection;
use serde::Deserialize;
use snake_dsl::{Limits, Program};
use tokio::sync::Semaphore;
use uuid::Uuid;

use self::{levels::LevelDraft, store::CompetitionInput};
use crate::training::{self, Lesson, LevelSummary, Scenario};

const COOKIE: &str = "arena_admin_session";
const SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
type Result<T, E = Error> = std::result::Result<T, E>;

// Общее состояние административного API: база, сессии и активные соревнования.
pub struct AdminStore {
    // Mutex защищает разделяемые данные, Semaphore ограничивает число операций.
    db: Mutex<Connection>,
    workers: Arc<Semaphore>,
    waiting: Semaphore,
    sessions: Mutex<BTreeMap<Uuid, Instant>>,
    attempts: Mutex<VecDeque<Instant>>,
    secure_cookie: bool,
    preview: training::Sessions,
    live: live::Live,
    public_origin: Option<String>,
}

impl AdminStore {
    /// Открывает базу и при необходимости настраивает первого администратора.
    pub fn open(
        path: Option<&FilePath>,
        password: Option<&str>,
        secure_cookie: bool,
    ) -> Result<Self> {
        Ok(Self {
            db: store::open(path, password)?,
            workers: Arc::new(Semaphore::new(8)),
            waiting: Semaphore::new(128),
            sessions: Mutex::default(),
            attempts: Mutex::default(),
            secure_cookie,
            preview: training::Sessions::default(),
            live: live::Live::default(),
            public_origin: None,
        })
    }

    /// Настраивает адрес, публикуемый для входа с проектора.
    pub fn with_public_origin(mut self, address: Option<&str>) -> Result<Self> {
        if let Some(address) = address {
            let uri: axum::http::Uri = address
                .parse()
                .map_err(|_| Error::invalid("Проверь ARENA_PUBLIC_URL."))?;
            let scheme = uri
                .scheme_str()
                .filter(|scheme| matches!(*scheme, "http" | "https"));
            if let (Some(scheme), Some(authority)) = (scheme, uri.authority())
                && matches!(uri.path(), "" | "/")
                && uri.query().is_none()
                && !authority.as_str().contains('@')
            {
                self.public_origin = Some(format!("{scheme}://{authority}"));
            } else {
                return Err(Error::invalid(
                    "ARENA_PUBLIC_URL должен содержать только http(s), адрес и порт.",
                ));
            }
        }
        Ok(self)
    }

    /// Выполняет серверные часы и шаги общих матчей.
    pub async fn run_contests(self: Arc<Self>) {
        live::run(self).await;
    }

    async fn database<T: Send + 'static>(
        self: &Arc<Self>,
        action: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.work(move |state| {
            let mut connection = state.db.lock().map_err(|_| Error::unavailable())?;
            action(&mut connection)
        })
        .await
    }

    async fn work<T: Send + 'static>(
        self: &Arc<Self>,
        action: impl FnOnce(&Self) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let queued = self
            .waiting
            .try_acquire()
            .map_err(|_| Error::unavailable())?;
        let permit =
            tokio::time::timeout(Duration::from_secs(2), self.workers.clone().acquire_owned())
                .await
                .map_err(|_| Error::unavailable())?
                .map_err(|_| Error::unavailable())?;
        drop(queued);
        let state = self.clone();
        // Background Worker: блокирующая работа выполняется в пуле Tokio.
        tokio::task::spawn_blocking(move || {
            // Лимит сохраняется, даже если клиент бросил HTTP-запрос.
            let _slot = permit;
            action(&state)
        })
        .await
        .map_err(Error::internal)?
    }

    fn token(&self, headers: &HeaderMap) -> Option<Uuid> {
        let id = token_cookie(headers)?;
        let mut sessions = self.sessions.lock().ok()?;
        let now = Instant::now();
        sessions.retain(|_, expiry| *expiry > now);
        sessions.contains_key(&id).then_some(id)
    }

    fn cookie(&self, token: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure_cookie { "; Secure" } else { "" };
        HeaderValue::from_str(&format!("{COOKIE}={token}; Path=/api/admin; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"))
            .expect("статические атрибуты и UUID")
    }
}

fn token_cookie(headers: &HeaderMap) -> Option<Uuid> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, token)| {
            (name == COOKIE)
                .then(|| Uuid::parse_str(token).ok())
                .flatten()
        })
}

pub(super) fn router(state: Arc<AdminStore>) -> Router {
    let protected = Router::new()
        .route("/session", get(session).delete(logout))
        .route("/templates", get(templates))
        .route("/levels", get(list_levels).post(create_level))
        .route(
            "/levels/{id}",
            get(read_level).put(update_level).delete(delete_level),
        )
        .route(
            "/competitions",
            get(list_competitions).post(create_competition),
        )
        .route(
            "/competitions/{id}",
            axum::routing::put(update_competition).delete(delete_competition),
        )
        .route("/competitions/{id}/duplicate", post(duplicate))
        .route("/competitions/{id}/archive", post(archive))
        .route("/preview", post(preview))
        .route("/preview/check", post(preview_check))
        .route("/preview/sessions", post(preview_create))
        .nest("/preview", training::session_routes(state.preview.clone()))
        .merge(live::admin_routes())
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize));
    Router::new()
        .route("/login", post(login))
        .merge(protected)
        .layer(DefaultBodyLimit::max(160 * 1024))
        .layer(middleware::from_fn(require_write_header))
        .layer(middleware::map_response(
            |mut response: Response| async move {
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                response
            },
        ))
        .with_state(state)
}

async fn require_write_header(request: Request, next: Next) -> Result<Response> {
    if !matches!(*request.method(), Method::GET | Method::HEAD)
        && request
            .headers()
            .get("x-arena-admin")
            .is_none_or(|value| value != "1")
    {
        return Err(Error(
            StatusCode::FORBIDDEN,
            "Административный запрос должен исходить из панели.".into(),
        ));
    }
    Ok(next.run(request).await)
}

// Защищённые маршруты проверяют административную сессию на сервере.
async fn authorize(
    State(state): State<Arc<AdminStore>>,
    request: Request,
    next: Next,
) -> Result<Response> {
    if state.token(request.headers()).is_none() {
        return Err(unauthorized());
    }
    Ok(next.run(request).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    password: String,
}

// Проверяет пароль по хешу и создаёт ограниченную по времени сессию.
async fn login(
    State(state): State<Arc<AdminStore>>,
    headers: HeaderMap,
    request: Result<Json<Credentials>, JsonRejection>,
) -> Result<Response> {
    let password = body(request)?.password;
    if password.is_empty() || password.len() > 256 {
        return Err(unauthorized());
    }
    {
        let mut attempts = state.attempts.lock().map_err(|_| Error::unavailable())?;
        let now = Instant::now();
        attempts.retain(|time| now.duration_since(*time) < Duration::from_secs(60));
        if attempts.len() >= 10 {
            return Err(Error(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много попыток. Попробуй через минуту.".into(),
            ));
        }
        attempts.push_back(now);
    }
    let hash = state
        .database(|db| store::password_hash(db))
        .await?
        .ok_or_else(|| {
            Error::unavailable_with(
                "Учётная запись не настроена. Задай пароль при запуске сервера.",
            )
        })?;
    state
        .work(move |_| {
            let hash: PasswordHash = hash.parse().map_err(Error::internal)?;
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .map_err(|_| unauthorized())
        })
        .await?;
    let token = Uuid::new_v4();
    {
        let mut sessions = state.sessions.lock().map_err(|_| Error::unavailable())?;
        let now = Instant::now();
        sessions.retain(|_, expiry| *expiry > now);
        if let Some(previous) = token_cookie(&headers) {
            sessions.remove(&previous);
        }
        if sessions.len() >= 32
            && let Some(id) = sessions
                .iter()
                .min_by_key(|(_, expiry)| *expiry)
                .map(|(id, _)| *id)
        {
            sessions.remove(&id);
        }
        sessions.insert(token, now + SESSION_TTL);
    }
    Ok((
        [(
            header::SET_COOKIE,
            state.cookie(&token.to_string(), SESSION_TTL.as_secs()),
        )],
        Json(serde_json::json!({ "role": "administrator" })),
    )
        .into_response())
}

async fn session() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "role": "administrator" }))
}

async fn logout(State(state): State<Arc<AdminStore>>, headers: HeaderMap) -> Result<Response> {
    if let Some(id) = token_cookie(&headers) {
        state
            .sessions
            .lock()
            .map_err(|_| Error::unavailable())?
            .remove(&id);
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, state.cookie("", 0))],
    )
        .into_response())
}

async fn templates() -> Json<Vec<LevelDraft>> {
    Json(levels::templates())
}

async fn list_levels(State(state): State<Arc<AdminStore>>) -> Result<Json<Vec<store::SavedLevel>>> {
    state.database(|db| store::list_levels(db)).await.map(Json)
}
async fn read_level(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<Json<store::SavedLevel>> {
    state
        .database(move |db| store::get_level(db, id))
        .await
        .map(Json)
}
async fn create_level(
    State(state): State<Arc<AdminStore>>,
    data: Result<Json<LevelDraft>, JsonRejection>,
) -> Result<(StatusCode, Json<store::SavedLevel>)> {
    let data = body(data)?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .database(move |db| store::save_level(db, None, data))
                .await?,
        ),
    ))
}
async fn update_level(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    data: Result<Json<LevelDraft>, JsonRejection>,
) -> Result<Json<store::SavedLevel>> {
    let data = body(data)?;
    state
        .database(move |db| store::save_level(db, Some(id), data))
        .await
        .map(Json)
}
async fn delete_level(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state
        .database(move |db| store::delete_level(db, id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn list_competitions(
    State(state): State<Arc<AdminStore>>,
) -> Result<Json<Vec<store::Competition>>> {
    state
        .database(|db| store::list_competitions(db))
        .await
        .map(Json)
}
async fn create_competition(
    State(state): State<Arc<AdminStore>>,
    data: Result<Json<CompetitionInput>, JsonRejection>,
) -> Result<(StatusCode, Json<store::Competition>)> {
    let data = body(data)?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .database(move |db| store::save_competition(db, None, data))
                .await?,
        ),
    ))
}
async fn update_competition(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    data: Result<Json<CompetitionInput>, JsonRejection>,
) -> Result<Json<store::Competition>> {
    let data = body(data)?;
    state
        .database(move |db| store::save_competition(db, Some(id), data))
        .await
        .map(Json)
}
async fn duplicate(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<Json<store::Competition>> {
    state
        .database(move |db| store::duplicate(db, id))
        .await
        .map(Json)
}
async fn archive(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<Json<store::Competition>> {
    state
        .database(move |db| store::archive(db, id))
        .await
        .map(Json)
}

async fn delete_competition(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    let service = state.clone();
    state
        .database(move |db| service.live.delete_competition(db, id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// Публичные тренировки — неизменяемые одиночные шаблоны, а не карты преподавателя из БД.
pub(super) fn training_lessons() -> Result<Vec<Lesson>> {
    levels::catalog()
        .filter(|(_, level)| level.competition.is_none() && level.players == 1)
        .map(|(key, level)| {
            let mut config = level.config().map_err(Error::invalid)?;
            config.end_when_one_snake_remains = false;
            config.starting_snakes[0].name = "Твоя змейка".into();
            // В задании на очки нужно дожить до конца заданного числа ходов:
            // ядро при этом сохраняет набранные очки и сообщает об успехе.
            if config.training_objective.is_none() {
                config.training_objective =
                    Some(arena_core::TrainingObjective::Steps(level.max_steps));
            }
            Ok(Lesson {
                level: LevelSummary {
                    id: key.into(),
                    difficulty: level.difficulty_label().into(),
                    criterion: level.criterion(),
                    title: level.title.clone(),
                    description: level.description.clone(),
                    max_steps: level.max_steps,
                    starter: String::new(),
                },
                solution: Some(level.starter.clone()),
                scenario: Scenario {
                    config,
                    seed: u64::from(level.seed),
                    features: level.features(),
                    rules: None,
                    opponents: false,
                },
            })
        })
        .collect()
}

pub(super) fn competitive_practice(id: &str, opponents: usize) -> Option<Scenario> {
    if !matches!(
        id,
        "contest-food" | "contest-survival" | "contest-territory"
    ) {
        return None;
    }
    let (_, level) = levels::competition_catalog().find(|(key, _)| *key == id)?;
    let mut config = level.config().ok()?;
    let seed = u64::from(level.seed);
    levels::shuffled_starts(&mut config, seed);
    config.starting_snakes.truncate(opponents + 1);
    config.starting_snakes[0].name = "Твоя змейка".into();
    Some(Scenario {
        config,
        seed,
        features: level.features(),
        rules: level.rules(),
        opponents: true,
    })
}

fn scenario(level: &LevelDraft) -> Result<Scenario> {
    let mut config = level.config().map_err(Error::invalid)?;
    let seed = u64::from(level.seed);
    levels::shuffled_starts(&mut config, seed);
    Ok(Scenario {
        config,
        seed,
        features: level.features(),
        rules: level.rules(),
        opponents: false,
    })
}

async fn preview(data: Result<Json<LevelDraft>, JsonRejection>) -> Result<Response> {
    let level = body(data)?;
    let scenario = scenario(&level)?;
    let arena = match scenario.arena() {
        Ok(arena) => arena,
        Err(error) => return Ok(error.into_response()),
    };
    Ok(Json(serde_json::json!({
        "id": "admin-preview", "title": level.title, "description": level.description,
        "difficulty": level.difficulty_label(), "criterion": level.criterion(),
        "max_steps": level.max_steps, "starter": level.starter, "goal": level.goal(),
        "commands": training::commands(scenario.features), "board": crate::arena_view(&arena),
        "ticks_per_second": level.ticks_per_second, "score_mode": scenario.config.training_objective.is_none(),
    })).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewSource {
    level: LevelDraft,
    source: String,
}

async fn preview_check(data: Result<Json<PreviewSource>, JsonRejection>) -> Result<Response> {
    let data = body(data)?;
    let scenario = scenario(&data.level)?;
    Ok(
        match Program::check(&data.source, scenario.features, Limits::default()) {
            Ok(()) => Json(serde_json::json!({ "valid": true })).into_response(),
            Err(error) => training::ApiError::diagnostic(error).into_response(),
        },
    )
}

async fn preview_create(
    State(state): State<Arc<AdminStore>>,
    data: Result<Json<PreviewSource>, JsonRejection>,
) -> Result<Response> {
    let data = body(data)?;
    let scenario = scenario(&data.level)?;
    Ok(training::create_session(&state.preview, scenario, &data.source).into_response())
}

fn body<T>(value: std::result::Result<Json<T>, JsonRejection>) -> Result<T> {
    value.map(|Json(value)| value).map_err(|error| {
        let message = if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            "Запрос слишком большой."
        } else {
            "Проверь заполнение полей и формат данных."
        };
        Error(error.status(), message.into())
    })
}

#[derive(Debug)]
pub struct Error(StatusCode, String);

impl Error {
    fn invalid(message: impl Into<String>) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, message.into())
    }
    fn conflict(message: &str) -> Self {
        Self(StatusCode::CONFLICT, message.into())
    }
    fn missing(message: &str) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }
    fn unavailable() -> Self {
        Self::unavailable_with("Сервер занят. Повтори попытку.")
    }
    fn unavailable_with(message: &str) -> Self {
        Self(StatusCode::SERVICE_UNAVAILABLE, message.into())
    }
    fn internal(error: impl fmt::Display) -> Self {
        eprintln!("Ошибка административного сервера: {error}");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Не удалось выполнить операцию.".into(),
        )
    }
}

fn unauthorized() -> Error {
    Error(
        StatusCode::UNAUTHORIZED,
        "Требуется вход администратора или пароль неверен.".into(),
    )
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::internal(error)
    }
}
impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::internal(error)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for Error {}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "message": self.1 }))).into_response()
    }
}
