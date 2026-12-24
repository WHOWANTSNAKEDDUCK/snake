//! Deterministic automatic placement for the empty demonstration arena.
use std::collections::HashSet;

use crate::{ConfigError, Direction, Position, SnakeConfig};

#[derive(Clone)]
struct Placement {
    snake: SnakeConfig,
    /// Entire start body plus the required unoccupied first target.
    footprint: Vec<Position>,
    /// Doubled center of the reserved footprint (integer half-cell precision).
    anchor: Position,
    runway: i32,
}

fn distance2(a: Position, b: Position) -> i32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

fn candidate(
    width: i32,
    height: i32,
    start: Position,
    direction: Direction,
    length: usize,
) -> Option<Placement> {
    let (dx, dy) = direction.delta();
    let mut footprint = Vec::with_capacity(length + 1);
    for i in 0..=length as i32 {
        let p = Position::new(start.x + dx * i, start.y + dy * i);
        if !(0..width).contains(&p.x) || !(0..height).contains(&p.y) {
            return None;
        }
        footprint.push(p);
    }
    let head = footprint[length - 1];
    let front = footprint[length];
    let runway = match direction {
        Direction::Up => front.y + 1,
        Direction::Right => width - front.x,
        Direction::Down => height - front.y,
        Direction::Left => front.x + 1,
    };
    Some(Placement {
        snake: SnakeConfig::straight("demo", head, length, direction)?,
        footprint,
        anchor: Position::new(start.x + front.x, start.y + front.y),
        runway,
    })
}

fn choose_spread(
    candidates: &[Placement],
    count: usize,
    center: Position,
) -> Option<Vec<Placement>> {
    let mut chosen: Vec<Placement> = Vec::with_capacity(count);
    let mut occupied = HashSet::new();
    for _ in 0..count {
        let next = candidates
            .iter()
            .filter(|c| c.footprint.iter().all(|p| !occupied.contains(p)))
            .max_by_key(|c| {
                let (min_distance, sum_distance) = if chosen.is_empty() {
                    let distance = distance2(c.anchor, center);
                    // A single student starts toward the center; a group starts apart.
                    let score = if count == 1 { -distance } else { distance };
                    (score, score)
                } else {
                    let distances = chosen.iter().map(|p| distance2(c.anchor, p.anchor));
                    (distances.clone().min().unwrap_or(0), distances.sum::<i32>())
                };
                (min_distance, sum_distance, c.runway)
            })?;
        occupied.extend(next.footprint.iter().copied());
        chosen.push(next.clone());
    }
    Some(chosen)
}

/// Pack disjoint horizontal footprints and use any unused strip for vertical ones,
/// or vice versa. This fallback avoids false failures from greedy spreading on
/// small, awkwardly sized boards.
fn packed_candidates(w: i32, h: i32, length: usize, horizontal_first: bool) -> Vec<Placement> {
    let span = length as i32 + 1;
    let mut packed = Vec::new();
    let mut add = |a: Position, b: Position, first: Direction, second: Direction| {
        if let Some(p) = candidate(w, h, a, first, length) {
            packed.push(p);
        }
        if let Some(p) = candidate(w, h, b, second, length) {
            packed.push(p);
        }
    };
    if horizontal_first {
        let edge = w / span * span;
        for y in 0..h {
            for x in (0..edge).step_by(span as usize) {
                add(
                    Position::new(x, y),
                    Position::new(x + span - 1, y),
                    Direction::Right,
                    Direction::Left,
                );
            }
        }
        for x in edge..w {
            for y in (0..h / span * span).step_by(span as usize) {
                add(
                    Position::new(x, y),
                    Position::new(x, y + span - 1),
                    Direction::Down,
                    Direction::Up,
                );
            }
        }
    } else {
        let edge = h / span * span;
        for x in 0..w {
            for y in (0..edge).step_by(span as usize) {
                add(
                    Position::new(x, y),
                    Position::new(x, y + span - 1),
                    Direction::Down,
                    Direction::Up,
                );
            }
        }
        for y in edge..h {
            for x in (0..w / span * span).step_by(span as usize) {
                add(
                    Position::new(x, y),
                    Position::new(x + span - 1, y),
                    Direction::Right,
                    Direction::Left,
                );
            }
        }
    }
    packed
}

/// Place 1–8 equal-length snakes on an unobstructed demo field (4–40 by 4–40).
/// Each start has its own body and next cell; no two footprints intersect. The
/// deterministic greedy spread favors distant starts and a longer forward runway.
pub fn demo_starts(
    width: u16,
    height: u16,
    participants: usize,
    length: usize,
) -> Result<Vec<SnakeConfig>, ConfigError> {
    if !(4..=40).contains(&width) || !(4..=40).contains(&height) {
        return Err(ConfigError::InvalidDimensions);
    }
    if !(1..=8).contains(&participants)
        || length == 0
        || length >= usize::from(width.max(height))
        || (length + 1) * participants > usize::from(width) * usize::from(height)
    {
        return Err(ConfigError::InvalidDemoPlacement);
    }
    let (w, h) = (i32::from(width), i32::from(height));
    let center = Position::new(w - 1, h - 1);
    let all: Vec<_> = (0..h)
        .flat_map(|y| {
            (0..w).flat_map(move |x| {
                Direction::ALL
                    .into_iter()
                    .filter_map(move |d| candidate(w, h, Position::new(x, y), d, length))
            })
        })
        .collect();
    let selected = choose_spread(&all, participants, center)
        .or_else(|| choose_spread(&packed_candidates(w, h, length, true), participants, center))
        .or_else(|| {
            choose_spread(
                &packed_candidates(w, h, length, false),
                participants,
                center,
            )
        })
        .ok_or(ConfigError::InvalidDemoPlacement)?;
    Ok(selected
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let mut snake = p.snake;
            snake.name = format!("Игрок {}", i + 1);
            snake
        })
        .collect())
}
