//! Состояния соревнования, серверные сроки, участники и атомарное сохранение решений.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use snake_dsl::{Limits, Program};
use uuid::Uuid;

use super::{Error, LevelDraft, Result};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn transaction(db: &mut Connection) -> Result<Transaction<'_>> {
    Ok(db.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

#[derive(Serialize)]
pub struct Event {
    pub id: i64,
    pub code: String,
    pub title: String,
    pub description: String,
    pub players: i64,
    pub phase: String,
    pub ordinal: i64,
    pub deadline_ms: Option<i64>,
    pub paused_ms: Option<i64>,
    pub interrupted: bool,
    pub round_count: i64,
}

pub fn event(db: &Connection, id: i64) -> Result<Event> {
    db.query_row(
        "SELECT c.id,c.code,c.title,c.description,c.players,COALESCE(e.phase,'draft'),
                COALESCE(e.ordinal,-1),e.deadline_ms,e.paused_ms,COALESCE(e.interrupted,0),
                (SELECT COUNT(*) FROM rounds r WHERE r.competition_id=c.id)
         FROM competitions c LEFT JOIN live_events e ON e.competition_id=c.id
         WHERE c.id=?1 AND (c.status<>'archived' OR e.phase='finished')",
        [id],
        |r| {
            Ok(Event {
                id: r.get(0)?,
                code: r.get(1)?,
                title: r.get(2)?,
                description: r.get(3)?,
                players: r.get(4)?,
                phase: r.get(5)?,
                ordinal: r.get(6)?,
                deadline_ms: r.get(7)?,
                paused_ms: r.get(8)?,
                interrupted: r.get(9)?,
                round_count: r.get(10)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| Error::missing("Соревнование не найдено."))
}

pub fn level(db: &Connection, event: &Event) -> Result<(LevelDraft, i64)> {
    let (definition, seconds): (String, i64) = db.query_row(
        "SELECT level_snapshot,writing_seconds FROM rounds WHERE competition_id=?1 AND ordinal=?2",
        params![event.id,event.ordinal], |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional()?.ok_or_else(|| Error::conflict("Задание ещё не открыто."))?;
    Ok((serde_json::from_str(&definition)?, seconds))
}

pub fn member(db: &Connection, competition: i64, token: Option<Uuid>) -> Result<Option<i64>> {
    let Some(token) = token else {
        return Ok(None);
    };
    Ok(db
        .query_row(
            "SELECT id FROM contestants WHERE competition_id=?1 AND token=?2 AND excluded=0",
            params![competition, token.to_string()],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn join(
    db: &mut Connection,
    code: String,
    name: String,
    token: Option<Uuid>,
) -> Result<(i64, Uuid)> {
    let name = name.trim();
    let code = code.trim();
    if code.chars().count() != 10 {
        return Err(Error::invalid("Код должен содержать ровно 10 знаков."));
    }
    if !code.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::invalid(
            "Используй только цифры 0–9 и латинские буквы A–F в коде.",
        ));
    }
    if !(1..=28).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(Error::invalid(
            "Введи имя или псевдоним от 1 до 28 символов без управляющих знаков.",
        ));
    }
    let tx = transaction(db)?;
    let id: i64 = tx
        .query_row(
            "SELECT id FROM competitions WHERE code=?1 AND status='ready'",
            [code.to_ascii_uppercase()],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::missing("Соревнование по этому коду не найдено."))?;
    if let Some(token) = token
        && member(&tx, id, Some(token))?.is_some()
    {
        return Ok((id, token));
    }
    let e = event(&tx, id)?;
    if e.phase != "lobby" {
        return Err(Error::conflict(
            "Подключение уже закрыто или ещё не открыто.",
        ));
    }
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM contestants WHERE competition_id=?1 AND excluded=0",
        [id],
        |r| r.get(0),
    )?;
    if count >= e.players {
        return Err(Error::conflict("Свободных мест больше нет."));
    }
    let key = name.to_lowercase();
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM contestants WHERE competition_id=?1 AND name_key=?2 AND excluded=0)",
        params![id,key],|r|r.get::<_,bool>(0))? { return Err(Error::conflict("Этот псевдоним уже занят. Выбери другой.")); }
    let token = Uuid::new_v4();
    tx.execute(
        "INSERT INTO contestants(competition_id,name,name_key,token) VALUES(?1,?2,?3,?4)",
        params![id, name, key, token.to_string()],
    )?;
    tx.commit()?;
    Ok((id, token))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Open,
    Start,
    Pause { ordinal: i64 },
    Resume { ordinal: i64 },
    Add { ordinal: i64, seconds: i64 },
    Stop { ordinal: i64 },
    Next { ordinal: i64 },
    Exclude { ordinal: i64, contestant_id: i64 },
}

// Начинает выбранный раунд и вычисляет срок приёма решений по серверному времени.
fn arm(tx: &Transaction<'_>, e: &Event, ordinal: i64) -> Result<()> {
    let registered: i64 = tx.query_row(
        "SELECT COUNT(*) FROM contestants WHERE competition_id=?1 AND excluded=0",
        [e.id],
        |r| r.get(0),
    )?;
    if registered < 2 {
        return Err(Error::conflict(
            "Для раунда нужны минимум два допущенных участника.",
        ));
    }
    validate_round(tx, e.id, ordinal, e.players)?;
    let seconds: i64 = tx.query_row(
        "SELECT writing_seconds FROM rounds WHERE competition_id=?1 AND ordinal=?2",
        params![e.id, ordinal],
        |r| r.get(0),
    )?;
    tx.execute("UPDATE live_events SET phase='writing',ordinal=?2,deadline_ms=?3,paused_ms=NULL,interrupted=0 WHERE competition_id=?1",
        params![e.id,ordinal,now()+seconds*1000])?;
    Ok(())
}

fn validate_round(db: &Connection, id: i64, ordinal: i64, players: i64) -> Result<()> {
    let source: String = db.query_row(
        "SELECT level_snapshot FROM rounds WHERE competition_id=?1 AND ordinal=?2",
        params![id, ordinal],
        |r| r.get(0),
    )?;
    let level: LevelDraft = serde_json::from_str(&source)?;
    if !(2..=30).contains(&players)
        || level.competition.is_none()
        || level.players < players as usize
    {
        return Err(Error::conflict(&format!(
            "Раунд {}: выбери соревновательную карту для указанного числа участников.",
            ordinal + 1
        )));
    }
    level.config().map_err(Error::invalid)?;
    Ok(())
}

fn open_lobby(db: &Connection, id: i64) -> Result<()> {
    let e = event(db, id)?;
    for ordinal in 0..e.round_count {
        validate_round(db, id, ordinal, e.players)?;
    }
    let open: i64 = db.query_row(
        "SELECT COUNT(*) FROM live_events WHERE phase<>'finished'",
        [],
        |r| r.get(0),
    )?;
    if open >= 4 {
        return Err(Error::unavailable_with(
            "Достигнут лимит в четыре открытых соревнования. Заверши одно из них и попробуй снова.",
        ));
    }
    db.execute(
        "INSERT INTO live_events(competition_id,phase) VALUES(?1,'lobby')",
        [id],
    )?;
    Ok(())
}

// Проверяет допустимость действий преподавателя для текущей фазы соревнования.
pub fn control(db: &mut Connection, id: i64, command: Command) -> Result<()> {
    let tx = transaction(db)?;
    let e = event(&tx, id)?;
    let expected = match command {
        Command::Pause { ordinal }
        | Command::Resume { ordinal }
        | Command::Add { ordinal, .. }
        | Command::Stop { ordinal }
        | Command::Next { ordinal }
        | Command::Exclude { ordinal, .. } => ordinal,
        Command::Open | Command::Start => e.ordinal,
    };
    if expected != e.ordinal {
        return Err(Error::conflict("Команда относится к другому раунду."));
    }
    let time = now();
    if e.phase == "writing" && e.deadline_ms.is_some_and(|deadline| deadline <= time) {
        freeze(&tx, &e)?;
        tx.commit()?;
        return if matches!(command, Command::Stop { .. }) {
            Ok(())
        } else {
            Err(Error::conflict("Время раунда уже истекло."))
        };
    }
    match (command, e.phase.as_str()) {
        (Command::Open, "draft") => {
            let ready = tx.query_row(
                "SELECT status='ready' FROM competitions WHERE id=?1",
                [id],
                |r| r.get::<_, bool>(0),
            )?;
            if !ready || e.round_count == 0 {
                return Err(Error::conflict(
                    "Сначала отметь соревнование как готовое и добавь раунды.",
                ));
            }
            open_lobby(&tx, id)?;
        }
        (Command::Start, "lobby") => {
            arm(&tx, &e, 0)?;
        }
        (Command::Pause { .. }, "writing") if e.deadline_ms.is_some() => {
            tx.execute(
                "UPDATE live_events SET paused_ms=?2,deadline_ms=NULL WHERE competition_id=?1",
                params![id, e.deadline_ms.unwrap() - time],
            )?;
        }
        (Command::Resume { .. }, "writing") if e.paused_ms.is_some() => {
            tx.execute(
                "UPDATE live_events SET deadline_ms=?2,paused_ms=NULL WHERE competition_id=?1",
                params![id, time + e.paused_ms.unwrap()],
            )?;
        }
        (Command::Add { seconds, .. }, "writing") if (1..=600).contains(&seconds) => {
            let remaining = e
                .paused_ms
                .or(e.deadline_ms.map(|deadline| deadline - time))
                .unwrap_or_default();
            if remaining + seconds * 1000 > 7_200_000 {
                return Err(Error::invalid("Лимит оставшегося времени — два часа."));
            }
            tx.execute("UPDATE live_events SET deadline_ms=deadline_ms+?2,paused_ms=paused_ms+?2 WHERE competition_id=?1",params![id,seconds*1000])?;
        }
        (Command::Stop { .. }, "writing") => freeze(&tx, &e)?,
        (Command::Stop { .. }, "frozen" | "countdown" | "match" | "results" | "finished") => {}
        (Command::Exclude { contestant_id, .. }, "lobby" | "writing") => {
            if tx.execute("UPDATE contestants SET excluded=1 WHERE competition_id=?1 AND id=?2 AND excluded=0",params![id,contestant_id])?==0 {
                return Err(Error::missing("Участник не найден."));
            }
        }
        (Command::Next { .. }, "results") => {
            if e.ordinal + 1 < e.round_count {
                arm(&tx, &e, e.ordinal + 1)?;
            } else {
                tx.execute(
                    "UPDATE live_events SET phase='finished' WHERE competition_id=?1",
                    [id],
                )?;
                tx.execute(
                    "UPDATE competitions SET finished_ms=?2 WHERE id=?1",
                    params![id, time],
                )?;
            }
        }
        (Command::Open, "lobby") => {}
        _ => return Err(Error::conflict("Это действие недоступно в текущей фазе.")),
    }
    tx.commit()?;
    Ok(())
}

// В той же транзакции закрывает приём решений и копирует последние версии исходников.
pub fn freeze(tx: &Transaction<'_>, e: &Event) -> Result<()> {
    if tx.execute("UPDATE live_events SET phase='frozen',deadline_ms=NULL,paused_ms=NULL WHERE competition_id=?1 AND phase='writing'",[e.id])?==1 {
        tx.execute("INSERT INTO frozen_programs(competition_id,ordinal,contestant_id,revision,source,status)
            SELECT c.competition_id,?2,c.id,d.revision,d.source,CASE WHEN d.source IS NULL THEN 'missing' ELSE 'pending' END
            FROM contestants c LEFT JOIN drafts d ON d.competition_id=c.competition_id AND d.ordinal=?2 AND d.contestant_id=c.id
            WHERE c.competition_id=?1 AND c.excluded=0",params![e.id,e.ordinal])?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    pub ordinal: i64,
    pub revision: i64,
    pub source: String,
    pub submit: bool,
}

#[derive(Serialize)]
pub struct Draft {
    pub revision: i64,
    pub source: Option<String>,
    pub saved_ms: Option<i64>,
    pub ready: bool,
    pub error: Option<String>,
}

pub fn draft(db: &Connection, id: i64, ordinal: i64, contestant: i64) -> Result<Draft> {
    Ok(db.query_row("SELECT revision,source,saved_ms,ready,check_error FROM drafts WHERE competition_id=?1 AND ordinal=?2 AND contestant_id=?3",
        params![id,ordinal,contestant],|r|Ok(Draft{revision:r.get(0)?,source:r.get(1)?,saved_ms:r.get(2)?,ready:r.get(3)?,error:r.get(4)?}))
        .optional()?.unwrap_or(Draft{revision:0,source:None,saved_ms:None,ready:false,error:None}))
}

// Принимает только актуальную редакцию от участника текущего раунда до истечения срока.
pub fn save(db: &mut Connection, id: i64, token: Option<Uuid>, data: Save) -> Result<Draft> {
    if data.source.len() > Limits::default().source_bytes {
        return Err(Error::invalid("Исходник превышает 16 КиБ."));
    }
    let tx = transaction(db)?;
    let who = member(&tx, id, token)?.ok_or_else(super::participant_required)?;
    let e = event(&tx, id)?;
    if e.phase != "writing" || e.ordinal != data.ordinal {
        return Err(Error::conflict("Редактирование этого раунда закрыто."));
    }
    if e.deadline_ms.is_some_and(|deadline| deadline <= now()) {
        freeze(&tx, &e)?;
        tx.commit()?;
        return Err(Error::conflict("Время истекло. Приём решений закрыт."));
    }
    let old = draft(&tx, id, e.ordinal, who)?;
    if old.revision != data.revision {
        return Err(Error::conflict(
            "На сервере уже есть более новая версия исходника.",
        ));
    }
    let diagnostic = if data.submit {
        Program::check(
            &data.source,
            level(&tx, &e)?.0.features(),
            Limits::default(),
        )
        .err()
    } else {
        None
    };
    // Проверка DSL тоже занимает время. Перед записью повторно проверяем срок под тем же замком.
    let time = now();
    if e.deadline_ms.is_some_and(|deadline| deadline <= time) {
        freeze(&tx, &e)?;
        tx.commit()?;
        return Err(Error::conflict("Время истекло. Приём решений закрыт."));
    }
    let ready = data.submit && diagnostic.is_none();
    let revision = old.revision + 1;
    let error = diagnostic.map(|error| error.to_string());
    tx.execute("INSERT INTO drafts VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(competition_id,ordinal,contestant_id) DO UPDATE SET revision=excluded.revision,source=excluded.source,saved_ms=excluded.saved_ms,ready=excluded.ready,check_error=excluded.check_error",
        params![id,e.ordinal,who,revision,data.source,time,ready,error])?;
    tx.commit()?;
    // Даже неудачная сдача сохраняет актуальный черновик, не помечая его готовым.
    Ok(Draft {
        revision,
        source: Some(data.source),
        saved_ms: Some(time),
        ready,
        error,
    })
}
