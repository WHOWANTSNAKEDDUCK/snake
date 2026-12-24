//! Presentation-only adapter. The DSL receives RelativeObservation, never the full board.
use crate::view::{CellPosition, position};
use arena_core::{Arena, ArenaSnapshot, CellState, Position, RelativeObservation, SnakeId};
use serde::Serialize;
use serde_json::{Value, json};
use snake_dsl::{DebugFrame, DebugValue};
use std::collections::BTreeMap;

#[derive(Clone, Serialize)]
pub(crate) struct ObservationView {
    tick: u64,
    size: u16,
    /// For rendering the vision outline on the teaching board only.
    origin: CellPosition,
    direction: String,
    length: usize,
    cells: Vec<Vec<&'static str>>,
    food: Vec<CellPosition>,
    opponents: Vec<OpponentView>,
    own_body: Vec<CellPosition>,
}
#[derive(Clone, Serialize)]
struct OpponentView {
    id: u32,
    head: Option<CellPosition>,
    body: Vec<CellPosition>,
}
#[derive(Clone, Serialize)]
pub(crate) struct DecisionTrace {
    pub observation: ObservationView,
    pub movement: Option<&'static str>,
    pub variables: BTreeMap<String, String>,
    pub line: Option<usize>,
    pub typed_variables: BTreeMap<String, Value>,
    pub condition: Option<bool>,
    pub condition_line: Option<usize>,
    pub instruction: usize,
    pub complete: bool,
    pub default_forward: bool,
}
impl DecisionTrace {
    pub fn from_frame(observation: ObservationView, frame: &DebugFrame) -> Self {
        let mut budget = 16_384;
        Self {
            observation,
            movement: frame.decision.as_ref().map(|d| d.relative),
            line: frame.location.map(|location| location.line),
            variables: frame
                .variables
                .iter()
                .map(|(name, value)| (name.clone(), value.short_display()))
                .collect(),
            typed_variables: frame
                .variables
                .iter()
                .map(|(name, value)| (name.clone(), typed(value, &mut budget)))
                .collect(),
            condition: frame
                .last_condition
                .as_ref()
                .map(|condition| condition.value),
            condition_line: frame
                .last_condition
                .as_ref()
                .map(|condition| condition.location.line),
            instruction: frame.cursor,
            complete: frame.terminal,
            default_forward: frame.decision.as_ref().is_some_and(|d| d.defaulted),
        }
    }
}

// Один кадр может содержать много ссылок на один и тот же массив. Ограничиваем
// только представление этих коллекций, не DSL и не значения числовых переменных.
// Обрезанные коллекции отмечены явно; обычные учебные программы передаются целиком.
fn items(values: &[DebugValue], budget: &mut usize) -> Vec<Value> {
    let mut list = Vec::new();
    for value in values {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        list.push(typed(value, budget));
    }
    list
}
fn typed(value: &DebugValue, budget: &mut usize) -> Value {
    match value {
        DebugValue::Number(v) => {
            if v.unsigned_abs() > 9_007_199_254_740_991 {
                json!({"kind":"number","value":v.to_string()})
            } else {
                json!({"kind":"number","value":v})
            }
        }
        DebugValue::Bool(v) => json!({"kind":"boolean","value":v}),
        DebugValue::Point(p) => json!({"kind":"point","value":position(*p)}),
        DebugValue::Array(v) => {
            let list = items(v, budget);
            json!({"kind":"array","count":v.len(),"truncated":list.len()!=v.len(),"value":list})
        }
        DebugValue::Opponent { id, head, body } => {
            let list = items(body, budget);
            json!({"kind":"opponent","truncated":list.len()!=body.len(),"value":{"id":id.0,"head":head.map(position),"body":list,"body_count":body.len()}})
        }
        DebugValue::Cell(v) => json!({"kind":"cell","value":v}),
        DebugValue::Null => json!({"kind":"null","value":null}),
    }
}

impl ObservationView {
    pub fn capture(arena: &Arena, size: u16) -> Option<Self> {
        let snapshot = arena.snapshot();
        let player = snapshot.snakes.first()?.id;
        Self::capture_for(&snapshot, player, size, arena.retains_bodies())
    }

    pub(crate) fn capture_for(
        snapshot: &ArenaSnapshot,
        actor: SnakeId,
        size: u16,
        retains_bodies: bool,
    ) -> Option<Self> {
        let view = RelativeObservation::from_snapshot(snapshot, actor, size, retains_bodies)?;
        Self::from_relative(snapshot, actor, view)
    }

    pub(crate) fn from_relative(
        snapshot: &ArenaSnapshot,
        actor: SnakeId,
        view: RelativeObservation,
    ) -> Option<Self> {
        let player = snapshot.snakes.iter().find(|snake| snake.id == actor)?;
        let size = view.size;
        let points = |xs: Vec<Position>| xs.into_iter().map(position).collect::<Vec<_>>();
        let name = |cell| match cell {
            CellState::Empty => "свободно",
            CellState::OutOfBounds | CellState::Obstacle => "стена",
            CellState::Food => "яблоко",
            CellState::OwnHead => "своя_голова",
            CellState::OwnBody => "тело_свое",
            CellState::OtherSnakeHead(_) => "голова_соперника",
            CellState::OtherSnakeBody(_) => "тело_соперника",
        };
        Some(Self {
            tick: snapshot.logical_step,
            length: player.length,
            size,
            origin: position(player.head),
            direction: format!("{:?}", view.direction).to_lowercase(),
            cells: view
                .cells
                .into_iter()
                .map(|row| row.into_iter().map(name).collect())
                .collect(),
            food: points(view.food),
            own_body: points(view.own_body),
            opponents: view
                .opponents
                .into_iter()
                .map(|v| OpponentView {
                    id: v.id.0,
                    head: v.head.map(position),
                    body: points(v.body),
                })
                .collect(),
        })
    }
}
