//! HTTP и WebSocket соревнований для преподавателя, участника и экрана трансляции.

mod db;
mod history;
mod matches;

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use snake_dsl::{Limits, Program};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::{
    AdminStore, Error, Result,
    levels::{self, LevelDraft},
};
use crate::training::{self, Scenario};

const COOKIE: &str = "arena_contestant";
const INTERVAL: Duration = Duration::from_millis(150);

pub(super) struct Live {
    matches: Mutex<BTreeMap<i64, matches::Active>>,
    presence: Mutex<BTreeMap<i64, usize>>,
    // Semaphore: одно разрешение на каждое открытое WebSocket-соединение.
    sockets: Arc<Semaphore>,
    practice: training::Sessions,
    summaries: Mutex<BTreeMap<i64, Roster>>,
    writes: Mutex<(Instant, usize)>,
}

struct Roster {
    built: Instant,
    ordinal: i64,
    phase: String,
    players: serde_json::Value,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            matches: Mutex::default(),
            presence: Mutex::default(),
            sockets: Arc::new(Semaphore::new(128)),
            practice: training::Sessions::default(),
            summaries: Mutex::default(),
            writes: Mutex::new((Instant::now(), 0)),
        }
    }
}

impl Live {
    pub(super) fn delete_competition(&self, conn: &mut Connection, id: i64) -> Result<()> {
        // Тот же порядок блокировок, что при игровом шаге: база, затем активные матчи.
        let mut active = self.matches.lock().map_err(|_| Error::unavailable())?;
        let mut summaries = self.summaries.lock().map_err(|_| Error::unavailable())?;
        super::store::delete_competition(conn, id)?;
        active.remove(&id);
        summaries.remove(&id);
        Ok(())
    }
}

/// При обновлении старой БД сохраняем уже принятые и рабочие версии даже
/// в открытом не первом раунде. Срок и номер раунда при этом не меняются.
pub(super) fn restore_legacy_writing(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    let events = tx
        .prepare(
            "SELECT competition_id,ordinal FROM live_events WHERE phase='writing' AND ordinal>0",
        )?
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, ordinal) in events {
        db::seed_round_drafts(tx, id, ordinal)?;
    }
    Ok(())
}

pub(super) fn admin_routes() -> Router<Arc<AdminStore>> {
    Router::new()
        .merge(history::routes())
        .route("/live/{id}", get(admin_view).post(control))
        .route("/live/{id}/ws", get(admin_ws))
        .route("/live/{id}/source/{who}", get(source))
}

pub(crate) fn router(state: Arc<AdminStore>) -> Router {
    let writing = Router::new()
        .route("/join", post(join))
        .route("/{id}/draft", put(save))
        .route("/{id}/practice/check", post(check))
        .route("/{id}/practice/sessions", post(practice))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            |State(state): State<Arc<AdminStore>>,
             request: axum::extract::Request,
             next: axum::middleware::Next| async move {
                if request
                    .headers()
                    .get("x-arena-participant")
                    .is_none_or(|value| value != "1")
                {
                    return Err(Error(
                        StatusCode::FORBIDDEN,
                        "Запрос должен исходить из рабочего места участника.".into(),
                    ));
                }
                {
                    let mut writes = state.live.writes.lock().map_err(|_| Error::unavailable())?;
                    if writes.0.elapsed() >= Duration::from_secs(1) {
                        *writes = (Instant::now(), 0);
                    }
                    if writes.1 >= 150 {
                        return Err(Error(
                            StatusCode::TOO_MANY_REQUESTS,
                            "Слишком много запросов. Повтори через секунду.".into(),
                        ));
                    }
                    writes.1 += 1;
                }
                Ok(next.run(request).await)
            },
        ));
    Router::new()
        .merge(writing)
        .route("/{id}/state", get(participant_view))
        .route("/{id}/work", get(work))
        .route("/{id}/ws", get(participant_ws))
        .route("/{id}/display", get(display_view))
        .route("/{id}/display/ws", get(display_ws))
        .nest(
            "/practice",
            training::session_routes(state.live.practice.clone()).route_layer(
                axum::middleware::from_fn_with_state(state.clone(), authorize_practice_session),
            ),
        )
        .layer(DefaultBodyLimit::max(100 * 1024))
        .layer(axum::middleware::map_response(
            |mut response: Response| async move {
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                response
            },
        ))
        .with_state(state)
}

async fn authorize_practice_session(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<String>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<Response> {
    let Some(capability) = token(request.headers()) else {
        return Err(participant_required());
    };
    if request.method() != axum::http::Method::GET {
        if request
            .headers()
            .get("x-arena-participant")
            .is_none_or(|value| value != "1")
        {
            return Err(Error(
                StatusCode::FORBIDDEN,
                "Запрос должен исходить из рабочего места участника.".into(),
            ));
        }
        let mut writes = state.live.writes.lock().map_err(|_| Error::unavailable())?;
        if writes.0.elapsed() >= Duration::from_secs(1) {
            *writes = (Instant::now(), 0);
        }
        if writes.1 >= 150 {
            return Err(Error(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много запросов. Повтори через секунду.".into(),
            ));
        }
        writes.1 += 1;
    }
    let cleanup = request.method() == axum::http::Method::DELETE;
    let owner = match state.live.practice.owner(&id) {
        Ok(owner) if owner.token == capability => owner,
        // Missing and foreign IDs intentionally have identical, harmless DELETE replies.
        _ if cleanup => return Ok(StatusCode::NO_CONTENT.into_response()),
        _ => return Err(Error::missing("Тренировка не найдена.")),
    };
    if cleanup {
        return Ok(next.run(request).await);
    }
    state
        .database(move |conn| {
            db::member(conn, owner.competition, Some(owner.token))?
                .ok_or_else(participant_required)?;
            let event = db::event(conn, owner.competition)?;
            if event.phase != "writing"
                || event.ordinal != owner.ordinal
                || event
                    .deadline_ms
                    .is_some_and(|deadline| deadline <= db::now())
            {
                return Err(Error::conflict(
                    "Приём решений закрыт, тренировка завершена.",
                ));
            }
            Ok(())
        })
        .await?;
    Ok(next.run(request).await)
}

pub(super) async fn run(state: Arc<AdminStore>) {
    let mut timer = tokio::time::interval(Duration::from_millis(25));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        let service = state.clone();
        if let Err(error) = state
            .database(move |conn| {
                let mut active = service
                    .live
                    .matches
                    .lock()
                    .map_err(|_| Error::unavailable())?;
                matches::tick(conn, &mut active)
            })
            .await
            && error.0 != StatusCode::SERVICE_UNAVAILABLE
        {
            eprintln!("Не удалось обновить соревнования: {error}");
        }
    }
}

pub fn participant_required() -> Error {
    Error(
        StatusCode::UNAUTHORIZED,
        "Сессия участника недоступна.".into(),
    )
}

fn token(headers: &HeaderMap) -> Option<Uuid> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|value| value.trim().split_once('='))
        .find_map(|(name, value)| {
            if name == COOKIE {
                Uuid::parse_str(value).ok()
            } else {
                None
            }
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Join {
    code: String,
    name: String,
}

async fn join(
    State(state): State<Arc<AdminStore>>,
    headers: HeaderMap,
    data: std::result::Result<Json<Join>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    let Join { code, name } = super::body(data)?;
    let old = token(&headers);
    let (id, capability) = state
        .database(move |conn| db::join(conn, code.trim().to_owned(), name, old))
        .await?;
    let secure = if state.secure_cookie { "; Secure" } else { "" };
    let cookie=HeaderValue::from_str(&format!("{COOKIE}={capability}; Path=/api/contest; HttpOnly; SameSite=Strict; Max-Age=604800{secure}"))
        .map_err(Error::internal)?;
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(serde_json::json!({"id":id})),
    )
        .into_response())
}

async fn save(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    data: std::result::Result<Json<db::Save>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<db::Draft>> {
    let capability = token(&headers);
    let data = super::body(data)?;
    state
        .database(move |conn| db::save(conn, id, capability, data))
        .await
        .map(Json)
}

async fn control(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    data: std::result::Result<Json<db::Command>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode> {
    let command = super::body(data)?;
    state
        .database(move |conn| db::control(conn, id, command))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn source(
    State(state): State<Arc<AdminStore>>,
    Path((id, who)): Path<(i64, i64)>,
) -> Result<Json<db::Draft>> {
    state
        .database(move |conn| {
            let e = db::event(conn, id)?;
            let belongs = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM contestants WHERE competition_id=?1 AND id=?2)",
                params![id, who],
                |r| r.get::<_, bool>(0),
            )?;
            if !belongs {
                return Err(Error::missing("Участник не найден."));
            }
            db::displayed_draft(conn, &e, who)
        })
        .await
        .map(Json)
}

#[derive(Clone, Copy)]
enum Role {
    Display,
    Participant(Option<Uuid>),
    Admin,
}

#[derive(Serialize)]
struct Player {
    id: i64,
    name: String,
    connected: bool,
    ready: bool,
    status: String,
    saved_ms: Option<i64>,
}

// Формирует снимок для конкретной роли и ограничивает доступ к персональному черновику.
async fn snapshot(state: &Arc<AdminStore>, id: i64, role: Role) -> Result<serde_json::Value> {
    let service = state.clone();
    state.database(move |conn|{
        let e=db::event(conn,id)?;
        if e.phase=="draft" && !matches!(role,Role::Admin) {return Err(Error::missing("Трансляция ещё не открыта."));}
        let me=match role {
            Role::Participant(token)=>Some(db::member(conn,id,token)?.ok_or_else(participant_required)?),
            _=>None,
        };
        let participants = {
            let mut summaries=service.live.summaries.lock().map_err(|_|Error::unavailable())?;
            let now=Instant::now();
            summaries.retain(|_,roster|now.duration_since(roster.built)<Duration::from_secs(2));
            if let Some(roster)=summaries.get(&id).filter(|roster|roster.ordinal==e.ordinal && roster.phase==e.phase && now.duration_since(roster.built)<INTERVAL) {
                roster.players.clone()
            } else {
            let online=service.live.presence.lock().map_err(|_|Error::unavailable())?;
            let mut query=conn.prepare("SELECT c.id,c.name,CASE WHEN f.status IS NULL THEN s.contestant_id IS NOT NULL ELSE f.status IN ('pending','eligible') END,COALESCE(f.status,CASE
                WHEN s.contestant_id IS NOT NULL THEN 'ready' WHEN d.check_error IS NOT NULL THEN 'invalid' WHEN d.revision IS NOT NULL THEN 'saved' ELSE 'empty' END),d.saved_ms
                FROM contestants c LEFT JOIN drafts d ON d.contestant_id=c.id AND d.ordinal=?2
                LEFT JOIN submitted_programs s ON s.contestant_id=c.id AND s.competition_id=c.competition_id
                LEFT JOIN frozen_programs f ON f.contestant_id=c.id AND f.ordinal=?2
                WHERE c.competition_id=?1 AND c.excluded=0 ORDER BY c.id")?;
            let players=query.query_map(params![id,e.ordinal],|r|{
                let id=r.get(0)?;
                Ok(Player{id,name:r.get(1)?,connected:online.contains_key(&id),ready:r.get(2)?,status:r.get(3)?,
                    saved_ms:r.get(4)?})
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            let value=serde_json::to_value(players)?;
            summaries.insert(id,Roster{built:now,ordinal:e.ordinal,phase:e.phase.clone(),players:value.clone()});
            value
            }
        };
        let mut participants=participants;
        if !matches!(role,Role::Admin) && let Some(players)=participants.as_array_mut() {
            for player in players { player["saved_ms"]=serde_json::Value::Null; }
        }
        let personal=me.map(|who|db::displayed_draft(conn,&e,who)).transpose()?;
        let own_error=if let Some(who)=me{
            conn.query_row("SELECT error FROM frozen_programs WHERE contestant_id=?1 AND ordinal=?2",params![who,e.ordinal],
                |r|r.get::<_,Option<String>>(0)).optional()?.flatten()
        }else{None};
        let arena=if matches!(role,Role::Display) {
            service.live.matches.lock().map_err(|_|Error::unavailable())?
                .get(&id).map(|running|crate::arena_view(&running.arena))
        }else{None};
        let round=if e.ordinal>=0 {
            let (level,seconds)=db::level(conn,&e)?;
            let level=if matches!(e.phase.as_str(),"results"|"finished"){level}else{level.canonical()};
            Some(serde_json::json!({"title":level.title,"description":level.description,"vision_size":level.vision_size,"seconds":seconds,"hz":level.ticks_per_second,"goal":level.goal(),"mode":level.mode_title(),"max_steps":level.max_steps}))
        }else{None};
        let final_phase=matches!(e.phase.as_str(),"results"|"finished");
        let results=if final_phase{matches::rows(conn,&e)?}else{Vec::new()};
        let totals=if final_phase{matches::totals(conn,&e)?}else{Vec::new()};
        let ready=participants.as_array().map_or(0,|players|players.iter().filter(|player|player["ready"]==true).count());
        Ok(serde_json::json!({"event":e,"participants":participants,"round":round,"me":me,"draft":personal,
            "own_error":own_error,"arena":arena,"results":results,"totals":totals,"server_ms":db::now(),"ready":ready,
            "join_origin":service.public_origin}))
    }).await
}

async fn admin_view(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    snapshot(&state, id, Role::Admin).await.map(Json)
}
async fn participant_view(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    snapshot(&state, id, Role::Participant(token(&headers)))
        .await
        .map(Json)
}
async fn display_view(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    snapshot(&state, id, Role::Display).await.map(Json)
}

fn practice_map(
    conn: &Connection,
    id: i64,
    capability: Option<Uuid>,
    ordinal: Option<i64>,
) -> Result<(db::Event, LevelDraft, Scenario)> {
    let who = db::member(conn, id, capability)?.ok_or_else(participant_required)?;
    let e = db::event(conn, id)?;
    if e.phase != "writing"
        || ordinal.is_some_and(|ordinal| ordinal != e.ordinal)
        || e.deadline_ms.is_some_and(|deadline| deadline <= db::now())
    {
        return Err(Error::conflict("Задание этого раунда закрыто."));
    }
    let mut level = db::level(conn, &e)?.0.canonical().compatible_starter();
    if !level.is_survival() {
        return Err(Error::conflict("Доступен только режим «Выживание»."));
    }
    let mut config = level.config().map_err(Error::invalid)?;
    let seed = u64::from(level.seed).wrapping_add(e.ordinal as u64);
    levels::shuffled_starts(&mut config, seed);
    let index = conn.query_row(
        "SELECT COUNT(*) FROM contestants WHERE competition_id=?1 AND excluded=0
         AND CASE WHEN ?3 THEN name < (SELECT name FROM contestants WHERE id=?2) COLLATE BINARY ELSE id<?2 END",
        params![id, who, level.rules().is_some()],
        |r| r.get::<_, u8>(0),
    )?;
    let mut start = config
        .starting_snakes
        .get(usize::from(index))
        .cloned()
        .ok_or_else(|| Error::conflict("Не удалось назначить стартовое место."))?;
    start.name = "Твоя змейка".into();
    config.starting_snakes = vec![start];
    config.end_when_one_snake_remains = false;
    let features = db::common_features(conn, id)?;
    if !level.starter.is_empty()
        && Program::check(&level.starter, features, Limits::default()).is_err()
    {
        level.starter.clear();
    }
    let vision_size = level.vision_size;
    let rules = level.rules();
    Ok((
        e,
        level,
        Scenario {
            config,
            seed,
            features,
            vision_size,
            rules,
            opponents: false,
        },
    ))
}

async fn work(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response> {
    let capability = token(&headers);
    let (event, level, scenario) = state
        .database(move |conn| practice_map(conn, id, capability, None))
        .await?;
    let arena = match scenario.arena() {
        Ok(arena) => arena,
        Err(error) => return Ok(error.into_response()),
    };
    Ok(Json(serde_json::json!({"id":format!("contest-{id}-{}",event.ordinal),"title":level.title,"difficulty":level.difficulty_label(),
        "description":level.description,"criterion":level.criterion(),"max_steps":level.max_steps,"starter":level.starter,
        "goal":level.goal(),"vision_size":level.vision_size,"commands":training::commands(scenario.features),"ticks_per_second":level.ticks_per_second,
        "score_mode":scenario.config.training_objective.is_none(),"board":crate::arena_view(&arena)})).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Practice {
    source: String,
    ordinal: i64,
}

async fn check(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    data: std::result::Result<Json<Practice>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    let data = super::body(data)?;
    let capability = token(&headers);
    let (_, _, scenario) = state
        .database(move |conn| practice_map(conn, id, capability, Some(data.ordinal)))
        .await?;
    Ok(
        match Program::check(&data.source, scenario.features, Limits::default()) {
            Ok(()) => Json(serde_json::json!({"valid":true})).into_response(),
            Err(error) => training::ApiError::diagnostic(error).into_response(),
        },
    )
}

async fn practice(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    data: std::result::Result<Json<Practice>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    let data = super::body(data)?;
    let capability = token(&headers);
    let sessions = state.live.practice.clone();
    let (_, _, scenario) = state
        .database(move |conn| {
            let map=practice_map(conn,id,capability,Some(data.ordinal))?;
            // Database lock remains held only for the bounded ownership check
            // and pruning, never for compilation or execution of the DSL.
            let active=conn.prepare("SELECT c.competition_id,e.ordinal,c.token FROM contestants c
                JOIN live_events e ON e.competition_id=c.competition_id
                WHERE c.excluded=0 AND e.phase='writing' AND (e.deadline_ms IS NULL OR e.deadline_ms>?1)")?
                .query_map([db::now()],|row|Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,String>(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter().filter_map(|(competition,ordinal,token)|Uuid::parse_str(&token).ok().map(|token|training::PracticeOwner {competition,ordinal,token}))
                .collect::<std::collections::BTreeSet<_>>();
            sessions.prune_stale_practice(&active).map_err(|_|Error::unavailable())?;
            Ok(map)
        })
        .await?;
    let owner = training::PracticeOwner {
        competition: id,
        ordinal: data.ordinal,
        token: capability.ok_or_else(participant_required)?,
    };
    Ok(
        training::create_owned_session(&state.live.practice, scenario, &data.source, Some(owner))
            .into_response(),
    )
}

async fn admin_ws(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(state, id, Role::Admin, headers, ws).await
}
async fn participant_ws(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(state, id, Role::Participant(token(&headers)), headers, ws).await
}
async fn display_ws(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(state, id, Role::Display, headers, ws).await
}

fn origin_matches(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some(origin) = origin
        .to_str()
        .ok()
        .and_then(|origin| origin.parse::<Uri>().ok())
    else {
        return false;
    };
    matches!(origin.scheme_str(), Some("http" | "https"))
        && headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
            == origin.authority().map(|authority| authority.as_str())
}

async fn upgrade(
    state: Arc<AdminStore>,
    id: i64,
    role: Role,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if !origin_matches(&headers) {
        return Err(Error(
            StatusCode::FORBIDDEN,
            "Недопустимый источник подключения.".into(),
        ));
    }
    let permit = state
        .live
        .sockets
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::unavailable())?;
    let first = snapshot(&state, id, role).await?;
    Ok(ws
        .max_message_size(1024)
        .max_frame_size(1024)
        .max_write_buffer_size(256 * 1024)
        .on_upgrade(move |socket| async move {
            let _slot = permit;
            let _presence = first["me"]
                .as_i64()
                .map(|who| Presence::new(state.clone(), who));
            stream(socket, state, id, role, headers).await;
        }))
}

struct Presence(Arc<AdminStore>, i64);
impl Presence {
    fn new(state: Arc<AdminStore>, who: i64) -> Self {
        if let Ok(mut present) = state.live.presence.lock() {
            *present.entry(who).or_default() += 1;
        }
        Self(state, who)
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        if let Ok(mut present) = self.0.live.presence.lock()
            && let Some(count) = present.get_mut(&self.1)
        {
            *count -= 1;
            if *count == 0 {
                present.remove(&self.1);
            }
        }
    }
}

// Передаёт клиенту актуальные снимки состояния через WebSocket.
async fn stream(
    mut socket: WebSocket,
    state: Arc<AdminStore>,
    id: i64,
    role: Role,
    headers: HeaderMap,
) {
    let mut frames = tokio::time::interval(INTERVAL);
    frames.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut ping = tokio::time::interval(Duration::from_secs(12));
    let mut received = Instant::now();
    let mut previous = serde_json::Value::Null;
    let mut refreshed = Instant::now();
    loop {
        // Синхронизация: ждём обновления поля, проверки связи или входящего сообщения.
        let outgoing = tokio::select! {
            _=frames.tick()=>{
                if matches!(role,Role::Admin) && state.token(&headers).is_none(){break;}
                match snapshot(&state,id,role).await{
                    Ok(mut value)=>{
                        let time=value["server_ms"].take();
                        if value==previous && refreshed.elapsed()<Duration::from_secs(1) {continue;}
                        previous=value.clone();
                        refreshed=Instant::now();
                        value["server_ms"]=time;
                        Message::Text(value.to_string().into())
                    }
                    Err(error) if error.0==StatusCode::SERVICE_UNAVAILABLE=>continue,
                    Err(_)=>break,
                }
            }
            _=ping.tick()=>{
                if received.elapsed()>Duration::from_secs(36){break;}
                Message::Ping(Default::default())
            }
            message=socket.recv()=>match message {
                Some(Ok(Message::Ping(_)|Message::Pong(_)))=>{received=Instant::now();continue;}
                _=>break,
            }
        };
        if !matches!(
            tokio::time::timeout(Duration::from_secs(2), socket.send(outgoing)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
}
