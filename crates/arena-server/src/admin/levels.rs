use std::collections::{HashSet, VecDeque};

use arena_core::{
    ArenaConfig, ConfigError, Direction, Position, RandomSource, SeededRng, SnakeConfig,
    SnakeConfigError, TrainingObjective,
};
use serde::{Deserialize, Serialize};
use snake_dsl::{Features, Limits, Program};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub(super) struct Point {
    pub x: i32,
    pub y: i32,
}

impl From<Point> for Position {
    fn from(value: Point) -> Self {
        Self::new(value.x, value.y)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Heading {
    Up,
    Right,
    Down,
    Left,
}

impl From<Heading> for Direction {
    fn from(value: Heading) -> Self {
        match value {
            Heading::Up => Self::Up,
            Heading::Right => Self::Right,
            Heading::Down => Self::Down,
            Heading::Left => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct Start {
    pub cell: Point,
    pub direction: Heading,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Difficulty {
    Beginner,
    Intermediate,
    Advanced,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Objective {
    Score,
    Reach { cell: Point },
    Food { count: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LevelDraft {
    pub title: String,
    pub description: String,
    pub difficulty: Difficulty,
    pub loops: bool,
    pub conditions: bool,
    pub logic: bool,
    pub starter: String,
    pub writing_seconds: u32,
    pub width: u16,
    pub height: u16,
    pub players: usize,
    pub length: usize,
    pub max_steps: u64,
    pub ticks_per_second: u16,
    pub food_target: usize,
    pub refill_food: bool,
    pub seed: u32,
    pub last_survivor: bool,
    pub objective: Objective,
    pub obstacles: Vec<Point>,
    pub food: Vec<Point>,
    pub starts: Vec<Start>,
}

impl LevelDraft {
    pub fn features(&self) -> Features {
        Features {
            loops: self.loops,
            conditions: self.conditions,
            logic: self.logic,
        }
    }

    pub fn difficulty_label(&self) -> &'static str {
        match self.difficulty {
            Difficulty::Beginner => "Начальный",
            Difficulty::Intermediate => "Средний",
            Difficulty::Advanced => "Продвинутый",
        }
    }

    pub fn goal(&self) -> Option<Point> {
        if let Objective::Reach { cell } = self.objective {
            Some(cell)
        } else {
            None
        }
    }

    pub fn criterion(&self) -> String {
        match self.objective {
            Objective::Score => "Набрать как можно больше очков".into(),
            Objective::Reach { .. } => "Достичь отмеченной клетки".into(),
            Objective::Food { count } => format!("Собрать еды: {count}"),
        }
    }

    fn contains(&self, cell: Point) -> bool {
        (0..i32::from(self.width)).contains(&cell.x)
            && (0..i32::from(self.height)).contains(&cell.y)
    }

    pub fn config(&self) -> Result<ArenaConfig, String> {
        if !(1..=80).contains(&self.title.trim().chars().count())
            || !(1..=3000).contains(&self.description.trim().chars().count())
        {
            return Err("Название должно содержать 1–80 символов, описание — 1–3000.".into());
        }
        if !(4..=40).contains(&self.width) || !(4..=40).contains(&self.height) {
            return Err("Ширина и высота должны быть от 4 до 40 клеток.".into());
        }
        if !(1..=arena_core::config::MAX_SNAKES).contains(&self.players)
            || self.starts.len() != self.players
        {
            return Err("Укажи от 1 до 30 участников и ровно один старт на каждого.".into());
        }
        if !(1..=12).contains(&self.length)
            || !(1..=5000).contains(&self.max_steps)
            || !(1..=20).contains(&self.ticks_per_second)
            || !(10..=7200).contains(&self.writing_seconds)
        {
            return Err(
                "Допустимы длина 1–12, 1–5000 шагов, 1–20 шагов/с и время 10–7200 секунд.".into(),
            );
        }
        if self.food_target > 100
            || (!self.refill_food && self.food_target != 0)
            || (self.refill_food && self.food_target == 0)
        {
            return Err("Для пополнения задай 1–100 объектов еды. При фиксированной еде оставь количество пополнения равным нулю.".into());
        }
        if (self.loops && matches!(self.difficulty, Difficulty::Beginner))
            || (self.conditions && !matches!(self.difficulty, Difficulty::Advanced))
            || (self.logic && !self.conditions)
        {
            return Err("Выбранные конструкции DSL недоступны на этом уровне сложности.".into());
        }
        if !self.starter.trim().is_empty() {
            Program::check(&self.starter, self.features(), Limits::default())
                .map_err(|error| format!("Стартовый пример. {error}"))?;
        }
        if self.starts.iter().any(|start| !self.contains(start.cell)) {
            return Err("Стартовая позиция за границей поля.".into());
        }
        let starting_snakes = self
            .starts
            .iter()
            .enumerate()
            .map(|(index, start)| {
                SnakeConfig::straight(
                    format!("Змейка {}", index + 1),
                    start.cell.into(),
                    self.length,
                    start.direction.into(),
                )
                .ok_or_else(|| format!("Не удалось построить стартовое тело змейки {}.", index + 1))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let training_objective = match self.objective {
            Objective::Score => None,
            Objective::Reach { cell } => Some(TrainingObjective::Reach(cell.into())),
            Objective::Food { count } => {
                if count == 0
                    || count > 100
                    || u64::from(count) > self.max_steps
                    || (!self.refill_food && count as usize > self.food.len())
                {
                    return Err(
                        "Цель по еде недостижима при заданном количестве еды или шагов.".into(),
                    );
                }
                Some(TrainingObjective::EatFood(count))
            }
        };
        let config = ArenaConfig {
            width: self.width,
            height: self.height,
            initial_snake_length: self.length,
            ticks_per_second: self.ticks_per_second,
            max_steps: self.max_steps,
            food_count: self.food_target,
            max_snakes: self.players,
            auto_spawn_food: self.refill_food,
            end_when_one_snake_remains: self.last_survivor,
            obstacles: self.obstacles.iter().copied().map(Into::into).collect(),
            initial_food: self.food.iter().copied().map(Into::into).collect(),
            starting_snakes,
            training_objective,
            ..ArenaConfig::default()
        };
        config.validate().map_err(explain)?;
        let free = usize::from(self.width) * usize::from(self.height)
            - self.obstacles.len()
            - self.players * self.length;
        if free == 0 || self.food_target > free {
            return Err(
                "На поле недостаточно свободных клеток для движения или появления еды.".into(),
            );
        }
        if let Some(goal) = self.goal() {
            if !self.contains(goal)
                || self.food.contains(&goal)
                || self.obstacles.contains(&goal)
                || config
                    .starting_snakes
                    .iter()
                    .any(|snake| snake.segments.contains(&goal.into()))
            {
                return Err("Цель должна быть на свободной клетке внутри поля.".into());
            }
            if self
                .starts
                .iter()
                .any(|start| !self.reaches(start.cell, goal))
            {
                return Err(
                    "От одного из стартов нет геометрического пути к цели за заданное число шагов."
                        .into(),
                );
            }
        }
        Ok(config)
    }

    fn reaches(&self, start: Point, goal: Point) -> bool {
        let blocked: HashSet<_> = self.obstacles.iter().copied().collect();
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([(start, 0)]);
        while let Some((cell, distance)) = queue.pop_front() {
            if cell == goal {
                return true;
            }
            if distance == self.max_steps {
                continue;
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let next = Point {
                    x: cell.x + dx,
                    y: cell.y + dy,
                };
                if self.contains(next) && !blocked.contains(&next) && seen.insert(next) {
                    queue.push_back((next, distance + 1));
                }
            }
        }
        false
    }
}

/// Порядок слотов для участников, заранее отсортированных по постоянному ID.
pub(super) fn shuffled_starts(config: &mut ArenaConfig, seed: u64) {
    let mut random = SeededRng::new(seed);
    for i in (1..config.starting_snakes.len()).rev() {
        config
            .starting_snakes
            .swap(i, (random.next_u64() % (i as u64 + 1)) as usize);
    }
}

fn explain(error: ConfigError) -> String {
    match error {
        ConfigError::UnsafeFirstStep(reason) => match reason {
            SnakeConfigError::Wall(index) => {
                format!("Первый ход змейки {} ведёт за границу поля.", index.0 + 1)
            }
            SnakeConfigError::Obstacle(index) => {
                format!("Первый ход змейки {} ведёт в препятствие.", index.0 + 1)
            }
            SnakeConfigError::Body(index) => {
                format!("Первый ход змейки {} ведёт в тело.", index.0 + 1)
            }
            SnakeConfigError::SharedHeadTarget(a, b) | SnakeConfigError::HeadSwap(a, b) => {
                format!("Первые ходы змеек {} и {} конфликтуют.", a.0 + 1, b.0 + 1)
            }
        },
        ConfigError::OverlappingSnakes(_) => "Стартовые тела змеек пересекаются.".into(),
        ConfigError::SnakeOnObstacle(_) => "Стартовое тело перекрывает препятствие.".into(),
        ConfigError::SnakeOutOfBounds(_) => "Часть стартового тела выходит за границу поля.".into(),
        ConfigError::FoodOnSnake(_) | ConfigError::FoodOnObstacle(_) => {
            "Еда перекрывает тело змейки или препятствие.".into()
        }
        ConfigError::FoodOutOfBounds(_) | ConfigError::ObstacleOutOfBounds(_) => {
            "Еда или препятствие за границей поля.".into()
        }
        ConfigError::DuplicateFood(_) | ConfigError::DuplicateObstacle(_) => {
            "На карте повторяются координаты объектов.".into()
        }
        _ => {
            "Начальная конфигурация арены недопустима. Проверь размеры и стартовые позиции.".into()
        }
    }
}

pub(super) fn templates() -> Vec<LevelDraft> {
    let p = |x, y| Point { x, y };
    let base = LevelDraft {
        title: "Первые шаги".into(),
        description: "Доведи змейку до цели четырьмя командами вправо.".into(),
        difficulty: Difficulty::Beginner,
        loops: false,
        conditions: false,
        logic: false,
        starter: "вправо\nвправо\nвправо\nвправо".into(),
        writing_seconds: 120,
        width: 10,
        height: 7,
        players: 1,
        length: 2,
        max_steps: 20,
        ticks_per_second: 4,
        food_target: 0,
        refill_food: false,
        seed: 42,
        last_survivor: false,
        objective: Objective::Reach { cell: p(5, 2) },
        obstacles: vec![],
        food: vec![],
        starts: vec![Start {
            cell: p(1, 2),
            direction: Heading::Right,
        }],
    };
    vec![
        base.clone(),
        LevelDraft { title: "Дорога к цели".into(), description: "Обойди стенку сверху. Цель находится за стенкой.".into(),
            obstacles: vec![p(4,2), p(4,3), p(4,4)], objective: Objective::Reach { cell: p(6,2) },
            starter: "вправо\nвправо\nвверх\nвправо\nвправо\nвправо\nвниз".into(), ..base.clone() },
        LevelDraft { title: "Повторение маршрута".into(), description: "Запиши отрезки вправо и вниз двумя циклами.".into(),
            difficulty: Difficulty::Intermediate, loops: true, objective: Objective::Reach { cell: p(6,5) },
            starter: "повторить 5 раз\n    вправо\nконец\nповторить 3 раз\n    вниз\nконец".into(), ..base.clone() },
        LevelDraft { title: "Лабиринт".into(), description: "Иди вправо, пока там свободно. Перед перегородкой найди путь сверху.".into(),
            difficulty: Difficulty::Advanced, loops: true, conditions: true, logic: true,
            obstacles: vec![p(4,2), p(4,3), p(4,4), p(4,5), p(5,4), p(6,4)],
            objective: Objective::Reach { cell: p(8,1) },
            starter: "пока справа свободно\n    вправо\nконец\nвверх\nпока справа свободно\n    вправо\nконец".into(), ..base.clone() },
        LevelDraft { title: "Охота за едой".into(), description: "Собери как можно больше ягод за восемь шагов. Сравни маршруты по очкам.".into(),
            difficulty: Difficulty::Advanced, loops: true, conditions: true, logic: true,
            food: vec![p(2,2), p(3,2), p(5,2), p(7,2)], max_steps: 8, objective: Objective::Score,
            starter: "повторять всегда\n    если справа еда или справа свободно и не справа препятствие\n        вправо\n    иначе\n        вниз\n    конец\nконец".into(), ..base.clone() },
        LevelDraft { title: "Королевская битва".into(), description: "Две змейки стартуют зеркально. Собирай ягоды и избегай встречных столкновений.".into(),
            difficulty: Difficulty::Advanced, loops: true, conditions: true, logic: true,
            players: 2, last_survivor: true, objective: Objective::Score, food: vec![p(2,2), p(7,2)],
            starts: vec![Start { cell: p(1,2), direction: Heading::Right }, Start { cell: p(8,2), direction: Heading::Left }],
            starter: "повторять всегда\n    если справа еда\n        вправо\n    иначе если слева еда\n        влево\n    иначе если снизу свободно\n        вниз\n    иначе\n        вверх\n    конец\nконец".into(), ..base },
    ]
}

pub(super) fn demo_levels() -> Vec<LevelDraft> {
    let mut level = templates().remove(0);
    level.width = 18;
    level.height = 12;
    level.players = 4;
    level.length = 2;
    level.starts = vec![
        Start {
            cell: Point { x: 2, y: 2 },
            direction: Heading::Right,
        },
        Start {
            cell: Point { x: 15, y: 9 },
            direction: Heading::Left,
        },
        Start {
            cell: Point { x: 2, y: 9 },
            direction: Heading::Right,
        },
        Start {
            cell: Point { x: 15, y: 2 },
            direction: Heading::Left,
        },
    ];
    level.starter.clear();
    level.objective = Objective::Score;
    level.max_steps = 22;
    level.ticks_per_second = 4;
    level.writing_seconds = 90;
    level.refill_food = true;
    level.food_target = 8;
    level.title = "Демо · Первый маршрут".into();
    level.description =
        "Доведи змейку до ягоды прямыми командами. Смотри на её старт и направление.".into();
    level.food = vec![
        Point { x: 4, y: 2 },
        Point { x: 13, y: 2 },
        Point { x: 4, y: 9 },
        Point { x: 13, y: 9 },
    ];
    let mut second = level.clone();
    second.title = "Демо · Повтори маршрут".into();
    second.description = "Запиши прямые участки циклами. Выбирай маршрут по своему старту.".into();
    second.difficulty = Difficulty::Intermediate;
    second.loops = true;
    second.seed = 73;
    let mut third = second.clone();
    third.title = "Демо · Охота за ягодами".into();
    third.description =
        "Проверяй клетки, обходи препятствия и собирай ягоды. Учитывай другие змейки.".into();
    third.difficulty = Difficulty::Advanced;
    third.conditions = true;
    third.logic = true;
    third.seed = 91;
    third.obstacles = vec![
        Point { x: 8, y: 5 },
        Point { x: 9, y: 5 },
        Point { x: 8, y: 6 },
        Point { x: 9, y: 6 },
    ];
    vec![level, second, third]
}

#[cfg(test)]
mod demo_tests {
    use super::*;
    use arena_core::{Arena, MatchState, SnakeStatus};
    use snake_dsl::step_arena;
    use std::collections::BTreeMap;

    #[test]
    fn demonstration_solutions_run_until_the_match_finishes() {
        let sources = [
            [
                include_str!("../../../../bots/demo/01-east.snake"),
                include_str!("../../../../bots/demo/01-west.snake"),
            ],
            [
                include_str!("../../../../bots/demo/02-east.snake"),
                include_str!("../../../../bots/demo/02-west.snake"),
            ],
            [
                include_str!("../../../../bots/demo/03-food.snake"),
                include_str!("../../../../bots/demo/03-keep-going.snake"),
            ],
        ];
        for (ordinal, (level, code)) in demo_levels().into_iter().zip(sources).enumerate() {
            let seed = u64::from(level.seed) + ordinal as u64;
            let mut config = level.config().unwrap();
            shuffled_starts(&mut config, seed);
            let mut arena = Arena::new(config, seed).unwrap();
            arena.start().unwrap();
            let mut bots: BTreeMap<_, _> = arena
                .snapshot()
                .snakes
                .iter()
                .map(|snake| {
                    let source = code[usize::from(snake.head.x > 9)];
                    (
                        snake.id,
                        Program::prepare(source, level.features(), Limits::default())
                            .unwrap()
                            .instantiate(),
                    )
                })
                .collect();
            while arena.state() != MatchState::Finished {
                assert!(
                    step_arena(&mut arena, &mut bots)
                        .unwrap()
                        .failures
                        .is_empty(),
                    "раунд {}",
                    ordinal + 1
                );
            }
            if ordinal < 2 {
                assert_eq!(arena.logical_step(), level.max_steps);
                assert!(
                    arena
                        .snapshot()
                        .snakes
                        .iter()
                        .all(|snake| snake.status == SnakeStatus::Alive)
                );
            }
        }
    }
}
