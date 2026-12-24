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
    setup_with_second(app, admin, false).await
}

async fn setup_with_second(
    app: &Router,
    admin: &str,
    restricted: bool,
) -> (String, String, String) {
    let (_, templates, _) = request(app, "GET", "/api/admin/templates", admin, Value::Null).await;
    let mut definition = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|level| level["competition"]["mode"] == "survival" && level["players"] == 2)
        .unwrap()
        .clone();
    definition["vision_size"] = 7.into();
    definition["ticks_per_second"] = 1.into();
    definition["last_survivor"] = false.into();
    definition["max_steps"] = 4.into();
    let (status, level, _) =
        request(app, "POST", "/api/admin/levels", admin, definition.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{level}");
    let round = json!({"level_id":level["id"],"writing_seconds":10});
    let second = if restricted {
        definition["title"] = "Вторая карта".into();
        definition["vision_size"] = 3.into();
        definition["conditions"] = false.into();
        definition["logic"] = false.into();
        let (status, second, _) =
            request(app, "POST", "/api/admin/levels", admin, definition).await;
        assert_eq!(status, StatusCode::CREATED, "{second}");
        json!({"level_id":second["id"], "writing_seconds":20})
    } else {
        round.clone()
    };
    let data = json!({"title":"Кубок","description":"Два раунда","ready":true,"players":2,"rounds":[round,second]});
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
    for count in [4usize, 8, 16, 30] {
        let mode = "survival";
        let dir = tempfile::tempdir().unwrap();
        let (app, state) = server(&dir.path().join("arena.sqlite3"), Some(PASSWORD));
        let admin = login(&app).await;
        let (_, templates, _) =
            request(&app, "GET", "/api/admin/templates", &admin, Value::Null).await;
        let mut level = templates
            .as_array()
            .unwrap()
            .iter()
            .find(|level| level["competition"]["mode"] == "survival")
            .unwrap()
            .clone();
        level["width"] = 36.into();
        level["height"] = 30.into();
        level["players"] = count.into();
        level["max_steps"] = 60.into();
        level["ticks_per_second"] = 20.into();
        level["last_survivor"] = false.into();
        level["food"] = json!([]);
        level["competition"] = json!({
            "mode":mode,"length_advantage":true,"food_initial":20,"food_minimum":8,
            "food_maximum":25,"food_period":5,"energy":null,
            "respawn_delay":null,"food_goal":null
        });
        level["obstacles"] = json!([]);
        level["starter"] = "".into();
        level["starts"] = json!(
            (0..count)
                .map(|i| json!({"cell":{"x":2+(i%6)*6,"y":1+(i/6)*6},"direction":"right"}))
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
        let path = format!("{prefix}/draft");
        let timings =
            futures_util::future::join_all(tokens.iter().enumerate().map(|(index, token)| {
                let path = &path;
                let app = &app;
                async move {
                    let side = if index % 2 == 0 { "направо" } else { "налево" };
                    let code = match index % 4 {
                        0 => "если количество(еда) > 0\nесли еда[0].x > 0\nнаправо\nиначе если еда[0].x < 0\nналево\nконец\nконец\nвперед".to_owned(),
                        1 | 2 => format!("если клетка(0, 1) = стена\n{side}\nконец\nвперед"),
                        _ => "вперед".to_owned(),
                    };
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
                        assert!(food > 0);
                        assert!(rows.iter().all(|row| row["details"]["respawns"] == 0));
                        assert!(rows.iter().all(|row| !row["winner"].as_bool().unwrap() || row["details"]["alive"] == true));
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
        request(&app, "PUT", &endpoint, "", draft(0, "направо", true))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, response, _) =
        request(&app, "PUT", &endpoint, &first, draft(0, "вперед", true)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["ready"], true);
    assert_eq!(
        request(&app, "PUT", &endpoint, &first, draft(0, "налево", false))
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
        request(&app, "PUT", &endpoint, &first, draft(2, "вперед", true)),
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
    assert_eq!(frozen, [(Some("вперед".into()), Some(1)), (None, None)]);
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
    let code = "вперед # личный черновик";
    assert_eq!(
        request(
            &app,
            "PUT",
            &format!("{contest}/draft"),
            &player,
            draft(0, code, true)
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
            draft(0, "налево", true)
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
    let (_, second_round, _) = request(
        &reopened,
        "GET",
        &format!("{contest}/state"),
        &player,
        Value::Null,
    )
    .await;
    assert_eq!(second_round["event"]["phase"], "writing");
    assert!(second_round["event"]["deadline_ms"].is_number());
    assert_eq!(second_round["draft"]["source"], code);
    assert_eq!(second_round["draft"]["revision"], 1);
    assert_eq!(second_round["draft"]["ready"], true);
    assert_eq!(second_round["round"]["vision_size"], 7);
    let mut resubmit = draft(1, "направо", true);
    resubmit["ordinal"] = 1.into();
    let (status, response, _) = request(
        &reopened,
        "PUT",
        &format!("{contest}/draft"),
        &player,
        resubmit,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["ready"], true);
    assert_eq!(
        control(
            &reopened,
            &manage,
            &renewed,
            json!({"action":"stop","ordinal":1})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let original:String=conn.query_row("SELECT source FROM frozen_programs f JOIN contestants c ON c.id=f.contestant_id WHERE f.ordinal=0 AND c.name='Даша'",[],|row|row.get(0)).unwrap();
    let changed:String=conn.query_row("SELECT source FROM frozen_programs f JOIN contestants c ON c.id=f.contestant_id WHERE f.ordinal=1 AND c.name='Даша'",[],|row|row.get(0)).unwrap();
    assert_eq!(original, code);
    assert_eq!(changed, "направо");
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
            draft(0, "вперед", true)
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
            draft(0, "налево", true)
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
            draft(0, "опечатка", true)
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
            draft(0, "вперед", true)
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

#[tokio::test]
async fn first_submission_and_workbench_respect_features_of_later_maps() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = server(&dir.path().join("arena.sqlite3"), Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup_with_second(&app, &admin, true).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, player) = join(&app, &code, "Север").await;
    assert_eq!(join(&app, &code, "Юг").await.0, StatusCode::OK);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, work, _) = request(
        &app,
        "GET",
        &format!("{contest}/work"),
        &player,
        Value::Null,
    )
    .await;
    assert_eq!(work["vision_size"], 7);
    let unsupported = "если 1 = 1\nвперед\nконец";
    let (status, response, _) = request(
        &app,
        "PUT",
        &format!("{contest}/draft"),
        &player,
        draft(0, unsupported, true),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["ready"], false);
    assert!(response["error"].as_str().unwrap().contains("Условия"));
    let (status, valid, _) = request(
        &app,
        "PUT",
        &format!("{contest}/draft"),
        &player,
        draft(1, "вперед", true),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(valid["ready"], true);
}

#[tokio::test]
async fn simultaneous_deaths_in_classic_match_have_no_winner() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arena.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (_, templates, _) = request(&app, "GET", "/api/admin/templates", &admin, Value::Null).await;
    let mut level = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|level| level["competition"]["mode"] == "survival" && level["players"] == 2)
        .unwrap()
        .clone();
    level["starts"] = json!([{"cell":{"x":2,"y":5},"direction":"right"},{"cell":{"x":6,"y":5},"direction":"left"}]);
    level["length"] = 2.into();
    level["obstacles"] = json!([]);
    level["food"] = json!([]);
    level["competition"]["food_initial"] = 0.into();
    level["competition"]["food_minimum"] = 0.into();
    level["competition"]["food_maximum"] = 0.into();
    level["competition"]["length_advantage"] = false.into();
    level["ticks_per_second"] = 20.into();
    level["max_steps"] = 6.into();
    let (status, map, _) = request(&app, "POST", "/api/admin/levels", &admin, level).await;
    assert_eq!(status, StatusCode::CREATED, "{map}");
    let (status, game, _) = request(&app,"POST","/api/admin/competitions",&admin,json!({"title":"Столкновение","description":"","ready":true,"players":2,"rounds":[{"level_id":map["id"],"writing_seconds":10}]})).await;
    assert_eq!(status, StatusCode::CREATED, "{game}");
    let id = game["id"].as_i64().unwrap();
    let manage = format!("/api/admin/live/{id}");
    let endpoint = format!("/api/contest/{id}/draft");
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let code = game["code"].as_str().unwrap();
    let (_, _, a) = join(&app, code, "А").await;
    let (_, _, b) = join(&app, code, "Б").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    for token in [&a, &b] {
        let (_, accepted, _) =
            request(&app, "PUT", &endpoint, token, draft(0, "вперед", true)).await;
        assert_eq!(accepted["ready"], true);
    }
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let phase = || {
        conn.query_row("SELECT phase FROM live_events", [], |row| {
            row.get::<_, String>(0)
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
    for _ in 0..150 {
        if phase() == "results" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(phase(), "results");
    let (_, view, _) = request(&app, "GET", &manage, &admin, Value::Null).await;
    let rows = view["results"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["winner"] == false
        && row["details"]["alive"] == false
        && row["details"]["respawns"] == 0
        && row["place"] == 1));
    assert_eq!(rows[0]["tournament_points"], rows[1]["tournament_points"]);
    worker.abort();
}

#[tokio::test]
async fn participant_debug_sessions_are_private_and_stop_when_submissions_close() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = server(&dir.path().join("arena.sqlite3"), Some(PASSWORD));
    let admin = login(&app).await;
    let (manage, contest, code) = setup(&app, &admin).await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let (_, _, player) = join(&app, &code, "А").await;
    let (_, _, rival) = join(&app, &code, "Б").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    let (status, created, _) = request(
        &app,
        "POST",
        &format!("{contest}/practice/sessions"),
        &player,
        json!({"ordinal":0,"source":"секрет = 314\nвперед"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let session = format!(
        "/api/contest/practice/sessions/{}",
        created["id"].as_str().unwrap()
    );
    for (cookie, expected) in [
        ("", StatusCode::UNAUTHORIZED),
        (rival.as_str(), StatusCode::NOT_FOUND),
    ] {
        for (method, suffix) in [
            ("GET", ""),
            ("POST", "/code-step"),
            ("POST", "/step"),
            ("POST", "/restart"),
            ("DELETE", ""),
        ] {
            let (status, body, _) = request(
                &app,
                method,
                &format!("{session}{suffix}"),
                cookie,
                Value::Null,
            )
            .await;
            let expected = if method == "DELETE" && !cookie.is_empty() {
                StatusCode::NO_CONTENT
            } else {
                expected
            };
            assert_eq!(status, expected, "{method} {suffix}: {body}");
            assert!(body.get("decision").is_none());
        }
    }
    let (status, own, _) = request(
        &app,
        "POST",
        &format!("{session}/code-step"),
        &player,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["decision"]["typed_variables"]["секрет"]["value"], 314);
    assert_eq!(own["board"]["tick"], 0);
    let (_, official, _) = request(
        &app,
        "GET",
        &format!("{contest}/state"),
        &rival,
        Value::Null,
    )
    .await;
    assert!(!official.to_string().contains("секрет"));
    assert!(official["arena"].is_null());
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    for (method, suffix) in [
        ("GET", ""),
        ("POST", "/code-step"),
        ("POST", "/step"),
        ("POST", "/restart"),
    ] {
        assert_eq!(
            request(
                &app,
                method,
                &format!("{session}{suffix}"),
                &player,
                Value::Null
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
    }
    for _ in 0..2 {
        assert_eq!(
            request(&app, "DELETE", &session, &player, Value::Null)
                .await
                .0,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(
        request(&app, "GET", &session, &player, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn each_round_has_new_timer_and_accepts_revisions_without_rewriting_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arena.sqlite3");
    let (app, state) = server(&path, Some(PASSWORD));
    let admin = login(&app).await;
    let (_, templates, _) = request(&app, "GET", "/api/admin/templates", &admin, Value::Null).await;
    let mut definition = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|level| level["competition"]["mode"] == "survival" && level["players"] == 2)
        .unwrap()
        .clone();
    definition["max_steps"] = 2.into();
    definition["ticks_per_second"] = 20.into();
    let (status, level, _) = request(&app, "POST", "/api/admin/levels", &admin, definition).await;
    assert_eq!(status, StatusCode::CREATED);
    let rounds =
        [10, 20, 30].map(|seconds| json!({"level_id":level["id"],"writing_seconds":seconds}));
    let (status, event, _) = request(
        &app,
        "POST",
        "/api/admin/competitions",
        &admin,
        json!({"title":"Три раунда","description":"","ready":true,"players":2,"rounds":rounds}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{event}");
    let id = event["id"].as_i64().unwrap();
    let manage = format!("/api/admin/live/{id}");
    let contest = format!("/api/contest/{id}");
    let endpoint = format!("{contest}/draft");
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"open"})).await,
        StatusCode::NO_CONTENT
    );
    let code = event["code"].as_str().unwrap();
    let (_, _, a) = join(&app, code, "А").await;
    let (_, _, b) = join(&app, code, "Б").await;
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"start"})).await,
        StatusCode::NO_CONTENT
    );
    let old_a = "счёт = 1\nвперед";
    let old_b = "счёт = 2\nвперед";
    for (token, source) in [(&a, old_a), (&b, old_b)] {
        assert_eq!(
            request(&app, "PUT", &endpoint, token, draft(0, source, true))
                .await
                .1["ready"],
            true
        );
    }
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &a,
            draft(1, "несданный = 111\nвперед", false)
        )
        .await
        .1["ready"],
        false
    );
    let (_, practice, _) = request(
        &app,
        "POST",
        &format!("{contest}/practice/sessions"),
        &a,
        json!({"ordinal":0,"source":old_a}),
    )
    .await;
    let old_practice = format!(
        "/api/contest/practice/sessions/{}/code-step",
        practice["id"].as_str().unwrap()
    );
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    let worker = tokio::spawn(state.run_contests());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let phase = || {
        conn.query_row(
            "SELECT phase FROM live_events WHERE competition_id=?1",
            [id],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    };
    async fn wait_until(phase: &impl Fn() -> String, target: &str) {
        for _ in 0..150 {
            if phase() == target {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("wanted {target}, actual {}", phase());
    }
    wait_until(&phase, "countdown").await;
    conn.execute(
        "UPDATE live_events SET deadline_ms=1 WHERE competition_id=?1",
        [id],
    )
    .unwrap();
    wait_until(&phase, "results").await;
    let (_, first, _) = request(&app, "GET", &manage, &admin, Value::Null).await;
    let original_results = first["results"].clone();
    assert_eq!(original_results.as_array().unwrap().len(), 2);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"next","ordinal":0})).await,
        StatusCode::NO_CONTENT
    );
    for (token, source) in [(&a, old_a), (&b, old_b)] {
        let (_, round, _) =
            request(&app, "GET", &format!("{contest}/state"), token, Value::Null).await;
        assert_eq!(round["event"]["phase"], "writing");
        assert_eq!(round["event"]["ordinal"], 1);
        assert_eq!(round["round"]["seconds"], 20);
        let remaining =
            round["event"]["deadline_ms"].as_i64().unwrap() - round["server_ms"].as_i64().unwrap();
        assert!((19000..=20000).contains(&remaining));
        assert_eq!(round["draft"]["source"], source);
        assert_eq!(round["draft"]["revision"], 1);
        assert_eq!(round["draft"]["ready"], true);
    }
    assert_eq!(
        request(&app, "POST", &old_practice, &a, Value::Null)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(&app, "GET", &format!("{contest}/work"), &a, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let (status, _, _) = request(
        &app,
        "POST",
        &format!("{contest}/practice/check"),
        &a,
        json!({"ordinal":1,"source":"вперед"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let new_a = "счёт = 3\nнаправо";
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &a,
            json!({"ordinal":1,"revision":1,"source":new_a,"submit":true})
        )
        .await
        .1["ready"],
        true
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &b,
            json!({"ordinal":1,"revision":1,"source":"опечатка","submit":true})
        )
        .await
        .1["ready"],
        false
    );
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &a,
            json!({"ordinal":1,"revision":2,"source":"несданный = 4\nвперед","submit":false})
        )
        .await
        .1["ready"],
        false
    );
    // Race against an elapsed server deadline, not the timer shown in the browser.
    conn.execute(
        "UPDATE live_events SET deadline_ms=1 WHERE competition_id=?1",
        [id],
    )
    .unwrap();
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &a,
            json!({"ordinal":1,"revision":3,"source":"налево","submit":true})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    wait_until(&phase, "countdown").await;
    conn.execute(
        "UPDATE live_events SET deadline_ms=1 WHERE competition_id=?1",
        [id],
    )
    .unwrap();
    wait_until(&phase, "results").await;
    let frozen = |ordinal: i64, name: &str| {
        conn.query_row("SELECT f.source FROM frozen_programs f JOIN contestants c ON c.id=f.contestant_id WHERE f.competition_id=?1 AND f.ordinal=?2 AND c.name=?3",rusqlite::params![id,ordinal,name],|row|row.get::<_,String>(0)).unwrap()
    };
    assert_eq!(frozen(0, "А"), old_a);
    assert_eq!(frozen(0, "Б"), old_b);
    assert_eq!(frozen(1, "А"), new_a);
    assert_eq!(frozen(1, "Б"), old_b);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"next","ordinal":1})).await,
        StatusCode::NO_CONTENT
    );
    let (_, third, _) = request(&app, "GET", &format!("{contest}/state"), &a, Value::Null).await;
    assert_eq!(third["event"]["ordinal"], 2);
    assert_eq!(third["event"]["phase"], "writing");
    assert_eq!(third["round"]["seconds"], 30);
    assert_eq!(third["draft"]["source"], new_a);
    assert_eq!(third["draft"]["revision"], 2);
    assert_eq!(third["draft"]["ready"], true);
    assert_eq!(
        request(
            &app,
            "PUT",
            &endpoint,
            &a,
            json!({"ordinal":1,"revision":2,"source":"вперед","submit":true})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    // Third round without new submissions carries the last accepted versions.
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"stop","ordinal":2})).await,
        StatusCode::NO_CONTENT
    );
    wait_until(&phase, "countdown").await;
    conn.execute(
        "UPDATE live_events SET deadline_ms=1 WHERE competition_id=?1",
        [id],
    )
    .unwrap();
    wait_until(&phase, "results").await;
    assert_eq!(frozen(2, "А"), new_a);
    assert_eq!(frozen(2, "Б"), old_b);
    assert_eq!(
        control(&app, &manage, &admin, json!({"action":"next","ordinal":2})).await,
        StatusCode::NO_CONTENT
    );
    let (_, history, _) = request(
        &app,
        "GET",
        &format!("/api/admin/history/{id}"),
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(history["rounds"][0]["results"], original_results);
    worker.abort();
}
