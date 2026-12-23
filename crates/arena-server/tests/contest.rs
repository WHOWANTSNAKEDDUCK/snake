use std::{path::Path, sync::Arc, time::Duration};

use arena_server::{AdminStore, router};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

const PASSWORD: &str = "тестовый пароль для изолированного соревнования";

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    cookie: &str,
    body: Value,
) -> (StatusCode, Value, String) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, cookie)
                .header("x-arena-admin", "1")
                .header("x-arena-participant", "1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let token = response
        .headers()
        .get(header::SET_COOKIE)
        .map_or("", |value| {
            value.to_str().unwrap().split(';').next().unwrap()
        })
        .to_owned();
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
        token,
    )
}

fn server(path: &Path, password: Option<&str>) -> (Router, Arc<AdminStore>) {
    let state = Arc::new(AdminStore::open(Some(path), password, false).unwrap());
    (router(state.clone()), state)
}

async fn login(app: &Router) -> String {
    let (status, _, token) = request(
        app,
        "POST",
        "/api/admin/login",
        "",
        json!({"password":PASSWORD}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    token
}

async fn setup(app: &Router, admin: &str) -> (String, String, String) {
    let (_, templates, _) = request(app, "GET", "/api/admin/templates", admin, Value::Null).await;
    let mut definition = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|level| level["competition"]["mode"] == "food_hunt" && level["players"] == 2)
        .unwrap()
        .clone();
    definition["ticks_per_second"] = 1.into();
    definition["last_survivor"] = false.into();
    definition["max_steps"] = 4.into();
    let (status, level, _) = request(app, "POST", "/api/admin/levels", admin, definition).await;
    assert_eq!(status, StatusCode::CREATED, "{level}");
    let round = json!({"level_id":level["id"],"writing_seconds":10});
    let data = json!({"title":"Кубок","description":"Два раунда","ready":true,"players":2,"rounds":[round.clone(),round]});
    let (status, event, _) = request(app, "POST", "/api/admin/competitions", admin, data).await;
    assert_eq!(status, StatusCode::CREATED, "{event}");
    let id = event["id"].as_i64().unwrap();
    (
        format!("/api/admin/live/{id}"),
        format!("/api/contest/{id}"),
        event["code"].as_str().unwrap().into(),
    )
}

async fn control(app: &Router, path: &str, token: &str, data: Value) -> StatusCode {
    request(app, "POST", path, token, data).await.0
}

async fn join(app: &Router, code: &str, name: &str) -> (StatusCode, Value, String) {
    request(
        app,
        "POST",
        "/api/contest/join",
        "",
        json!({"code":code,"name":name}),
    )
    .await
}

fn draft(revision: i64, source: &str, submit: bool) -> Value {
    json!({"ordinal":0,"revision":revision,"source":source,"submit":submit})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "Нагрузочный сценарий запускается явно"]
async fn classroom_load() {
    use std::time::Instant;
    for (count, mode) in [4usize, 8, 16, 30].into_iter().flat_map(|count| {
        ["food_hunt", "survival", "territory"]
            .into_iter()
            .map(move |mode| (count, mode))
    }) {
        let dir = tempfile::tempdir().unwrap();
        let (app, state) = server(&dir.path().join("arena.sqlite3"), Some(PASSWORD));
        let admin = login(&app).await;
        let (_, templates, _) =
            request(&app, "GET", "/api/admin/templates", &admin, Value::Null).await;
        let mut level = templates[5].clone();
        level["width"] = 36.into();
        level["height"] = 30.into();
        level["players"] = count.into();
        level["max_steps"] = 60.into();
        level["ticks_per_second"] = 20.into();
        level["last_survivor"] = false.into();
        level["food"] = json!([]);
        level["competition"] = json!({
            "mode":mode,"length_advantage":true,"food_initial":20,"food_minimum":8,
            "food_maximum":25,"food_period":5,"energy":(mode=="survival").then_some(25),
            "respawn_delay":(mode=="food_hunt").then_some(3),"food_goal":null
        });
        level["obstacles"] = json!([]);
        level["starter"] = "".into();
        level["starts"] = json!(
            (0..count)
                .map(|i| json!({"cell":{"x":1+(i%6)*6,"y":1+(i/6)*6},"direction":"right"}))
                .collect::<Vec<_>>()
        );
        let (status, level, _) = request(&app, "POST", "/api/admin/levels", &admin, level).await;
        assert_eq!(status, StatusCode::CREATED, "{level}");
        let (status, contest, _) = request(
            &app,
            "POST",
            "/api/admin/competitions",
            &admin,
            json!({
                "title":"Нагрузочный прогон","description":"","ready":true,"players":count,
                "rounds":[{"level_id":level["id"],"writing_seconds":60}]
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{contest}");
        let id = contest["id"].as_i64().unwrap();
        let code = contest["code"].as_str().unwrap();
        let live = format!("/api/admin/live/{id}");
        let prefix = format!("/api/contest/{id}");
        assert_eq!(
            control(&app, &live, &admin, json!({"action":"open"})).await,
            StatusCode::NO_CONTENT
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = app.clone();
        let serving = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let driver = tokio::spawn(state.run_contests());
        let mut tokens = Vec::new();
        let mut sockets = Vec::new();
        for index in 0..count {
            let (status, _, token) = join(&app, code, &format!("Участник {}", index + 1)).await;
            assert_eq!(status, StatusCode::OK);
            let mut handshake = format!("ws://{address}{prefix}/ws")
                .into_client_request()
                .unwrap();
            handshake
                .headers_mut()
                .insert(header::COOKIE, token.parse().unwrap());
            let (mut socket, _) = connect_async(handshake).await.unwrap();
            sockets.push(tokio::spawn(async move {
                while let Some(frame) = socket.next().await {
                    if frame.is_err() {
                        break;
                    }
                }
            }));
            tokens.push(token);
        }
        let (mut projector, _) = connect_async(format!("ws://{address}{prefix}/display/ws"))
            .await
            .unwrap();
        assert_eq!(
            control(&app, &live, &admin, json!({"action":"start"})).await,
            StatusCode::NO_CONTENT
        );
        let movements = ["вправо", "вниз", "влево", "вверх"];
        let path = format!("{prefix}/draft");
        let timings =
            futures_util::future::join_all(tokens.iter().enumerate().map(|(index, token)| {
                let path = &path;
                let app = &app;
                async move {
                    let directions = [
                        ("справа", "вправо"),
                        ("снизу", "вниз"),
                        ("слева", "влево"),
                        ("сверху", "вверх"),
                    ];
                    let mut code = String::from("повторять всегда\n");
                    if index % 4 == 3 {
                        code.push_str(movements[index % movements.len()]);
                        code.push('\n');
                    } else {
                        for (n, &(side, movement)) in directions
                            .iter()
                            .cycle()
                            .skip(index % 4)
                            .take(4)
                            .enumerate()
                        {
                            code.push_str(if n == 0 {
                                "если "
                            } else {
                                "иначе если "
                            });
                            code.push_str(&format!(
                                "{side} {}\n{movement}\n",
                                if index % 4 == 0 {
                                    "ближайшая еда"
                                } else {
                                    "свободно"
                                }
                            ));
                        }
                        code.push_str("иначе\nвниз\nконец\n");
                    }
                    code.push_str("конец");
                    let started = Instant::now();
                    let (status, body, _) =
                        request(app, "PUT", path, token, draft(0, &code, true)).await;
                    assert_eq!(status, StatusCode::OK, "{body}");
                    assert_eq!(body["ready"], true);
                    started.elapsed().as_secs_f64() * 1000.0
                }
            }))
            .await;
        assert_eq!(
            control(&app, &live, &admin, json!({"action":"stop","ordinal":0})).await,
            StatusCode::NO_CONTENT
        );
        let (frames, peak, play_time) = tokio::time::timeout(Duration::from_secs(12), async {
            let mut frames = 0;
            let mut peak = 0;
            let mut started = None;
            while let Some(Ok(frame)) = projector.next().await {
                if let Message::Text(payload) = frame {
                    let value: Value = serde_json::from_str(&payload).unwrap();
                    if value["event"]["phase"] == "match" {
                        assert_eq!(value["arena"]["snakes"].as_array().unwrap().len(), count);
                        started.get_or_insert_with(Instant::now);
                        frames += 1;
                        peak = peak.max(payload.len());
                    }
                    if value["event"]["phase"] == "results" {
                        let rows = value["results"].as_array().unwrap();
                        assert_eq!(rows.len(), count);
                        assert!(rows.iter().all(|row| row["details"]["mode"] == mode));
                        let food: u64 = rows.iter().filter_map(|row| row["food"].as_u64()).sum();
                        let deaths: u64 = rows.iter().filter_map(|row| row["details"]["deaths"].as_u64()).sum();
                        assert!(deaths > 0);
                        if mode == "territory" { assert_eq!(food, 0); }
                        if mode == "food_hunt" { assert!(food > 0); }
                        println!("mode={mode} class={count} total_food={food} deaths={deaths} first_place={} compute_us={} ticks={}",rows[0]["name"],rows[0]["details"]["match_compute_us"],rows[0]["details"]["match_steps"]);
                        return (frames, peak, started.unwrap().elapsed().as_secs_f64());
                    }
                }
            }
            panic!("потеряно соединение проектора");
        })
        .await
        .unwrap();
        let mut timings = timings;
        timings.sort_by(f64::total_cmp);
        let p95 = timings[(timings.len() * 95).div_ceil(100) - 1];
        println!(
            "mode={mode} class={count} match_s={play_time:.3} projector_frames={frames} peak_json_bytes={peak} save_p95_ms={p95:.2}"
        );
        assert!(frames >= 1 && peak < 128 * 1024);
        for socket in sockets {
            socket.abort();
        }
        driver.abort();
        serving.abort();
    }
}

#[tokio::test]
async fn join_distinguishes_code_length_format_and_name_errors() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = server(&dir.path().join("join.sqlite3"), Some(PASSWORD));
    for (code, expected) in [
        ("ABCD", "Код должен содержать ровно 10 знаков."),
        ("ABCDEF01234", "Код должен содержать ровно 10 знаков."),
        (
            "ZZZZZZZZZZ",
            "Используй только цифры 0–9 и латинские буквы A–F в коде.",
        ),
        (
            "АБВГДЕЖЗИК",
            "Используй только цифры 0–9 и латинские буквы A–F в коде.",
        ),
    ] {
        let (status, body, _) = join(&app, code, "Ученик").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["message"], expected);
    }
    let (status, body, _) = join(&app, "ABCDEF0123", " ").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["message"],
        "Введи имя или псевдоним от 1 до 28 символов без управляющих знаков."
    );
    assert_eq!(
        join(&app, "abcdef0123", "Ученик").await.0,
        StatusCode::NOT_FOUND
    );
    let admin = login(&app).await;
    let (manage, _, code) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (status, _, token) = join(&app, &code.to_ascii_lowercase(), "Ученик").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!token.is_empty());
}

#[tokio::test]
async fn submission_identity_revision_and_deadline_race() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contest.sqlite3");
    let (app, _) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    assert_eq!(join(&app, &code, "Лена").await.0, StatusCode::CONFLICT);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (status, _, first) = join(&app, &code, "Лена").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(join(&app, &code, "лена").await.0, StatusCode::CONFLICT);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::CONFLICT
    );
    let (status, _, second) = join(&app, &code, "Саша").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(join(&app, &code, "Серёжа").await.0, StatusCode::CONFLICT);
    assert_eq!(
        control(&app, &manage, &first, json!({"action":"start"})).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    let endpoint = format!("{contest}/draft");
    assert_eq!(
        request(&app, "PUT", &endpoint, "", draft(0, "вниз", true))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, response, _) =
        request(&app, "PUT", &endpoint, &first, draft(0, "вверх", true)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["ready"], true);
    assert_eq!(
        request(&app, "PUT", &endpoint, &first, draft(0, "влево", false))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (_, response, _) = request(&app, "PUT", &endpoint, &first, draft(1, "впрво", true)).await;
    assert_eq!(response["ready"], false);
    assert!(
        response["error"]
            .as_str()
            .unwrap()
            .contains("Неизвестная команда")
    );
    let (_, state, _) = request(
        &app,
        "GET",
        &format!("{contest}/state"),
        &second,
        Value::Null,
    )
    .await;
    assert_eq!(state["draft"]["revision"], 0);
    assert!(!state.to_string().contains("впрво"));
    assert!(
        request(&app, "GET", &format!("{contest}/display"), "", Value::Null)
            .await
            .1["draft"]
            .is_null()
    );

    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"pause","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    assert!(
        request(&app, "GET", &manage, &admin, Value::Null).await.1["event"]["paused_ms"]
            .is_number()
    );
    assert_eq!(
        control(
            &app,
            &manage,
            &admin,
            json!({"action":"resume","ordinal":0})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute("UPDATE live_events SET deadline_ms=1", [])
        .unwrap();
    let (stopped, late) = tokio::join!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})),
        request(&app, "PUT", &endpoint, &first, draft(2, "вправо", true)),
    );
    assert_eq!(stopped, StatusCode::NO_CONTENT);
    assert_eq!(late.0, StatusCode::CONFLICT);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let mut rows = conn
        .prepare("SELECT source,revision FROM frozen_programs ORDER BY contestant_id")
        .unwrap();
    let frozen = rows
        .query_map([], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(frozen, [(Some("впрво".into()), Some(2)), (None, None)]);
}

#[tokio::test]
async fn websocket_redacts_sources_and_restart_marks_active_match_interrupted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contest.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, player) = join(&app, &code, "Даша").await;
    let (_, _, rival) = join(&app, &code, "Соперник").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    let code = "повторять всегда\n вправо\nконец # личный черновик";
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &player,
            draft(0, code, false)
        )
        .await
        .0,
        StatusCode::OK
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = app.clone();
    let serving = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let mut foreign = format!("ws://{address}{contest}/display/ws")
        .into_client_request()
        .unwrap();
    foreign
        .headers_mut()
        .insert(header::ORIGIN, "https://other.invalid".parse().unwrap());
    assert!(connect_async(foreign).await.is_err());
    let (mut viewer, _) = connect_async(format!("ws://{address}{contest}/display/ws"))
        .await
        .unwrap();
    let payload = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = viewer.next().await {
            if let Message::Text(text) = message.unwrap() {
                return text;
            }
        }
        panic!("Трансляция закрылась без сообщения");
    })
    .await
    .unwrap();
    let value: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(value["event"]["phase"], "writing");
    assert!(value["draft"].is_null());
    assert!(!payload.contains("личный черновик"));
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &rival,
            draft(0, "повторять всегда\n влево\nконец", true)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let get_phase = || {
        conn.query_row("SELECT phase FROM live_events", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap()
    };
    for _ in 0..50 {
        if get_phase() == "countdown" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(get_phase(), "countdown");
    conn.execute("UPDATE live_events SET deadline_ms=1", [])
        .unwrap();
    for _ in 0..50 {
        if get_phase() == "match" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(get_phase(), "match");
    worker.abort();
    serving.abort();
    drop(app);
    let (reopened, _) = server(&path, None);
    let (status, state, _) = request(
        &reopened,
        "GET",
        &format!("{contest}/state"),
        &player,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["event"]["phase"], "results");
    assert_eq!(state["event"]["interrupted"], true);
    assert_eq!(state["results"], json!([]));
    let renewed = login(&reopened).await;
    assert_eq!(
        control(
            &reopened,
            &manage,
            &renewed,
            json!({"action":"next","ordinal":0})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        control(
            &reopened,
            &manage,
            &renewed,
            json!({"action":"stop","ordinal":0})
        )
        .await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(&reopened, "GET", &manage, &renewed, Value::Null)
            .await
            .1["event"]["ordinal"],
        1
    );
}

#[tokio::test]
async fn deleting_running_competition_stops_match_and_preserves_other_records() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contest.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    let (other, _, _) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, player) = join(&app, &code, "Игрок").await;
    let (_, _, rival) = join(&app, &code, "Соперник").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &player,
            draft(0, "повторять всегда\n вправо\nконец", true)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &rival,
            draft(0, "повторять всегда\n влево\nконец", true)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let id: i64 = manage.rsplit('/').next().unwrap().parse().unwrap();
    let phase = || {
        conn.query_row(
            "SELECT phase FROM live_events WHERE competition_id=?1",
            [id],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    };
    for _ in 0..50 {
        if phase() == "countdown" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(phase(), "countdown");
    conn.execute(
        "UPDATE live_events SET deadline_ms=1 WHERE competition_id=?1",
        [id],
    )
    .unwrap();
    for _ in 0..50 {
        if phase() == "match" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(phase(), "match");
    let delete = format!("/api/admin/competitions/{id}");
    assert_eq!(
        request(&app, "DELETE", &delete, &player, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, "DELETE", &delete, &admin, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", &format!("{contest}/display"), "", Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&app, "GET", &other, &admin, Value::Null).await.0,
        StatusCode::OK
    );
    for table in [
        "competitions",
        "rounds",
        "live_events",
        "contestants",
        "drafts",
        "frozen_programs",
        "round_results",
    ] {
        let column = if table == "competitions" {
            "id"
        } else {
            "competition_id"
        };
        assert_eq!(
            conn.query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE {column}=?1"),
                [id],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM levels", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        32
    );
    worker.abort();
}

#[tokio::test]
async fn round_without_eligible_programs_still_persists_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contest.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, missing) = join(&app, &code, "Без решения").await;
    let (_, _, invalid) = join(&app, &code, "С ошибкой").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &invalid,
            draft(0, "опечатка", false)
        )
        .await
        .0,
        StatusCode::OK
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let get_phase = || {
        conn.query_row("SELECT phase FROM live_events", [], |row| {
            row.get::<_, String>(0)
        })
        .unwrap()
    };
    conn.execute("UPDATE live_events SET deadline_ms=1", [])
        .unwrap();
    for _ in 0..50 {
        if get_phase() == "countdown" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(get_phase(), "countdown");
    conn.execute("UPDATE live_events SET deadline_ms=1", [])
        .unwrap();
    for _ in 0..50 {
        if get_phase() == "results" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(get_phase(), "results");
    worker.abort();
    drop(app);
    let (reopened, _) = server(&path, None);
    let (_, value, _) = request(
        &reopened,
        "GET",
        &format!("{contest}/state"),
        &missing,
        Value::Null,
    )
    .await;
    assert_eq!(value["event"]["interrupted"], false);
    assert_eq!(value["results"][0]["reason"], "Решение отсутствует");
    assert_eq!(value["results"][1]["reason"], "Ошибка исходного кода");
    assert_eq!(value["totals"][0]["points"], 0);
    assert_eq!(value["totals"][1]["place"], 1);
}

#[tokio::test]
async fn one_eligible_program_finishes_round_without_winner() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contest.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, player) = join(&app, &code, "Игрок").await;
    let (_, _, _) = join(&app, &code, "Без решения").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &player,
            draft(0, "повторять всегда\n вправо\nконец", true)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let phase = || {
        conn.query_row("SELECT phase FROM live_events", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap()
    };
    for _ in 0..100 {
        if phase() == "countdown" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(phase(), "countdown");
    conn.execute("UPDATE live_events SET deadline_ms=1", [])
        .unwrap();
    for _ in 0..100 {
        if phase() == "results" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(phase(), "results");
    let (_, view, _) = request(
        &app,
        "GET",
        &format!("{contest}/state"),
        &player,
        Value::Null,
    )
    .await;
    let rows = view["results"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row["winner"] == false && row["place"].is_null())
    );
    let correct = rows.iter().find(|row| row["name"] == "Игрок").unwrap();
    assert_eq!(correct["algorithm_error"], false);
    assert_eq!(correct["reason"], "Недостаточно допущенных участников");
    assert_eq!(correct["tournament_points"].as_f64(), Some(0.0));
    worker.abort();
}
