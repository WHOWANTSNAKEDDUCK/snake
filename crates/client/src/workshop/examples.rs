#[derive(Clone, Copy)]
pub(super) struct Example {
    pub file: &'static str,
    pub title: &'static str,
    pub level: &'static str,
    pub description: &'static str,
    pub concepts: &'static str,
    pub source: &'static str,
}

pub(super) const EXAMPLES: [Example; 6] = [
    Example {
        file: "01_first_move.rs",
        title: "Первый ход",
        level: "Начальный",
        description: "Возвращает фиксированное направление и знакомит с decide.",
        concepts: "функции, enum",
        source: include_str!("../../../../bots/sdk-examples/01_first_move.rs"),
    },
    Example {
        file: "02_follow_food.rs",
        title: "Следуем к еде",
        level: "Начальный",
        description: "Выбирает ход к ближайшему объекту еды.",
        concepts: "Option, if, переменные",
        source: include_str!("../../../../bots/sdk-examples/02_follow_food.rs"),
    },
    Example {
        file: "03_avoid_walls.rs",
        title: "Избегаем стен",
        level: "Начальный",
        description: "Проверяет границы и очевидные препятствия перед ходом.",
        concepts: "условия, методы, логика",
        source: include_str!("../../../../bots/sdk-examples/03_avoid_walls.rs"),
    },
    Example {
        file: "04_safe_moves.rs",
        title: "Безопасные ходы",
        level: "Средний",
        description: "Перебирает варианты и выбирает допустимый следующий ход.",
        concepts: "массивы, циклы, ссылки",
        source: include_str!("../../../../bots/sdk-examples/04_safe_moves.rs"),
    },
    Example {
        file: "05_survival.rs",
        title: "Оценка пространства",
        level: "Продвинутый",
        description: "Самостоятельно оценивает доступное пространство вокруг змейки.",
        concepts: "коллекции, функции, Flood Fill",
        source: include_str!("../../../../bots/sdk-examples/05_survival.rs"),
    },
    Example {
        file: "06_pathfinder.rs",
        title: "Поиск пути",
        level: "Продвинутый",
        description: "Находит маршрут к еде с помощью BFS и детерминированных соседей.",
        concepts: "VecDeque, HashSet, BFS",
        source: include_str!("../../../../bots/sdk-examples/06_pathfinder.rs"),
    },
];
