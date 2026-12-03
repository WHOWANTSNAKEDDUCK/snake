use serde::{Deserialize, Serialize};

use crate::Direction;

/// Координата клетки: `x` растёт вправо, `y` — вниз.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Position {
    /// Номер столбца, начиная с нуля.
    pub x: i32,
    /// Номер строки, начиная с нуля.
    pub y: i32,
}

impl Position {
    /// Создаёт координату клетки.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Смещает координату; возвращает `None`, если переполнился `i32`.
    pub const fn offset(self, dx: i32, dy: i32) -> Option<Self> {
        let Some(x) = self.x.checked_add(dx) else {
            return None;
        };
        let Some(y) = self.y.checked_add(dy) else {
            return None;
        };
        Some(Self { x, y })
    }

    /// Возвращает соседнюю клетку в указанном направлении.
    pub const fn stepped(self, direction: Direction) -> Option<Self> {
        let (dx, dy) = direction.delta();
        self.offset(dx, dy)
    }

    /// Сумма расстояний по осям. Результат не переполняется для координат `i32`.
    pub fn manhattan_distance(self, other: Self) -> u64 {
        u64::from(self.x.abs_diff(other.x)) + u64::from(self.y.abs_diff(other.y))
    }

    /// Соседние клетки в стабильном порядке `Up`, `Right`, `Down`, `Left`.
    /// Сосед, который нельзя представить типом `i32`, пропускается.
    pub fn neighbors(self) -> impl Iterator<Item = Self> {
        Direction::all()
            .into_iter()
            .filter_map(move |direction| self.stepped(direction))
    }
}
