//! Представление игровой арены для веб-клиента.
use arena_core::{Arena, ArenaSnapshot, MatchState, Position, SnakeStatus};
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum BoardState {
    Running,
    Finished,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct CellPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SnakeView {
    pub id: u32,
    pub name: String,
    pub segments: Vec<CellPosition>,
    pub direction: String,
    pub score: u32,
    pub food_eaten: u32,
    pub steps_alive: u64,
    pub alive: bool,
    pub death_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respawns: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retained: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub waiting_respawn: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ArenaView {
    pub width: u16,
    pub height: u16,
    pub tick: u64,
    pub food: Vec<CellPosition>,
    pub obstacles: Vec<CellPosition>,
    pub snakes: Vec<SnakeView>,
    pub winner: Option<u32>,
    state: BoardState,
}

pub(super) fn position(value: Position) -> CellPosition {
    CellPosition {
        x: value.x,
        y: value.y,
    }
}

fn snapshot_view(snapshot: ArenaSnapshot) -> ArenaView {
    ArenaView {
        width: snapshot.board_width,
        height: snapshot.board_height,
        tick: snapshot.logical_step,
        food: snapshot
            .food
            .into_iter()
            .map(|food| position(food.position))
            .collect(),
        obstacles: snapshot.obstacles.into_iter().map(position).collect(),
        snakes: snapshot
            .snakes
            .into_iter()
            .map(|snake| SnakeView {
                id: snake.id.0,
                name: snake.name,
                segments: snake.segments.into_iter().map(position).collect(),
                direction: format!("{:?}", snake.direction).to_lowercase(),
                score: snake.score,
                food_eaten: snake.food_eaten,
                steps_alive: snake.steps_alive,
                alive: matches!(snake.status, SnakeStatus::Alive),
                energy: None,
                deaths: None,
                respawns: None,
                retained: false,
                waiting_respawn: false,
                death_reason: match snake.status {
                    SnakeStatus::Alive => None,
                    SnakeStatus::Dead(reason) => Some(format!("{reason:?}")),
                },
            })
            .collect(),
        winner: snapshot
            .result
            .as_ref()
            .and_then(|result| result.winner.map(|id| id.0)),
        state: if snapshot.state == MatchState::Finished {
            BoardState::Finished
        } else {
            BoardState::Running
        },
    }
}

pub(super) fn arena_view(arena: &Arena) -> ArenaView {
    let mut view = snapshot_view(arena.snapshot());
    for (row, snake) in view.snakes.iter_mut().zip(arena.snakes()) {
        row.energy = snake.energy();
        if arena.rules().is_some() {
            row.deaths = Some(snake.deaths());
            row.respawns = Some(snake.respawns());
            row.retained = !row.alive && arena.retains_bodies();
            row.waiting_respawn = snake.awaiting_respawn();
            if !row.retained && !row.alive {
                row.segments.clear();
            }
            row.death_reason = snake.death_reason().map(death_message).map(str::to_owned);
        }
    }
    view
}

fn death_message(reason: &arena_core::DeathReason) -> &'static str {
    use arena_core::DeathReason;
    match reason {
        DeathReason::Wall { .. } => "Змейка столкнулась со стеной.",
        DeathReason::Obstacle { .. } => "Змейка столкнулась с препятствием.",
        DeathReason::OwnBody { .. } => "Змейка столкнулась со своим телом.",
        DeathReason::SnakeBody { .. } => "Змейка столкнулась с соперником.",
        DeathReason::HeadCollision { .. } => {
            "Головы столкнулись. При равной максимальной длине выигрыша нет."
        }
        DeathReason::HeadSwap { .. } => "Змейки обменялись клетками голов и выбыли.",
        DeathReason::Starvation => "Змейке не хватило энергии. Попробуй чаще искать еду.",
        DeathReason::BotFailure => "Алгоритм не выдал допустимый ход.",
    }
}
