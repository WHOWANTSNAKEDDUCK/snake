//! Хранение уровней и соревнований в SQLite, включая миграции и начальную настройку.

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
    // SQLite требует отключить внешние ключи до транзакции замены родительской таблицы.
    db.pragma_update(None, "foreign_keys", false)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Версия схемы определяет, какие миграции ещё нужны существующей базе.
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => {
            tx.execute_batch(include_str!("001.sql"))?;
        }
        1..=9 => {}
        _ => return Err(Error::invalid("Версия базы новее версии сервера.")),
    }
    if version < 2 {
        tx.execute_batch(include_str!("002.sql"))?;
        tx.pragma_update(None, "user_version", 2)?;
    }
    if version < 3 {
        tx.execute_batch(include_str!("003.sql"))?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            [],
            |row| row.get::<_, bool>(0),
        )? {
            return Err(Error::invalid(
                "Миграция обнаружила нарушенные ссылки в базе.",
            ));
        }
        tx.pragma_update(None, "user_version", 3)?;
    }
    if version < 4 {
        tx.execute_batch(include_str!("004.sql"))?;
        for (key, level) in super::levels::catalog() {
            level
                .config()
                .map_err(|why| Error::invalid(format!("Шаблон {key}: {why}")))?;
            tx.execute(
                "INSERT INTO levels (definition, template_key) VALUES (?1, ?2)",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        tx.pragma_update(None, "user_version", 4)?;
    }
    if version < 5 {
        tx.execute_batch(include_str!("005.sql"))?;
        for (key, level) in super::levels::competition_catalog() {
            level
                .config()
                .map_err(|why| Error::invalid(format!("Шаблон {key}: {why}")))?;
            tx.execute(
                "INSERT INTO levels (definition, template_key) VALUES (?1, ?2)",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        tx.pragma_update(None, "user_version", 5)?;
    }
    // Обновляем только встроенные карты; сохранённые снимки раундов и пользовательские карты неизменны.
    if version < 6 {
        for (key, level) in super::levels::competition_catalog() {
            level
                .config()
                .map_err(|why| Error::invalid(format!("Шаблон {key}: {why}")))?;
            tx.execute(
                "INSERT INTO levels (definition, template_key) VALUES (?1, ?2)
                 ON CONFLICT(template_key) DO UPDATE SET definition=excluded.definition",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        tx.pragma_update(None, "user_version", 6)?;
    }
    if version < 7 {
        tx.execute_batch(include_str!("007.sql"))?;
        // Обновляются только защищённые встроенные карты; их пользовательские копии,
        // исходники, снимки прошедших раундов и результаты остаются нетронутыми.
        for (key, level) in super::levels::catalog().chain(super::levels::competition_catalog()) {
            level
                .config()
                .map_err(|why| Error::invalid(format!("Шаблон {key}: {why}")))?;
            tx.execute(
                "UPDATE levels SET definition=?1 WHERE template_key=?2",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        super::live::restore_legacy_writing(&tx)?;
        tx.pragma_update(None, "user_version", 7)?;
    }
    if version < 8 {
        // Обновляем только канонические встроенные карты. Архивные шаблоны, карты
        // преподавателей, исходники и снимки ранее сыгранных раундов сохраняются.
        for (key, level) in
            super::levels::competition_catalog().filter(|(_, level)| level.is_survival())
        {
            tx.execute(
                "UPDATE levels SET definition=?1 WHERE template_key=?2",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        // Незавершённое старое соревнование с несовместимым режимом нельзя
        // честно продолжить в новой версии. Закрываем его, ничего не пересчитывая.
        tx.execute("UPDATE competitions SET finished_ms=COALESCE(finished_ms,unixepoch()*1000)
            WHERE id IN (SELECT e.competition_id FROM live_events e WHERE e.phase<>'finished' AND EXISTS (
                SELECT 1 FROM rounds r WHERE r.competition_id=e.competition_id
                AND json_extract(r.level_snapshot,'$.competition.mode') IN ('food_hunt','territory')))", [])?;
        tx.execute("UPDATE live_events SET phase='finished',interrupted=1,deadline_ms=NULL,paused_ms=NULL
            WHERE phase<>'finished' AND EXISTS (SELECT 1 FROM rounds r WHERE r.competition_id=live_events.competition_id
                AND json_extract(r.level_snapshot,'$.competition.mode') IN ('food_hunt','territory'))", [])?;
        tx.pragma_update(None, "user_version", 8)?;
    }
    if version < 9 {
        // Уточнённые правила и геометрия влияют только на будущие соревнования.
        for (key, level) in
            super::levels::competition_catalog().filter(|(_, level)| level.is_survival())
        {
            tx.execute(
                "UPDATE levels SET definition=?1 WHERE template_key=?2",
                params![serde_json::to_string(&level)?, key],
            )?;
        }
        tx.pragma_update(None, "user_version", 9)?;
    }
    tx.execute("UPDATE live_events SET phase='results', interrupted=1, deadline_ms=NULL WHERE phase='match'", [])?;
    // Пароль первого администратора сохраняется в виде хеша Argon2.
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
    db.pragma_update(None, "foreign_keys", true)?;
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
    pub(super) id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) template_key: Option<String>,
    #[serde(flatten)]
    pub(super) definition: LevelDraft,
}

pub(super) fn list_levels(db: &Connection) -> Result<Vec<SavedLevel>> {
    let mut statement = db.prepare(
        "SELECT id, definition, template_key FROM levels
         WHERE template_key IS NULL OR json_extract(definition,'$.competition.mode')='survival'
             OR (json_extract(definition,'$.competition') IS NULL AND json_extract(definition,'$.players')=1)
         ORDER BY template_key IS NOT NULL, CASE WHEN template_key IS NULL THEN -id ELSE id END",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get(0)?, row.get::<_, String>(1)?, row.get(2)?))
    })?;
    rows.map(|row| {
        let (id, json, template_key): (_, _, Option<String>) = row?;
        let definition: LevelDraft = serde_json::from_str(&json)?;
        let definition = if template_key.is_some() && definition.is_survival() {
            definition.canonical()
        } else {
            definition
        };
        Ok(SavedLevel {
            id,
            template_key,
            definition,
        })
    })
    .collect()
}

pub(super) fn get_level(db: &Connection, id: i64) -> Result<SavedLevel> {
    let (json, template_key): (String, Option<String>) = db
        .query_row(
            "SELECT definition, template_key FROM levels WHERE id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| Error::missing("Уровень не найден."))?;
    let definition: LevelDraft = serde_json::from_str(&json)?;
    let definition = if template_key.is_some() && definition.is_survival() {
        definition.canonical()
    } else {
        definition
    };
    Ok(SavedLevel {
        id,
        template_key,
        definition,
    })
}

pub(super) fn save_level(
    db: &Connection,
    id: Option<i64>,
    definition: LevelDraft,
) -> Result<SavedLevel> {
    if definition.competition.is_some() && !definition.is_survival() {
        return Err(Error::invalid(
            "Для новых карт доступен только режим «Выживание».",
        ));
    }
    let definition = definition.canonical();
    definition.config().map_err(Error::invalid)?;
    let json = serde_json::to_string(&definition)?;
    let id = if let Some(id) = id {
        editable_level(db, id)?;
        db.execute(
            "UPDATE levels SET definition=?1 WHERE id=?2",
            params![json, id],
        )?;
        id
    } else {
        db.execute("INSERT INTO levels (definition) VALUES (?1)", [json])?;
        db.last_insert_rowid()
    };
    Ok(SavedLevel {
        id,
        template_key: None,
        definition,
    })
}

fn editable_level(db: &Connection, id: i64) -> Result<()> {
    if get_level(db, id)?.template_key.is_some() {
        return Err(Error::conflict(
            "Встроенный уровень можно редактировать только в копии.",
        ));
    }
    Ok(())
}

pub(super) fn delete_level(db: &mut Connection, id: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    editable_level(&tx, id)?;
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM rounds WHERE level_id=?1)",
        [id],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::conflict(
            "Уровень используется в соревновании и не может быть удалён.",
        ));
    }
    tx.execute("DELETE FROM levels WHERE id=?1", [id])?;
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
    vision_size: u16,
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
            vision_size: level.vision_size,
        });
    }
    Ok(competition)
}

pub(super) fn list_competitions(db: &Connection) -> Result<Vec<Competition>> {
    let mut statement = db.prepare(
        "SELECT id, code, title, description, players, status FROM competitions c
         WHERE status<>'archived' AND NOT EXISTS(
             SELECT 1 FROM live_events e WHERE e.competition_id=c.id AND e.phase='finished'
         ) ORDER BY id DESC",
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
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = write_competition(&tx, id, data)?;
    tx.commit()?;
    get_competition(db, id)
}

// Сохраняет параметры соревнования и снимки уровней, чтобы последующие изменения карт не затронули раунды.
fn write_competition(db: &Connection, id: Option<i64>, data: CompetitionInput) -> Result<i64> {
    let title = data.title.trim();
    if !(1..=80).contains(&title.chars().count())
        || data.description.chars().count() > 3000
        || !(2..=arena_core::config::MAX_SNAKES).contains(&data.players)
        || data.rounds.len() > 20
    {
        return Err(Error::invalid(
            "Проверь название (до 80 символов), описание (до 3000), число участников (2–30) и число раундов (до 20).",
        ));
    }
    if data.ready && data.rounds.is_empty() {
        return Err(Error::invalid(
            "Для готового соревнования нужен хотя бы один раунд.",
        ));
    }
    let status = if data.ready { "ready" } else { "draft" };
    let id = if let Some(id) = id {
        if get_competition(db, id)?.status == "archived" {
            return Err(Error::conflict(
                "Архивное соревнование можно только скопировать.",
            ));
        }
        if db.query_row(
            "SELECT EXISTS(SELECT 1 FROM live_events WHERE competition_id=?1)",
            [id],
            |row| row.get::<_, bool>(0),
        )? {
            return Err(Error::conflict(
                "Соревнование открыто. Его раунды и настройки зафиксированы.",
            ));
        }
        db.execute(
            "UPDATE competitions SET title=?1, description=?2, players=?3, status=?4 WHERE id=?5",
            params![title, data.description, data.players as u8, status, id],
        )?;
        db.execute("DELETE FROM rounds WHERE competition_id=?1", [id])?;
        id
    } else {
        insert_competition(db, title, &data.description, data.players, status)?
    };
    for (ordinal, round) in data.rounds.iter().enumerate() {
        let level = get_level(db, round.level_id)?
            .definition
            .canonical()
            .compatible_starter();
        if !level.is_survival() {
            return Err(Error::invalid(format!(
                "Раунд {}: для нового соревнования выбери карту режима «Выживание».",
                ordinal + 1
            )));
        }
        if data.players > level.players {
            return Err(Error::invalid(format!(
                "Раунд {} «{}» вмещает до {} участников. Уменьши число участников или выбери другую карту.",
                ordinal + 1,
                level.title,
                level.players
            )));
        }
        if !(10..=7200).contains(&round.writing_seconds) {
            return Err(Error::invalid(format!(
                "Раунд {}. Укажи время от 10 секунд до 120 минут.",
                ordinal + 1
            )));
        }
        db.execute(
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
    Ok(id)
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
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM live_events WHERE competition_id=?1 AND phase<>'finished')",
        [id],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::conflict("Сначала заверши открытое соревнование."));
    }
    if db.execute(
        "UPDATE competitions SET status='archived' WHERE id=?1",
        [id],
    )? == 0
    {
        return Err(Error::missing("Соревнование не найдено."));
    }
    get_competition(db, id)
}

/// Удаляет соревнование вместе с участниками, решениями и результатами.
pub(super) fn delete_competition(db: &mut Connection, id: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Удаляем дочерние записи до родительских, сохраняя общую библиотеку уровней.
    tx.execute("DELETE FROM round_results WHERE competition_id=?1", [id])?;
    tx.execute("DELETE FROM frozen_programs WHERE competition_id=?1", [id])?;
    tx.execute("DELETE FROM drafts WHERE competition_id=?1", [id])?;
    if tx.execute("DELETE FROM competitions WHERE id=?1", [id])? == 0 {
        return Err(Error::missing("Соревнование не найдено."));
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_from_v2_keeps_frozen_programs_and_results() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("old.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(include_str!("001.sql")).unwrap();
        db.execute_batch(include_str!("002.sql")).unwrap();
        db.execute_batch(
            "
            PRAGMA user_version=2;
            INSERT INTO levels VALUES(1,'{}');
            INSERT INTO competitions VALUES(42,'OLD','Старый кубок','',4,'ready');
            INSERT INTO rounds VALUES(42,0,1,60,'{}');
            INSERT INTO live_events (competition_id,phase,ordinal) VALUES(42,'finished',0);
            INSERT INTO contestants VALUES(9,42,'Псевдоним','псевдоним','test-token',0);
            INSERT INTO frozen_programs VALUES(42,0,9,3,'вправо','eligible',NULL);
            INSERT INTO round_results VALUES(42,0,9,1,20,2,2,4,'Завершён',0,1);
        ",
        )
        .unwrap();
        let definition = serde_json::to_string(&super::super::levels::templates()[0]).unwrap();
        db.execute("UPDATE levels SET definition=?1", [&definition])
            .unwrap();
        db.execute("UPDATE rounds SET level_snapshot=?1", [&definition])
            .unwrap();
        drop(db);
        let mut migrated = open(Some(&path), None).unwrap().into_inner().unwrap();
        assert_eq!(
            migrated
                .query_row(
                    "SELECT score FROM round_results WHERE competition_id=42",
                    [],
                    |row| row.get::<_, u32>(0)
                )
                .unwrap(),
            20
        );
        assert_eq!(
            migrated
                .query_row(
                    "SELECT source FROM frozen_programs WHERE contestant_id=9",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "вправо"
        );
        archive(&migrated, 42).unwrap();
        assert_eq!(
            migrated
                .query_row("SELECT COUNT(*) FROM round_results", [], |row| row
                    .get::<_, u32>(0))
                .unwrap(),
            1
        );
        assert!(insert_competition(&migrated, "Новый кубок", "", 30, "draft").unwrap() > 42);
        assert_eq!(list_competitions(&migrated).unwrap().len(), 1);
        delete_competition(&mut migrated, 42).unwrap();
        for table in [
            "round_results",
            "frozen_programs",
            "contestants",
            "live_events",
            "rounds",
        ] {
            assert_eq!(
                migrated
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row
                        .get::<_, u32>(0))
                    .unwrap(),
                0
            );
        }
        assert!(get_level(&migrated, 1).is_ok());
        assert_eq!(list_competitions(&migrated).unwrap().len(), 1);
    }
}
