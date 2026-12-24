//! Описание карт, справочник готовых уровней и проверка параметров перед запуском арены.

use std::collections::{HashSet, VecDeque};

use arena_core::{
    Arena, ArenaConfig, CompetitionMode, CompetitionRules, ConfigError, Direction, FoodSchedule,
    Position, RandomSource, SeededRng, SnakeConfig, SnakeConfigError, TrainingObjective,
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
    #[serde(default = "default_vision_size")]
    pub vision_size: u16,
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
    #[serde(default)]
    pub competition: Option<Rules>,
    pub objective: Objective,
    pub obstacles: Vec<Point>,
    pub food: Vec<Point>,
    pub starts: Vec<Start>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    FoodHunt,
    Survival,
    Territory,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rules {
    mode: Mode,
    length_advantage: bool,
    food_initial: usize,
    food_minimum: usize,
    food_maximum: usize,
    food_period: u64,
    energy: Option<u32>,
    respawn_delay: Option<u64>,
    food_goal: Option<u32>,
}

impl Rules {
    fn title(self) -> &'static str {
        match self.mode {
            Mode::FoodHunt => "Охота за едой",
            Mode::Survival if self.energy.is_some() => "Последний выживший",
            Mode::Survival => "Выживание",
            Mode::Territory => "Захват пространства",
        }
    }

    fn criterion(self) -> &'static str {
        match self.mode {
            Mode::FoodHunt => {
                "Собери больше еды. При равенстве учитываются смерти и успешные шаги."
            }
            Mode::Survival => {
                "Выживи и набери как можно большую длину. Каждое съеденное яблоко добавляет сегмент и сразу заменяется новым. При столкновении голов обе змейки гибнут независимо от длины."
            }
            Mode::Territory => {
                "Останься последним. Змейка растёт каждый ход, тела выбывших остаются на поле."
            }
        }
    }
}

const fn default_vision_size() -> u16 {
    11
}

impl LevelDraft {
    /// Старые сохранённые карты могут содержать пример для прежнего DSL. При запуске
    /// не подставляем его ученику, но не перезаписываем оригинал и архивы.
    pub fn compatible_starter(mut self) -> Self {
        if !self.starter.is_empty()
            && Program::check(&self.starter, self.features(), Limits::default()).is_err()
        {
            self.starter.clear();
        }
        self
    }

    pub(super) fn is_survival(&self) -> bool {
        self.competition
            .is_some_and(|rules| rules.mode == Mode::Survival)
    }

    pub(super) fn is_public_template(&self) -> bool {
        self.is_survival() || (self.competition.is_none() && self.players == 1)
    }

    pub(super) fn canonical(mut self) -> Self {
        if let Some(rules) = self
            .competition
            .as_mut()
            .filter(|rules| rules.mode == Mode::Survival)
        {
            self.description = self.description.replace(
                "Один алгоритм действует во всех раундах:",
                "Перед каждым раундом можно изменить алгоритм.",
            );
            rules.length_advantage = false;
            rules.food_minimum = rules.food_initial;
            rules.food_maximum = rules.food_initial;
            rules.food_period = 0;
            rules.energy = None;
            rules.respawn_delay = None;
            rules.food_goal = None;
        }
        self
    }

    pub fn features(&self) -> Features {
        Features {
            loops: self.loops,
            conditions: self.conditions,
            logic: self.logic,
            advanced: matches!(self.difficulty, Difficulty::Advanced),
            energy: false,
        }
    }

    pub fn difficulty_label(&self) -> &'static str {
        match self.difficulty {
            Difficulty::Beginner => "Начальный",
            Difficulty::Intermediate => "Средний",
            Difficulty::Advanced => "Продвинутый",
        }
    }

    // Переводит настройки уровня в правила конкретного соревновательного режима.
    pub fn rules(&self) -> Option<CompetitionRules> {
        self.competition.map(|rules| CompetitionRules {
            mode: match rules.mode {
                Mode::FoodHunt => CompetitionMode::FoodHunt,
                Mode::Survival => CompetitionMode::Survival,
                Mode::Territory => CompetitionMode::Territory,
            },
            length_advantage: rules.length_advantage,
            // Неиспользуемые настройки старых сохранённых карт не влияют на матч.
            food: if rules.mode == Mode::Territory {
                FoodSchedule {
                    initial: 0,
                    minimum: 0,
                    maximum: 0,
                    period: 0,
                }
            } else {
                FoodSchedule {
                    initial: rules.food_initial,
                    minimum: rules.food_minimum,
                    maximum: rules.food_maximum,
                    period: rules.food_period,
                }
            },
            energy: None,
            respawn_delay: None,
            food_goal: None,
        })
    }

    pub fn mode_title(&self) -> Option<&'static str> {
        self.competition.map(Rules::title)
    }

    pub fn arena(&self, config: ArenaConfig, seed: u64) -> Result<Arena, ConfigError> {
        if let Some(rules) = self.rules() {
            Arena::new_competition(config, seed, rules)
        } else {
            Arena::new(config, seed)
        }
    }

    pub fn goal(&self) -> Option<Point> {
        if self.competition.is_none()
            && let Objective::Reach { cell } = self.objective
        {
            Some(cell)
        } else {
            None
        }
    }

    pub fn criterion(&self) -> String {
        if let Some(rules) = self.competition {
            return rules.criterion().into();
        }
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

    // Преобразует данные конструктора в конфигурацию ядра и проверяет возможность старта.
    pub fn config(&self) -> Result<ArenaConfig, String> {
        if !(1..=80).contains(&self.title.trim().chars().count())
            || !(1..=3000).contains(&self.description.trim().chars().count())
        {
            return Err("Название должно содержать 1–80 символов, описание — 1–3000.".into());
        }
        if !(4..=40).contains(&self.width) || !(4..=40).contains(&self.height) {
            return Err("Ширина и высота должны быть от 4 до 40 клеток.".into());
        }
        if !(3..=41).contains(&self.vision_size) || self.vision_size.is_multiple_of(2) {
            return Err("Размер области видимости должен быть нечётным числом от 3 до 41.".into());
        }
        let minimum = if self.competition.is_some() { 2 } else { 1 };
        if !(minimum..=arena_core::config::MAX_SNAKES).contains(&self.players)
            || self.starts.len() != self.players
        {
            return Err(format!(
                "Укажи от {minimum} до 30 участников и ровно один старт на каждого."
            ));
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
        if self.competition.is_none()
            && (self.food_target > 100
                || (!self.refill_food && self.food_target != 0)
                || (self.refill_food && self.food_target == 0))
        {
            return Err("Для пополнения задай 1–100 объектов еды. При фиксированной еде оставь количество пополнения равным нулю.".into());
        }
        if (self.loops && matches!(self.difficulty, Difficulty::Beginner))
            || (self.conditions
                && !(self.competition.is_none() && self.players == 1)
                && !matches!(self.difficulty, Difficulty::Advanced)
                && !(self.competition.is_some()
                    && matches!(self.difficulty, Difficulty::Intermediate)))
            || (self.logic
                && (!self.conditions || !matches!(self.difficulty, Difficulty::Advanced)))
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
        let training_objective = if self.competition.is_some() {
            None
        } else {
            match self.objective {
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
            initial_food: if self
                .competition
                .is_some_and(|rules| rules.mode == Mode::Territory)
            {
                vec![]
            } else {
                self.food.iter().copied().map(Into::into).collect()
            },
            starting_snakes,
            training_objective,
            ..ArenaConfig::default()
        };
        config.validate().map_err(explain)?;
        let free = usize::from(self.width) * usize::from(self.height)
            - self.obstacles.len()
            - self.players * self.length;
        if let Some(rules) = self.competition {
            if self.is_survival() && self.food.len() > rules.food_initial {
                return Err("Количество вручную расставленных яблок превышает заданное число яблок на поле.".into());
            }
            if self.is_survival() && rules.food_initial > free.min(100) {
                return Err(
                    "Число яблок должно быть от 0 до 100 и не превышать число свободных клеток."
                        .into(),
                );
            }
            let invalid_food = rules.mode != Mode::Territory
                && (rules.food_maximum > free.min(100)
                    || rules.food_initial > rules.food_maximum
                    || rules.food_minimum > rules.food_maximum
                    || self.food.len() > rules.food_initial
                    || rules.food_period > 5000);
            let invalid_energy = rules.mode == Mode::Survival
                && rules
                    .energy
                    .is_some_and(|energy| !(1..=5000).contains(&energy));
            let invalid_hunt = rules.mode == Mode::FoodHunt
                && (rules
                    .respawn_delay
                    .is_some_and(|delay| !(1..=5000).contains(&delay))
                    || rules
                        .food_goal
                        .is_some_and(|goal| goal == 0 || u64::from(goal) > self.max_steps));
            if invalid_food || invalid_energy || invalid_hunt {
                return Err("Проверь лимиты еды, энергии, цели и задержку возрождения.".into());
            }
        }
        if free == 0 || (self.competition.is_none() && self.food_target > free) {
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

const TEMPLATE_KEYS: [&str; 15] = [
    "first-steps",
    "road-to-goal",
    "repeat-route",
    "maze",
    "food-hunt",
    "battle",
    "lower-detour",
    "two-turns",
    "three-berries",
    "parallel-4",
    "parallel-16",
    "parallel-30",
    "demo-route",
    "demo-loops",
    "demo-berries",
];

pub(super) const DEMO_KEYS: [&str; 3] = [
    "contest-demo-food",
    "contest-demo-survival",
    "contest-demo-territory",
];
const COMPETITION_KEYS: [&str; 3] = ["contest-food", "contest-survival", "contest-territory"];
const SMALL_COMPETITION_KEYS: [[&str; 3]; 3] = [
    [
        "contest-2-food",
        "contest-2-survival",
        "contest-2-territory",
    ],
    [
        "contest-8-food",
        "contest-8-survival",
        "contest-8-territory",
    ],
    [
        "contest-16-food",
        "contest-16-survival",
        "contest-16-territory",
    ],
];
const MODES: [Mode; 3] = [Mode::FoodHunt, Mode::Survival, Mode::Territory];

fn rules_for(mode: Mode) -> Rules {
    let initial = match mode {
        Mode::FoodHunt => 20,
        Mode::Survival => 10,
        Mode::Territory => 0,
    };
    Rules {
        mode,
        length_advantage: mode != Mode::Survival,
        food_initial: initial,
        food_minimum: if mode == Mode::Survival {
            initial
        } else {
            initial / 2
        },
        food_maximum: if mode == Mode::Survival {
            initial
        } else {
            initial + usize::from(initial > 0) * 5
        },
        food_period: if mode == Mode::Survival { 0 } else { 8 },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    }
}

/// Все стартовые позиции находятся на общей карте и смотрят в сторону центра.
/// Между стартовыми телами и первыми целевыми клетками оставлено место для манёвра.
fn competition_level(base: &LevelDraft, players: usize, mode: Mode) -> LevelDraft {
    let (width, height, columns, rows): (u16, u16, &[i32], &[i32]) = match players {
        2 => (14, 12, &[2, 11], &[5]),
        4 => (18, 12, &[2, 15], &[2, 9]),
        8 => (24, 18, &[3, 8, 15, 20], &[4, 13]),
        16 => (28, 24, &[3, 9, 18, 24], &[3, 8, 15, 20]),
        30 => (36, 30, &[3, 9, 15, 20, 26, 32], &[3, 9, 14, 20, 26]),
        _ => unreachable!("в каталоге только фиксированные вместимости"),
    };
    let (dx, dy) = if mode == Mode::Survival {
        ((40 - i32::from(width)) / 2, (40 - i32::from(height)) / 2)
    } else {
        (0, 0)
    };
    let starts = columns
        .iter()
        .enumerate()
        .flat_map(|(column, &x)| {
            rows.iter().map(move |&y| Start {
                cell: Point {
                    x: x + dx,
                    y: y + dy,
                },
                direction: if column < columns.len() / 2 {
                    Heading::Right
                } else {
                    Heading::Left
                },
            })
        })
        .collect();
    // Сохраняем компактные карты старых четырёхместных шаблонов.
    let obstacles = if players == 4 {
        match mode {
            Mode::FoodHunt => vec![],
            Mode::Survival => vec![
                Point {
                    x: 8 + dx,
                    y: 4 + dy,
                },
                Point {
                    x: 9 + dx,
                    y: 7 + dy,
                },
            ],
            Mode::Territory => vec![
                Point { x: 7, y: 4 },
                Point { x: 10, y: 7 },
                Point { x: 7, y: 5 },
                Point { x: 10, y: 6 },
            ],
        }
    } else {
        vec![]
    };
    let rules = rules_for(mode);
    LevelDraft {
        title: format!("{} · до {} участников", rules.title(), players),
        description: format!(
            "{} Перед каждым раундом можно изменить алгоритм. На каждом тике он заново выбирает поворот или движение вперёд.",
            rules.criterion()
        ),
        difficulty: Difficulty::Advanced,
        loops: true,
        conditions: true,
        logic: true,
        starter: String::new(),
        writing_seconds: 120,
        width: if mode == Mode::Survival { 40 } else { width },
        height: if mode == Mode::Survival { 40 } else { height },
        players,
        length: 3,
        vision_size: default_vision_size(),
        ticks_per_second: 4,
        max_steps: match mode {
            Mode::Survival => 500,
            Mode::FoodHunt => 300,
            Mode::Territory => 400,
        },
        food_target: 0,
        refill_food: false,
        last_survivor: false,
        competition: Some(rules),
        objective: Objective::Score,
        obstacles,
        food: vec![],
        starts,
        ..base.clone()
    }
}

pub(super) fn competition_catalog() -> impl Iterator<Item = (&'static str, LevelDraft)> {
    let base = lesson_levels().remove(0);
    // Первые три записи сохраняют прежний порядок для тренировочных предпросмотров.
    // Старые ключи contest-demo-* используются как постоянные ссылки на карты 4 участников.
    [
        (30, COMPETITION_KEYS),
        (4, DEMO_KEYS),
        (2, SMALL_COMPETITION_KEYS[0]),
        (8, SMALL_COMPETITION_KEYS[1]),
        (16, SMALL_COMPETITION_KEYS[2]),
    ]
    .into_iter()
    .flat_map(move |(players, keys)| {
        let base = base.clone();
        keys.into_iter()
            .zip(MODES)
            .map(move |(key, mode)| (key, competition_level(&base, players, mode)))
    })
}

pub(super) fn catalog() -> impl Iterator<Item = (&'static str, LevelDraft)> {
    let mut levels = lesson_levels();
    levels.extend(demo_levels(levels[0].clone()));
    assert_eq!(levels.len(), TEMPLATE_KEYS.len());
    TEMPLATE_KEYS.into_iter().zip(levels)
}

pub(super) fn templates() -> Vec<LevelDraft> {
    catalog()
        .chain(competition_catalog())
        .filter(|(_, level)| level.is_public_template())
        .map(|(_, level)| level)
        .collect()
}

fn lesson_levels() -> Vec<LevelDraft> {
    let p = |x, y| Point { x, y };
    let base = LevelDraft {
        title: "Первые шаги".into(),
        description: "Сохраняй курс: одна и та же программа запускается с начала каждый тик."
            .into(),
        difficulty: Difficulty::Beginner,
        loops: false,
        conditions: false,
        logic: false,
        starter: "вперед".into(),
        writing_seconds: 120,
        vision_size: default_vision_size(),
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
        competition: None,
        objective: Objective::Reach { cell: p(5, 2) },
        obstacles: vec![],
        food: vec![],
        starts: vec![Start {
            cell: p(1, 2),
            direction: Heading::Right,
        }],
    };
    // Walls border the actual path; the solution reacts to local geometry, not a tick counter.
    let corridor = |title: &str, description: &str, path: &[(i32, i32)], difficulty| {
        let mut obstacles = Vec::new();
        for &(x, y) in path {
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let (xx, yy) = (x + dx, y + dy);
                if (0..10).contains(&xx)
                    && (0..7).contains(&yy)
                    && !path.contains(&(xx, yy))
                    && !obstacles.contains(&p(xx, yy))
                {
                    obstacles.push(p(xx, yy));
                }
            }
        }
        let &(x, y) = path.last().unwrap();
        LevelDraft { title:title.into(), description:description.into(), difficulty, conditions:true,
            obstacles, max_steps:(path.len()-2) as u64, objective:Objective::Reach {cell:p(x,y)},
            starter:"если клетка(0, 1) = свободно\n    вперед\nиначе если клетка(-1, 0) = свободно\n    налево\nиначе\n    направо\nконец".into(), ..base.clone() }
    };
    vec![
        base.clone(),
        corridor("Дорога к цели","Обойди стену сверху. Проверь клетку впереди и поверни только тогда, когда проход закрыт.", &[(0,2),(1,2),(2,2),(3,2),(3,1),(4,1),(5,1),(6,1),(6,2)], Difficulty::Beginner),
        corridor("Лестница","Пройди ступеньки. После каждого поворота левая и правая сторона определяются заново.", &[(0,2),(1,2),(2,2),(2,3),(3,3),(3,4),(4,4),(4,5)], Difficulty::Intermediate),
        corridor("Лабиринт","Пройди три изгиба узкого коридора: если впереди стена, сравни доступные боковые клетки.", &[(0,2),(1,2),(2,2),(3,2),(3,1),(4,1),(5,1),(6,1),(6,2),(6,3),(7,3),(8,3)], Difficulty::Advanced),
        LevelDraft { title:"Охота за едой".into(), description:"Собери четыре яблока за восемь шагов. Сравни смещения всех видимых яблок: цель выбирает твой код.".into(),
            difficulty:Difficulty::Advanced, conditions:true, loops:true, logic:true,
            food:vec![p(2,2),p(2,3),p(3,3),p(3,4)], obstacles:vec![p(3,2),p(2,4)],
            max_steps:8, objective:Objective::Food {count:4},
            starter:"минимум = 999\nцель = 0\nдля каждого плод из еда\n    d = модуль(плод.x) + модуль(плод.y)\n    если d < минимум\n        минимум = d\n        цель = плод.x\n    конец\nконец\nесли цель > 0\n    направо\nиначе если цель < 0\n    налево\nконец\nвперед".into(), ..base.clone() },
        LevelDraft {title:"Королевская битва".into(), description:"Две змейки стартуют зеркально. Собирай яблоки и избегай встречных столкновений.".into(),
            difficulty:Difficulty::Advanced, loops:true, conditions:true, logic:true,players:2,last_survivor:true,
            objective:Objective::Score, food:vec![p(2,2),p(7,2)],starts:vec![Start{cell:p(1,2),direction:Heading::Right},Start{cell:p(8,2),direction:Heading::Left}],starter:String::new(),..base.clone()},
        corridor("Нижний обход","Поверни от стены к нижнему проходу и вернись к цели.", &[(0,2),(1,2),(2,2),(3,2),(3,3),(4,3),(5,3),(6,3),(6,2)], Difficulty::Beginner),
        corridor("Два поворота","Пройди два поворота одним условием, которое снова выполняется перед каждым ходом.", &[(0,2),(1,2),(2,2),(3,2),(3,3),(3,4),(3,5),(4,5),(5,5),(6,5),(7,5),(8,5)], Difficulty::Intermediate),
        LevelDraft { title:"Три ягоды за углом".into(), description:"Собери три яблока. Увидев сбоку яблоко, поверни к нему; иначе проверяй путь впереди.".into(),
            difficulty:Difficulty::Advanced,conditions:true,logic:true,loops:true, obstacles:vec![p(4,1),p(4,2),p(4,3)],
            food:vec![p(2,2),p(3,3),p(3,4)], objective:Objective::Food {count:3},
            starter:"если клетка(1, 0) = яблоко\n    направо\nиначе если клетка(-1, 0) = яблоко\n    налево\nконец\nвперед".into(),..base.clone()},
        parallel_lanes(&base,"Четыре дорожки",4,1), parallel_lanes(&base,"Ягодная эстафета",8,2), parallel_lanes(&base,"Школьный турнир",10,3),
    ]
}

fn parallel_lanes(base: &LevelDraft, title: &str, rows: i32, columns: i32) -> LevelDraft {
    let width = 12 * columns;
    let height = 3 * rows + 1;
    let mut starts = Vec::new();
    let mut food = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let x = 12 * column + 2;
            let y = 3 * row + 1;
            starts.push(Start {
                cell: Point { x, y },
                direction: Heading::Right,
            });
            food.extend([Point { x: x + 2, y }, Point { x: x + 5, y }]);
        }
    }
    LevelDraft {
        title: title.into(),
        description: "У всех по две ягоды на одинаковом расстоянии. Собери их за шесть ходов. Если очки и выживание совпадут, участники разделят место.".into(),
        difficulty: Difficulty::Intermediate, loops: true,
        width: width as u16, height: height as u16, players: starts.len(),
        starts, food,
        objective: Objective::Score, max_steps: 6,
        starter: "вперед".into(),
        ..base.clone()
    }
}

fn demo_levels(mut level: LevelDraft) -> Vec<LevelDraft> {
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
    second.description = "Вычисляй решение по видимым клеткам на каждом тике.".into();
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
mod catalog_tests {
    use super::*;
    use arena_core::{MatchState, SnakeStatus};
    use snake_dsl::step_arena_with_vision;
    use std::collections::{BTreeMap, BTreeSet};

    const STRATEGIES: [&str; 3] = [
        "если клетка(0, 1) = стена\nнаправо\nконец\nвперед",
        "если клетка(0, 1) = стена\nналево\nконец\nвперед",
        "вперед",
    ];

    #[test]
    fn public_competitive_catalog_has_all_capacities() {
        let levels: Vec<_> = competition_catalog()
            .filter(|(_, level)| level.is_public_template())
            .collect();
        assert_eq!(levels.len(), 5);
        for (_, level) in &levels {
            assert_eq!(
                (
                    level.width,
                    level.height,
                    level.length,
                    level.max_steps,
                    level.ticks_per_second,
                    level.vision_size
                ),
                (40, 40, 3, 500, 4, 11)
            );
            let rules = level.rules().unwrap();
            assert_eq!(
                (
                    rules.food.initial,
                    rules.food.minimum,
                    rules.food.maximum,
                    rules.food.period
                ),
                (10, 10, 10, 0)
            );
            assert!(!rules.length_advantage);
        }
        assert_eq!(
            levels
                .iter()
                .map(|(key, _)| *key)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
        for players in [2, 4, 8, 16, 30] {
            let matching = levels
                .iter()
                .filter(|(_, level)| level.players == players && level.is_survival())
                .count();
            assert_eq!(matching, 1, "{players} участ.");
        }
    }

    #[test]
    fn every_public_competition_geometry_runs_with_diverse_dsl() {
        for (key, level) in competition_catalog().filter(|(_, level)| level.is_survival()) {
            let mode = Mode::Survival;
            let seed = u64::from(level.seed);
            let mut config = level
                .config()
                .unwrap_or_else(|error| panic!("{key} {mode:?}: {error}"));
            let occupied: BTreeSet<_> = config
                .starting_snakes
                .iter()
                .flat_map(|snake| snake.segments.iter().copied())
                .collect();
            assert_eq!(occupied.len(), level.players * level.length, "{key}");
            assert!(
                occupied.iter().all(|cell| !config.obstacles.contains(cell)),
                "{key}"
            );
            shuffled_starts(&mut config, seed);
            let mut arena = level.arena(config, seed).unwrap();
            let snapshot = arena.snapshot();
            assert_eq!(snapshot.snakes.len(), level.players);
            assert_eq!(
                snapshot.food.len(),
                rules_for(mode).food_initial,
                "{key} {mode:?}"
            );
            assert!(
                snapshot
                    .food
                    .iter()
                    .all(|food| !occupied.contains(&food.position)
                        && !snapshot.obstacles.contains(&food.position))
            );
            arena.start().unwrap();
            let mut bots: BTreeMap<_, _> = snapshot
                .snakes
                .iter()
                .enumerate()
                .map(|(i, snake)| {
                    let source = STRATEGIES[i % STRATEGIES.len()];
                    (
                        snake.id,
                        Program::prepare(source, level.features(), Limits::default())
                            .unwrap()
                            .instantiate(),
                    )
                })
                .collect();
            let first = step_arena_with_vision(&mut arena, &mut bots, level.vision_size).unwrap();
            assert!(first.failures.is_empty(), "{key} {mode:?}");
            assert_eq!(first.step.moved.len(), level.players, "{key} {mode:?}");
            assert!(
                arena
                    .snapshot()
                    .snakes
                    .iter()
                    .all(|snake| snake.status == SnakeStatus::Alive)
            );
            while arena.state() != MatchState::Finished {
                let report =
                    step_arena_with_vision(&mut arena, &mut bots, level.vision_size).unwrap();
                assert!(
                    report.failures.is_empty(),
                    "{key} {mode:?}: {:?}",
                    report.failures
                );
                assert!(arena.logical_step() <= level.max_steps, "{key} {mode:?}");
            }
            assert_eq!(
                arena.snapshot().result.unwrap().final_standings.len(),
                level.players,
                "{key} {mode:?}"
            );
        }
    }

    #[test]
    fn competitive_map_requires_two_starts_and_ignores_irrelevant_rules() {
        let first = lesson_levels().remove(0);
        let mut level = competition_level(&first, 2, Mode::Survival);
        level.players = 1;
        level.starts.truncate(1);
        assert!(level.config().is_err());
        assert!(first.config().is_ok());
        let mut level = competition_level(&first, 2, Mode::Survival);
        let mut rules = rules_for(Mode::Survival);
        rules.energy = Some(50);
        rules.food_goal = Some(5);
        level.competition = Some(rules);
        let level = level.canonical();
        let normalized = level.rules().unwrap();
        assert_eq!(normalized.food.initial, 10);
        assert_eq!(normalized.food.minimum, 10);
        assert_eq!(normalized.food.maximum, 10);
        assert_eq!(normalized.food.period, 0);
        assert!(!normalized.length_advantage);
        assert_eq!(normalized.energy, None);
        assert_eq!(normalized.respawn_delay, None);
        assert_eq!(normalized.food_goal, None);
        assert!(level.config().is_ok());
    }
}
