//! Архив соревнований, результаты раундов, сохранённые решения и экспорт CSV.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::header,
    response::IntoResponse,
    routing::get,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::{AdminStore, Error, LevelDraft, Result, db, matches};

pub(super) fn routes() -> Router<Arc<AdminStore>> {
    Router::new()
        .route("/history", get(list))
        .route("/history/{id}", get(detail))
        .route("/history/{id}/csv", get(csv))
        .route("/history/{id}/rounds/{ordinal}/source/{who}", get(source))
}

async fn list(State(state): State<Arc<AdminStore>>) -> Result<Json<Vec<Value>>> {
    state
        .database(|conn| {
            let mut statement = conn.prepare(
                "SELECT c.id,c.title,c.status,c.created_ms,c.finished_ms,
            (SELECT COUNT(*) FROM rounds r WHERE r.competition_id=c.id)
            FROM competitions c LEFT JOIN live_events e ON e.competition_id=c.id
            WHERE e.phase='finished' OR c.status='archived'
            ORDER BY COALESCE(c.finished_ms,c.created_ms) DESC,c.id DESC",
            )?;
            let rows=statement.query_map([],|row|Ok(json!({
            "id":row.get::<_,i64>(0)?,"title":row.get::<_,String>(1)?,
            "status":if row.get::<_,String>(2)?=="archived"{"archived"}else{"finished"},
            "created_ms":row.get::<_,Option<i64>>(3)?,"finished_ms":row.get::<_,Option<i64>>(4)?,
            "round_count":row.get::<_,i64>(5)?
        })))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
        .map(Json)
}

fn completed(conn: &Connection, id: i64) -> Result<()> {
    let visible=conn.query_row("SELECT EXISTS(SELECT 1 FROM competitions c LEFT JOIN live_events e ON e.competition_id=c.id
        WHERE c.id=?1 AND (e.phase='finished' OR c.status='archived'))",[id],|row|row.get::<_,bool>(0))?;
    if visible {
        Ok(())
    } else {
        Err(Error::missing(
            "Завершённое или архивное соревнование не найдено.",
        ))
    }
}

fn read(conn: &Connection, id: i64) -> Result<Value> {
    completed(conn, id)?;
    let (title, description) = conn.query_row(
        "SELECT title,description FROM competitions WHERE id=?1",
        [id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?;
    let mut statement = conn.prepare(
        "SELECT ordinal,level_snapshot FROM rounds WHERE competition_id=?1 ORDER BY ordinal",
    )?;
    let mut rounds = Vec::new();
    for row in statement.query_map([id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })? {
        let (ordinal, definition) = row?;
        let level: LevelDraft = serde_json::from_str(&definition)?;
        let results = matches::rows_at(conn, id, ordinal)?;
        let attempted: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM frozen_programs WHERE competition_id=?1 AND ordinal=?2)
             OR EXISTS(SELECT 1 FROM live_events WHERE competition_id=?1 AND ordinal>=?2)",
            params![id, ordinal],
            |row| row.get(0),
        )?;
        let programs = {
            let mut query = conn.prepare(
                "SELECT c.id,c.name,f.status,f.error IS NOT NULL,f.source IS NOT NULL
                FROM frozen_programs f JOIN contestants c ON c.id=f.contestant_id
                WHERE f.competition_id=?1 AND f.ordinal=?2 ORDER BY c.id",
            )?;
            query.query_map(params![id,ordinal],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,
                "status":r.get::<_,String>(2)?,"has_error":r.get::<_,bool>(3)?,"has_source":r.get::<_,bool>(4)?})))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        rounds.push(json!({"ordinal":ordinal,"title":level.title,"attempted":attempted,"results":results,"programs":programs}));
    }
    let totals = if let Ok(event) = db::event(conn, id) {
        matches::totals(conn, &event)?
    } else {
        Vec::new()
    };
    let mut statement =
        conn.prepare("SELECT name,excluded FROM contestants WHERE competition_id=?1 ORDER BY id")?;
    let participants = statement
        .query_map([id], |row| {
            Ok(json!({"name":row.get::<_,String>(0)?,"excluded":row.get::<_,bool>(1)?}))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(
        json!({"title":title,"description":description,"rounds":rounds,"totals":totals,"participants":participants}),
    )
}

async fn detail(State(state): State<Arc<AdminStore>>, Path(id): Path<i64>) -> Result<Json<Value>> {
    state.database(move |conn| read(conn, id)).await.map(Json)
}

async fn source(
    State(state): State<Arc<AdminStore>>,
    Path((id, ordinal, who)): Path<(i64, i64, i64)>,
) -> Result<Json<Value>> {
    state.database(move|conn|{
        completed(conn,id)?;
        conn.query_row("SELECT f.source,f.revision,f.error,f.status,c.name FROM frozen_programs f JOIN contestants c ON f.contestant_id=c.id
            WHERE f.competition_id=?1 AND f.ordinal=?2 AND f.contestant_id=?3",params![id,ordinal,who],|r|Ok(json!({
            "source":r.get::<_,Option<String>>(0)?,"revision":r.get::<_,Option<i64>>(1)?,"error":r.get::<_,Option<String>>(2)?,
            "status":r.get::<_,String>(3)?,"name":r.get::<_,String>(4)?
        }))).optional()?.ok_or_else(||Error::missing("Зафиксированная версия не найдена."))
    }).await.map(Json)
}

// Экранирует поля CSV и защищает экспорт от интерпретации пользовательского текста как формул.
fn record(output: &mut String, fields: impl IntoIterator<Item = String>) {
    for (index, field) in fields.into_iter().enumerate() {
        if index > 0 {
            output.push(';');
        }
        output.push('"');
        let first = field
            .trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}')
            .chars()
            .next();
        if field.starts_with(['\t', '\r', '\n'])
            || matches!(
                first,
                Some('=' | '+' | '-' | '@' | '＝' | '＋' | '－' | '＠')
            )
        {
            output.push('\'');
        }
        for ch in field.chars() {
            if ch == '"' {
                output.push('"');
            }
            output.push(ch);
        }
        output.push('"');
    }
    output.push_str("\r\n");
}

async fn csv(
    State(state): State<Arc<AdminStore>>,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse> {
    let output = state
        .database(move |conn| {
            let value = read(conn, id)?;
            let mut output = String::from("\u{feff}");
            record(
                &mut output,
                [
                    "Соревнование",
                    "Раздел",
                    "Раунд",
                    "Уровень",
                    "Участник",
                    "Место",
                    "Очки или баллы",
                    "Длина",
                    "Еда",
                    "Шаги",
                    "Причина",
                    "Статус алгоритма",
                ]
                .map(String::from),
            );
            let title = value["title"].as_str().unwrap_or_default();
            let cell = |value: &Value| {
                value.as_str().map_or_else(
                    || {
                        if value.is_null() {
                            String::new()
                        } else {
                            value.to_string()
                        }
                    },
                    str::to_owned,
                )
            };
            for round in value["rounds"].as_array().into_iter().flatten() {
                let ordinal = (round["ordinal"].as_i64().unwrap_or_default() + 1).to_string();
                let name = cell(&round["title"]);
                for result in round["results"].as_array().into_iter().flatten() {
                    let algorithm = if result["algorithm_error"] == true {
                        "Ошибка или отсутствует"
                    } else {
                        "Исполнен"
                    };
                    record(
                        &mut output,
                        [
                            title.into(),
                            "Раунд".into(),
                            ordinal.clone(),
                            name.clone(),
                            cell(&result["name"]),
                            cell(&result["place"]),
                            cell(&result["score"]),
                            cell(&result["length"]),
                            cell(&result["food"]),
                            cell(&result["steps"]),
                            cell(&result["reason"]),
                            algorithm.into(),
                        ],
                    );
                }
                if round["attempted"] == true
                    && round["results"].as_array().is_some_and(Vec::is_empty)
                {
                    record(
                        &mut output,
                        [
                            title.into(),
                            "Раунд".into(),
                            ordinal,
                            name,
                            String::new(),
                            String::new(),
                            String::new(),
                            String::new(),
                            String::new(),
                            String::new(),
                            "Нет начисленных результатов".into(),
                            String::new(),
                        ],
                    );
                }
            }
            for total in value["totals"].as_array().into_iter().flatten() {
                record(
                    &mut output,
                    [
                        title.into(),
                        "Общий зачёт".into(),
                        String::new(),
                        String::new(),
                        cell(&total["name"]),
                        cell(&total["place"]),
                        cell(&total["points"]),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                );
            }
            Ok(output)
        })
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=arena-{id}.csv"),
            ),
        ],
        output,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_escapes_formulas_quotes_line_breaks_and_separators() {
        let mut output = String::new();
        record(
            &mut output,
            [
                " =1+1",
                "\t123",
                "-1",
                "＠команда",
                "Алёна; \"А\"\nВторая строка",
            ]
            .map(String::from),
        );
        assert_eq!(
            output,
            "\"' =1+1\";\"'\t123\";\"'-1\";\"'＠команда\";\"Алёна; \"\"А\"\"\nВторая строка\"\r\n"
        );
    }
}
