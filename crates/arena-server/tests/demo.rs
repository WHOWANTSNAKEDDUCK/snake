use arena_server::{AdminStore, router};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

async fn request(app: &Router, method: &str, path: &str, data: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    let data = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, data)
}
async fn demo(app: &Router, config: Value, sources: Value) -> (String, Value) {
    let (status, value) = request(
        app,
        "POST",
        "/api/demo/sessions",
        json!({"config":config,"sources":sources}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    (
        format!("/api/demo/sessions/{}", value["id"].as_str().unwrap()),
        value,
    )
}
fn app() -> Router {
    router(Arc::new(AdminStore::open(None, None, false).unwrap()))
}

#[tokio::test]
async fn demo_defaults_settings_and_source_validation() {
    let app = app();
    let (status, defaults) = request(&app, "GET", "/api/demo/defaults", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        defaults["config"],
        json!({"width":40,"height":40,"food_count":10,"vision_size":11,"max_steps":500,"seed":42})
    );
    let sources = defaults["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 8);
    assert_eq!(
        sources
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        8
    );
    let (path, view) = demo(
        &app,
        defaults["config"].clone(),
        defaults["sources"].clone(),
    )
    .await;
    assert_eq!(view["board"]["snakes"].as_array().unwrap().len(), 8);
    assert_eq!(view["board"]["food"].as_array().unwrap().len(), 10);
    assert_eq!(view["selected_id"], 1);
    assert_eq!(view["observation"]["size"], 11);
    assert_eq!(view["observation"]["length"], 3);
    assert_eq!(view["board"]["tick"], 0);
    assert_eq!(
        request(&app, "DELETE", &path, Value::Null).await.0,
        StatusCode::NO_CONTENT
    );
    for (config, sources) in [
        (json!({"width":3}), json!(["вперед"])),
        (json!({"height":41}), json!(["вперед"])),
        (
            json!({"width":4,"height":4,"food_count":0}),
            json!(vec!["вперед"; 8]),
        ),
        (json!({"vision_size":4}), json!(["вперед"])),
        (json!({"food_count":101}), json!(["вперед"])),
        (json!({"max_steps":0}), json!(["вперед"])),
        (json!({}), json!([])),
        (json!({}), json!(vec!["вперед"; 9])),
        (json!({}), json!(["опечатка"])),
        (
            json!({"width":4,"height":4,"food_count":5}),
            json!(vec!["вперед"; 4]),
        ),
    ] {
        let (status, error) = request(
            &app,
            "POST",
            "/api/demo/sessions",
            json!({"config":config,"sources":sources}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    }
    let (_, small) = demo(
        &app,
        json!({"width":4,"height":4,"food_count":4,"vision_size":3}),
        json!(vec!["вперед"; 4]),
    )
    .await;
    assert_eq!(small["board"]["food"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn focus_switch_edit_and_code_step_use_one_shared_tick() {
    let app = app();
    let config = json!({"max_steps":10,"food_count":3,"vision_size":7,"seed":123});
    let sources = json!(["число = 1\nвперед", "число = 2\nвперед"]);
    let (path, initial) = demo(&app, config.clone(), sources.clone()).await;
    let (other, other_initial) = demo(&app, config, sources).await;
    assert_eq!(initial["board"], other_initial["board"]);
    let (status, first) = request(
        &app,
        "POST",
        &format!("{path}/code-step"),
        json!({"snake_id":1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["board"], initial["board"]);
    assert_eq!(first["decision"]["typed_variables"]["число"]["value"], 1);
    let (_, selected) = request(&app, "GET", &format!("{path}?snake_id=2"), Value::Null).await;
    assert_eq!(selected["selected_id"], 2);
    assert!(selected["decision"].is_null());
    assert_eq!(selected["board"], initial["board"]);
    assert_ne!(
        selected["observation"]["origin"],
        initial["observation"]["origin"]
    );
    let (_, back) = request(&app, "GET", &format!("{path}?snake_id=1"), Value::Null).await;
    assert!(back["decision"].is_null());
    let (_, first_again) = request(
        &app,
        "POST",
        &format!("{path}/code-step"),
        json!({"snake_id":1}),
    )
    .await;
    assert_eq!(first_again["decision"]["instruction"], 1);
    let (status, error) = request(
        &app,
        "PUT",
        &format!("{path}/programs/2"),
        json!({"source":"опечатка"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    let (_, unchanged) = request(&app, "GET", &path, Value::Null).await;
    assert_eq!(unchanged["sources"][1], "число = 2\nвперед");
    assert_eq!(unchanged["decision"]["instruction"], 1);
    let (status, updated) = request(
        &app,
        "PUT",
        &format!("{path}/programs/2"),
        json!({"source":"число = 99\nнаправо"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["selected_id"], 2);
    assert_eq!(updated["board"], initial["board"]);
    assert_eq!(updated["sources"][0], "число = 1\nвперед");
    assert_eq!(updated["sources"][1], "число = 99\nнаправо");
    let (_, pending) = request(
        &app,
        "POST",
        &format!("{path}/code-step"),
        json!({"snake_id":2}),
    )
    .await;
    assert_eq!(pending["decision"]["typed_variables"]["число"]["value"], 99);
    assert_eq!(pending["board"], initial["board"]);
    assert_eq!(pending["decision"]["complete"], false);
    let (_, done) = request(&app, "POST", &format!("{path}/step"), json!({"snake_id":2})).await;
    assert_eq!(done["board"]["tick"], 1);
    assert_eq!(done["decision"]["movement"], "направо");
    assert_eq!(done["decision"]["observation"]["tick"], 0);
    let (_, actor1) = request(&app, "GET", &format!("{path}?snake_id=1"), Value::Null).await;
    assert_eq!(actor1["board"], done["board"]);
    assert_eq!(actor1["decision"]["movement"], "вперед");
    assert_eq!(actor1["decision"]["typed_variables"]["число"]["value"], 1);
    let (_, still_other) = request(&app, "GET", &other, Value::Null).await;
    assert_eq!(still_other["board"], other_initial["board"]);
    assert_eq!(still_other["sources"][1], "число = 2\nвперед");
    request(
        &app,
        "PUT",
        &format!("{other}/programs/2"),
        json!({"source":"число = 99\nнаправо"}),
    )
    .await;
    let (_, other_tick) = request(
        &app,
        "POST",
        &format!("{other}/step"),
        json!({"snake_id":2}),
    )
    .await;
    assert_eq!(other_tick["board"], done["board"]);
    assert_eq!(
        request(&app, "DELETE", &path, Value::Null).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", &path, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&app, "GET", &other, Value::Null).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn demo_retains_last_failed_frame_and_excludes_failed_bot_from_ranking() {
    let app = app();
    let (path, _) = demo(
        &app,
        json!({"max_steps":2,"food_count":0}),
        json!(["ноль = 0\nчисло = 1 / ноль\nвперед", "вперед", "вперед"]),
    )
    .await;
    let (status, failed) =
        request(&app, "POST", &format!("{path}/step"), json!({"snake_id":1})).await;
    assert_eq!(status, StatusCode::OK, "{failed}");
    assert_eq!(failed["board"]["tick"], 1);
    assert_eq!(failed["diagnostic"]["line"], 2);
    assert!(failed["observation"].is_null());
    assert_eq!(failed["decision"]["complete"], true);
    assert_eq!(failed["board"]["snakes"][0]["alive"], false);
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("{path}/code-step"),
            json!({"snake_id":1})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (_, finished) = request(&app, "POST", &format!("{path}/step"), json!({"snake_id":2})).await;
    assert_eq!(finished["board"]["tick"], 2);
    assert_eq!(finished["finished"], true);
    assert!(
        finished["placements"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["snake_id"] != 1)
    );
    let (_, observed) = request(&app, "GET", &format!("{path}?snake_id=1"), Value::Null).await;
    assert_eq!(observed["decision"], failed["decision"]);
    assert_eq!(observed["diagnostic"], failed["diagnostic"]);
    let (status, edit) = request(
        &app,
        "PUT",
        &format!("{path}/programs/1"),
        json!({"source":"вперед"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edit}");
    assert_eq!(edit["board"], finished["board"]);
    assert_eq!(edit["sources"][0], "вперед");
    assert!(edit["decision"].is_null());
}

#[tokio::test]
async fn demo_is_neither_a_training_session_nor_a_database_record() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("arena.sqlite3");
    let app = router(Arc::new(AdminStore::open(Some(&db), None, false).unwrap()));
    let conn = rusqlite::Connection::open(&db).unwrap();
    let tables = [
        "competitions",
        "contestants",
        "live_events",
        "drafts",
        "frozen_programs",
        "round_results",
        "levels",
    ];
    let sizes = || {
        tables.map(|table| {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
        })
    };
    let before = sizes();
    let (path, demo) = demo(&app, json!({"max_steps":1}), json!(["вперед"])).await;
    let id = demo["id"].as_str().unwrap();
    assert_eq!(
        request(
            &app,
            "GET",
            &format!("/api/training/sessions/{id}"),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (_, finished) = request(&app, "POST", &format!("{path}/step"), json!({"snake_id":1})).await;
    assert_eq!(finished["finished"], true);
    assert_eq!(finished["board"]["winner"], 1);
    assert_eq!(finished["placements"], json!([{"snake_id":1,"place":1}]));
    assert_eq!(sizes(), before);
}
