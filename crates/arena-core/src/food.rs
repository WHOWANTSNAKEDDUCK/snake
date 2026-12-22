//! Размещение еды и воспроизводимый генератор случайных чисел.

use std::collections::HashSet;

use super::{board::Board, position::Position};

/// Поддерживаемые типы еды. Новые виды могут добавляться игровыми режимами.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FoodKind {
    /// Стандартная еда, очки за которую задаются конфигурацией.
    Normal,
}

/// Игровой объект еды.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Food {
    /// Клетка, занятая едой.
    pub position: Position,
    /// Вид еды для правил режима и отрисовки.
    pub kind: FoodKind,
}

/// Минимальный интерфейс воспроизводимого источника случайности.
pub trait RandomSource {
    /// Возвращает следующее псевдослучайное 64-битное значение.
    fn next_u64(&mut self) -> u64;
}

/// Компактный детерминированный генератор, инициализируемый seed.
#[derive(Clone, Debug)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }
}

impl RandomSource for SeededRng {
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }
}

/// Выбирает свободную клетку конечным перебором без случайного цикла поиска.
pub fn spawn_food<R: RandomSource>(
    board: &Board,
    occupied: &HashSet<Position>,
    rng: &mut R,
) -> Option<Food> {
    let free: Vec<_> = board
        .all_positions()
        .filter(|position| board.is_free(*position, occupied))
        .collect();
    if free.is_empty() {
        return None;
    }
    let index = (rng.next_u64() % free.len() as u64) as usize;
    Some(Food {
        position: free[index],
        kind: FoodKind::Normal,
    })
}
