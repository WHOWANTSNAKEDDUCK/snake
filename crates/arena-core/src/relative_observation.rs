//! Field of view handed to a player program. All positions are relative to its head.
use crate::{ArenaSnapshot, CellState, Direction, Position, SnakeId, SnakeStatus};

pub const DEFAULT_VISION_SIZE: u16 = 11;
pub const MIN_VISION_SIZE: u16 = 3;
pub const MAX_VISION_SIZE: u16 = 41;

pub const fn valid_vision_size(size: u16) -> bool {
    size >= MIN_VISION_SIZE && size <= MAX_VISION_SIZE && size % 2 == 1
}

/// No entry is emitted for a fully hidden opponent. Body excludes a living head.
/// For an eliminated snake whose body remains on the arena, all visible segments
/// are body cells (including the former head).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleOpponent {
    pub id: SnakeId,
    pub head: Option<Position>,
    pub body: Vec<Position>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelativeObservation {
    pub size: u16,
    /// Host metadata for converting a relative turn to a core action; not a DSL variable.
    pub direction: Direction,
    /// Indexed as [y + radius][x + radius]. +Y is forward; +X is right.
    pub cells: Vec<Vec<CellState>>,
    pub food: Vec<Position>,
    pub opponents: Vec<VisibleOpponent>,
    /// Visible segments of the observer, excluding the head at (0, 0).
    pub own_body: Vec<Position>,
}

impl RelativeObservation {
    /// Unknown outside the viewing square; OutOfBounds is a visible board boundary.
    pub fn cell_at(&self, position: Position) -> Option<CellState> {
        let r = i32::from(self.size / 2);
        let y = usize::try_from(position.y.checked_add(r)?).ok()?;
        let x = usize::try_from(position.x.checked_add(r)?).ok()?;
        self.cells.get(y)?.get(x).copied()
    }

    /// Build a view from an immutable pre-step snapshot. Rows go from rear to front.
    /// No board dimensions, global coordinates or hidden object metadata are retained.
    pub fn from_snapshot(
        snapshot: &ArenaSnapshot,
        snake_id: SnakeId,
        vision_size: u16,
        retains_bodies: bool,
    ) -> Option<Self> {
        if !valid_vision_size(vision_size) {
            return None;
        }
        let own = snapshot.snakes.iter().find(|s| {
            s.id == snake_id && s.status == SnakeStatus::Alive && !s.segments.is_empty()
        })?;
        let r = i32::from(vision_size / 2);
        let (fx, fy) = own.direction.delta();
        let (rx, ry) = own.direction.right().delta();
        let local = |p: Position| {
            let dx = p.x.checked_sub(own.head.x)?;
            let dy = p.y.checked_sub(own.head.y)?;
            if !(-r..=r).contains(&dx)
                || !(-r..=r).contains(&dy)
                || p.x < 0
                || p.y < 0
                || p.x >= i32::from(snapshot.board_width)
                || p.y >= i32::from(snapshot.board_height)
            {
                return None;
            }
            Some(Position::new(dx * rx + dy * ry, dx * fx + dy * fy))
        };
        let mut cells: Vec<Vec<CellState>> = (-r..=r)
            .map(|y| {
                (-r..=r)
                    .map(|x| {
                        let wx = i64::from(own.head.x) + i64::from(x * rx + y * fx);
                        let wy = i64::from(own.head.y) + i64::from(x * ry + y * fy);
                        if (0..i64::from(snapshot.board_width)).contains(&wx)
                            && (0..i64::from(snapshot.board_height)).contains(&wy)
                        {
                            CellState::Empty
                        } else {
                            CellState::OutOfBounds
                        }
                    })
                    .collect()
            })
            .collect();
        let mut put = |p: Position, c| {
            cells[(p.y + r) as usize][(p.x + r) as usize] = c;
        };
        for p in snapshot.obstacles.iter().copied().filter_map(local) {
            put(p, CellState::Obstacle);
        }
        let mut food: Vec<_> = snapshot
            .food
            .iter()
            .filter_map(|f| local(f.position))
            .collect();
        sort_positions(&mut food);
        for &p in &food {
            put(p, CellState::Food);
        }
        let mut opponents = Vec::new();
        for other in snapshot
            .snakes
            .iter()
            .filter(|s| s.id != snake_id && (retains_bodies || s.status == SnakeStatus::Alive))
        {
            let alive = other.status == SnakeStatus::Alive;
            let head = if alive {
                other.segments.first().copied().and_then(local)
            } else {
                None
            };
            let mut body: Vec<_> = other
                .segments
                .iter()
                .skip(usize::from(alive))
                .copied()
                .filter_map(local)
                .collect();
            sort_positions(&mut body);
            for &p in &body {
                put(p, CellState::OtherSnakeBody(other.id));
            }
            if let Some(p) = head {
                put(p, CellState::OtherSnakeHead(other.id));
            }
            if head.is_some() || !body.is_empty() {
                opponents.push(VisibleOpponent {
                    id: other.id,
                    head,
                    body,
                });
            }
        }
        opponents.sort_by_key(|s| s.id);
        let mut own_body: Vec<_> = own
            .segments
            .iter()
            .skip(1)
            .copied()
            .filter_map(local)
            .collect();
        sort_positions(&mut own_body);
        for &p in &own_body {
            put(p, CellState::OwnBody);
        }
        put(Position::new(0, 0), CellState::OwnHead);
        Some(Self {
            size: vision_size,
            direction: own.direction,
            cells,
            food,
            opponents,
            own_body,
        })
    }
}

/// Coordinate order, not original segment order (which can reveal offscreen paths).
fn sort_positions(points: &mut Vec<Position>) {
    points.sort_unstable_by_key(|p| (p.y, p.x));
    points.dedup();
}
