use super::direction::Direction;

/// Целочисленная координата клетки игрового поля.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position {
    /// Номер столбца, начиная с нуля.
    pub x: i32,
    /// Номер строки, начиная с нуля.
    pub y: i32,
}

impl Position {
    /// Создаёт координату столбца `x` и строки `y`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Возвращает соседнюю клетку или `None` при переполнении координат.
    pub fn stepped(self, direction: Direction) -> Option<Self> {
        let (dx, dy) = direction.delta();
        Some(Self {
            x: self.x.checked_add(dx)?,
            y: self.y.checked_add(dy)?,
        })
    }
}

