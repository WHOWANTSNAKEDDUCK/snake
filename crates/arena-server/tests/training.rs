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
async fn debug_snapshot_matches_pre_move_and_practice_uses_real_opponents() {
    let app = app();
    let (ok, level) = request(&app, "GET", "/levels/lab", None).await;
    assert_eq!(ok, StatusCode::OK, "{level}");
    let view = &level["observation"];
    assert_eq!(view["size"], 11);
    assert_eq!(view["length"], 3);
    assert_eq!(view["own_body"].as_array().unwrap().len(), 2);
    assert!(
        level["board"]["snakes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|snake| snake["segments"].as_array().unwrap().len() == 3)
    );
    assert_eq!(view["cells"][5][5], "своя_голова");
    assert_eq!(view["cells"][4][5], "тело_свое");
    assert_eq!(view["food"].as_array().unwrap().len(), 3);
    assert_eq!(view["opponents"].as_array().unwrap().len(), 2);
    assert_eq!(level["board"]["snakes"].as_array().unwrap().len(), 3);
    let id = start(&app, "lab", "плодов = количество(еда)\nнаправо").await;
    let (_, initial) = request(&app, "GET", &id, None).await;
    assert!(initial["decision"].is_null());
    let (_, next) = request(&app, "POST", &format!("{id}/step"), None).await;
    assert_eq!(next["decision"]["observation"], *view);
    assert_eq!(next["decision"]["variables"]["плодов"], "3");
    assert_eq!(next["decision"]["movement"], "направо");
    assert_eq!(next["decision"]["line"], 2);
    assert_eq!(next["observation"]["direction"], "down");
    assert_eq!(next["observation"]["origin"], json!({"x":2,"y":3}));
    assert_eq!(next["observation"]["tick"], 1);
    let (_, again) = request(&app, "POST", &format!("{id}/restart"), Some("вперед")).await;
    assert!(again["decision"].is_null());
    assert_eq!(again["observation"], *view);

    let solution = level["solution"].as_str().unwrap();
    let id = start(&app, "lab", solution).await;
    let mut result = Value::Null;
    for _ in 0..40 {
        result = request(&app, "POST", &format!("{id}/step"), None).await.1;
        assert_eq!(
            result["board"]["food"].as_array().unwrap().len(),
            3,
            "lab must replenish food"
        );
        if result["finished"] == true {
            break;
        }
    }
    assert_eq!(result["finished"], true, "{result}");
    assert_eq!(result["success"], true, "lab example must win: {result}");
    assert!(result["board"]["snakes"][0]["food_eaten"].as_u64().unwrap() >= 3);
    for snake in result["board"]["snakes"].as_array().unwrap() {
        assert_eq!(snake["respawns"], 0);
        if snake["alive"] == false {
            assert_eq!(snake["segments"], json!([]));
        }
    }
}

#[tokio::test]
async fn rejects_legacy_syntax_and_enforces_body_limit() {
    let app = app();
    for code in [
        "# заметка\n вправо",
        "повторять всегда\nвперед\nконец",
        "если справа ближайшая еда\nналево\nконец",
    ] {
        let (status, body) = request(&app, "POST", "/levels/food/check", Some(code)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{code}");
        assert!(body["diagnostic"]["line"].as_u64().unwrap() >= 1);
        assert!(body["diagnostic"]["column"].as_u64().unwrap() >= 1);
    }
    let (status, _) = request(
        &app,
        "POST",
        "/levels/first/check",
        Some(&" ".repeat(110 * 1024)),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let id = start(&app, "first", "").await;
    for tick in 1..=4 {
        let (_, v) = request(&app, "POST", &format!("{id}/step"), None).await;
        assert_eq!(v["board"]["tick"], tick);
        assert!(v["diagnostic"].is_null());
        assert_eq!(v["decision"]["movement"], "вперед");
        assert!(v["decision"]["line"].is_null());
    }
}

#[tokio::test]
async fn sessions_are_independent_and_restart_uses_new_source() {
    let app = app();
    let a = start(&app, "first", "вперед").await;
    let b = start(&app, "first", "направо").await;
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
    let (_, restarted) = request(&app, "POST", &format!("{a}/restart"), Some("направо")).await;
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
async fn staircase_needs_turns_and_food_hunt_needs_apples() {
    let app = app();
    let id = start(&app, "repeat-route", "вперед").await;
    let (_, first) = request(&app, "POST", &format!("{id}/step"), None).await;
    assert_eq!(first["finished"], false);
    let (_, second) = request(&app, "POST", &format!("{id}/step"), None).await;
    assert_eq!(second["finished"], true);
    assert_eq!(second["success"], false);
    assert!(second["collision"].is_string());
    let id = start(&app, "food-hunt", "налево").await;
    let mut result = Value::Null;
    for _ in 0..8 {
        result = request(&app, "POST", &format!("{id}/step"), None).await.1;
        if result["finished"] == true {
            break;
        }
    }
    assert_eq!(result["success"], false);
    assert!(result["board"]["snakes"][0]["food_eaten"].as_u64().unwrap() < 4);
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
        "starter":"вперед", "writing_seconds":120, "width":10, "height":7, "players":2,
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
        ("POST", "/check", Some("вперед")),
        ("POST", "/sessions", Some("вперед")),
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
    assert_eq!(detail["starter"], "вперед");
    assert_eq!(detail["board"]["snakes"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn every_reference_example_runs_and_runtime_failure_has_no_decision() {
    let app = app();
    for id in ["first", "route", "food", "lab"] {
        let (_, v) = request(&app, "GET", &format!("/levels/{id}"), None).await;
        for cmd in v["commands"].as_array().unwrap() {
            let snippet = cmd["example"].as_str().unwrap();
            let src = if cmd["fragment"] == true {
                format!("значение = {snippet}")
            } else {
                snippet.to_owned()
            };
            let sid = start(&app, id, &src).await;
            let (_, step) = request(&app, "POST", &format!("{sid}/step"), None).await;
            assert!(
                step["diagnostic"].is_null(),
                "{id}: {snippet}: {}",
                step["diagnostic"]
            );
            request(&app, "DELETE", &sid, None).await;
        }
    }
    let sid = start(&app, "first", "число = 1 / 0").await;
    let (_, failed) = request(&app, "POST", &format!("{sid}/step"), None).await;
    assert_eq!(failed["diagnostic"]["kind"], "runtime");
    assert_eq!(failed["diagnostic"]["line"], 1);
    assert!(failed["decision"]["movement"].is_null());
}

#[tokio::test]
async fn code_steps_freeze_arena_until_move_and_match_full_tick() {
    let app = app();
    let source = "число = 9007199254740993\nплоды = еда\nесли количество(плоды) > 0\n    число = число + 1\nконец\nнаправо";
    let session = start(&app, "lab", source).await;
    let full = start(&app, "lab", source).await;
    let (_, initial) = request(&app, "GET", &session, None).await;
    let (_, first) = request(&app, "POST", &format!("{session}/code-step"), None).await;
    assert_eq!(first["board"], initial["board"]);
    assert_eq!(first["decision"]["line"], 1);
    assert_eq!(first["decision"]["instruction"], 1);
    assert_eq!(first["decision"]["complete"], false);
    assert!(first["decision"]["movement"].is_null());
    assert_eq!(
        first["decision"]["typed_variables"]["число"],
        json!({"kind":"number","value":"9007199254740993"})
    );
    let (_, second) = request(&app, "POST", &format!("{session}/code-step"), None).await;
    assert_eq!(second["board"], initial["board"]);
    let fruit = &second["decision"]["typed_variables"]["плоды"];
    assert_eq!(fruit["kind"], "array");
    assert_eq!(fruit["value"].as_array().unwrap().len(), 3);
    assert_eq!(fruit["truncated"], false);
    let (_, condition) = request(&app, "POST", &format!("{session}/code-step"), None).await;
    assert_eq!(condition["decision"]["condition"], true);
    assert_eq!(condition["decision"]["condition_line"], 3);
    assert_eq!(condition["board"], initial["board"]);
    let (_, completed) = request(&app, "POST", &format!("{session}/step"), None).await;
    let (_, ordinary) = request(&app, "POST", &format!("{full}/step"), None).await;
    assert_eq!(completed["board"], ordinary["board"]);
    assert_eq!(completed["decision"], ordinary["decision"]);
    assert_eq!(completed["board"]["tick"], 1);
    assert_eq!(completed["decision"]["complete"], true);
    assert_eq!(completed["decision"]["movement"], "направо");
    assert_eq!(completed["decision"]["observation"], initial["observation"]);
    assert_eq!(completed["decision"]["observation"]["length"], 3);
    let (_, new_tick) = request(&app, "POST", &format!("{session}/code-step"), None).await;
    assert_eq!(new_tick["decision"]["instruction"], 1);
    assert_eq!(new_tick["board"], completed["board"]);
    assert!(
        new_tick["decision"]["typed_variables"]
            .get("плоды")
            .is_none()
    );
    let (_, reset) = request(&app, "POST", &format!("{session}/restart"), Some("а = 1")).await;
    assert!(reset["decision"].is_null());
    assert_eq!(reset["board"]["tick"], 0);
    let mut next = Value::Null;
    for _ in 0..3 {
        next = request(&app, "POST", &format!("{session}/code-step"), None)
            .await
            .1;
        if next["decision"]["complete"] == true {
            break;
        }
    }
    assert_eq!(next["board"]["tick"], 1);
    assert_eq!(next["decision"]["default_forward"], true);
    assert_eq!(next["decision"]["movement"], "вперед");
}

#[tokio::test]
async fn debug_runtime_error_commits_exactly_one_tick() {
    let app = app();
    let session = start(
        &app,
        "lab",
        "число = 1\nноль = 0\nчисло = число / ноль\nвперед",
    )
    .await;
    for _ in 0..2 {
        let (status, paused) = request(&app, "POST", &format!("{session}/code-step"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(paused["board"]["tick"], 0);
        assert_eq!(paused["decision"]["complete"], false);
    }
    let (status, failed) = request(&app, "POST", &format!("{session}/code-step"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(failed["decision"]["complete"], true);
    assert_eq!(failed["diagnostic"]["line"], 3);
    assert!(failed["decision"]["movement"].is_null());
    assert_eq!(failed["board"]["tick"], 1);
    assert_eq!(failed["board"]["snakes"][0]["alive"], false);
    assert_eq!(failed["finished"], false);
    assert_eq!(
        request(&app, "POST", &format!("{session}/code-step"), None)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (_, unchanged) = request(&app, "GET", &session, None).await;
    assert_eq!(unchanged["board"], failed["board"]);
    let (_, next) = request(&app, "POST", &format!("{session}/step"), None).await;
    assert_eq!(next["board"]["tick"], 2);
    assert_eq!(next["diagnostic"], failed["diagnostic"]);
    assert_eq!(next["decision"], failed["decision"]);
}

#[tokio::test]
async fn code_check_reports_facts_without_strategy_or_rewrite_advice() {
    let app = app();
    let long = format!("сумма = 1{}", " + 1".repeat(90));
    for (source, line, column, message) in [
        (
            "# комментарий\n  вправо",
            2,
            3,
            "Неизвестная команда «вправо».",
        ),
        (
            "а = еда = еда",
            1,
            9,
            "Сравнение массивов целиком не поддерживается.",
        ),
        (&long, 1, 325, "В строке больше 160 элементов синтаксиса."),
    ] {
        let (status, result) = request(&app, "POST", "/levels/lab/check", Some(source)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let diagnostic = &result["diagnostic"];
        assert_eq!(diagnostic["line"], line);
        // Позиция ошибки — фактический символ в строке, а не позиция в байтах UTF-8.
        assert_eq!(diagnostic["column"], column);
        assert_eq!(diagnostic["message"], message);
    }
    // Синтаксически допустимая, но ошибочная во время исполнения программа
    // не вызывает непрошенных советов от статической проверки.
    let (status, result) = request(&app, "POST", "/levels/lab/check", Some("а = 1 / 0")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result, json!({"valid":true}));
}

#[tokio::test]
async fn tutorial_curriculum_has_checked_questions_and_executable_non_solution_examples() {
    // The browser reads this same data. The JSON-compatible TS export avoids a duplicate
    // example fixture; validate every example using the real per-lesson language flags.
    let content = include_str!("../../../web/src/trainingLessons.ts");
    let payload = content
        .split_once("export const trainingLessons: Record<string, LessonTutorial> = ")
        .expect("tutorial export")
        .1
        .trim()
        .trim_end_matches(';');
    let curriculum: Value = serde_json::from_str(payload).expect("JSON-compatible tutorial data");
    let app = app();
    let (_, catalog) = request(&app, "GET", "/levels", None).await;
    let mut ids: Vec<&str> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|level| level["id"].as_str().unwrap())
        .collect();
    ids.push("lab");
    assert_eq!(curriculum.as_object().unwrap().len(), ids.len());
    for id in ids {
        let lesson = &curriculum[id];
        assert!(!lesson["title"].as_str().unwrap().trim().is_empty(), "{id}");
        assert!(!lesson["goal"].as_str().unwrap().trim().is_empty(), "{id}");
        assert!(
            (2..=3).contains(&lesson["steps"].as_array().unwrap().len()),
            "{id}"
        );
        for step in lesson["steps"].as_array().unwrap() {
            assert!(!step["title"].as_str().unwrap().trim().is_empty());
            assert!(!step["text"].as_str().unwrap().trim().is_empty());
        }
        let checks = lesson["checks"].as_array().unwrap();
        assert!((1..=2).contains(&checks.len()), "{id}");
        for check in checks {
            assert!(!check["question"].as_str().unwrap().trim().is_empty());
            let options = check["options"].as_array().unwrap();
            let explanations = check["explanations"].as_array().unwrap();
            let correct = check["correct"].as_u64().unwrap() as usize;
            assert!(options.len() >= 2 && correct < options.len());
            assert_eq!(options.len(), explanations.len());
            for explanation in explanations {
                assert!(!explanation.as_str().unwrap().trim().is_empty());
            }
        }
        let source = lesson["example"]["source"].as_str().unwrap();
        let (_, detail) = request(&app, "GET", &format!("/levels/{id}"), None).await;
        assert_eq!(detail["starter"], "");
        if id != "first" {
            assert_ne!(
                detail["solution"].as_str(),
                Some(source),
                "{id}: not a solution"
            );
        }
        let (status, checked) =
            request(&app, "POST", &format!("/levels/{id}/check"), Some(source)).await;
        assert_eq!(status, StatusCode::OK, "{id}: {checked}");
        let session = start(&app, id, source).await;
        let (status, view) = request(&app, "POST", &format!("{session}/step"), None).await;
        assert_eq!(status, StatusCode::OK, "{id}");
        assert_eq!(view["board"]["tick"], 1, "{id}");
        assert!(view["diagnostic"].is_null(), "{id}: {}", view["diagnostic"]);
        let vars = &view["decision"]["typed_variables"];
        match id {
            "route" => {
                assert_eq!(vars["расстояние"]["value"], 6);
                assert_eq!(vars["остаток"]["value"], 2);
                assert_eq!(vars["число"]["value"], 6);
            }
            "maze" => {
                assert_eq!(vars["центр"]["value"], "своя_голова");
                assert_eq!(vars["скрытая"]["value"], "невидимо");
                assert_eq!(vars["видна"]["value"], false);
            }
            "food-hunt" => assert_eq!(vars["сумма"]["value"], 10),
            "lab" => assert_eq!(vars["число_соперников"]["value"], 2),
            _ => {}
        }
        request(&app, "DELETE", &session, None).await;
    }
    let array_example = curriculum["food-hunt"]["example"]["source"]
        .as_str()
        .unwrap();
    // The maze has no apples. The exact same tutorial snippet handles that snapshot.
    let session = start(&app, "maze", array_example).await;
    let (_, view) = request(&app, "POST", &format!("{session}/step"), None).await;
    assert!(view["diagnostic"].is_null());
    let vars = &view["decision"]["typed_variables"];
    assert_eq!(vars["сумма"]["value"], 0);
    assert!(vars.get("первый").is_none());
    assert!(vars.get("первое_расстояние").is_none());
}

#[tokio::test]
async fn concurrent_steps_and_invalid_restart_do_not_corrupt_debug_cursor() {
    let app = app();
    let session = start(&app, "lab", "а = 1\nб = а + 1\nвперед").await;
    let endpoint = format!("{session}/code-step");
    let (a, b) = tokio::join!(
        request(&app, "POST", &endpoint, None),
        request(&app, "POST", &endpoint, None)
    );
    assert_eq!(a.0, StatusCode::OK);
    assert_eq!(b.0, StatusCode::OK);
    let mut frames = [a.1, b.1];
    frames.sort_by_key(|frame| frame["decision"]["instruction"].as_u64().unwrap());
    assert_eq!(frames[0]["decision"]["instruction"], 1);
    assert_eq!(frames[1]["decision"]["instruction"], 2);
    assert_eq!(frames[0]["board"], frames[1]["board"]);
    assert_eq!(frames[1]["board"]["tick"], 0);
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("{session}/restart"),
            Some("незнакомая_команда")
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (_, current) = request(&app, "GET", &session, None).await;
    assert_eq!(current["decision"], frames[1]["decision"]);
    let (_, finished) = request(&app, "POST", &endpoint, None).await;
    assert_eq!(finished["board"]["tick"], 1);
    assert_eq!(finished["decision"]["movement"], "вперед");
}
