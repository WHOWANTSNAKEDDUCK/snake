//! Локальный авторитетный сервер для матчей доверенных Native-алгоритмов.
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use arena_core::{
    Arena, ArenaConfig, ArenaSnapshot, BotAction, BotObservation, Direction, MatchState, Position,
    SnakeConfig, SnakeStatus,
};
use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use network_protocol::{
    ArenaView, CellPosition, ClientMessage, MAX_MESSAGE_BYTES, PROTOCOL_VERSION, PlayerView,
    RoomState, RoomView, ServerMessage, SnakeView, TrustedBot, decode_client,
};
use tokio::sync::{Semaphore, mpsc};
use uuid::Uuid;

const MAX_CONNECTIONS: usize = 64;
mod admin;
mod training;
pub use admin::{AdminStore, Error as AdminError};
const MAX_RETAINED_SESSIONS: usize = 256;
const MAX_ROOMS: usize = 16;
const OUTBOUND_CAPACITY: usize = 64;

/// Разделяемое состояние сервера. Все изменения комнат проходят через один mutex.
pub struct ServerState {
    registry: Mutex<Registry>,
    slots: Arc<Semaphore>,
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            registry: Mutex::new(Registry::default()),
            slots: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
        }
    }
}

#[derive(Default)]
struct Registry {
    next_session: u64,
    next_room: u64,
    sessions: BTreeMap<u64, Session>,
    rooms: BTreeMap<u64, Room>,
}

struct Session {
    name: Option<String>,
    room_id: Option<u64>,
    sender: mpsc::Sender<ServerMessage>,
    resume_token: Uuid,
    connected: bool,
    disconnected_at: Option<Instant>,
}

struct Room {
    id: u64,
    name: String,
    owner: u64,
    max_players: u8,
    invite_code: Option<String>,
    players: BTreeMap<u64, PlayerView>,
    phase: RoomState,
    arena: Option<Arena>,
    updated_at: Instant,
}

impl Room {
    fn view(&self) -> RoomView {
        RoomView {
            id: self.id,
            name: self.name.clone(),
            max_players: self.max_players,
            players: self.players.values().cloned().collect(),
            state: self.phase.clone(),
            private: self.invite_code.is_some(),
        }
    }
}

/// Создаёт HTTP/WebSocket маршруты сервера.
pub fn router(state: Arc<ServerState>) -> Router {
    router_with_admin(
        state,
        Arc::new(AdminStore::open(None, None, false).expect("миграция тестовой базы")),
    )
}

/// Создаёт маршруты с постоянным административным хранилищем.
pub fn router_with_admin(state: Arc<ServerState>, admin: Arc<AdminStore>) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws", get(upgrade))
        .with_state(state)
        .nest(
            "/api/training",
            training::router(training::Sessions::default()),
        )
        .nest("/api/admin", admin::router(admin.clone()))
        .nest("/api/contest", admin::live::router(admin))
}

async fn upgrade(
    ws: WebSocketUpgrade,
    State(state): State<Arc<ServerState>>,
) -> impl axum::response::IntoResponse {
    ws.max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<ServerState>) {
    let Ok(_permit) = state.slots.clone().try_acquire_owned() else {
        return;
    };
    let (sender, mut receiver) = mpsc::channel(OUTBOUND_CAPACITY);
    let mut session_id = {
        let mut registry = state.registry.lock().expect("registry mutex poisoned");
        if registry.sessions.len() >= MAX_RETAINED_SESSIONS {
            return;
        }
        registry.next_session += 1;
        let id = registry.next_session;
        registry.sessions.insert(
            id,
            Session {
                name: None,
                room_id: None,
                sender: sender.clone(),
                resume_token: Uuid::new_v4(),
                connected: true,
                disconnected_at: None,
            },
        );
        id
    };
    let (mut output, mut input) = socket.split();
    let mut window = Instant::now();
    let mut count = 0u8;
    let mut idle_deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        tokio::select! {
            outgoing = receiver.recv() => {
                let Some(outgoing) = outgoing else { break; };
                let Ok(json) = serde_json::to_string(&outgoing) else { break; };
                if output.send(Message::Text(json.into())).await.is_err() { break; }
            }
            incoming = tokio::time::timeout_at(idle_deadline, input.next()) => {
                let Ok(Some(Ok(message))) = incoming else { break; };
                idle_deadline = tokio::time::Instant::now() + Duration::from_secs(60);
                if window.elapsed() >= Duration::from_secs(1) { window = Instant::now(); count = 0; }
                count = count.saturating_add(1);
                if count > 20 {
                    error(&sender, "rate_limited", "Слишком много сообщений в секунду");
                    break;
                }
                if matches!(message, Message::Close(_)) {
                    break;
                }
                let Message::Text(text) = message else { continue; };
                match decode_client(text.as_bytes()) {
                    Ok(ClientMessage::Resume { version, session_id: old_id, token }) => {
                        if let Some(resumed_id) = resume(&state, session_id, old_id, version, &token) {
                            session_id = resumed_id;
                        }
                    }
                    Ok(command) => process(&state, session_id, command),
                    Err(code) => error(&sender, code, "Некорректное сообщение"),
                }
            }
        }
    }
    disconnect(&state, session_id);
}

fn error(sender: &mpsc::Sender<ServerMessage>, code: &str, message: &str) {
    let _ = sender.try_send(ServerMessage::Error {
        code: code.into(),
        message: message.into(),
    });
}

fn process(state: &Arc<ServerState>, session_id: u64, command: ClientMessage) {
    let mut start_room = None;
    {
        let mut registry = state.registry.lock().expect("registry mutex poisoned");
        let Some(session) = registry.sessions.get(&session_id) else {
            return;
        };
        let sender = session.sender.clone();
        if !matches!(command, ClientMessage::Hello { .. }) && session.name.is_none() {
            error(&sender, "hello_required", "Сначала отправьте hello");
            return;
        }
        match command {
            ClientMessage::Hello { version, name } => {
                if version != PROTOCOL_VERSION {
                    error(
                        &sender,
                        "protocol_version",
                        "Несовместимая версия протокола",
                    );
                    return;
                }
                if !valid_name(&name) || registry.sessions[&session_id].name.is_some() {
                    error(
                        &sender,
                        "invalid_hello",
                        "Недопустимое имя или повторный hello",
                    );
                    return;
                }
                registry
                    .sessions
                    .get_mut(&session_id)
                    .expect("session exists")
                    .name = Some(name);
                let _ = sender.try_send(ServerMessage::Welcome {
                    version: PROTOCOL_VERSION,
                    session_id,
                    resume_token: registry.sessions[&session_id].resume_token.to_string(),
                });
                let _ = sender.try_send(ServerMessage::Rooms {
                    rooms: public_rooms(&registry),
                });
            }
            ClientMessage::Resume { .. } => error(
                &sender,
                "invalid_resume",
                "Повторное восстановление сессии невозможно",
            ),
            ClientMessage::ListRooms => {
                let _ = sender.try_send(ServerMessage::Rooms {
                    rooms: public_rooms(&registry),
                });
            }
            ClientMessage::CreateRoom {
                name,
                max_players,
                private,
            } => {
                if registry.sessions[&session_id].room_id.is_some()
                    || !valid_name(&name)
                    || !(2..=8).contains(&max_players)
                    || registry.rooms.len() >= MAX_ROOMS
                {
                    error(
                        &sender,
                        "invalid_room",
                        "Нельзя создать комнату с этими параметрами",
                    );
                    return;
                }
                registry.next_room += 1;
                let room_id = registry.next_room;
                let invite_code = private.then(|| format!("{:06}", room_id));
                let player = PlayerView {
                    session_id,
                    name: registry.sessions[&session_id]
                        .name
                        .clone()
                        .unwrap_or_default(),
                    ready: false,
                    bot: TrustedBot::Greedy,
                };
                let mut players = BTreeMap::new();
                players.insert(session_id, player);
                let room = Room {
                    id: room_id,
                    name,
                    owner: session_id,
                    max_players,
                    invite_code: invite_code.clone(),
                    players,
                    phase: RoomState::Waiting,
                    arena: None,
                    updated_at: Instant::now(),
                };
                let view = room.view();
                registry.rooms.insert(room_id, room);
                registry
                    .sessions
                    .get_mut(&session_id)
                    .expect("session exists")
                    .room_id = Some(room_id);
                let _ = sender.try_send(ServerMessage::Room {
                    room: view,
                    invite_code,
                });
            }
            ClientMessage::JoinRoom {
                room_id,
                invite_code,
            } => {
                if registry.sessions[&session_id].room_id.is_some() {
                    error(&sender, "already_in_room", "Сначала покиньте комнату");
                    return;
                }
                let player_name = registry.sessions[&session_id]
                    .name
                    .clone()
                    .unwrap_or_default();
                let Some(room) = registry.rooms.get_mut(&room_id) else {
                    error(&sender, "room_missing", "Комната не найдена");
                    return;
                };
                if room.phase != RoomState::Waiting
                    || room.players.len() >= usize::from(room.max_players)
                    || room
                        .invite_code
                        .as_ref()
                        .is_some_and(|code| invite_code.as_ref() != Some(code))
                {
                    error(
                        &sender,
                        "join_denied",
                        "Комната закрыта, заполнена или код неверен",
                    );
                    return;
                }
                room.players.insert(
                    session_id,
                    PlayerView {
                        session_id,
                        name: player_name,
                        ready: false,
                        bot: TrustedBot::Greedy,
                    },
                );
                room.updated_at = Instant::now();
                let view = room.view();
                registry
                    .sessions
                    .get_mut(&session_id)
                    .expect("session exists")
                    .room_id = Some(room_id);
                broadcast(&registry, &view, None);
            }
            ClientMessage::LeaveRoom => {
                if registry.sessions[&session_id]
                    .room_id
                    .and_then(|id| registry.rooms.get(&id))
                    .is_some_and(|room| room.phase == RoomState::Running)
                {
                    error(
                        &sender,
                        "match_running",
                        "Нельзя покинуть активный матч; отключение не прекращает алгоритм",
                    );
                    return;
                }
                leave_room(&mut registry, session_id);
            }
            ClientMessage::Ready { ready } => {
                let Some(room_id) = registry.sessions[&session_id].room_id else {
                    error(&sender, "not_in_room", "Сначала войдите в комнату");
                    return;
                };
                let Some(room) = registry.rooms.get_mut(&room_id) else {
                    return;
                };
                if room.phase != RoomState::Waiting {
                    error(&sender, "match_running", "Матч уже идёт");
                    return;
                }
                if let Some(player) = room.players.get_mut(&session_id) {
                    player.ready = ready;
                }
                room.updated_at = Instant::now();
                let view = room.view();
                broadcast(&registry, &view, None);
            }
            ClientMessage::ChooseBot { bot } => {
                let Some(room_id) = registry.sessions[&session_id].room_id else {
                    error(&sender, "not_in_room", "Сначала войдите в комнату");
                    return;
                };
                let Some(room) = registry.rooms.get_mut(&room_id) else {
                    return;
                };
                if room.phase != RoomState::Waiting {
                    error(
                        &sender,
                        "match_running",
                        "Нельзя менять алгоритм во время матча",
                    );
                    return;
                }
                if let Some(player) = room.players.get_mut(&session_id) {
                    player.bot = bot;
                    player.ready = false;
                }
                room.updated_at = Instant::now();
                let view = room.view();
                broadcast(&registry, &view, None);
            }
            ClientMessage::StartMatch => {
                let Some(room_id) = registry.sessions[&session_id].room_id else {
                    error(&sender, "not_in_room", "Сначала войдите в комнату");
                    return;
                };
                let Some(room) = registry.rooms.get_mut(&room_id) else {
                    return;
                };
                if room.owner != session_id
                    || room.phase != RoomState::Waiting
                    || room.players.len() < 2
                    || room.players.values().any(|player| !player.ready)
                {
                    error(
                        &sender,
                        "not_ready",
                        "Нужны владелец, два участника и готовность всех",
                    );
                    return;
                }
                match make_arena(room) {
                    Ok(arena) => {
                        room.arena = Some(arena);
                        room.phase = RoomState::Running;
                        room.updated_at = Instant::now();
                        start_room = Some(room_id);
                    }
                    Err(message) => {
                        error(&sender, "arena_config", &message);
                        return;
                    }
                }
                let view = room.view();
                broadcast(&registry, &view, None);
            }
            ClientMessage::Ping => {
                let _ = sender.try_send(ServerMessage::Pong);
            }
            ClientMessage::RegisterWasm { .. } => error(
                &sender,
                "wasm_disabled",
                "Сетевой WASM отключён до проверки системной изоляции",
            ),
        }
    }
    if let Some(room_id) = start_room {
        tokio::spawn(room_loop(state.clone(), room_id));
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 40 && !name.chars().any(char::is_control)
}

fn public_rooms(registry: &Registry) -> Vec<RoomView> {
    registry
        .rooms
        .values()
        .filter(|room| room.invite_code.is_none())
        .map(Room::view)
        .collect()
}

fn broadcast(registry: &Registry, room: &RoomView, snapshot: Option<ServerMessage>) {
    for player in &room.players {
        if let Some(session) = registry.sessions.get(&player.session_id) {
            if !session.connected {
                continue;
            }
            let _ = session.sender.try_send(ServerMessage::Room {
                room: room.clone(),
                invite_code: None,
            });
            if let Some(message) = &snapshot {
                let _ = session.sender.try_send(message.clone());
            }
        }
    }
}

fn leave_room(registry: &mut Registry, session_id: u64) {
    let Some(room_id) = registry
        .sessions
        .get(&session_id)
        .and_then(|session| session.room_id)
    else {
        return;
    };
    let Some(room) = registry.rooms.get_mut(&room_id) else {
        return;
    };
    if room.phase == RoomState::Running {
        return;
    }
    room.players.remove(&session_id);
    room.updated_at = Instant::now();
    if room.owner == session_id {
        room.owner = room.players.keys().next().copied().unwrap_or(0);
    }
    let view = room.view();
    if room.players.is_empty() {
        registry.rooms.remove(&room_id);
    } else {
        broadcast(registry, &view, None);
    }
    if let Some(session) = registry.sessions.get_mut(&session_id) {
        session.room_id = None;
    }
}

fn resume(
    state: &ServerState,
    current_id: u64,
    old_id: u64,
    version: u16,
    token: &str,
) -> Option<u64> {
    let mut registry = state.registry.lock().expect("registry mutex poisoned");
    let current = registry.sessions.get(&current_id)?;
    let sender = current.sender.clone();
    if current.name.is_some() {
        error(&sender, "invalid_resume", "Сессия уже установлена");
        return None;
    }
    if version != PROTOCOL_VERSION {
        error(
            &sender,
            "protocol_version",
            "Несовместимая версия протокола",
        );
        return None;
    }
    let old = registry.sessions.get(&old_id);
    if old.is_none_or(|session| {
        session.connected
            || session.name.is_none()
            || Uuid::parse_str(token).ok() != Some(session.resume_token)
    }) {
        error(
            &sender,
            "invalid_resume",
            "Сессия истекла или токен неверен",
        );
        return None;
    }
    registry.sessions.remove(&current_id);
    let old_session = registry.sessions.get_mut(&old_id)?;
    old_session.sender = sender.clone();
    old_session.connected = true;
    old_session.disconnected_at = None;
    let room_id = old_session.room_id;
    let resume_token = old_session.resume_token.to_string();
    let _ = sender.try_send(ServerMessage::Welcome {
        version: PROTOCOL_VERSION,
        session_id: old_id,
        resume_token,
    });
    if let Some(room) = room_id.and_then(|id| registry.rooms.get(&id)) {
        let _ = sender.try_send(ServerMessage::Room {
            room: room.view(),
            invite_code: (room.owner == old_id)
                .then(|| room.invite_code.clone())
                .flatten(),
        });
        if let Some(arena) = &room.arena {
            let _ = sender.try_send(ServerMessage::Snapshot {
                room_id: room.id,
                arena: snapshot_view(arena.snapshot()),
                events: Vec::new(),
            });
        }
    } else {
        let _ = sender.try_send(ServerMessage::Rooms {
            rooms: public_rooms(&registry),
        });
    }
    Some(old_id)
}

fn disconnect(state: &ServerState, session_id: u64) {
    let mut registry = state.registry.lock().expect("registry mutex poisoned");
    let keep_room = registry
        .sessions
        .get(&session_id)
        .and_then(|session| session.room_id)
        .and_then(|id| registry.rooms.get(&id))
        .is_some_and(|room| room.phase != RoomState::Waiting);
    if !keep_room {
        leave_room(&mut registry, session_id);
    }
    if let Some(session) = registry.sessions.get_mut(&session_id) {
        if session.name.is_some() {
            session.connected = false;
            session.disconnected_at = Some(Instant::now());
        } else {
            registry.sessions.remove(&session_id);
        }
    }
}

fn make_arena(room: &Room) -> Result<Arena, String> {
    let mut config = ArenaConfig {
        max_snakes: room.max_players as usize,
        ..ArenaConfig::default()
    };
    for (index, player) in room.players.values().enumerate() {
        let row = 5 + (index / 2) as i32 * 8;
        let (x, direction) = if index % 2 == 0 {
            (5, Direction::Right)
        } else {
            (34, Direction::Left)
        };
        let snake = SnakeConfig::straight(&player.name, Position::new(x, row), 4, direction)
            .ok_or("Некорректная стартовая позиция")?;
        config.starting_snakes.push(snake);
    }
    let mut arena = Arena::new(config, room.id).map_err(|error| error.to_string())?;
    arena.start().map_err(|error| error.to_string())?;
    Ok(arena)
}

async fn room_loop(state: Arc<ServerState>, room_id: u64) {
    let mut interval = tokio::time::interval(Duration::from_millis(100));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        let mut registry = state.registry.lock().expect("registry mutex poisoned");
        let Some(room) = registry.rooms.get_mut(&room_id) else {
            break;
        };
        if room.phase != RoomState::Running {
            break;
        }
        // Arena::new выдаёт ID в порядке starting_snakes; состав комнаты во время матча неизменен.
        let bots: Vec<_> = room.players.values().map(|player| player.bot).collect();
        let Some(arena) = room.arena.as_mut() else {
            break;
        };
        let actions = arena
            .snapshot()
            .snakes
            .iter()
            .filter(|snake| matches!(snake.status, SnakeStatus::Alive))
            .filter_map(|snake| {
                arena.observe(snake.id).map(|observation| BotAction {
                    snake_id: snake.id,
                    direction: choose_direction(
                        &observation,
                        bots.get(snake.id.0.saturating_sub(1) as usize)
                            .copied()
                            .unwrap_or_default(),
                    ),
                })
            })
            .collect::<Vec<_>>();
        let _ = arena.step(&actions);
        let snapshot = arena.snapshot();
        let events = arena
            .drain_events()
            .into_iter()
            .map(|event| format!("{event:?}"))
            .collect();
        if snapshot.state == MatchState::Finished {
            room.phase = RoomState::Finished;
            room.updated_at = Instant::now();
        }
        let view = room.view();
        let message = ServerMessage::Snapshot {
            room_id,
            arena: snapshot_view(snapshot),
            events,
        };
        let finished = room.phase == RoomState::Finished;
        broadcast(&registry, &view, Some(message));
        if finished {
            break;
        }
    }
}

/// Удаляет давно пустующие комнаты. Запускается отдельной задачей сервера.
pub async fn cleanup_task(state: Arc<ServerState>) {
    let mut timer = tokio::time::interval(Duration::from_secs(30));
    loop {
        timer.tick().await;
        let mut registry = state.registry.lock().expect("registry mutex poisoned");
        let now = Instant::now();
        let removed: Vec<_> = registry
            .rooms
            .iter()
            .filter(|(_, room)| match room.phase {
                RoomState::Waiting => {
                    now.duration_since(room.updated_at) > Duration::from_secs(600)
                }
                RoomState::Finished => {
                    now.duration_since(room.updated_at) > Duration::from_secs(300)
                }
                RoomState::Running => false,
            })
            .map(|(id, _)| *id)
            .collect();
        for id in &removed {
            registry.rooms.remove(id);
        }
        for session in registry.sessions.values_mut() {
            if session.room_id.is_some_and(|id| removed.contains(&id)) {
                session.room_id = None;
            }
        }
        registry.sessions.retain(|_, session| {
            session.connected
                || session
                    .disconnected_at
                    .is_some_and(|time| now.duration_since(time) < Duration::from_secs(300))
        });
    }
}

fn choose_direction(observation: &BotObservation, bot: TrustedBot) -> Direction {
    match bot {
        TrustedBot::Greedy => greedy_direction(observation),
        TrustedBot::Survival => survival_direction(observation),
        TrustedBot::WallFollower => wall_follower_direction(observation),
    }
}

fn greedy_direction(observation: &BotObservation) -> Direction {
    let head = observation.own_snake.head;
    let nearest = observation
        .food
        .iter()
        .min_by_key(|food| head.x.abs_diff(food.position.x) + head.y.abs_diff(food.position.y));
    observation
        .safe_directions()
        .into_iter()
        .min_by_key(|direction| {
            let Some(next) = head.stepped(*direction) else {
                return u32::MAX;
            };
            nearest.map_or(0, |food| {
                next.x.abs_diff(food.position.x) + next.y.abs_diff(food.position.y)
            })
        })
        .unwrap_or(observation.own_snake.direction)
}

fn wall_follower_direction(observation: &BotObservation) -> Direction {
    let current = observation.own_snake.direction;
    [current.right(), current, current.left(), current.opposite()]
        .into_iter()
        .find(|direction| observation.is_safe(*direction))
        .unwrap_or(current)
}

fn survival_direction(observation: &BotObservation) -> Direction {
    observation
        .safe_directions()
        .into_iter()
        .max_by_key(|direction| {
            observation
                .own_snake
                .head
                .stepped(*direction)
                .map(|next| reachable_cells(observation, next))
                .unwrap_or(0)
        })
        .unwrap_or(observation.own_snake.direction)
}

fn reachable_cells(observation: &BotObservation, start: Position) -> usize {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::from([start]);
    visited.insert(start);
    while let Some(position) = queue.pop_front() {
        for direction in Direction::ALL {
            let Some(next) = position.stepped(direction) else {
                continue;
            };
            if !visited.insert(next) {
                continue;
            }
            if !matches!(
                observation.cell_at(next),
                arena_core::CellState::Empty | arena_core::CellState::Food
            ) {
                visited.remove(&next);
                continue;
            }
            queue.push_back(next);
        }
    }
    visited.len()
}

fn position(value: Position) -> CellPosition {
    CellPosition {
        x: value.x,
        y: value.y,
    }
}

fn snapshot_view(snapshot: ArenaSnapshot) -> ArenaView {
    ArenaView {
        width: snapshot.board_width,
        height: snapshot.board_height,
        tick: snapshot.logical_step,
        food: snapshot
            .food
            .into_iter()
            .map(|food| position(food.position))
            .collect(),
        obstacles: snapshot.obstacles.into_iter().map(position).collect(),
        snakes: snapshot
            .snakes
            .into_iter()
            .map(|snake| SnakeView {
                id: snake.id.0,
                name: snake.name,
                segments: snake.segments.into_iter().map(position).collect(),
                direction: format!("{:?}", snake.direction).to_lowercase(),
                score: snake.score,
                food_eaten: snake.food_eaten,
                steps_alive: snake.steps_alive,
                alive: matches!(snake.status, SnakeStatus::Alive),
                energy: None,
                deaths: None,
                respawns: None,
                retained: false,
                waiting_respawn: false,
                death_reason: match snake.status {
                    SnakeStatus::Alive => None,
                    SnakeStatus::Dead(reason) => Some(format!("{reason:?}")),
                },
            })
            .collect(),
        winner: snapshot
            .result
            .as_ref()
            .and_then(|result| result.winner.map(|id| id.0)),
        state: if snapshot.state == MatchState::Finished {
            RoomState::Finished
        } else {
            RoomState::Running
        },
    }
}

fn arena_view(arena: &Arena) -> ArenaView {
    let mut view = snapshot_view(arena.snapshot());
    for (row, snake) in view.snakes.iter_mut().zip(arena.snakes()) {
        row.energy = snake.energy();
        if arena.rules().is_some() {
            row.deaths = Some(snake.deaths());
            row.respawns = Some(snake.respawns());
            row.retained = !row.alive && arena.retains_bodies();
            row.waiting_respawn = snake.awaiting_respawn();
            if !row.retained && !row.alive {
                row.segments.clear();
            }
            row.death_reason = snake.death_reason().map(death_message).map(str::to_owned);
        }
    }
    view
}

fn death_message(reason: &arena_core::DeathReason) -> &'static str {
    use arena_core::DeathReason;
    match reason {
        DeathReason::Wall { .. } => "Змейка столкнулась со стеной.",
        DeathReason::Obstacle { .. } => "Змейка столкнулась с препятствием.",
        DeathReason::OwnBody { .. } => "Змейка столкнулась со своим телом.",
        DeathReason::SnakeBody { .. } => "Змейка столкнулась с соперником.",
        DeathReason::HeadCollision { .. } => {
            "Головы столкнулись. При равной максимальной длине выигрыша нет."
        }
        DeathReason::HeadSwap { .. } => "Змейки обменялись клетками голов и выбыли.",
        DeathReason::Starvation => "Змейке не хватило энергии. Попробуй чаще искать еду.",
        DeathReason::BotFailure => "Алгоритм не выдал допустимый ход.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_strategies_choose_distinct_safe_moves() {
        let config = ArenaConfig {
            width: 12,
            height: 12,
            food_count: 1,
            auto_spawn_food: false,
            initial_food: vec![Position::new(9, 5)],
            starting_snakes: vec![
                SnakeConfig::straight("test", Position::new(5, 5), 3, Direction::Right).unwrap(),
            ],
            ..ArenaConfig::default()
        };
        let mut arena = Arena::new(config, 17).unwrap();
        arena.start().unwrap();
        let observation = arena.observe(arena.snapshot().snakes[0].id).unwrap();
        assert_eq!(
            choose_direction(&observation, TrustedBot::Greedy),
            Direction::Right
        );
        assert_eq!(
            choose_direction(&observation, TrustedBot::WallFollower),
            Direction::Down
        );
        assert!(observation.is_safe(choose_direction(&observation, TrustedBot::Survival)));
    }
}
