use std::{path::Path, sync::Arc};

use arena_server::{AdminStore, router};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "тестовый пароль для изолированной базы";

fn app(path: Option<&Path>, password: Option<&str>) -> Router {
    router(Arc::new(AdminStore::open(path, password, false).unwrap()))
}

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value, Option<String>) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, token)
                .header("x-arena-admin", "1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
        cookie,
    )
}

async fn login(app: &Router) -> String {
    let (status, _, cookie) = request(
        app,
        "POST",
        "/api/admin/login",
        "",
        json!({"password":PASSWORD}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = cookie.unwrap();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    cookie.split(';').next().unwrap().to_owned()
}

async fn templates(app: &Router, token: &str) -> Vec<Value> {
    let (status, list, _) = request(app, "GET", "/api/admin/templates", token, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    list.as_array().unwrap().clone()
}

#[tokio::test]
async fn participant_has_no_admin_rights_and_logout_revokes_server_session() {
    let app = app(None, Some(PASSWORD));
    let (_, participant, _) = request(
        &app,
        "POST",
        "/api/training/levels/first/sessions",
        "",
        json!({"source":"вперед"}),
    )
    .await;
    let participant_cookie = format!(
        "arena_admin_session={}",
        participant["id"].as_str().unwrap()
    );
    for (method, path) in [
        ("GET", "/api/admin/levels"),
        ("POST", "/api/admin/levels"),
        ("POST", "/api/admin/competitions"),
        ("POST", "/api/admin/preview"),
        ("POST", "/api/admin/preview/sessions/a/step"),
        ("POST", "/api/admin/preview/sessions/a/code-step"),
    ] {
        assert_eq!(
            request(&app, method, path, &participant_cookie, Value::Null)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(
            &app,
            "POST",
            "/api/admin/login",
            "",
            json!({"password":"неверный пароль"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let token = login(&app).await;
    let no_write_header = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/admin/session")
                .header(header::COOKIE, &token)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_write_header.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        request(&app, "DELETE", "/api/admin/session", &token, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", "/api/admin/levels", &token, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn maps_rounds_and_credentials_restore_after_reopening_the_database() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("arena.sqlite3");
    let first_app = app(Some(&path), Some(PASSWORD));
    let token = login(&first_app).await;
    let data = templates(&first_app, &token).await;
    for size in [1, 2, 4, 42, 43] {
        let mut invalid = data[0].clone();
        invalid["vision_size"] = size.into();
        let (status, error, _) =
            request(&first_app, "POST", "/api/admin/levels", &token, invalid).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(error["message"].as_str().unwrap().contains("видимости"));
    }
    let mut invalid = data[0].clone();
    invalid["obstacles"] = json!([{"x":0,"y":2}]);
    let (status, invalid, _) =
        request(&first_app, "POST", "/api/admin/levels", &token, invalid).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(invalid["message"].as_str().unwrap().contains("перекрывает"));
    let mut unreachable = data[0].clone();
    unreachable["obstacles"] = json!((0..7).map(|y| json!({"x":3,"y":y})).collect::<Vec<_>>());
    assert_eq!(
        request(&first_app, "POST", "/api/admin/levels", &token, unreachable)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, level, _) = request(
        &first_app,
        "POST",
        "/api/admin/levels",
        &token,
        data[9].clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = level["id"].as_i64().unwrap();
    let (_, second, _) = request(
        &first_app,
        "POST",
        "/api/admin/levels",
        &token,
        data[10].clone(),
    )
    .await;
    let competition = json!({
        "title":"Школьный турнир","description":"Два раунда","ready":true,"players":2,
        "rounds":[{"level_id":second["id"],"writing_seconds":150},{"level_id":id,"writing_seconds":60}]
    });
    let (status, saved, _) = request(
        &first_app,
        "POST",
        "/api/admin/competitions",
        &token,
        competition.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let cid = saved["id"].as_i64().unwrap();
    let mut update = competition.clone();
    update["players"] = 1.into();
    assert_eq!(
        request(
            &first_app,
            "PUT",
            &format!("/api/admin/competitions/{cid}"),
            &token,
            update
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut renamed = data[9].clone();
    renamed["vision_size"] = 19.into();
    renamed["title"] = "Новая дорога".into();
    assert_eq!(
        request(
            &first_app,
            "PUT",
            &format!("/api/admin/levels/{id}"),
            &token,
            renamed
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(
            &first_app,
            "DELETE",
            &format!("/api/admin/levels/{id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    drop(first_app);
    let db = rusqlite::Connection::open(&path).unwrap();
    let hash: String = db
        .query_row("SELECT password_hash FROM administrator", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(hash.starts_with("$argon2id$") && !hash.contains(PASSWORD));
    drop(db);

    let reopened = app(Some(&path), None);
    assert_eq!(
        request(&reopened, "GET", "/api/admin/levels", &token, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let token = login(&reopened).await;
    let (_, map, _) = request(
        &reopened,
        "GET",
        &format!("/api/admin/levels/{id}"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(map["vision_size"], 19);
    assert_eq!(map["title"], "Новая дорога");
    assert_eq!(map["obstacles"], level["obstacles"]);
    let (_, restored, _) = request(
        &reopened,
        "GET",
        "/api/admin/competitions",
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(restored[0], saved, "изменение уровня не переписывает раунд");
    let (_, copy, _) = request(
        &reopened,
        "POST",
        &format!("/api/admin/competitions/{cid}/duplicate"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(copy["status"], "draft");
    assert_eq!(copy["rounds"], saved["rounds"]);
    assert_ne!(copy["code"], saved["code"]);
    let (_, archived, _) = request(
        &reopened,
        "POST",
        &format!("/api/admin/competitions/{cid}/archive"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(archived["status"], "archived");
    assert_eq!(
        request(
            &reopened,
            "PUT",
            &format!("/api/admin/competitions/{cid}"),
            &token,
            competition
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let delete_path = format!("/api/admin/competitions/{cid}");
    assert_eq!(
        request(&reopened, "DELETE", &delete_path, "", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (_, active, _) = request(
        &reopened,
        "GET",
        "/api/admin/competitions",
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(active.as_array().unwrap().len(), 1);
    assert_eq!(
        request(
            &reopened,
            "DELETE",
            &format!("/api/admin/competitions/{}", copy["id"]),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&reopened, "DELETE", &delete_path, &token, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &reopened,
            "GET",
            &format!("/api/admin/history/{cid}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (_, unused, _) = request(
        &reopened,
        "POST",
        "/api/admin/levels",
        &token,
        data[0].clone(),
    )
    .await;
    let unused_id = unused["id"].as_i64().unwrap();
    assert_eq!(
        request(
            &reopened,
            "DELETE",
            &format!("/api/admin/levels/{unused_id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &reopened,
            "GET",
            &format!("/api/admin/levels/{unused_id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn preinstalled_levels_are_stable_and_deleted_competitions_free_lobby_slots() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("arena.sqlite3");
    let app_before = app(Some(&path), Some(PASSWORD));
    let token = login(&app_before).await;
    let (_, levels, _) =
        request(&app_before, "GET", "/api/admin/levels", &token, Value::Null).await;
    assert_eq!(levels.as_array().unwrap().len(), 13);
    assert!(
        levels
            .as_array()
            .unwrap()
            .iter()
            .all(|level| level["competition"].is_null()
                || level["competition"]["mode"] == "survival")
    );
    let lanes = levels
        .as_array()
        .unwrap()
        .iter()
        .find(|level| level["template_key"] == "contest-demo-survival")
        .unwrap();
    let level_path = format!("/api/admin/levels/{}", lanes["id"]);
    assert_eq!(
        request(&app_before, "DELETE", &level_path, &token, Value::Null)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let mut ids = Vec::new();
    for i in 0..5 {
        let (status, event, _) = request(
            &app_before,
            "POST",
            "/api/admin/competitions",
            &token,
            json!({
                "title":format!("Кубок {i}"),"description":"","players":4,"ready":true,
                "rounds":[{"level_id":lanes["id"],"writing_seconds":60}]
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{event}");
        assert_eq!(event["rounds"][0]["level_id"], lanes["id"]);
        assert_eq!(event["rounds"][0]["writing_seconds"], 60);
        let live_path = format!("/api/admin/live/{}", event["id"]);
        ids.push(event["id"].as_i64().unwrap());
        let (status, _, _) = request(
            &app_before,
            "POST",
            &live_path,
            &token,
            json!({"action":"open"}),
        )
        .await;
        assert_eq!(
            status,
            if i < 4 {
                StatusCode::NO_CONTENT
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            }
        );
    }
    assert_eq!(
        request(
            &app_before,
            "DELETE",
            &format!("/api/admin/competitions/{}", ids[0]),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app_before,
            "POST",
            &format!("/api/admin/live/{}", ids[4]),
            &token,
            json!({"action":"open"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    // Завершённая запись также освобождает место.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE live_events SET phase='finished' WHERE competition_id=?1",
        [ids[1]],
    )
    .unwrap();
    let (_, replacement, _) = request(
        &app_before,
        "POST",
        "/api/admin/competitions",
        &token,
        json!({
            "title":"Следующий кубок","description":"","players":4,"ready":true,
            "rounds":[{"level_id":lanes["id"],"writing_seconds":60}]
        }),
    )
    .await;
    assert_eq!(
        request(
            &app_before,
            "POST",
            &format!("/api/admin/live/{}", replacement["id"]),
            &token,
            json!({"action":"open"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (_, list, _) = request(
        &app_before,
        "GET",
        "/api/admin/competitions",
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 4);
    for route in [
        "/api/admin/competitions/quick",
        "/api/admin/competitions/demo",
    ] {
        assert!(
            !request(&app_before, "POST", route, &token, Value::Null)
                .await
                .0
                .is_success()
        );
    }
    drop(app_before);

    let restored = app(Some(&path), None);
    let token = login(&restored).await;
    let (_, restored_levels, _) =
        request(&restored, "GET", "/api/admin/levels", &token, Value::Null).await;
    assert_eq!(restored_levels, levels);
}

#[tokio::test]
async fn every_template_runs_real_dsl_via_the_preview_api() {
    let app = app(None, Some(PASSWORD));
    let token = login(&app).await;
    let data = templates(&app, &token).await;
    assert_eq!(data.len(), 13);
    for (index, level) in data.into_iter().enumerate() {
        let (status, detail, _) =
            request(&app, "POST", "/api/admin/preview", &token, level.clone()).await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        let source = level["starter"].as_str().unwrap();
        if level["competition"]["mode"] == "survival" {
            assert!(source.is_empty());
            continue;
        }
        let (status, mut board, _) = request(
            &app,
            "POST",
            "/api/admin/preview/sessions",
            &token,
            json!({"level":level,"source":source}),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{board}");
        let session = format!(
            "/api/admin/preview/sessions/{}",
            board["id"].as_str().unwrap()
        );
        assert_eq!(detail["board"], board["board"]);
        for _ in 0..level["max_steps"].as_u64().unwrap() {
            let (status, next, _) = request(
                &app,
                "POST",
                &format!("{session}/step"),
                &token,
                Value::Null,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{next}");
            board = next;
            if board["finished"] == true {
                break;
            }
        }
        assert_eq!(board["finished"], true, "{board}");
        let snakes = board["board"]["snakes"].as_array().unwrap();
        assert_eq!(board["success"], true, "{board}");
        if index == 4 {
            assert_eq!(snakes[0]["food_eaten"], 4);
        }
        assert_eq!(
            request(&app, "DELETE", &session, &token, Value::Null)
                .await
                .0,
            StatusCode::NO_CONTENT
        );
    }
}

#[tokio::test]
async fn only_compatible_competitive_maps_and_two_to_thirty_players_allowed() {
    let app = app(None, Some(PASSWORD));
    let token = login(&app).await;
    let (_, list, _) = request(&app, "GET", "/api/admin/levels", &token, Value::Null).await;
    let levels = list.as_array().unwrap();
    let lesson = levels
        .iter()
        .find(|l| l["template_key"] == "first-steps")
        .unwrap();
    let duel = levels
        .iter()
        .find(|l| l["template_key"] == "contest-2-survival")
        .unwrap();
    let template = duel.as_object().unwrap();
    let mut definition = json!(template);
    let obj = definition.as_object_mut().unwrap();
    obj.remove("id");
    obj.remove("template_key");
    definition["competition"]["length_advantage"] = true.into();
    definition["competition"]["food_minimum"] = 1.into();
    definition["competition"]["food_maximum"] = 20.into();
    definition["competition"]["food_period"] = 12.into();
    definition["competition"]["energy"] = 100.into();
    definition["competition"]["food_goal"] = 2.into();
    definition["competition"]["respawn_delay"] = 5.into();
    let (status, normalized, _) = request(
        &app,
        "POST",
        "/api/admin/levels",
        &token,
        definition.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{normalized}");
    let rules = &normalized["competition"];
    assert_eq!(rules["food_initial"], 10);
    assert_eq!(rules["food_minimum"], 10);
    assert_eq!(rules["food_maximum"], 10);
    assert_eq!(rules["food_period"], 0);
    assert_eq!(rules["length_advantage"], false);
    for key in ["energy", "food_goal", "respawn_delay"] {
        assert!(normalized["competition"][key].is_null());
    }
    let mut invalid_count = definition.clone();
    invalid_count["competition"]["food_initial"] = 0.into();
    invalid_count["food"] = json!([{"x":0,"y":0}]);
    let (status, error, _) = request(
        &app,
        "POST",
        "/api/admin/levels",
        &token,
        invalid_count.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("расставленных яблок")
    );
    invalid_count["food"] = json!([]);
    let (status, empty, _) =
        request(&app, "POST", "/api/admin/levels", &token, invalid_count).await;
    assert_eq!(status, StatusCode::CREATED, "{empty}");
    assert_eq!(empty["competition"]["food_initial"], 0);
    assert_eq!(empty["competition"]["food_maximum"], 0);
    for mode in ["food_hunt", "territory"] {
        definition["competition"]["mode"] = mode.into();
        let (status, _, _) = request(
            &app,
            "POST",
            "/api/admin/levels",
            &token,
            definition.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    for (players, level, ready) in [
        (1, duel, true),
        (31, duel, true),
        (2, lesson, true),
        (2, lesson, false),
        (3, duel, true),
        (3, duel, false),
    ] {
        let (status, response, _) = request(
            &app,
            "POST",
            "/api/admin/competitions",
            &token,
            json!({"title":"Проверка","description":"","ready":ready,"players":players,
            "rounds":[{"level_id":level["id"],"writing_seconds":60}]}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    }
}

#[tokio::test]
async fn administrator_preview_supports_instruction_step() {
    let app = app(None, Some(PASSWORD));
    let admin = login(&app).await;
    let level = templates(&app, &admin)
        .await
        .into_iter()
        .find(|level| level["competition"]["mode"] == "survival")
        .unwrap();
    let (status, created, _) = request(
        &app,
        "POST",
        "/api/admin/preview/sessions",
        &admin,
        json!({"level":level,"source":"число = 123\nвперед"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let endpoint = format!(
        "/api/admin/preview/sessions/{}/code-step",
        created["id"].as_str().unwrap()
    );
    let (status, paused, _) = request(&app, "POST", &endpoint, &admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    assert_eq!(paused["board"], created["board"]);
    assert_eq!(paused["decision"]["typed_variables"]["число"]["value"], 123);
    assert_eq!(paused["decision"]["complete"], false);
    let (status, done, _) = request(&app, "POST", &endpoint, &admin, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["board"]["tick"], 1);
    assert_eq!(done["decision"]["complete"], true);
}
