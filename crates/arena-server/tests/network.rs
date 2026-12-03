use std::{sync::Arc, time::Duration};

use arena_server::router;
use futures_util::{SinkExt, StreamExt};
use network_protocol::{ClientMessage, PROTOCOL_VERSION, RoomState, ServerMessage, TrustedBot};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn send(client: &mut Client, message: ClientMessage) {
    let json = serde_json::to_string(&message).unwrap();
    client.send(Message::Text(json.into())).await.unwrap();
}

async fn receive(client: &mut Client) -> ServerMessage {
    let frame = timeout(Duration::from_secs(5), client.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Text(text) = frame else {
        panic!("expected text frame");
    };
    serde_json::from_str(text.as_ref()).unwrap()
}

async fn receive_until(
    client: &mut Client,
    predicate: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    for _ in 0..24 {
        let value = receive(client).await;
        if predicate(&value) {
            return value;
        }
    }
    panic!("expected response was not received");
}

async fn connect(address: std::net::SocketAddr, name: &str) -> (Client, u64, String) {
    let (mut client, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    send(
        &mut client,
        ClientMessage::Hello {
            version: PROTOCOL_VERSION,
            name: name.into(),
        },
    )
    .await;
    let ServerMessage::Welcome {
        session_id,
        version,
        resume_token,
    } = receive(&mut client).await
    else {
        panic!("missing welcome");
    };
    assert_eq!(version, PROTOCOL_VERSION);
    assert!(matches!(
        receive(&mut client).await,
        ServerMessage::Rooms { .. }
    ));
    (client, session_id, resume_token)
}

#[tokio::test]
async fn two_clients_share_authoritative_snapshots_and_wasm_is_disabled() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, router(Arc::default())).await.unwrap() });
    let (mut alice, alice_id, _) = connect(address, "Alice").await;
    let (mut bob, bob_id, bob_token) = connect(address, "Bob").await;
    assert_ne!(alice_id, bob_id);

    send(
        &mut alice,
        ClientMessage::CreateRoom {
            name: "Duel".into(),
            max_players: 2,
            private: false,
        },
    )
    .await;
    let ServerMessage::Room { room, .. } = receive(&mut alice).await else {
        panic!("missing room");
    };
    let room_id = room.id;
    send(
        &mut bob,
        ClientMessage::JoinRoom {
            room_id,
            invite_code: None,
        },
    )
    .await;
    let bob_room = receive_until(
        &mut bob,
        |message| matches!(message, ServerMessage::Room { room, .. } if room.players.len() == 2),
    )
    .await;
    assert!(matches!(bob_room, ServerMessage::Room { room, .. } if room.players.len() == 2));

    send(
        &mut bob,
        ClientMessage::ChooseBot {
            bot: TrustedBot::Survival,
        },
    )
    .await;
    let updated = receive_until(&mut bob, |message| matches!(message, ServerMessage::Room { room, .. } if room.players.iter().any(|player| player.bot == TrustedBot::Survival))).await;
    assert!(
        matches!(updated, ServerMessage::Room { room, .. } if room.players.iter().any(|player| player.bot == TrustedBot::Survival))
    );

    send(&mut alice, ClientMessage::Ready { ready: true }).await;
    send(&mut bob, ClientMessage::Ready { ready: true }).await;
    let _ = receive_until(&mut alice, |message| matches!(message, ServerMessage::Room { room, .. } if room.players.iter().all(|player| player.ready))).await;
    let _ = receive_until(&mut bob, |message| matches!(message, ServerMessage::Room { room, .. } if room.players.iter().all(|player| player.ready))).await;
    send(&mut alice, ClientMessage::StartMatch).await;

    let first = receive_until(&mut alice, |message| {
        matches!(message, ServerMessage::Snapshot { .. })
    })
    .await;
    let second = receive_until(&mut bob, |message| {
        matches!(message, ServerMessage::Snapshot { .. })
    })
    .await;
    let (ServerMessage::Snapshot { arena: a, .. }, ServerMessage::Snapshot { arena: b, .. }) =
        (first, second)
    else {
        unreachable!()
    };
    assert_eq!(a, b);
    assert_eq!(a.tick, 1);
    assert_eq!(a.snakes.len(), 2);
    assert_eq!(a.state, RoomState::Running);

    send(
        &mut bob,
        ClientMessage::ChooseBot {
            bot: TrustedBot::Greedy,
        },
    )
    .await;
    let rejected = receive_until(
        &mut bob,
        |message| matches!(message, ServerMessage::Error { code, .. } if code == "match_running"),
    )
    .await;
    assert!(matches!(rejected, ServerMessage::Error { code, .. } if code == "match_running"));

    send(
        &mut alice,
        ClientMessage::RegisterWasm {
            module: "invalid".into(),
        },
    )
    .await;
    let rejection = receive_until(
        &mut alice,
        |message| matches!(message, ServerMessage::Error { code, .. } if code == "wasm_disabled"),
    )
    .await;
    assert!(matches!(rejection, ServerMessage::Error { code, .. } if code == "wasm_disabled"));

    bob.close(None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (mut resumed, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    send(
        &mut resumed,
        ClientMessage::Resume {
            version: PROTOCOL_VERSION,
            session_id: bob_id,
            token: bob_token,
        },
    )
    .await;
    assert!(
        matches!(receive(&mut resumed).await, ServerMessage::Welcome { session_id, .. } if session_id == bob_id)
    );
    assert!(matches!(
        receive(&mut resumed).await,
        ServerMessage::Room { .. }
    ));
    assert!(
        matches!(receive(&mut resumed).await, ServerMessage::Snapshot { arena, .. } if arena.tick >= 1)
    );
    alice.close(None).await.unwrap();
    resumed.close(None).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn wrong_protocol_and_malformed_json_do_not_crash_server() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, router(Arc::default())).await.unwrap() });
    let (mut client, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    send(
        &mut client,
        ClientMessage::Hello {
            version: PROTOCOL_VERSION + 1,
            name: "Wrong".into(),
        },
    )
    .await;
    assert!(
        matches!(receive(&mut client).await, ServerMessage::Error { code, .. } if code == "protocol_version")
    );
    client
        .send(Message::Text("broken-json".into()))
        .await
        .unwrap();
    assert!(
        matches!(receive(&mut client).await, ServerMessage::Error { code, .. } if code == "invalid_json")
    );
    send(
        &mut client,
        ClientMessage::Resume {
            version: PROTOCOL_VERSION,
            session_id: 999,
            token: "wrong".into(),
        },
    )
    .await;
    assert!(
        matches!(receive(&mut client).await, ServerMessage::Error { code, .. } if code == "invalid_resume")
    );
    send(
        &mut client,
        ClientMessage::Hello {
            version: PROTOCOL_VERSION,
            name: "Recovered".into(),
        },
    )
    .await;
    assert!(matches!(
        receive(&mut client).await,
        ServerMessage::Welcome { .. }
    ));
    assert!(matches!(
        receive(&mut client).await,
        ServerMessage::Rooms { .. }
    ));
    server.abort();
}
