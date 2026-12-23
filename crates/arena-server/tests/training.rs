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
    assert_eq!(levels.as_array().unwrap().len(), 10);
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

#[tokio::test]
async fn all_ten_individual_lessons_have_hidden_working_solutions() {
    let app = app();
    let (status, levels) = request(&app, "GET", "/levels", None).await;
    assert_eq!(status, StatusCode::OK);
    let levels = levels.as_array().unwrap();
    let ids: Vec<_> = levels
        .iter()
        .map(|level| level["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "first",
            "road-to-goal",
            "lower-detour",
            "route",
            "repeat-route",
            "two-turns",
            "food",
            "maze",
            "food-hunt",
            "three-berries",
        ]
    );
    for level in levels {
        let id = level["id"].as_str().unwrap();
        assert_eq!(level["starter"], "");
        assert!(level.get("solution").is_none());
        let (status, detail) = request(&app, "GET", &format!("/levels/{id}"), None).await;
        assert_eq!(status, StatusCode::OK, "{id}");
        assert_eq!(detail["starter"], "", "{id}");
        assert_eq!(
            detail["board"]["snakes"].as_array().unwrap().len(),
            1,
            "{id}"
        );
        let solution = detail["solution"]
            .as_str()
            .filter(|source| !source.trim().is_empty())
            .unwrap_or_else(|| panic!("missing solution for {id}"));
        let (status, checked) =
            request(&app, "POST", &format!("/levels/{id}/check"), Some(solution)).await;
        assert_eq!(status, StatusCode::OK, "{id}: {checked}");
        let session = start(&app, id, solution).await;
        let mut result = Value::Null;
        for _ in 0..detail["max_steps"].as_u64().unwrap() {
            let (status, view) = request(&app, "POST", &format!("{session}/step"), None).await;
            assert_eq!(status, StatusCode::OK, "{id}");
            if view["finished"] == true {
                result = view;
                break;
            }
        }
        assert_eq!(result["success"], true, "{id}: {result}");
        assert!(result["collision"].is_null(), "{id}: {result}");
        assert!(result["diagnostic"].is_null(), "{id}: {result}");
        if id == "food-hunt" {
            assert_eq!(detail["score_mode"], false);
            assert!(result["board"]["tick"].as_u64().unwrap() <= 8);
            assert_eq!(result["board"]["snakes"][0]["food_eaten"], 4);
        }
        if id == "repeat-route" {
            assert_eq!(result["board"]["tick"], 6);
            assert_eq!(detail["goal"], json!({"x":4,"y":5}));
        }
        assert_eq!(
            request(&app, "DELETE", &session, None).await.0,
            StatusCode::NO_CONTENT
        );
    }
}

#[tokio::test]
async fn staircase_requires_turns_and_food_hunt_requires_collecting_berries() {
    let app = app();
    let route = start(
        &app,
        "repeat-route",
        "повторить 5 раз\nвправо\nконец\nповторить 3 раз\nвниз\nконец",
    )
    .await;
    let (_, first) = request(&app, "POST", &format!("{route}/step"), None).await;
    assert_eq!(first["finished"], false);
    let (_, second) = request(&app, "POST", &format!("{route}/step"), None).await;
    assert_eq!(second["finished"], true);
    assert_eq!(second["success"], false);
    assert!(second["collision"].is_string());

    // Прожить восемь ходов, не собрав ни одной ягоды, недостаточно.
    let hunt = start(
        &app,
        "food-hunt",
        "повторить 3 раз\nвниз\nконец\nповторить 5 раз\nвправо\nконец",
    )
    .await;
    let mut result = Value::Null;
    for _ in 0..8 {
        let (status, view) = request(&app, "POST", &format!("{hunt}/step"), None).await;
        assert_eq!(status, StatusCode::OK);
        result = view;
    }
    assert_eq!(result["board"]["tick"], 8);
    assert_eq!(result["board"]["snakes"][0]["alive"], true);
    assert_eq!(result["board"]["snakes"][0]["food_eaten"], 0);
    assert_eq!(result["finished"], true);
    assert_eq!(result["success"], false);
    assert!(result["collision"].is_null());
    assert!(result["diagnostic"].is_null());
}

#[tokio::test]
async fn saved_custom_educational_maps_are_hidden_but_remain_in_admin() {
    const PASSWORD: &str = "тестовый пароль для каталога тренировок";
    let app = router(Arc::new(
        AdminStore::open(None, Some(PASSWORD), false).unwrap(),
    ));
    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/login")
                .header("content-type", "application/json")
                .header("x-arena-admin", "1")
                .body(Body::from(json!({"password": PASSWORD}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let cookie = login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    let custom = json!({
        "title":"Учебная карта преподавателя", "description":"Индивидуальный маршрут",
        "difficulty":"beginner", "loops":false, "conditions":false, "logic":false,
        "starter":"вправо", "writing_seconds":120, "width":10, "height":7, "players":2,
        "length":2, "max_steps":20, "ticks_per_second":4, "food_target":0,
        "refill_food":false, "seed":42, "last_survivor":false, "competition":null,
        "objective":{"kind":"reach","cell":{"x":4,"y":2}},
        "obstacles":[], "food":[],
        "starts":[{"cell":{"x":1,"y":2},"direction":"right"}, {"cell":{"x":8,"y":4},"direction":"left"}]
    });
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/levels")
                .header("content-type", "application/json")
                .header("x-arena-admin", "1")
                .header("cookie", &cookie)
                .body(Body::from(custom.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let saved: Value =
        serde_json::from_slice(&to_bytes(created.into_body(), 128 * 1024).await.unwrap()).unwrap();
    let id = format!("custom-{}", saved["id"].as_i64().unwrap());
    let (_, levels) = request(&app, "GET", "/levels", None).await;
    assert_eq!(levels.as_array().unwrap().len(), 10);
    assert!(
        levels
            .as_array()
            .unwrap()
            .iter()
            .all(|level| level["id"] != id)
    );
    for (method, tail, source) in [
        ("GET", "", None),
        ("POST", "/check", Some("вправо")),
        ("POST", "/sessions", Some("вправо")),
    ] {
        assert_eq!(
            request(&app, method, &format!("/levels/{id}{tail}"), source)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }

    // Учитель по-прежнему может открыть сохранённую карту и проверить её отдельно.
    let admin_level = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/admin/levels/{}",
                    saved["id"].as_i64().unwrap()
                ))
                .header("x-arena-admin", "1")
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(admin_level.status(), StatusCode::OK);
    let preserved: Value =
        serde_json::from_slice(&to_bytes(admin_level.into_body(), 128 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(preserved, saved);
    let preview = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/preview")
                .header("content-type", "application/json")
                .header("x-arena-admin", "1")
                .header("cookie", &cookie)
                .body(Body::from(custom.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let detail: Value =
        serde_json::from_slice(&to_bytes(preview.into_body(), 128 * 1024).await.unwrap()).unwrap();
    assert_eq!(detail["starter"], "вправо");
    assert_eq!(detail["board"]["snakes"].as_array().unwrap().len(), 2);
}
