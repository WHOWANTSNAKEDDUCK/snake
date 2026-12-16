//! Версионируемые JSON-сообщения локального сетевого прототипа.
use serde::{Deserialize, Serialize};

/// Версия протокола WebSocket.
pub const PROTOCOL_VERSION: u16 = 2;

/// Максимальный размер входящего JSON-сообщения, в байтах.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

/// Команды клиента. Сервер самостоятельно вычисляет всю игровую симуляцию.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientMessage {
    Hello {
        version: u16,
        name: String,
    },
    Resume {
        version: u16,
        session_id: u64,
        token: String,
    },
    ListRooms,
    CreateRoom {
        name: String,
        max_players: u8,
        private: bool,
    },
    JoinRoom {
        room_id: u64,
        invite_code: Option<String>,
    },
    LeaveRoom,
    Ready {
        ready: bool,
    },
    ChooseBot {
        bot: TrustedBot,
    },
    StartMatch,
    Ping,
    /// Зарезервировано: сетевой WASM отклоняется до подтверждённой изоляции.
    RegisterWasm {
        module: String,
    },
}

/// Видимое состояние комнаты. Код приглашения сообщается владельцу отдельно.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomView {
    pub id: u64,
    pub name: String,
    pub max_players: u8,
    pub players: Vec<PlayerView>,
    pub state: RoomState,
    pub private: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RoomState {
    Waiting,
    Running,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerView {
    pub session_id: u64,
    pub name: String,
    pub ready: bool,
    pub bot: TrustedBot,
}

/// Разрешённые на локальном сервере доверенные демонстрационные алгоритмы.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrustedBot {
    #[default]
    Greedy,
    Survival,
    WallFollower,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnakeView {
    pub id: u32,
    pub name: String,
    pub segments: Vec<CellPosition>,
    pub direction: String,
    pub score: u32,
    pub food_eaten: u32,
    pub steps_alive: u64,
    pub alive: bool,
    pub death_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub respawns: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retained: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting_respawn: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArenaView {
    pub width: u16,
    pub height: u16,
    pub tick: u64,
    pub food: Vec<CellPosition>,
    pub obstacles: Vec<CellPosition>,
    pub snakes: Vec<SnakeView>,
    pub winner: Option<u32>,
    pub state: RoomState,
}

/// Серверные сообщения. Снимок имеет монотонный tick в пределах матча.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        version: u16,
        session_id: u64,
        resume_token: String,
    },
    Rooms {
        rooms: Vec<RoomView>,
    },
    Room {
        room: RoomView,
        invite_code: Option<String>,
    },
    Snapshot {
        room_id: u64,
        arena: ArenaView,
        events: Vec<String>,
    },
    Error {
        code: String,
        message: String,
    },
    Pong,
}

/// Декодирует одно ограниченное входящее сообщение.
pub fn decode_client(bytes: &[u8]) -> Result<ClientMessage, &'static str> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err("message_too_large");
    }
    serde_json::from_slice(bytes).map_err(|_| "invalid_json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_and_unknown_commands_are_rejected() {
        assert_eq!(
            decode_client(&vec![b'a'; MAX_MESSAGE_BYTES + 1]),
            Err("message_too_large")
        );
        assert_eq!(
            decode_client(br#"{"type":"not_a_command"}"#),
            Err("invalid_json")
        );
    }
}
