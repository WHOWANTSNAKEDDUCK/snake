use std::collections::{HashSet, VecDeque};

use arena_core::{BotObservation, Direction, Position, RandomSource, SeededRng};

/// Общий контракт встроенных доверенных демонстрационных алгоритмов.
pub trait DemoBot {
    fn name(&self) -> &'static str;
    fn decide(&mut self, observation: &BotObservation) -> Direction;
}

/// Выбирает любое безопасное по текущему снимку направление воспроизводимо.
pub struct RandomBot {
    rng: SeededRng,
}

impl RandomBot {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: SeededRng::new(seed),
        }
    }
}

impl DemoBot for RandomBot {
    fn name(&self) -> &'static str {
        "Random Bot"
    }

    fn decide(&mut self, observation: &BotObservation) -> Direction {
        choose_random_safe(observation, &mut self.rng)
    }
}

/// Движется к ближайшей еде кратчайшим манхэттенским расстоянием.
#[derive(Default)]
pub struct GreedyBot;

impl DemoBot for GreedyBot {
    fn name(&self) -> &'static str {
        "Greedy Bot"
    }

    fn decide(&mut self, observation: &BotObservation) -> Direction {
        let safe = observation.safe_directions();
        if safe.is_empty() {
            return observation.own_snake.direction;
        }
        let Some(food) = observation
            .food
            .iter()
            .min_by_key(|food| manhattan(observation.own_snake.head, food.position))
        else {
            return safe[0];
        };
        safe.into_iter()
            .min_by_key(|direction| {
                observation
                    .own_snake
                    .head
                    .stepped(*direction)
                    .map(|target| manhattan(target, food.position))
                    .unwrap_or(u32::MAX)
            })
            .unwrap_or(observation.own_snake.direction)
    }
}

/// Выбирает следующий ход по числу доступных клеток flood fill.
#[derive(Default)]
pub struct SurvivalBot;

impl DemoBot for SurvivalBot {
    fn name(&self) -> &'static str {
        "Survival Bot"
    }

    fn decide(&mut self, observation: &BotObservation) -> Direction {
        observation
            .safe_directions()
            .into_iter()
            .max_by_key(|direction| {
                observation
                    .own_snake
                    .head
                    .stepped(*direction)
                    .map(|target| reachable_cells(observation, target))
                    .unwrap_or(0)
            })
            .unwrap_or(observation.own_snake.direction)
    }
}

/// Следует правой стене с приоритетом поворота направо, затем движения прямо.
#[derive(Default)]
pub struct WallFollowerBot;

impl DemoBot for WallFollowerBot {
    fn name(&self) -> &'static str {
        "Wall Follower Bot"
    }

    fn decide(&mut self, observation: &BotObservation) -> Direction {
        let direction = observation.own_snake.direction;
        [
            direction.right(),
            direction,
            direction.left(),
            direction.opposite(),
        ]
        .into_iter()
        .find(|candidate| observation.is_safe(*candidate))
        .unwrap_or(direction)
    }
}

fn choose_random_safe<R: RandomSource>(observation: &BotObservation, rng: &mut R) -> Direction {
    let safe = observation.safe_directions();
    if safe.is_empty() {
        return observation.own_snake.direction;
    }
    let index = (rng.next_u64() % safe.len() as u64) as usize;
    safe[index]
}

fn manhattan(left: Position, right: Position) -> u32 {
    left.x
        .abs_diff(right.x)
        .saturating_add(left.y.abs_diff(right.y))
}

fn reachable_cells(observation: &BotObservation, start: Position) -> usize {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);
    while let Some(position) = queue.pop_front() {
        for direction in Direction::ALL {
            let Some(next) = position.stepped(direction) else {
                continue;
            };
            if visited.contains(&next) {
                continue;
            }
            if !matches!(
                observation.cell_at(next),
                arena_core::CellState::Empty | arena_core::CellState::Food
            ) {
                continue;
            }
            visited.insert(next);
            queue.push_back(next);
        }
    }
    visited.len()
}

#[cfg(test)]
mod tests {
    use arena_core::{Arena, ArenaConfig, BotAction, MatchState, SnakeConfig, SnakeStatus};

    use super::*;

    fn observation() -> BotObservation {
        let config = ArenaConfig {
            width: 12,
            height: 10,
            food_count: 1,
            auto_spawn_food: false,
            initial_food: vec![Position::new(8, 4)],
            starting_snakes: vec![SnakeConfig::straight(
                "test",
                Position::new(3, 4),
                3,
                Direction::Right,
            )
            .unwrap()],
            ..ArenaConfig::default()
        };
        let mut arena = Arena::new(config, 17).unwrap();
        arena.start().unwrap();
        arena.observe(arena_core::SnakeId(1)).unwrap()
    }

    #[test]
    fn random_bot_is_seeded_and_returns_a_valid_direction() {
        let observation = observation();
        let mut first = RandomBot::new(91);
        let mut second = RandomBot::new(91);
        let first_choices: Vec<_> = (0..20).map(|_| first.decide(&observation)).collect();
        let second_choices: Vec<_> = (0..20).map(|_| second.decide(&observation)).collect();
        assert_eq!(first_choices, second_choices);
        assert!(first_choices
            .iter()
            .all(|choice| observation.is_safe(*choice)));
    }

    #[test]
    fn greedy_bot_moves_towards_the_nearest_food() {
        let observation = observation();
        assert_eq!(GreedyBot.decide(&observation), Direction::Right);
    }

    #[test]
    fn survival_bot_uses_only_a_safe_move() {
        let observation = observation();
        assert!(observation.is_safe(SurvivalBot.decide(&observation)));
    }

    #[test]
    fn wall_follower_prefers_the_right_turn_when_open() {
        let observation = observation();
        assert_eq!(WallFollowerBot.decide(&observation), Direction::Down);
    }

    #[test]
    fn demo_bot_actions_can_be_applied_to_an_arena_without_graphics() {
        let mut arena = Arena::new(
            ArenaConfig {
                width: 12,
                height: 10,
                food_count: 0,
                auto_spawn_food: false,
                starting_snakes: vec![SnakeConfig::straight(
                    "wall",
                    Position::new(3, 4),
                    3,
                    Direction::Right,
                )
                .unwrap()],
                ..ArenaConfig::default()
            },
            5,
        )
        .unwrap();
        arena.start().unwrap();
        let observation = arena.observe(arena_core::SnakeId(1)).unwrap();
        let action = BotAction {
            snake_id: arena_core::SnakeId(1),
            direction: WallFollowerBot.decide(&observation),
        };
        arena.step(&[action]).unwrap();
        assert_eq!(arena.snapshot().state, MatchState::Running);
        assert!(matches!(arena.snakes()[0].status(), SnakeStatus::Alive));
    }
}
