use std::{sync::mpsc, thread, time::Duration};

use egui_macroquad::egui::{self, Color32, RichText, Sense, Vec2};
use futures_util::{SinkExt, StreamExt};
use network_protocol::{
    ArenaView, ClientMessage, RoomView, ServerMessage, TrustedBot, PROTOCOL_VERSION,
};
use tokio::sync::mpsc as async_mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

enum Request {
    Send(ClientMessage),
    Exit,
}
enum Event {
    Message(ServerMessage),
    Disconnected(String),
}

struct Connection {
    sender: async_mpsc::UnboundedSender<Request>,
    receiver: mpsc::Receiver<Event>,
    handle: Option<thread::JoinHandle<()>>,
}

/// Состояние сетевой страницы; WebSocket выполняется в отдельном потоке.
pub(super) struct OnlineApp {
    address: String,
    name: String,
    room_name: String,
    room_id_input: String,
    invite_input: String,
    max_players: u8,
    private: bool,
    selected_bot: TrustedBot,
    connection: Option<Connection>,
    session_id: Option<u64>,
    resume: Option<(u64, String)>,
    rooms: Vec<RoomView>,
    room: Option<RoomView>,
    invite_code: Option<String>,
    snapshot: Option<ArenaView>,
    events: Vec<String>,
    error: Option<String>,
}

impl Default for OnlineApp {
    fn default() -> Self {
        Self {
            address: "ws://127.0.0.1:3000/ws".into(),
            name: "Гость".into(),
            room_name: "Дуэль".into(),
            room_id_input: String::new(),
            invite_input: String::new(),
            max_players: 2,
            private: false,
            selected_bot: TrustedBot::Greedy,
            connection: None,
            session_id: None,
            resume: None,
            rooms: Vec::new(),
            room: None,
            invite_code: None,
            snapshot: None,
            events: Vec::new(),
            error: None,
        }
    }
}

impl OnlineApp {
    pub(super) fn connected(&self) -> bool {
        self.session_id.is_some()
    }

    fn connect(&mut self) {
        self.shutdown();
        self.error = None;
        let endpoint = self.address.clone();
        let name = self.name.clone();
        let resume = self.resume.clone();
        let (sender, mut commands) = async_mpsc::unbounded_channel();
        let (events, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = events.send(Event::Disconnected(error.to_string()));
                    return;
                }
            };
            runtime.block_on(async move {
                let connection = tokio::select! {
                    result = tokio::time::timeout(Duration::from_secs(8), connect_async(&endpoint)) => result,
                    _ = commands.recv() => return,
                };
                let (socket, _) = match connection {
                    Ok(Ok(value)) => value,
                    Ok(Err(error)) => { let _ = events.send(Event::Disconnected(error.to_string())); return; }
                    Err(_) => { let _ = events.send(Event::Disconnected("Время подключения истекло".into())); return; }
                };
                let (mut output, mut input) = socket.split();
                let hello = if let Some((session_id, token)) = resume {
                    ClientMessage::Resume { version: PROTOCOL_VERSION, session_id, token }
                } else {
                    ClientMessage::Hello { version: PROTOCOL_VERSION, name }
                };
                if let Ok(json) = serde_json::to_string(&hello) {
                    if !matches!(tokio::time::timeout(Duration::from_secs(2), output.send(Message::Text(json.into()))).await, Ok(Ok(()))) { return; }
                }
                let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
                heartbeat.tick().await;
                loop {
                    tokio::select! {
                        _ = heartbeat.tick() => {
                            let Ok(json) = serde_json::to_string(&ClientMessage::Ping) else { break; };
                            if !matches!(tokio::time::timeout(Duration::from_secs(2), output.send(Message::Text(json.into()))).await, Ok(Ok(()))) { break; }
                        }
                        command = commands.recv() => match command {
                            Some(Request::Send(value)) => {
                                let Ok(json) = serde_json::to_string(&value) else { continue; };
                                if !matches!(tokio::time::timeout(Duration::from_secs(2), output.send(Message::Text(json.into()))).await, Ok(Ok(()))) { break; }
                            }
                            Some(Request::Exit) | None => break,
                        },
                        incoming = input.next() => match incoming {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(message) = serde_json::from_str(text.as_ref()) {
                                    let _ = events.send(Event::Message(message));
                                }
                            }
                            Some(Ok(_)) => {},
                            Some(Err(error)) => { let _ = events.send(Event::Disconnected(error.to_string())); break; }
                            None => { let _ = events.send(Event::Disconnected("Соединение закрыто".into())); break; }
                        }
                    }
                }
            });
        });
        self.connection = Some(Connection {
            sender,
            receiver,
            handle: Some(handle),
        });
    }

    fn send(&mut self, message: ClientMessage) {
        if let Some(connection) = &self.connection {
            let _ = connection.sender.send(Request::Send(message));
        }
    }

    pub(super) fn poll(&mut self) {
        while let Some(event) = self
            .connection
            .as_ref()
            .and_then(|connection| connection.receiver.try_recv().ok())
        {
            match event {
                Event::Message(ServerMessage::Welcome {
                    session_id,
                    resume_token,
                    ..
                }) => {
                    self.session_id = Some(session_id);
                    self.resume = Some((session_id, resume_token));
                    self.error = None;
                }
                Event::Message(ServerMessage::Rooms { rooms }) => self.rooms = rooms,
                Event::Message(ServerMessage::Room { room, invite_code }) => {
                    if invite_code.is_some() {
                        self.invite_code = invite_code;
                    }
                    self.room = Some(room);
                }
                Event::Message(ServerMessage::Snapshot {
                    room_id,
                    arena,
                    events,
                }) => {
                    if self.room.as_ref().is_some_and(|room| room.id == room_id)
                        && self
                            .snapshot
                            .as_ref()
                            .is_none_or(|current| arena.tick >= current.tick)
                    {
                        self.snapshot = Some(arena);
                        self.events = events.into_iter().rev().take(6).collect();
                    }
                }
                Event::Message(ServerMessage::Error { code, message }) => {
                    self.error = Some(format!("{code}: {message}"));
                    if code == "invalid_resume" {
                        self.resume = None;
                        self.send(ClientMessage::Hello {
                            version: PROTOCOL_VERSION,
                            name: self.name.clone(),
                        });
                    }
                }
                Event::Message(ServerMessage::Pong) => {}
                Event::Disconnected(error) => {
                    self.error = Some(error);
                    self.shutdown();
                    break;
                }
            }
        }
    }

    pub(super) fn shutdown(&mut self) {
        if let Some(mut connection) = self.connection.take() {
            let _ = connection.sender.send(Request::Exit);
            if let Some(handle) = connection.handle.take() {
                let _ = handle.join();
            }
        }
        self.session_id = None;
        self.room = None;
        self.snapshot = None;
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        ui.heading("Сетевая арена");
        ui.label("Локальный гостевой режим. Матч рассчитывает сервер; сетевые WASM-модули отключены до проверки изоляции.");
        ui.horizontal(|ui| {
            ui.label("Сервер:");
            ui.text_edit_singleline(&mut self.address);
            ui.label("Имя:");
            ui.text_edit_singleline(&mut self.name);
            if self.connection.is_none() {
                if ui.button("Подключиться").clicked() {
                    self.connect();
                }
            } else if ui.button("Отключиться").clicked() {
                self.shutdown();
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        if self.session_id.is_none() {
            ui.label("Нет активной сессии");
            return;
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Обновить комнаты").clicked() {
                self.send(ClientMessage::ListRooms);
            }
            ui.label("Новая комната:");
            ui.text_edit_singleline(&mut self.room_name);
            ui.add(egui::Slider::new(&mut self.max_players, 2..=8).text("участников"));
            ui.checkbox(&mut self.private, "По коду");
            if ui.button("Создать").clicked() {
                self.send(ClientMessage::CreateRoom {
                    name: self.room_name.clone(),
                    max_players: self.max_players,
                    private: self.private,
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("ID комнаты:");
            ui.text_edit_singleline(&mut self.room_id_input);
            ui.label("Код:");
            ui.text_edit_singleline(&mut self.invite_input);
            if ui.button("Войти").clicked() {
                if let Ok(room_id) = self.room_id_input.parse() {
                    let invite_code =
                        (!self.invite_input.is_empty()).then(|| self.invite_input.clone());
                    self.send(ClientMessage::JoinRoom {
                        room_id,
                        invite_code,
                    });
                }
            }
        });
        egui::ScrollArea::vertical()
            .max_height(90.0)
            .show(ui, |ui| {
                for room in &self.rooms {
                    ui.label(format!(
                        "#{}  {}  {}/{}  {:?}",
                        room.id,
                        room.name,
                        room.players.len(),
                        room.max_players,
                        room.state
                    ));
                }
            });
        if let Some(room) = &self.room {
            let room_id = room.id;
            let running = room.state == network_protocol::RoomState::Running;
            ui.separator();
            ui.heading(format!("Комната #{}: {}", room_id, room.name));
            if let Some(code) = &self.invite_code {
                ui.label(format!("Код приглашения: {code}"));
            }
            for player in &room.players {
                ui.label(format!(
                    "{} — {:?}, {}",
                    player.name,
                    player.bot,
                    if player.ready {
                        "готов"
                    } else {
                        "ожидает"
                    }
                ));
            }
            if !running {
                ui.horizontal(|ui| {
                    ui.label("Алгоритм:");
                    egui::ComboBox::from_id_salt("trusted_bot")
                        .selected_text(format!("{:?}", self.selected_bot))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.selected_bot,
                                TrustedBot::Greedy,
                                "Greedy",
                            );
                            ui.selectable_value(
                                &mut self.selected_bot,
                                TrustedBot::Survival,
                                "Survival",
                            );
                            ui.selectable_value(
                                &mut self.selected_bot,
                                TrustedBot::WallFollower,
                                "Wall Follower",
                            );
                        });
                    if ui.button("Выбрать алгоритм").clicked() {
                        self.send(ClientMessage::ChooseBot {
                            bot: self.selected_bot,
                        });
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Готов").clicked() {
                    self.send(ClientMessage::Ready { ready: true });
                }
                if ui.button("Снять готовность").clicked() {
                    self.send(ClientMessage::Ready { ready: false });
                }
                if ui.button("Начать матч").clicked() {
                    self.send(ClientMessage::StartMatch);
                }
                if ui
                    .add_enabled(!running, egui::Button::new("Покинуть"))
                    .clicked()
                {
                    self.send(ClientMessage::LeaveRoom);
                    self.room = None;
                    self.snapshot = None;
                }
            });
        }
        if let Some(arena) = &self.snapshot {
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Серверный тик: {} • Состояние: {:?} • Победитель: {:?}",
                    arena.tick, arena.state, arena.winner
                ))
                .strong(),
            );
            paint_arena(ui, arena);
            ui.horizontal_wrapped(|ui| {
                for snake in &arena.snakes {
                    ui.label(format!(
                        "{}: {} очков, {} еды, {}",
                        snake.name,
                        snake.score,
                        snake.food_eaten,
                        if snake.alive {
                            "в игре"
                        } else {
                            "выбыл"
                        }
                    ));
                }
            });
            for event in &self.events {
                ui.label(RichText::new(event).small().weak());
            }
        }
    }
}

fn paint_arena(ui: &mut egui::Ui, arena: &ArenaView) {
    let size = ui
        .available_width()
        .min(ui.available_height().max(260.0))
        .min(610.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(19, 23, 29));
    let cell = size / f32::from(arena.width.max(arena.height));
    let origin = rect.min;
    let center = |x: i32, y: i32| {
        egui::pos2(
            origin.x + (x as f32 + 0.5) * cell,
            origin.y + (y as f32 + 0.5) * cell,
        )
    };
    for x in 0..=arena.width {
        let px = origin.x + f32::from(x) * cell;
        painter.line_segment(
            [
                egui::pos2(px, origin.y),
                egui::pos2(px, origin.y + f32::from(arena.height) * cell),
            ],
            (0.5, Color32::from_rgb(40, 45, 50)),
        );
    }
    for y in 0..=arena.height {
        let py = origin.y + f32::from(y) * cell;
        painter.line_segment(
            [
                egui::pos2(origin.x, py),
                egui::pos2(origin.x + f32::from(arena.width) * cell, py),
            ],
            (0.5, Color32::from_rgb(40, 45, 50)),
        );
    }
    for block in &arena.obstacles {
        painter.rect_filled(
            egui::Rect::from_center_size(center(block.x, block.y), Vec2::splat(cell * 0.85)),
            2.0,
            Color32::from_rgb(95, 104, 115),
        );
    }
    for food in &arena.food {
        painter.circle_filled(
            center(food.x, food.y),
            cell * 0.32,
            Color32::from_rgb(229, 140, 70),
        );
    }
    let colors = [
        Color32::from_rgb(77, 185, 164),
        Color32::from_rgb(129, 154, 233),
        Color32::from_rgb(219, 108, 132),
        Color32::from_rgb(186, 168, 93),
    ];
    for snake in &arena.snakes {
        if !snake.alive {
            continue;
        }
        let color = colors[snake.id as usize % colors.len()];
        for pair in snake.segments.windows(2) {
            painter.line_segment(
                [center(pair[0].x, pair[0].y), center(pair[1].x, pair[1].y)],
                (cell * 0.64, color),
            );
        }
        for (index, segment) in snake.segments.iter().enumerate() {
            painter.circle_filled(
                center(segment.x, segment.y),
                cell * if index == 0 { 0.44 } else { 0.33 },
                color,
            );
        }
    }
}
