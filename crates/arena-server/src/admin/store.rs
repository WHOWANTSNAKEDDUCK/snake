use std::{path::Path, sync::Mutex, time::Duration};

use argon2::{Argon2, PasswordHasher};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Error, Result, levels::LevelDraft};

pub(super) fn open(
    path: Option<&Path>,
    initial_password: Option<&str>,
) -> Result<Mutex<Connection>> {
    let mut db = if let Some(path) = path {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(Error::internal)?;
        }
        Connection::open(path)?
    } else {
        Connection::open_in_memory()?
    };
    db.busy_timeout(Duration::from_secs(3))?;
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => {
            tx.execute_batch(include_str!("001.sql"))?;
            tx.pragma_update(None, "user_version", 1)?;
        }
        1 => {}
        _ => return Err(Error::invalid("Версия базы новее версии сервера.")),
    }
    if let Some(password) = initial_password
        && password_hash(&tx)?.is_none()
    {
        if password.chars().count() < 12 || password.len() > 256 {
            return Err(Error::invalid(
                "Пароль администратора должен содержать минимум 12 символов и не более 256 байт.",
            ));
        }
        let hash = Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(Error::internal)?;
        tx.execute(
            "INSERT INTO administrator (id, password_hash) VALUES (1, ?1)",
            [hash.to_string()],
        )?;
    }
    tx.commit()?;
    Ok(Mutex::new(db))
}

pub(super) fn password_hash(db: &Connection) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT password_hash FROM administrator WHERE id=1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

#[derive(Serialize)]
pub(super) struct SavedLevel {
    id: i64,
    #[serde(flatten)]
    definition: LevelDraft,
}

pub(super) fn list_levels(db: &Connection) -> Result<Vec<SavedLevel>> {
    let mut statement = db.prepare("SELECT id, definition FROM levels ORDER BY id DESC")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
    rows.map(|row| {
        let (id, json) = row?;
        Ok(SavedLevel {
            id,
            definition: serde_json::from_str(&json)?,
        })
    })
    .collect()
}

pub(super) fn get_level(db: &Connection, id: i64) -> Result<SavedLevel> {
    let json: String = db
        .query_row("SELECT definition FROM levels WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::missing("Уровень не найден."))?;
    Ok(SavedLevel {
        id,
        definition: serde_json::from_str(&json)?,
    })
}

pub(super) fn save_level(
    db: &Connection,
    id: Option<i64>,
    definition: LevelDraft,
) -> Result<SavedLevel> {
    definition.config().map_err(Error::invalid)?;
    let json = serde_json::to_string(&definition)?;
    let id = if let Some(id) = id {
        if db.execute(
            "UPDATE levels SET definition=?1 WHERE id=?2",
            params![json, id],
        )? == 0
        {
            return Err(Error::missing("Уровень не найден."));
        }
        id
    } else {
        db.execute("INSERT INTO levels (definition) VALUES (?1)", [json])?;
        db.last_insert_rowid()
    };
    Ok(SavedLevel { id, definition })
}

pub(super) fn delete_level(db: &mut Connection, id: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM rounds WHERE level_id=?1)",
        [id],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::conflict(
            "Уровень используется в соревновании и не может быть удалён.",
        ));
    }
    if tx.execute("DELETE FROM levels WHERE id=?1", [id])? == 0 {
        return Err(Error::missing("Уровень не найден."));
    }
    tx.commit()?;
    Ok(())
}

#[derive(Clone, Deserialize)]
pub(super) struct RoundInput {
    level_id: i64,
    writing_seconds: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompetitionInput {
    title: String,
    description: String,
    players: usize,
    ready: bool,
    rounds: Vec<RoundInput>,
}

#[derive(Serialize)]
struct Round {
    level_id: i64,
    writing_seconds: u32,
    title: String,
}

#[derive(Serialize)]
pub(super) struct Competition {
    id: i64,
    code: String,
    title: String,
    description: String,
    players: usize,
    status: String,
    rounds: Vec<Round>,
}

fn read_competition(row: &rusqlite::Row<'_>) -> rusqlite::Result<Competition> {
    Ok(Competition {
        id: row.get(0)?,
        code: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        players: usize::from(row.get::<_, u8>(4)?),
        status: row.get(5)?,
        rounds: Vec::new(),
    })
}

fn load_rounds(db: &Connection, mut competition: Competition) -> Result<Competition> {
    let mut statement = db.prepare("SELECT level_id, writing_seconds, level_snapshot FROM rounds WHERE competition_id=?1 ORDER BY ordinal")?;
    let rows = statement.query_map([competition.id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?))
    })?;
    for row in rows {
        let (level_id, writing_seconds, json) = row?;
        let level: LevelDraft = serde_json::from_str(&json)?;
        competition.rounds.push(Round {
            level_id,
            writing_seconds,
            title: level.title,
        });
    }
    Ok(competition)
}

pub(super) fn list_competitions(db: &Connection) -> Result<Vec<Competition>> {
    let mut statement = db.prepare(
        "SELECT id, code, title, description, players, status FROM competitions ORDER BY id DESC",
    )?;
    statement
        .query_map([], read_competition)?
        .map(|row| load_rounds(db, row?))
        .collect()
}

fn get_competition(db: &Connection, id: i64) -> Result<Competition> {
    let competition = db
        .query_row(
            "SELECT id, code, title, description, players, status FROM competitions WHERE id=?1",
            [id],
            read_competition,
        )
        .optional()?
        .ok_or_else(|| Error::missing("Соревнование не найдено."))?;
    load_rounds(db, competition)
}

fn insert_competition(
    db: &Connection,
    title: &str,
    description: &str,
    players: usize,
    status: &str,
) -> Result<i64> {
    for _ in 0..8 {
        let code = Uuid::new_v4().simple().to_string()[..10].to_ascii_uppercase();
        if db.execute("INSERT INTO competitions (code, title, description, players, status) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(code) DO NOTHING",
            params![code, title, description, players as u8, status])? == 1
        { return Ok(db.last_insert_rowid()); }
    }
    Err(Error::conflict("Не удалось выделить код. Повтори попытку."))
}

pub(super) fn save_competition(
    db: &mut Connection,
    id: Option<i64>,
    data: CompetitionInput,
) -> Result<Competition> {
    let title = data.title.trim();
    if !(1..=80).contains(&title.chars().count())
        || data.description.chars().count() > 3000
        || !(1..=8).contains(&data.players)
        || data.rounds.len() > 20
    {
        return Err(Error::invalid(
            "Проверь название (до 80 символов), описание (до 3000), число участников (1–8) и число раундов (до 20).",
        ));
    }
    if data.ready && data.rounds.is_empty() {
        return Err(Error::invalid(
            "Для готового соревнования нужен хотя бы один раунд.",
        ));
    }
    let status = if data.ready { "ready" } else { "draft" };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = if let Some(id) = id {
        if get_competition(&tx, id)?.status == "archived" {
            return Err(Error::conflict(
                "Архивное соревнование можно только скопировать.",
            ));
        }
        tx.execute(
            "UPDATE competitions SET title=?1, description=?2, players=?3, status=?4 WHERE id=?5",
            params![title, data.description, data.players as u8, status, id],
        )?;
        tx.execute("DELETE FROM rounds WHERE competition_id=?1", [id])?;
        id
    } else {
        insert_competition(&tx, title, &data.description, data.players, status)?
    };
    for (ordinal, round) in data.rounds.iter().enumerate() {
        let level = get_level(&tx, round.level_id)?.definition;
        if (data.ready && data.players > level.players)
            || !(10..=7200).contains(&round.writing_seconds)
        {
            return Err(Error::invalid(format!(
                "Раунд {}. Проверь вместимость уровня и время (10–7200 секунд).",
                ordinal + 1
            )));
        }
        tx.execute(
            "INSERT INTO rounds VALUES (?1,?2,?3,?4,?5)",
            params![
                id,
                ordinal as u8,
                round.level_id,
                round.writing_seconds,
                serde_json::to_string(&level)?
            ],
        )?;
    }
    tx.commit()?;
    get_competition(db, id)
}

pub(super) fn duplicate(db: &mut Connection, id: i64) -> Result<Competition> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let old = get_competition(&tx, id)?;
    let title: String = old.title.chars().take(72).collect();
    let copy = insert_competition(
        &tx,
        &format!("{title} — копия"),
        &old.description,
        old.players,
        "draft",
    )?;
    tx.execute("INSERT INTO rounds SELECT ?1, ordinal, level_id, writing_seconds, level_snapshot FROM rounds WHERE competition_id=?2", params![copy, id])?;
    tx.commit()?;
    get_competition(db, copy)
}

pub(super) fn archive(db: &Connection, id: i64) -> Result<Competition> {
    if db.execute(
        "UPDATE competitions SET status='archived' WHERE id=?1",
        [id],
    )? == 0
    {
        return Err(Error::missing("Соревнование не найдено."));
    }
    get_competition(db, id)
}
