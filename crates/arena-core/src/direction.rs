/// Одно из четырёх ортогональных направлений движения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Смещение на строку вверх.
    Up,
    /// Смещение на строку вниз.
    Down,
    /// Смещение на столбец влево.
    Left,
    /// Смещение на столбец вправо.
    Right,
}

impl Direction {
    /// Все направления в стабильном порядке для детерминированных алгоритмов.
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// Смещение координат при движении на одну клетку.
    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }

    /// Направление, противоположное текущему.
    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Направление после поворота направо.
    pub const fn right(self) -> Self {
        match self {
            Self::Up => Self::Right,
            Self::Right => Self::Down,
            Self::Down => Self::Left,
            Self::Left => Self::Up,
        }
    }

    /// Направление после поворота налево.
    pub const fn left(self) -> Self {
        self.right().opposite()
    }
}

