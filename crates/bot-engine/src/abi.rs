use arena_core::{BotObservation, Direction};

use crate::BotError;

/// Версия минимального контракта между хостом и WASM-ботом.
pub const ABI_VERSION: i32 = 1;

/// ABI v2 передаёт сериализованный `snake_sdk::GameState` через линейную память.
pub const SDK_ABI_VERSION: i32 = 2;

/// Входные значения ABI v1. Координаты еды равны `-1, -1`, если еды нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotInput {
    /// Координата головы по X.
    pub head_x: i32,
    /// Координата головы по Y.
    pub head_y: i32,
    /// Координата ближайшей по манхэттенскому расстоянию еды по X или -1.
    pub food_x: i32,
    /// Координата ближайшей по манхэттенскому расстоянию еды по Y или -1.
    pub food_y: i32,
    /// Направление движения в числовом формате ABI v1.
    pub current_direction: i32,
    /// Биты допустимых направлений: bit 0 Up, bit 1 Right, bit 2 Down, bit 3 Left.
    pub allowed_moves: i32,
}

impl BotInput {
    /// Создаёт компактный ввод из неизменяемого наблюдения арены.
    pub fn from_observation(observation: &BotObservation) -> Self {
        let head = observation.own_snake.head;
        let nearest_food = observation.food.iter().min_by_key(|food| {
            let distance = head
                .x
                .abs_diff(food.position.x)
                .saturating_add(head.y.abs_diff(food.position.y));
            (distance, food.position.x, food.position.y)
        });
        let (food_x, food_y) = nearest_food
            .map(|food| (food.position.x, food.position.y))
            .unwrap_or((-1, -1));
        let allowed_moves = Direction::ALL.into_iter().fold(0, |mask, direction| {
            if observation.is_safe(direction) {
                mask | (1 << direction_to_abi(direction))
            } else {
                mask
            }
        });

        Self {
            head_x: head.x,
            head_y: head.y,
            food_x,
            food_y,
            current_direction: direction_to_abi(observation.own_snake.direction),
            allowed_moves,
        }
    }

    pub(crate) const fn is_allowed(self, direction: Direction) -> bool {
        self.allowed_moves & (1 << direction_to_abi(direction)) != 0
    }

    pub(crate) fn validate(self) -> Result<(), BotError> {
        if self.head_x < 0 || self.head_y < 0 {
            return Err(BotError::InvalidBotInput(
                "координаты головы должны быть неотрицательными",
            ));
        }
        if direction_from_abi(self.current_direction).is_none() {
            return Err(BotError::InvalidBotInput(
                "код текущего направления вне диапазона 0..=3",
            ));
        }
        if self.allowed_moves < 0 || self.allowed_moves & !0b1111 != 0 {
            return Err(BotError::InvalidBotInput(
                "маска содержит биты вне диапазона 0..=3",
            ));
        }
        let no_food = self.food_x == -1 && self.food_y == -1;
        let has_food = self.food_x >= 0 && self.food_y >= 0;
        if !no_food && !has_food {
            return Err(BotError::InvalidBotInput(
                "еда должна иметь две неотрицательные координаты или sentinel -1, -1",
            ));
        }
        Ok(())
    }
}

/// Решение и счётчик успешных вызовов конкретного экземпляра.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotDecision {
    /// Выбранное направление движения.
    pub direction: Direction,
    /// Число вызовов decide, успешно завершившихся к этому моменту.
    pub successful_calls: u64,
}

/// Явное преобразование направления арены в стабильные целые числа ABI v1.
pub const fn direction_to_abi(direction: Direction) -> i32 {
    match direction {
        Direction::Up => 0,
        Direction::Right => 1,
        Direction::Down => 2,
        Direction::Left => 3,
    }
}

/// Проверяет и преобразует целое число, возвращённое модулем.
pub const fn direction_from_abi(value: i32) -> Option<Direction> {
    match value {
        0 => Some(Direction::Up),
        1 => Some(Direction::Right),
        2 => Some(Direction::Down),
        3 => Some(Direction::Left),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use arena_core::{Food, FoodKind, Position, SnakeId, SnakeSnapshot, SnakeStatus};

    use super::*;

    #[test]
    fn abi_direction_mapping_is_explicit_and_stable() {
        assert_eq!(direction_to_abi(Direction::Up), 0);
        assert_eq!(direction_to_abi(Direction::Right), 1);
        assert_eq!(direction_to_abi(Direction::Down), 2);
        assert_eq!(direction_to_abi(Direction::Left), 3);
        assert_eq!(direction_from_abi(-1), None);
        assert_eq!(direction_from_abi(4), None);
    }

    #[test]
    fn observation_projection_uses_nearest_food_and_safe_move_bits() {
        let observation = BotObservation {
            board_width: 10,
            board_height: 10,
            own_snake: SnakeSnapshot {
                id: SnakeId(1),
                name: "bot".to_owned(),
                head: Position::new(3, 3),
                segments: vec![Position::new(3, 3), Position::new(2, 3)],
                direction: Direction::Right,
                length: 2,
                score: 0,
                food_eaten: 0,
                steps_alive: 0,
                status: SnakeStatus::Alive,
            },
            other_snakes: Vec::new(),
            food: vec![
                Food {
                    position: Position::new(5, 3),
                    kind: FoodKind::Normal,
                },
                Food {
                    position: Position::new(3, 5),
                    kind: FoodKind::Normal,
                },
            ],
            obstacles: vec![Position::new(4, 3)],
            logical_step: 0,
            energy: None,
        };
        let input = BotInput::from_observation(&observation);
        assert_eq!((input.head_x, input.head_y), (3, 3));
        assert_eq!((input.food_x, input.food_y), (3, 5));
        assert_eq!(input.current_direction, 1);
        assert_eq!(input.allowed_moves, (1 << 0) | (1 << 2));

        let no_food = BotObservation {
            food: Vec::new(),
            ..observation
        };
        let input = BotInput::from_observation(&no_food);
        assert_eq!((input.food_x, input.food_y), (-1, -1));
        assert!(input.validate().is_ok());
    }
}
