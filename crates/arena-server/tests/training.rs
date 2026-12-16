use arena_server::{AdminStore, router};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const BASE: &str = "/api/training";

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    source: Option<&str>,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(format!("{BASE}{path}"))
                .header("content-type", "application/json")
                .body(source.map_or_else(Body::empty, |source| {
                    Body::from(json!({ "source": source }).to_string())
                }))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
    )
}

fn app() -> Router {
    router(Arc::new(AdminStore::open(None, None, false).unwrap()))
}

async fn start(app: &Router, level: &str, source: &str) -> String {
    let (status, session) = request(
        app,
        "POST",
        &format!("/levels/{level}/sessions"),
        Some(source),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{session}");
    assert_eq!(session["board"]["tick"], 0);
    format!("/sessions/{}", session["id"].as_str().unwrap())
}

#[tokio::test]
async fn levels_serve_the_right_commands_and_accept_working_solutions() {
    let app = app();
    let (status, levels) = request(&app, "GET", "/levels", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(levels.as_array().unwrap().len(), 6);
    let solutions = [
        ("first", "вправо\nвправо\nвправо\nвправо", 4, 0, 4),
        (
            "route",
            "повторить 5 раз\n вправо\nконец\nповторить 3 раз\n вниз\nконец",
            8,
            0,
            6,
        ),
        (
            "food",
            "повторять всегда\n если справа свободно\n  вправо\n иначе\n  вверх\n конец\nконец",
            6,
            3,
            21,
        ),
    ];
    for (level, code, steps, food, command_count) in solutions {
        let (_, detail) = request(&app, "GET", &format!("/levels/{level}"), None).await;
        assert_eq!(detail["commands"].as_array().unwrap().len(), command_count);
        assert_eq!(detail["board"]["width"], 10);
        let (status, body) =
            request(&app, "POST", &format!("/levels/{level}/check"), Some(code)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["valid"], true);
        let id = start(&app, level, code).await;
        for tick in 1..=steps {
            let (status, body) = request(&app, "POST", &format!("{id}/step"), None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["board"]["tick"], tick);
            assert_eq!(body["finished"], tick == steps, "{body}");
            assert!(body["move_line"].as_u64().unwrap() > 0);
            if tick == steps {
                assert_eq!(body["success"], true);
                assert_eq!(body["board"]["snakes"][0]["food_eaten"], food);
            }
        }
    }
}

#[tokio::test]
async fn diagnostics_include_syntax_level_runtime_and_payload_errors() {
    let app = app();
    for (code, level, kind, line) in [
        ("# комментарий\n впрво", "first", "syntax", 2),
        ("повторять всегда\nвправо", "route", "syntax", 1),
        (
            "пока справа свободно\nвправо\nконец",
            "route",
            "forbidden_construct",
            1,
        ),
        ("повторить 99999 раз\nвправо\nконец", "route", "limit", 1),
    ] {
        let (status, body) =
            request(&app, "POST", &format!("/levels/{level}/check"), Some(code)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["diagnostic"]["kind"], kind);
        assert_eq!(body["diagnostic"]["line"], line);
    }
    let (status, _) = request(
        &app,
        "POST",
        "/levels/first/check",
        Some(&" ".repeat(110 * 1024)),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let loop_id = start(&app, "route", "повторять всегда\nконец").await;
    let (_, failed) = request(&app, "POST", &format!("{loop_id}/step"), None).await;
    assert_eq!(failed["diagnostic"]["kind"], "operation_budget");
    assert_eq!(failed["finished"], true);
    let short = start(&app, "first", "вправо").await;
    let (_, first) = request(&app, "POST", &format!("{short}/step"), None).await;
    assert_eq!(first["finished"], false);
    let (_, completed) = request(&app, "POST", &format!("{short}/step"), None).await;
    assert_eq!(completed["diagnostic"]["kind"], "program_ended");
}

#[tokio::test]
async fn sessions_are_independent_and_restart_uses_new_source() {
    let app = app();
    let a = start(&app, "first", "вправо").await;
    let b = start(&app, "first", "вниз").await;
    assert_ne!(a, b);
    let (_, first) = request(&app, "POST", &format!("{a}/step"), None).await;
    assert_eq!(
        first["board"]["snakes"][0]["segments"][0],
        json!({"x":2,"y":2})
    );
    let (_, other) = request(&app, "GET", &b, None).await;
    assert_eq!(other["board"]["tick"], 0);
    let (status, _) = request(&app, "POST", &format!("{a}/restart"), Some("опечатка")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, a_old) = request(&app, "GET", &a, None).await;
    assert_eq!(a_old["board"]["tick"], 1);
    let (_, restarted) = request(&app, "POST", &format!("{a}/restart"), Some("вниз")).await;
    assert_eq!(restarted["board"]["tick"], 0);
    let (_, changed) = request(&app, "POST", &format!("{a}/step"), None).await;
    assert_eq!(
        changed["board"]["snakes"][0]["segments"][0],
        json!({"x":1,"y":3})
    );
    assert_eq!(
        request(&app, "DELETE", &a, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", &a, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(request(&app, "GET", &b, None).await.0, StatusCode::OK);
}
