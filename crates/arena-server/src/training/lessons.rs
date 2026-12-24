//! Public training curriculum. Independent of teacher maps and saved competition snapshots.
use super::{ApiError, ApiResult, Lesson, LevelSummary, Scenario};
use arena_core::{
    ArenaConfig, CompetitionMode, CompetitionRules, Direction, FoodSchedule, Position, SnakeConfig,
    TrainingObjective,
};
use snake_dsl::Features;

struct Exercise {
    id: &'static str,
    title: &'static str,
    difficulty: &'static str,
    description: &'static str,
    criterion: &'static str,
    source: &'static str,
}

fn p(x: i32, y: i32) -> Position {
    Position::new(x, y)
}
fn starting(x: i32, y: i32, heading: Direction) -> ApiResult<SnakeConfig> {
    SnakeConfig::straight("Твоя змейка", p(x, y), 2, heading).ok_or_else(ApiError::internal)
}
fn solo(
    width: u16,
    height: u16,
    start: SnakeConfig,
    steps: u64,
    objective: TrainingObjective,
) -> ArenaConfig {
    ArenaConfig {
        width,
        height,
        max_steps: steps,
        max_snakes: 1,
        ticks_per_second: 4,
        auto_spawn_food: false,
        initial_food: vec![],
        obstacles: vec![],
        starting_snakes: vec![start],
        training_objective: Some(objective),
        end_when_one_snake_remains: false,
        ..ArenaConfig::default()
    }
}
fn exercise(meta: Exercise, config: ArenaConfig, features: Features, vision_size: u16) -> Lesson {
    Lesson {
        level: LevelSummary {
            id: meta.id.into(),
            title: meta.title.into(),
            difficulty: meta.difficulty.into(),
            description: meta.description.into(),
            criterion: meta.criterion.into(),
            max_steps: config.max_steps,
            starter: String::new(),
        },
        solution: Some(meta.source.into()),
        scenario: Scenario {
            config,
            seed: 42,
            features,
            rules: None,
            opponents: false,
            vision_size,
        },
    }
}
const CONDITION: Features = Features {
    conditions: true,
    ..Features::BEGINNER
};
const CALCULATE: Features = Features {
    conditions: true,
    ..Features::INTERMEDIATE
};
const BEGINNER: &str = "Начальный";
const INTERMEDIATE: &str = "Средний";
const ADVANCED: &str = "Продвинутый";
const REACH: &str = "Достичь зелёной цели";
const CORRIDOR: &str = r#"если клетка(0, 1) = свободно
    вперед
иначе если клетка(-1, 0) = свободно
    налево
иначе
    направо
конец"#;
const LAB_STRATEGY: &str = r#"лучший = 99999
выбор = 0
поворот = -1
повторить 3 раз
    x = поворот
    y = 0
    если поворот = 0
        y = 1
    конец
    если клетка(x, y) = свободно или клетка(x, y) = яблоко
        расстояние = 999
        для каждого плод из еда
            d = модуль(плод.x - x) + модуль(плод.y - y)
            если d < расстояние
                расстояние = d
            конец
        конец
        для каждого враг из соперники
            если есть_голова(враг)
                если модуль(враг.голова.x - x) + модуль(враг.голова.y - y) <= 1
                    расстояние = расстояние + 1000
                конец
            конец
        конец
        если поворот = 0
            расстояние = расстояние - 1
        конец
        если расстояние < лучший
            лучший = расстояние
            выбор = поворот
        конец
    конец
    поворот = поворот + 1
конец
если выбор < 0
    налево
иначе если выбор > 0
    направо
конец
вперед"#;

fn corridor(
    meta: Exercise,
    path: &[(i32, i32)],
    features: Features,
    size: u16,
) -> ApiResult<Lesson> {
    let &(x, y) = path.last().expect("nonempty path");
    let mut config = solo(
        10,
        7,
        starting(1, 2, Direction::Right)?,
        (path.len() - 2) as u64,
        TrainingObjective::Reach(p(x, y)),
    );
    // A geometrical route, never a sequence of absolute commands or persistent tick counters.
    for &(x, y) in path {
        for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            let (xx, yy) = (x + dx, y + dy);
            if (0..10).contains(&xx)
                && (0..7).contains(&yy)
                && !path.contains(&(xx, yy))
                && !config.obstacles.contains(&p(xx, yy))
            {
                config.obstacles.push(p(xx, yy));
            }
        }
    }
    Ok(exercise(meta, config, features, size))
}

/// Built-in lessons don't require a DB migration. Their stable IDs and saved student drafts are preserved.
pub(super) fn catalog() -> ApiResult<Vec<Lesson>> {
    let mut lessons = Vec::new();
    lessons.push(exercise(Exercise{
        id:"first",title:"01 · Движение вперёд",difficulty:BEGINNER,
        description:"Доберись до цели, сохраняя курс. Один тик — одна клетка; алгоритм каждый тик начинается заново. Координата (0, 1) всегда указывает вперёд. В компактных учебных заданиях стартовая длина — 2 клетки; в классическом матче — 3.",
        criterion:REACH,source:"вперед"
    },solo(10,7,starting(1,2,Direction::Right)?,8,TrainingObjective::Reach(p(5,2))),Features::BEGINNER,3));
    lessons.push(corridor(Exercise{
        id:"road-to-goal",title:"02 · Относительный поворот налево",difficulty:BEGINNER,
        description:"Дойди до цели через левый поворот. Поле обзора 3×3. Клетка (0, 1) находится впереди, (-1, 0) слева; после поворота оси меняются.",
        criterion:REACH,source:"если клетка(0, 1) = стена\n    налево\nконец\nвперед"
    },&[(0,2),(1,2),(2,2),(3,2),(4,2),(4,1)],CONDITION,3)?);
    lessons.push(corridor(Exercise{
        id:"lower-detour",title:"03 · Относительный поворот направо",difficulty:BEGINNER,
        description:"Дойди до цели через правый поворот. Вправо означает сторону головы, а не правый край карты. Используй относительный обзор 5×5.",
        criterion:REACH,source:"если клетка(0, 1) = стена\n    направо\nконец\nвперед"
    },&[(0,2),(1,2),(2,2),(3,2),(4,2),(4,3),(4,4)],CONDITION,5)?);
    let mut route = solo(
        10,
        7,
        starting(1, 1, Direction::Right)?,
        12,
        TrainingObjective::Reach(p(6, 4)),
    );
    route.obstacles = vec![p(7, 1)];
    lessons.push(exercise(Exercise{
        id:"route",title:"04 · Переменная и условие",difficulty:INTERMEDIATE,
        description:"Проведи змейку через изгиб маршрута. Используй переменную для данных о поле. Отладчик позволяет увидеть значение на каждом тике — оно не сохраняется между тиками.",
        criterion:REACH,source:"перед = клетка(0, 1)\nесли перед = стена\n    направо\nконец\nвперед"
    },route,CALCULATE,5));
    lessons.push(corridor(Exercise{
        id:"repeat-route",title:"05 · Ветвление на лестнице",difficulty:INTERMEDIATE,
        description:"Преодолей ступеньки за шесть тиков. Один и тот же алгоритм должен принимать разные решения в зависимости от направления головы и окружения.",
        criterion:REACH,source:CORRIDOR
    },&[(0,2),(1,2),(2,2),(2,3),(3,3),(3,4),(4,4),(4,5)],CALCULATE,5)?);
    lessons.push(corridor(Exercise{
        id:"two-turns",title:"06 · Цикл выбора направления",difficulty:INTERMEDIATE,
        description:"Пройди коридор. Попробуй конечный цикл для анализа трёх вариантов движения в одном тике. Помни: цикл с командой движения не выполняет несколько игровых ходов.",
        criterion:REACH,
        source:r#"выбор = 0
x = -1
повторить 3 раз
    y = 0
    если x = 0
        y = 1
    конец
    если клетка(x, y) = свободно
        выбор = x
    конец
    x = x + 1
конец
если выбор < 0
    налево
иначе если выбор > 0
    направо
конец
вперед"#
    },&[(0,2),(1,2),(2,2),(3,2),(3,3),(3,4),(3,5),(4,5),(5,5),(6,5),(7,5),(8,5)],CALCULATE,7)?);
    let mut food = solo(
        10,
        7,
        starting(1, 2, Direction::Right)?,
        18,
        TrainingObjective::EatFood(3),
    );
    food.initial_food = vec![p(3, 2), p(4, 1), p(6, 1)];
    food.obstacles = vec![p(4, 2), p(4, 3), p(4, 4)];
    lessons.push(exercise(Exercise{
        id:"food",title:"07 · Безопасная дорога к яблокам",difficulty:ADVANCED,
        description:"Собери три яблока, обходя препятствие. Яблоко — проходимая клетка, но стена и тело опасны. Попрактикуй составные логические условия.",
        criterion:"Собрать 3 яблока",source:r#"если клетка(1, 0) = яблоко
    направо
иначе если клетка(0, 1) = стена и (клетка(-1, 0) = свободно или клетка(-1, 0) = яблоко)
    налево
конец
вперед"#
    },food,Features::ADVANCED,7));
    let mut maze = corridor(
        Exercise {
            id: "maze",
            title: "08 · Дальние клетки в лабиринте",
            difficulty: ADVANCED,
            description: "В лабиринте есть тупиковая развилка. Ближайшие клетки не всегда подсказывают правильный поворот; обзор 7×7 позволяет проверить более дальние клетки. Достигни цели без столкновений.",
            criterion: REACH,
            source: r#"если клетка(0, 1) = свободно
    вперед
иначе если клетка(-1, 0) = свободно и клетка(-2, 0) = свободно
    налево
иначе если клетка(1, 0) = свободно
    направо
конец
вперед"#,
        },
        &[
            (0, 2),
            (1, 2),
            (2, 2),
            (3, 2),
            (3, 3),
            (3, 4),
            (4, 4),
            (5, 4),
            (6, 4),
            (6, 3),
            (6, 2),
            (7, 2),
            (8, 2),
        ],
        Features::ADVANCED,
        7,
    )?;
    // The branch at (3,1) looks safe one cell away, but (3,0) is blocked.
    maze.scenario
        .config
        .obstacles
        .retain(|cell| *cell != p(3, 1));
    for wall in [p(3, 0), p(2, 1), p(4, 1)] {
        if !maze.scenario.config.obstacles.contains(&wall) {
            maze.scenario.config.obstacles.push(wall);
        }
    }
    lessons.push(maze);
    let mut hunt = solo(
        10,
        7,
        starting(1, 2, Direction::Right)?,
        8,
        TrainingObjective::EatFood(4),
    );
    hunt.initial_food = vec![p(2, 2), p(2, 3), p(3, 3), p(3, 4)];
    hunt.obstacles = vec![p(3, 2), p(2, 4)];
    lessons.push(exercise(Exercise{
        id:"food-hunt",title:"09 · Массив яблок и ближайшая цель",difficulty:ADVANCED,
        description:"Собери четыре яблока за восемь тиков. Цель выбирается из массива видимой еды; расстояние до яблока нужно вычислить. Исследуй изменение переменных и обработку пустого массива в отладчике.",
        criterion:"Собрать 4 яблока за 8 тиков",
        source:r#"минимум = 999
цель = 0
для каждого плод из еда
    d = модуль(плод.x) + модуль(плод.y)
    если d < минимум
        минимум = d
        цель = плод.x
    конец
конец
если цель > 0
    направо
иначе если цель < 0
    налево
конец
вперед"#
    },hunt,Features::ADVANCED,11));
    let mut survival = solo(
        10,
        7,
        starting(1, 2, Direction::Right)?,
        24,
        TrainingObjective::Steps(24),
    );
    survival.initial_food = vec![p(3, 2), p(8, 3), p(4, 6)];
    lessons.push(exercise(Exercise{
        id:"three-berries",title:"10 · Выживание и своё тело",difficulty:ADVANCED,
        description:"Продержись 24 тика. При поедании яблока длина увеличивается, столкновение со стеной или своим телом завершает попытку. Попрактикуй анализ массива «свое_тело».",
        criterion:"Остаться живым после 24 тиков",
        source:r#"прямо = клетка(0, 1) != стена
справа = клетка(1, 0) != стена
слева = клетка(-1, 0) != стена
для каждого сегмент из свое_тело
    если сегмент.x = 0 и сегмент.y = 1
        прямо = ложь
    иначе если сегмент.x = 1 и сегмент.y = 0
        справа = ложь
    иначе если сегмент.x = -1 и сегмент.y = 0
        слева = ложь
    конец
конец
если прямо
    вперед
иначе если справа
    направо
иначе если слева
    налево
конец
вперед"#
    },survival,Features::ADVANCED,11));
    Ok(lessons)
}

pub(super) fn lab() -> ApiResult<Lesson> {
    let mut config = solo(
        11,
        9,
        SnakeConfig::straight("Твоя змейка", p(2, 2), 3, Direction::Right)
            .ok_or_else(ApiError::internal)?,
        40,
        TrainingObjective::Steps(40),
    );
    config.starting_snakes.push(
        SnakeConfig::straight("Синий бот", p(6, 5), 3, Direction::Left)
            .ok_or_else(ApiError::internal)?,
    );
    config.starting_snakes.push(
        SnakeConfig::straight("Розовый бот", p(7, 6), 3, Direction::Right)
            .ok_or_else(ApiError::internal)?,
    );
    config.max_snakes = 3;
    config.end_when_one_snake_remains = true;
    config.training_objective = None;
    config.initial_food = vec![p(4, 2), p(5, 1), p(7, 1)];
    config.obstacles = vec![p(5, 2), p(5, 3), p(5, 4)];
    let mut lesson = exercise(
        Exercise {
            id: "lab",
            title: "Лаборатория · классическое выживание",
            difficulty: "Практикум",
            description: "Все змейки начинают с 3 клеток. Два самостоятельных бота, три постоянно пополняемых яблока и перегородка. Рассчитай безопасный ход по полю видимости, оцени доступную еду и положение голов соперников. Если видна лишь часть тела, расположение головы неизвестно. Возрождения нет; любое столкновение убивает.",
            criterion: "Выжить и стать длиннее соперников",
            source: LAB_STRATEGY,
        },
        config,
        Features::ADVANCED,
        11,
    );
    lesson.scenario.rules = Some(CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: false,
        food: FoodSchedule {
            initial: 3,
            minimum: 3,
            maximum: 3,
            period: 0,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    });
    lesson.scenario.opponents = true;
    Ok(lesson)
}

pub(super) fn competitive_practice(opponents: usize) -> ApiResult<Lesson> {
    let scenario = super::super::admin::competitive_practice("contest-survival", opponents)
        .ok_or_else(ApiError::internal)?;
    Ok(Lesson {
        level: LevelSummary {
            id: "contest-survival".into(),
            title: "Выживание".into(),
            difficulty: ADVANCED.into(),
            description: "Расти, собирая яблоки, и избегай столкновений с другими змейками.".into(),
            criterion: "Останься в живых и набери как можно большую длину.".into(),
            max_steps: scenario.config.max_steps,
            starter: String::new(),
        },
        scenario,
        solution: None,
    })
}
