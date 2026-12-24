//! Серверный цикл соревнования, запуск интерпретаторов и сохранение результатов раундов.

use std::{
    cmp::Reverse,
    collections::BTreeMap,
    time::{Duration, Instant},
};

use arena_core::{Arena, DeathReason, MatchEndReason, MatchState, SnakeId, SnakeStatus};
use rusqlite::{Connection, params};
use serde::Serialize;
use snake_dsl::{Interpreter, Limits, Program, step_arena_with_vision};

use super::{Error, Result, db, levels};

// Хранит работающую арену, связь змеек с участниками и время следующего игрового шага.
pub struct Active {
    pub arena: Arena,
    ids: BTreeMap<SnakeId, i64>,
    interpreters: BTreeMap<SnakeId, Interpreter>,
    failures: BTreeMap<SnakeId, snake_dsl::Diagnostic>,
    vision_size: u16,
    next: Instant,
    interval: Duration,
    compute: Duration,
}

fn programs(conn: &Connection, e: &db::Event) -> Result<Vec<Frozen>> {
    let mut statement=conn.prepare("SELECT c.id,c.name,f.source,f.status FROM frozen_programs f
        JOIN contestants c ON c.id=f.contestant_id WHERE f.competition_id=?1 AND f.ordinal=?2 ORDER BY c.id")?;
    let rows = statement.query_map(params![e.id, e.ordinal], |r| {
        Ok(Frozen {
            id: r.get(0)?,
            name: r.get(1)?,
            source: r.get(2)?,
            status: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

struct Frozen {
    id: i64,
    name: String,
    source: Option<String>,
    status: String,
}

// Находит раунды, которым требуется переход фазы или очередной игровой шаг.
pub fn tick(conn: &mut Connection, active: &mut BTreeMap<i64, Active>) -> Result<()> {
    let ids = {
        let mut statement = conn.prepare(
            "SELECT competition_id FROM live_events WHERE phase IN ('frozen','match') OR
            (phase IN ('writing','countdown') AND deadline_ms<=?1) ORDER BY competition_id",
        )?;
        statement
            .query_map([db::now()], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for id in ids {
        if let Err(error) = advance(conn, active, id) {
            eprintln!("Не удалось продолжить соревнование {id}: {error}");
            // Ошибка инфраструктуры помечает раунд как прерванный, вместо повторного матча.
            conn.execute("UPDATE live_events SET phase='results',interrupted=1,deadline_ms=NULL WHERE competition_id=?1", [id])?;
            active.remove(&id);
        }
    }
    Ok(())
}

fn advance(conn: &mut Connection, live: &mut BTreeMap<i64, Active>, id: i64) -> Result<()> {
    let e = db::event(conn, id)?;
    match e.phase.as_str() {
        "writing" => {
            let tx = db::transaction(conn)?;
            let current = db::event(&tx, id)?;
            if current.phase == "writing"
                && current
                    .deadline_ms
                    .is_some_and(|deadline| deadline <= db::now())
            {
                db::freeze(&tx, &current)?;
            }
            tx.commit()?;
        }
        "frozen" => {
            let tx = db::transaction(conn)?;
            let features = db::common_features(&tx, id)?;
            for entry in programs(&tx, &e)? {
                let Some(source) = entry.source else { continue };
                let checked = Program::check(&source, features, Limits::default());
                let status = if checked.is_ok() {
                    "eligible"
                } else {
                    "invalid"
                };
                tx.execute("UPDATE frozen_programs SET status=?4,error=?5 WHERE competition_id=?1 AND ordinal=?2 AND contestant_id=?3",
                    params![id,e.ordinal,entry.id,status,checked.err().map(|error|error.to_string())])?;
            }
            tx.execute("UPDATE live_events SET phase='countdown',deadline_ms=?2 WHERE competition_id=?1 AND phase='frozen'",params![id,db::now()+3000])?;
            tx.commit()?;
        }
        // После отсчёта создаём арену только для допущенных программ и распределяем старты по seed.
        "countdown" => {
            let mut entries = programs(conn, &e)?;
            let level = db::level(conn, &e)?.0.canonical().compatible_starter();
            if !level.is_survival() {
                return Err(Error::conflict("Доступен только режим «Выживание»."));
            }
            if level.rules().is_some() {
                entries.sort_by(|a, b| a.name.cmp(&b.name));
            }
            let features = db::common_features(conn, id)?;
            let seed = u64::from(level.seed).wrapping_add(e.ordinal as u64);
            let mut config = level.config().map_err(Error::invalid)?;
            if level.rules().is_some() {
                config.end_when_one_snake_remains = true;
            }
            levels::shuffled_starts(&mut config, seed);
            let mut candidates = Vec::new();
            let slots = std::mem::take(&mut config.starting_snakes);
            for (mut slot, entry) in slots.into_iter().zip(entries) {
                if entry.status == "eligible"
                    && let Some(source) = entry.source
                {
                    let program = Program::prepare(&source, features, Limits::default())
                        .map_err(Error::internal)?;
                    slot.name = entry.name;
                    config.starting_snakes.push(slot);
                    candidates.push((entry.id, program.instantiate()));
                }
            }
            if candidates.len() < 2 || level.rules().is_none() {
                let tx = db::transaction(conn)?;
                persist_ineligible(&tx, &e)?;
                // Корректная программа не дисквалифицируется, но без соперника матч не проводится.
                tx.execute(
                    "INSERT INTO round_results (competition_id,ordinal,contestant_id,place,score,length,food,steps,reason,algorithm_error,winner,points_twice)
                     SELECT competition_id,ordinal,contestant_id,NULL,0,0,0,0,
                     'Недостаточно допущенных участников',0,0,0 FROM frozen_programs
                     WHERE competition_id=?1 AND ordinal=?2 AND status='eligible'",
                    params![id, e.ordinal],
                )?;
                tx.execute("UPDATE live_events SET phase='results',deadline_ms=NULL WHERE competition_id=?1",[id])?;
                tx.commit()?;
                return Ok(());
            }
            let mut arena = level.arena(config, seed).map_err(Error::internal)?;
            arena.start().map_err(Error::internal)?;
            let mut ids = BTreeMap::new();
            let mut interpreters = BTreeMap::new();
            for (snake, (who, interpreter)) in arena.snakes().iter().zip(candidates) {
                ids.insert(snake.id(), who);
                interpreters.insert(snake.id(), interpreter);
            }
            conn.execute(
                "UPDATE live_events SET phase='match',deadline_ms=NULL WHERE competition_id=?1",
                [id],
            )?;
            live.insert(
                id,
                Active {
                    arena,
                    vision_size: level.vision_size,
                    ids,
                    interpreters,
                    failures: BTreeMap::new(),
                    next: Instant::now() + Duration::from_millis(450),
                    compute: Duration::ZERO,
                    interval: Duration::from_secs_f64(1.0 / f64::from(level.ticks_per_second)),
                },
            );
        }
        "match" => {
            let running = live
                .get_mut(&id)
                .ok_or_else(|| Error::conflict("Состояние активного матча утрачено."))?;
            if running.next > Instant::now() {
                return Ok(());
            }
            if running.arena.state() != MatchState::Finished {
                let started = Instant::now();
                let report = step_arena_with_vision(
                    &mut running.arena,
                    &mut running.interpreters,
                    running.vision_size,
                )
                .map_err(Error::internal)?;
                running.compute += started.elapsed();
                for (id, error) in report.failures {
                    running.failures.insert(id, error);
                }
                running.next += running.interval;
                if running.next < Instant::now() {
                    running.next = Instant::now();
                }
            }
            if running.arena.state() == MatchState::Finished {
                persist(conn, &e, running)?;
                live.remove(&id);
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Row {
    pub contestant_id: i64,
    pub name: String,
    pub place: Option<i64>,
    pub score: u32,
    pub length: i64,
    pub food: u32,
    pub steps: i64,
    pub reason: String,
    pub algorithm_error: bool,
    pub winner: bool,
    pub tournament_points: Option<f64>,
    pub details: Option<serde_json::Value>,
}

fn persist_ineligible(conn: &Connection, e: &db::Event) -> Result<()> {
    conn.execute("INSERT INTO round_results (competition_id,ordinal,contestant_id,place,score,length,food,steps,reason,algorithm_error,winner) SELECT competition_id,ordinal,contestant_id,NULL,0,0,0,0,
        CASE WHEN status='missing' THEN 'Решение отсутствует' ELSE 'Ошибка исходного кода' END,1,0
        FROM frozen_programs WHERE competition_id=?1 AND ordinal=?2 AND status IN ('invalid','missing')",
        params![e.id,e.ordinal])?;
    Ok(())
}

// Рассчитывает места и сохраняет результаты вместе с завершением раунда в одной транзакции.
fn persist(conn: &mut Connection, e: &db::Event, running: &Active) -> Result<()> {
    let snapshot = running.arena.snapshot();
    let result = snapshot
        .result
        .as_ref()
        .ok_or_else(|| Error::conflict("Матч ещё не завершён."))?;
    let rules = running.arena.rules();
    let states: BTreeMap<_, _> = running
        .arena
        .snakes()
        .iter()
        .map(|snake| (snake.id(), snake))
        .collect();
    let key = |snake: &arena_core::SnakeSnapshot| {
        if let Some(rules) = rules {
            return rules.ranking(states[&snake.id]);
        }
        (
            result.winner == Some(snake.id),
            u64::from(snake.status == SnakeStatus::Alive),
            u64::from(snake.score),
            snake.length as u64,
        )
    };
    let mut sorted: Vec<_> = snapshot.snakes.iter().collect();
    sorted.sort_by_key(|snake| (Reverse(key(snake)), snake.id));
    let admitted = sorted.len() as i64;
    let mut ties = BTreeMap::new();
    for snake in sorted
        .iter()
        .filter(|snake| !running.failures.contains_key(&snake.id))
    {
        *ties.entry(key(snake)).or_insert(0_i64) += 1;
    }
    let mut previous = None;
    let (mut index, mut place) = (0, 0);
    let tx = db::transaction(conn)?;
    persist_ineligible(&tx, e)?;
    for snake in sorted {
        let id = running.ids[&snake.id];
        let failed = running.failures.get(&snake.id);
        let ranked = failed.is_none();
        let mut winner = false;
        if ranked {
            index += 1;
            let score = key(snake);
            if previous != Some(score) {
                place = index;
                previous = Some(score);
            }
            winner = result.winner == Some(snake.id)
                || (rules.is_none()
                    && result.winner.is_none()
                    && place == 1
                    && snake.status == SnakeStatus::Alive
                    && matches!(
                        result.reason,
                        MatchEndReason::StepLimit | MatchEndReason::ObjectiveCompleted
                    ));
        }
        let reason = match &snake.status {
            SnakeStatus::Dead(DeathReason::BotFailure) => failed.map_or(
                "Ошибка исполнения алгоритма",
                |failure| match failure.kind {
                    snake_dsl::ErrorKind::ProgramEnded => "Исполнение программы остановлено.",
                    snake_dsl::ErrorKind::OperationBudget => {
                        "Алгоритм превысил лимит вычислений за ход."
                    }
                    _ => "Ошибка исполнения алгоритма",
                },
            ),
            SnakeStatus::Dead(DeathReason::Starvation) => "Змейке не хватило энергии.",
            SnakeStatus::Dead(DeathReason::Wall { .. }) => "Столкновение со стеной",
            SnakeStatus::Dead(DeathReason::Obstacle { .. }) => "Столкновение с препятствием",
            SnakeStatus::Dead(DeathReason::OwnBody { .. }) => "Столкновение со своим телом",
            SnakeStatus::Dead(DeathReason::SnakeBody { .. }) => "Столкновение с другой змейкой",
            SnakeStatus::Dead(DeathReason::HeadCollision { .. } | DeathReason::HeadSwap { .. }) => {
                "Столкновение голов"
            }
            SnakeStatus::Alive if result.reason == MatchEndReason::ObjectiveCompleted => {
                "Достигнута цель"
            }
            SnakeStatus::Alive if result.reason == MatchEndReason::StepLimit => "Лимит шагов",
            _ => "Матч завершён",
        };
        // При ничьей делим сумму баллов занятых мест. Храним удвоенные баллы для точных половин.
        let points_twice = rules.map(|_| {
            if ranked {
                (admitted + 1 - place) * 2 - (ties[&key(snake)] - 1)
            } else {
                0
            }
        });
        let state = states[&snake.id];
        let details = rules.map(|rules| serde_json::json!({
            "rules_version":3, "alive":snake.status == SnakeStatus::Alive,
            "mode": match rules.mode {
                arena_core::CompetitionMode::FoodHunt => "food_hunt",
                arena_core::CompetitionMode::Survival => "survival",
                arena_core::CompetitionMode::Territory => "territory",
            },
            "initial_length":state.initial_length(), "max_length":state.max_length(),
            "successful_steps":state.successful_steps(), "deaths":state.deaths(), "respawns":state.respawns(),
            "occupied_cells":(rules.mode == arena_core::CompetitionMode::Territory).then_some(state.len()),
            "algorithm_status":if ranked { "eligible" } else { "disqualified" },
            "match_compute_us":running.compute.as_micros() as u64, "match_steps":snapshot.logical_step,
        }).to_string());
        tx.execute(
            "INSERT INTO round_results (competition_id,ordinal,contestant_id,place,score,length,food,steps,reason,algorithm_error,winner,points_twice,details)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                e.id,
                e.ordinal,
                id,
                ranked.then_some(place),
                snake.score,
                snake.length as i64,
                snake.food_eaten,
                snake.steps_alive as i64,
                reason,
                !ranked,
                winner, points_twice, details
            ],
        )?;
        if let Some(error) = failed {
            tx.execute("UPDATE frozen_programs SET error=?4 WHERE competition_id=?1 AND ordinal=?2 AND contestant_id=?3",
                params![e.id,e.ordinal,id,error.to_string()])?;
        }
    }
    tx.execute(
        "UPDATE live_events SET phase='results' WHERE competition_id=?1",
        [e.id],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn rows(conn: &Connection, e: &db::Event) -> Result<Vec<Row>> {
    rows_at(conn, e.id, e.ordinal)
}

pub fn rows_at(conn: &Connection, id: i64, ordinal: i64) -> Result<Vec<Row>> {
    let mut query=conn.prepare("SELECT r.contestant_id,c.name,r.place,r.score,r.length,r.food,r.steps,r.reason,r.algorithm_error,r.winner,r.points_twice,r.details
        FROM round_results r JOIN contestants c ON c.id=r.contestant_id WHERE r.competition_id=?1 AND r.ordinal=?2
        ORDER BY r.place IS NULL,r.place,r.contestant_id")?;
    Ok(query
        .query_map(params![id, ordinal], |r| {
            Ok(Row {
                contestant_id: r.get(0)?,
                name: r.get(1)?,
                place: r.get(2)?,
                score: r.get(3)?,
                length: r.get(4)?,
                food: r.get(5)?,
                steps: r.get(6)?,
                reason: r.get(7)?,
                algorithm_error: r.get(8)?,
                winner: r.get(9)?,
                tournament_points: r.get::<_, Option<i64>>(10)?.map(|n| n as f64 / 2.0),
                details: r
                    .get::<_, Option<String>>(11)?
                    .and_then(|value| serde_json::from_str(&value).ok()),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

#[derive(Serialize)]
pub struct Total {
    pub name: String,
    pub points: serde_json::Number,
    pub place: i64,
}

// Суммирует баллы завершённых раундов и назначает места с учётом ничьих.
pub fn totals(conn: &Connection, e: &db::Event) -> Result<Vec<Total>> {
    let mut query=conn.prepare("WITH scores AS (
        SELECT c.id,c.name,COALESCE(SUM(COALESCE(r.points_twice, CASE WHEN r.place IS NOT NULL THEN 2*(?2+1-r.place) ELSE 0 END)),0) AS points
        FROM contestants c LEFT JOIN round_results r ON r.contestant_id=c.id WHERE c.competition_id=?1
        GROUP BY c.id HAVING c.excluded=0 OR COUNT(r.contestant_id)>0
    ) SELECT name,points,RANK() OVER(ORDER BY points DESC) FROM scores ORDER BY points DESC,id")?;
    Ok(query
        .query_map(params![e.id, e.players], |r| {
            Ok(Total {
                name: r.get(0)?,
                points: {
                    let twice: i64 = r.get(1)?;
                    if twice % 2 == 0 {
                        (twice / 2).into()
                    } else {
                        serde_json::Number::from_f64(twice as f64 / 2.0)
                            .expect("finite half points")
                    }
                },
                place: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
