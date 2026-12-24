//! Состояние матча и одновременное разрешение ходов всех змеек.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fmt,
    time::Duration,
};

use crate::{
    spawn_food, ArenaConfig, Board, BotObservation, CompetitionMode, CompetitionRules, ConfigError,
    DeathReason, Direction, Food, FoodKind, GameEvent, MatchEndReason, MatchResult, Position,
    SeededRng, Snake, SnakeConfig, SnakeId, SnakeStatus, Standing, TrainingObjective,
};

const MAX_PENDING_EVENTS: usize = 256;
const MAX_STEPS_PER_ADVANCE: usize = 8;

/// Состояние матча.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchState {
    /// Расстановка загружена, матч ещё не запущен.
    Ready,
    /// Логические шаги выполняются.
    Running,
    /// Автоматическое продвижение остановлено; разрешён ручной шаг.
    Paused,
    /// Зафиксирован результат матча.
    Finished,
}

/// Команда алгоритма для участника на один логический шаг.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotAction {
    /// ID змейки, для которой предназначено решение.
    pub snake_id: SnakeId,
    /// Направление одного следующего шага.
    pub direction: Direction,
}

/// Снимок одной змейки для отрисовки, интерфейса и протокола.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnakeSnapshot {
    /// Уникальный ID участника.
    pub id: SnakeId,
    /// Имя участника или алгоритма.
    pub name: String,
    /// Координата головы.
    pub head: Position,
    /// Координаты сегментов от головы к хвосту.
    pub segments: Vec<Position>,
    /// Последнее принятое направление.
    pub direction: Direction,
    /// Число сегментов.
    pub length: usize,
    /// Набранные очки.
    pub score: u32,
    /// Число поглощённых объектов еды.
    pub food_eaten: u32,
    /// Число шагов, в которых змейка участвовала.
    pub steps_alive: u64,
    /// Статус и причина выбытия.
    pub status: SnakeStatus,
}

/// Неизменяемая копия состояния арены.
#[derive(Clone, Debug, PartialEq)]
pub struct ArenaSnapshot {
    /// Ширина арены в клетках.
    pub board_width: u16,
    /// Высота арены в клетках.
    pub board_height: u16,
    /// Копии всех участников, в том числе выбывших.
    pub snakes: Vec<SnakeSnapshot>,
    /// Копии объектов еды в стабильном порядке.
    pub food: Vec<Food>,
    /// Копии препятствий в стабильном порядке.
    pub obstacles: Vec<Position>,
    /// Число завершённых логических шагов.
    pub logical_step: u64,
    /// Состояние матча.
    pub state: MatchState,
    /// Результат завершённого матча.
    pub result: Option<MatchResult>,
    /// Количество активных змеек.
    pub survivors: usize,
    /// Доля времени до следующего логического шага в диапазоне 0..=1.
    pub interpolation_alpha: f32,
}

/// Краткий отчёт об одном полностью разрешённом шаге.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepReport {
    /// Номер только что разрешённого шага.
    pub logical_step: u64,
    /// ID змеек, которые переместились.
    pub moved: Vec<SnakeId>,
    /// ID змеек, выбывших на этом шаге.
    pub died: Vec<SnakeId>,
    pub respawned: Vec<SnakeId>,
    /// ID выживших змеек, поглотивших еду.
    pub ate_food: Vec<SnakeId>,
    /// Число активных змеек после шага.
    pub survivors: usize,
}

/// Ошибки подачи действий или управления состоянием матча.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArenaError {
    /// Недопустимая конфигурация.
    Config(ConfigError),
    /// Нельзя запустить арену без змеек.
    NoParticipants,
    /// Шаг запрошен до запуска или во время состояния, где он недопустим.
    MatchNotRunning,
    /// Матч уже завершён.
    MatchFinished,
    /// Для ID переданы несколько команд.
    DuplicateAction(SnakeId),
    /// Участник перечислен в списке дисквалификации более одного раза.
    DuplicateDisqualification(SnakeId),
    /// Для того же шага передана команда дисквалифицированному участнику.
    ActionForDisqualifiedSnake(SnakeId),
    /// ID отсутствует в арене.
    UnknownSnake(SnakeId),
    /// Команда направлена выбывшей змейке.
    InactiveSnake(SnakeId),
}

impl fmt::Display for ArenaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => write!(f, "{error}"),
            Self::NoParticipants => write!(f, "для запуска арены нужна хотя бы одна змейка"),
            Self::MatchNotRunning => write!(f, "матч не запущен или приостановлен"),
            Self::MatchFinished => write!(f, "матч уже завершён"),
            Self::DuplicateAction(id) => {
                write!(f, "для змейки {:?} передано несколько действий", id)
            }
            Self::DuplicateDisqualification(id) => {
                write!(f, "змейка {:?} дважды указана для дисквалификации", id)
            }
            Self::ActionForDisqualifiedSnake(id) => write!(
                f,
                "для дисквалифицированной змейки {:?} передано действие",
                id
            ),
            Self::UnknownSnake(id) => write!(f, "неизвестный идентификатор змейки {:?}", id),
            Self::InactiveSnake(id) => write!(f, "змейка {:?} уже выбыла", id),
        }
    }
}

impl std::error::Error for ArenaError {}

impl From<ConfigError> for ArenaError {
    fn from(value: ConfigError) -> Self {
        Self::Config(value)
    }
}

/// Ошибки набора команд. Все проверки выполняются до изменения состояния.
pub type ActionError = ArenaError;

/// Детерминированная арена с одновременным разрешением действий.
pub struct Arena {
    // Элемент ООП: структура инкапсулирует игровое состояние, методы управляют его изменением.
    config: ArenaConfig,
    rules: Option<CompetitionRules>,
    seed: u64,
    rng: SeededRng,
    board: Board,
    snakes: Vec<Snake>,
    food: Vec<Food>,
    state: MatchState,
    logical_step: u64,
    next_snake_id: u32,
    accumulator: Duration,
    events: VecDeque<GameEvent>,
    result: Option<MatchResult>,
}

#[derive(Clone)]
struct PlannedMove {
    target: Position,
    direction: Direction,
    grows: bool,
    death: Option<DeathReason>,
}

impl Arena {
    /// Создаёт арену и размещает заданных участников, препятствия и еду.
    pub fn new(config: ArenaConfig, seed: u64) -> Result<Self, ConfigError> {
        Self::create(config, seed, None)
    }

    pub fn new_competition(
        mut config: ArenaConfig,
        seed: u64,
        mut rules: CompetitionRules,
    ) -> Result<Self, ConfigError> {
        // Legacy mode tags may still occur in archived maps. Every new match
        // uses the same survival rules.
        rules.mode = CompetitionMode::Survival;
        rules.length_advantage = false;
        rules.food.minimum = rules.food.initial;
        rules.food.maximum = rules.food.initial;
        rules.food.period = 0;
        rules.respawn_delay = None;
        rules.food_goal = None;
        rules.energy = None;
        config.auto_spawn_food = false;
        config.training_objective = None;
        Self::create(config, seed, Some(rules))
    }

    fn create(
        config: ArenaConfig,
        seed: u64,
        rules: Option<CompetitionRules>,
    ) -> Result<Self, ConfigError> {
        config.validate()?;
        let board = Board::new(config.width, config.height, &config.obstacles).map_err(
            |error| match error {
                crate::BoardError::InvalidDimensions => ConfigError::InvalidDimensions,
                crate::BoardError::ObstacleOutOfBounds(position) => {
                    ConfigError::ObstacleOutOfBounds(position)
                }
                crate::BoardError::DuplicateObstacle(position) => {
                    ConfigError::DuplicateObstacle(position)
                }
            },
        )?;
        let mut snakes = Vec::with_capacity(config.starting_snakes.len());
        for (index, snake_config) in config.starting_snakes.iter().cloned().enumerate() {
            let mut snake = Snake::from_config(SnakeId(index as u32 + 1), snake_config);
            snake.energy = rules.and_then(|rules| rules.energy);
            snakes.push(snake);
        }
        let next_snake_id = snakes.len() as u32 + 1;
        let mut fixed_food: Vec<_> = config
            .initial_food
            .iter()
            .copied()
            .map(|position| Food {
                position,
                kind: FoodKind::Normal,
            })
            .collect();
        if let Some(rules) = rules {
            fixed_food.sort_by_key(|food| food.position);
            fixed_food.truncate(rules.food.initial);
        }
        let mut arena = Self {
            config,
            rules,
            seed,
            rng: SeededRng::new(seed),
            board,
            snakes,
            food: fixed_food,
            state: MatchState::Ready,
            logical_step: 0,
            next_snake_id,
            accumulator: Duration::ZERO,
            events: VecDeque::new(),
            result: None,
        };
        let mut fixed_food_events = arena.food.clone();
        fixed_food_events.sort_by_key(|item| item.position);
        for food in fixed_food_events {
            arena.emit(GameEvent::FoodSpawned(food));
        }
        arena.refill_food();
        Ok(arena)
    }

    /// Возвращает исходную конфигурацию матча.
    pub fn rules(&self) -> Option<CompetitionRules> {
        self.rules
    }

    pub fn retains_bodies(&self) -> bool {
        self.rules
            .is_some_and(|rules| rules.mode == CompetitionMode::Territory)
    }

    pub fn config(&self) -> &ArenaConfig {
        &self.config
    }
    /// Текущее состояние матча.
    pub const fn state(&self) -> MatchState {
        self.state
    }
    /// Номер последнего завершённого логического шага.
    pub const fn logical_step(&self) -> u64 {
        self.logical_step
    }
    /// Seed, использованный для генерации еды и перезапуска.
    pub const fn seed(&self) -> u64 {
        self.seed
    }
    /// Возвращает участников, включая выбывших, в стабильном порядке ID.
    pub fn snakes(&self) -> &[Snake] {
        &self.snakes
    }
    /// Возвращает еду в стабильном порядке координат.
    pub fn food(&self) -> &[Food] {
        &self.food
    }
    /// Возвращает завершённый результат, если матч закончен.
    pub fn result(&self) -> Option<&MatchResult> {
        self.result.as_ref()
    }

    /// Добавляет участника до запуска матча и возвращает его уникальный ID.
    pub fn add_snake(&mut self, snake: SnakeConfig) -> Result<SnakeId, ConfigError> {
        if self.state != MatchState::Ready {
            return Err(ConfigError::InvalidSnake(
                "змейку можно добавить только до запуска".to_owned(),
            ));
        }
        if self.snakes.len() >= self.config.max_snakes {
            return Err(ConfigError::TooManyStartingSnakes);
        }
        let mut candidate = self.config.clone();
        candidate.starting_snakes.push(snake.clone());
        candidate.validate()?;

        let id = SnakeId(self.next_snake_id);
        self.next_snake_id = self.next_snake_id.saturating_add(1);
        self.food
            .retain(|food| !snake.segments.contains(&food.position));
        self.snakes.push(Snake::from_config(id, snake.clone()));
        self.config.starting_snakes.push(snake);
        self.refill_food();
        Ok(id)
    }

    /// Добавляет прямую змейку длиной `ArenaConfig::initial_snake_length`.
    pub fn add_default_snake(
        &mut self,
        name: impl Into<String>,
        head: Position,
        direction: Direction,
    ) -> Result<SnakeId, ConfigError> {
        let snake = SnakeConfig::straight(name, head, self.config.initial_snake_length, direction)
            .ok_or_else(|| {
                ConfigError::InvalidSnake("начальная длина змейки недопустима".to_owned())
            })?;
        self.add_snake(snake)
    }

    /// Запускает матч из состояния ожидания.
    pub fn start(&mut self) -> Result<(), ArenaError> {
        if self.state == MatchState::Finished {
            return Err(ArenaError::MatchFinished);
        }
        if self.state != MatchState::Ready {
            return Ok(());
        }
        if self.snakes.is_empty() {
            return Err(ArenaError::NoParticipants);
        }
        self.state = MatchState::Running;
        self.emit(GameEvent::MatchStarted);
        Ok(())
    }

    /// Приостанавливает активный матч.
    pub fn pause(&mut self) -> bool {
        if self.state != MatchState::Running {
            return false;
        }
        self.state = MatchState::Paused;
        self.accumulator = Duration::ZERO;
        self.emit(GameEvent::MatchPaused);
        true
    }

    /// Продолжает приостановленный матч.
    pub fn resume(&mut self) -> bool {
        if self.state != MatchState::Paused {
            return false;
        }
        self.state = MatchState::Running;
        self.accumulator = Duration::ZERO;
        self.emit(GameEvent::MatchResumed);
        true
    }

    /// Переключает между запущенным и приостановленным состояниями.
    pub fn toggle_pause(&mut self) -> bool {
        match self.state {
            MatchState::Running => self.pause(),
            MatchState::Paused => self.resume(),
            MatchState::Ready | MatchState::Finished => false,
        }
    }

    /// Выполняет один шаг. При паузе это используется для пошаговой отладки.
    pub fn step(&mut self, actions: &[BotAction]) -> Result<StepReport, ActionError> {
        self.step_with_disqualified(actions, &[])
    }

    /// Выполняет один шаг и одновременно исключает ботов, чьё решение завершилось ошибкой.
    ///
    /// Проверки всех ID выполняются до мутации. Дисквалифицированные змейки считаются
    /// выбывшими в начале фазы применения шага; их тела не участвуют в столкновениях этого
    /// шага. Остальные команды рассчитываются и разрешаются одновременно как обычно.
    pub fn step_with_disqualified(
        &mut self,
        actions: &[BotAction],
        disqualified: &[SnakeId],
    ) -> Result<StepReport, ActionError> {
        match self.state {
            MatchState::Ready => return Err(ArenaError::MatchNotRunning),
            MatchState::Finished => return Err(ArenaError::MatchFinished),
            MatchState::Running | MatchState::Paused => {}
        }
        let mut disqualified_set = BTreeSet::new();
        for id in disqualified {
            let Some(snake) = self.snakes.iter().find(|snake| snake.id == *id) else {
                return Err(ArenaError::UnknownSnake(*id));
            };
            if !matches!(&snake.status, SnakeStatus::Alive) {
                return Err(ArenaError::InactiveSnake(*id));
            }
            if !disqualified_set.insert(*id) {
                return Err(ArenaError::DuplicateDisqualification(*id));
            }
        }

        let mut submitted = BTreeMap::new();
        for action in actions {
            let Some(snake) = self.snakes.iter().find(|snake| snake.id == action.snake_id) else {
                return Err(ArenaError::UnknownSnake(action.snake_id));
            };
            if !matches!(&snake.status, SnakeStatus::Alive) {
                return Err(ArenaError::InactiveSnake(action.snake_id));
            }
            if disqualified_set.contains(&action.snake_id) {
                return Err(ArenaError::ActionForDisqualifiedSnake(action.snake_id));
            }
            if submitted
                .insert(action.snake_id, action.direction)
                .is_some()
            {
                return Err(ArenaError::DuplicateAction(action.snake_id));
            }
        }

        // Сначала составляем планы ходов по одному состоянию поля, учитывая запрет разворота и рост.
        let active_ids = self.active_ids();
        let moving_ids: Vec<_> = active_ids
            .iter()
            .copied()
            .filter(|id| !disqualified_set.contains(id))
            .collect();
        let mut planned = BTreeMap::new();
        for id in &moving_ids {
            let snake = self
                .snake_by_id(*id)
                .expect("active ID was collected from this arena");
            let requested = submitted.get(id).copied().unwrap_or(snake.direction);
            let direction = if requested == snake.direction.opposite() {
                snake.direction
            } else {
                requested
            };
            let target = snake.head().stepped(direction).unwrap_or(snake.head());
            let grows =
                self.retains_bodies() || self.food.iter().any(|food| food.position == target);
            planned.insert(
                *id,
                PlannedMove {
                    target,
                    direction,
                    grows,
                    death: None,
                },
            );
        }

        // До изменения тел определяем все столкновения, включая встречи и обмен клетками голов.
        self.mark_static_and_body_collisions(&moving_ids, &mut planned);
        self.mark_head_collisions(&moving_ids, &mut planned);
        self.mark_head_swaps(&moving_ids, &mut planned);
        if self.rules.is_some() {
            self.mark_nonvacating_tail_collisions(&moving_ids, &mut planned);
        }

        // После проверки применяем результаты, начисляем очки и формируем события шага.
        let mut report = StepReport::default();
        let mut eaten_positions = BTreeSet::new();
        let mut step_events = Vec::new();
        let points_per_food = self.config.points_per_food;
        let energy_limit = self.rules.and_then(|rules| rules.energy);
        let respawn_at = self
            .rules
            .and_then(|rules| rules.respawn_delay)
            .map(|delay| self.logical_step.saturating_add(1).saturating_add(delay));
        for id in &active_ids {
            if !disqualified_set.contains(id) {
                continue;
            }
            let snake = self
                .snake_by_id_mut(*id)
                .expect("active ID remains in the arena");
            snake.steps_alive = snake.steps_alive.saturating_add(1);
            snake.die(DeathReason::BotFailure, None);
            report.died.push(*id);
            step_events.push(GameEvent::SnakeDied {
                snake_id: *id,
                reason: DeathReason::BotFailure,
            });
        }
        for id in &moving_ids {
            let movement = planned
                .get(id)
                .expect("every active snake has a plan")
                .clone();
            let eaten = if movement.death.is_none() && movement.grows {
                self.food
                    .iter()
                    .find(|food| food.position == movement.target)
                    .copied()
            } else {
                None
            };
            {
                let snake = self
                    .snake_by_id_mut(*id)
                    .expect("active ID remains in the arena");
                snake.steps_alive = snake.steps_alive.saturating_add(1);
                if let Some(reason) = movement.death {
                    snake.die(reason.clone(), respawn_at);
                    report.died.push(*id);
                    step_events.push(GameEvent::SnakeDied {
                        snake_id: *id,
                        reason,
                    });
                } else {
                    let from = snake.head();
                    snake.move_to(movement.target, movement.direction, movement.grows);
                    report.moved.push(*id);
                    if let Some(food) = eaten {
                        eaten_positions.insert(food.position);
                        let points = points_per_food;
                        snake.score = snake.score.saturating_add(points);
                        snake.food_eaten = snake.food_eaten.saturating_add(1);
                        report.ate_food.push(*id);
                        step_events.push(GameEvent::FoodEaten {
                            snake_id: *id,
                            food,
                            points,
                            total_score: snake.score,
                        });
                    }
                    if let Some(energy) = &mut snake.energy {
                        *energy = if eaten.is_some() {
                            energy_limit.unwrap_or(*energy)
                        } else {
                            energy.saturating_sub(1)
                        };
                        if *energy == 0 {
                            snake.die(DeathReason::Starvation, None);
                            report.died.push(*id);
                            step_events.push(GameEvent::SnakeDied {
                                snake_id: *id,
                                reason: DeathReason::Starvation,
                            });
                        }
                    }
                    step_events.push(GameEvent::SnakeMoved {
                        snake_id: *id,
                        from,
                        to: movement.target,
                        direction: movement.direction,
                    });
                }
            }
        }
        for event in step_events {
            self.emit(event);
        }
        self.food
            .retain(|food| !eaten_positions.contains(&food.position));
        if self.rules.is_none() {
            self.refill_food();
        }
        self.logical_step = self.logical_step.saturating_add(1);
        if self.rules.is_some() {
            // Refill immediately, even when this is the final tick of a match.
            self.refill_food();
            self.update_match_end();
            if self.state != MatchState::Finished {
                self.respawn_ready(&mut report);
            }
        }
        report.logical_step = self.logical_step;
        report.survivors = self.active_ids().len();
        // Events: ядро сообщает о завершении шага через типизированное событие.
        self.emit(GameEvent::StepCompleted {
            step: self.logical_step,
        });
        if self.rules.is_none() {
            self.update_match_end();
        }
        Ok(report)
    }

    /// Выполняет фиксированные шаги по времени. Без callback змейки продолжают движение.
    pub fn advance(&mut self, frame_delta: Duration) -> usize {
        self.advance_with(frame_delta, |_, observation| {
            observation.own_snake.direction
        })
    }

    /// Автоматически продвигает матч, получая новое решение каждой змейки перед каждым шагом.
    /// Все callback-вызовы для одного тика получают наблюдения до изменения арены.
    pub fn advance_with<F>(&mut self, frame_delta: Duration, mut decide: F) -> usize
    where
        F: FnMut(SnakeId, &BotObservation) -> Direction,
    {
        self.advance_with_outcomes(frame_delta, |id, observation| {
            Ok::<Direction, ()>(decide(id, observation))
        })
    }

    /// Продвигает фиксированные шаги; ошибка одного алгоритма дисквалифицирует только его.
    ///
    /// Результат callback вычисляется по наблюдению до начала шага. Ошибки callback не
    /// прерывают расчёт решений остальных активных змей.
    pub fn advance_with_outcomes<F, E>(&mut self, frame_delta: Duration, mut decide: F) -> usize
    where
        F: FnMut(SnakeId, &BotObservation) -> Result<Direction, E>,
    {
        if self.state != MatchState::Running {
            self.accumulator = Duration::ZERO;
            return 0;
        }
        let interval = self.step_interval();
        let max_delta = interval.saturating_mul(MAX_STEPS_PER_ADVANCE as u32);
        self.accumulator = self.accumulator.saturating_add(frame_delta.min(max_delta));
        let mut steps = 0;
        while steps < MAX_STEPS_PER_ADVANCE && self.accumulator >= interval {
            let active_ids = self.active_ids();
            let mut actions = Vec::with_capacity(active_ids.len());
            let mut disqualified = Vec::new();
            for id in &active_ids {
                let Some(observation) = self.observe(*id) else {
                    continue;
                };
                match decide(*id, &observation) {
                    Ok(direction) => actions.push(BotAction {
                        snake_id: *id,
                        direction,
                    }),
                    Err(_) => disqualified.push(*id),
                }
            }
            self.accumulator -= interval;
            if self
                .step_with_disqualified(&actions, &disqualified)
                .is_err()
            {
                break;
            }
            steps += 1;
            if self.state != MatchState::Running {
                self.accumulator = Duration::ZERO;
                break;
            }
        }
        steps
    }

    /// Создаёт копию состояния для renderer и внешнего интерфейса.
    pub fn snapshot(&self) -> ArenaSnapshot {
        let interval = self.step_interval();
        let alpha = if interval.is_zero() {
            0.0
        } else {
            (self.accumulator.as_secs_f64() / interval.as_secs_f64()).clamp(0.0, 1.0) as f32
        };
        let snakes = self
            .snakes
            .iter()
            .map(|snake| {
                let mut view = SnakeSnapshot::from(snake);
                if self.rules.is_some() && snake.status != SnakeStatus::Alive {
                    // Keep final length and statistics, but not occupied cells on the board.
                    view.segments.clear();
                }
                view
            })
            .collect();
        let mut food = self.food.clone();
        food.sort_by_key(|item| item.position);
        ArenaSnapshot {
            board_width: self.board.width(),
            board_height: self.board.height(),
            snakes,
            food,
            obstacles: self.board.obstacles(),
            logical_step: self.logical_step,
            state: self.state,
            result: self.result.clone(),
            survivors: self.active_ids().len(),
            interpolation_alpha: alpha,
        }
    }

    /// Строит индивидуальное read-only наблюдение для активного участника.
    pub fn observe(&self, snake_id: SnakeId) -> Option<BotObservation> {
        let own_snake = self
            .snakes
            .iter()
            .find(|snake| snake.id == snake_id && matches!(&snake.status, SnakeStatus::Alive))?;
        let mut other_snakes: Vec<_> = self
            .snakes
            .iter()
            .filter(|snake| {
                snake.id != snake_id
                    && (self.retains_bodies() || snake.status == SnakeStatus::Alive)
            })
            .map(SnakeSnapshot::from)
            .collect();
        other_snakes.sort_by_key(|snake| snake.id);
        let mut food = self.food.clone();
        food.sort_by_key(|item| item.position);
        Some(BotObservation {
            board_width: self.board.width(),
            board_height: self.board.height(),
            own_snake: SnakeSnapshot::from(own_snake),
            other_snakes,
            food,
            obstacles: self.board.obstacles(),
            logical_step: self.logical_step,
            energy: own_snake.energy(),
        })
    }

    /// Извлекает одно ожидающее событие.
    pub fn pop_event(&mut self) -> Option<GameEvent> {
        self.events.pop_front()
    }
    /// Извлекает все события в порядке возникновения.
    pub fn drain_events(&mut self) -> Vec<GameEvent> {
        self.events.drain(..).collect()
    }
    /// Число ожидающих событий.
    pub fn pending_event_count(&self) -> usize {
        self.events.len()
    }

    /// Завершает матч вручную и сохраняет текущие standings.
    pub fn finish_manually(&mut self) {
        if self.state == MatchState::Finished {
            return;
        }
        self.finish(MatchEndReason::Manual, None);
    }

    /// Перезапускает арену с исходной конфигурацией и тем же seed.
    pub fn restart(&mut self) -> Result<(), ConfigError> {
        let replacement = Self::create(self.config.clone(), self.seed, self.rules)?;
        *self = replacement;
        Ok(())
    }

    /// Перезапускает арену с теми же настройками и новым seed.
    pub fn restart_with_seed(&mut self, seed: u64) -> Result<(), ConfigError> {
        let replacement = Self::create(self.config.clone(), seed, self.rules)?;
        *self = replacement;
        Ok(())
    }

    fn step_interval(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.config.ticks_per_second))
    }

    fn active_ids(&self) -> Vec<SnakeId> {
        let mut ids: Vec<_> = self
            .snakes
            .iter()
            .filter(|snake| matches!(&snake.status, SnakeStatus::Alive))
            .map(|snake| snake.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    fn snake_by_id(&self, id: SnakeId) -> Option<&Snake> {
        self.snakes.iter().find(|snake| snake.id == id)
    }

    fn snake_by_id_mut(&mut self, id: SnakeId) -> Option<&mut Snake> {
        self.snakes.iter_mut().find(|snake| snake.id == id)
    }

    // Проверяет стены, препятствия и тела с учётом освобождаемых хвостовых клеток.
    fn mark_static_and_body_collisions(
        &self,
        active_ids: &[SnakeId],
        planned: &mut BTreeMap<SnakeId, PlannedMove>,
    ) {
        let mut moving_bodies = HashMap::new();
        for snake in &self.snakes {
            if let Some(movement) = planned.get(&snake.id) {
                let occupied = snake.len() - usize::from(!movement.grows);
                let skip = usize::from(self.rules.is_none());
                moving_bodies.extend(
                    snake
                        .segments
                        .iter()
                        .take(occupied)
                        .skip(skip)
                        .map(|&position| (position, snake.id)),
                );
            } else if self.retains_bodies() {
                // In the current mode, disqualified snakes have no planned move:
                // they are excluded before collision resolution, not stationary bodies.
                moving_bodies.extend(snake.segments.iter().map(|&position| (position, snake.id)));
            }
        }
        for id in active_ids {
            let target = planned[id].target;
            if !self.board.contains(target) {
                planned.get_mut(id).expect("plan exists").death =
                    Some(DeathReason::Wall { position: target });
                continue;
            }
            if self.board.has_obstacle(target) {
                planned.get_mut(id).expect("plan exists").death =
                    Some(DeathReason::Obstacle { position: target });
                continue;
            }
            if let Some(&owner) = moving_bodies.get(&target) {
                // In a competition, a mutual exchange of old head cells is resolved
                // by the head-swap rule, not as ordinary contact with one body.
                // All other contacts (including a third snake entering this head)
                // remain body collisions.
                if self.rules.is_some()
                    && owner != *id
                    && self.snake_by_id(owner).is_some_and(|s| s.head() == target)
                    && self
                        .snake_by_id(*id)
                        .is_some_and(|s| planned.get(&owner).is_some_and(|m| m.target == s.head()))
                {
                    continue;
                }
                let death = if owner == *id {
                    DeathReason::OwnBody { position: target }
                } else {
                    DeathReason::SnakeBody {
                        position: target,
                        owner,
                    }
                };
                planned.get_mut(id).expect("plan exists").death = Some(death);
            }
        }
    }

    // Разрешает претензии нескольких голов на общую клетку по правилам режима.
    fn mark_head_collisions(
        &self,
        active_ids: &[SnakeId],
        planned: &mut BTreeMap<SnakeId, PlannedMove>,
    ) {
        let mut targets: BTreeMap<Position, Vec<SnakeId>> = BTreeMap::new();
        for id in active_ids {
            targets.entry(planned[id].target).or_default().push(*id);
        }
        for (position, ids) in targets.into_iter().filter(|(_, ids)| ids.len() > 1) {
            let max_length = ids
                .iter()
                .filter_map(|id| self.snake_by_id(*id).map(Snake::len))
                .max()
                .unwrap_or(0);
            let leaders: Vec<_> = ids
                .iter()
                .copied()
                .filter(|id| {
                    self.snake_by_id(*id)
                        .is_some_and(|snake| snake.len() == max_length)
                })
                .collect();
            if leaders.len() != 1 || self.rules.is_some_and(|rules| !rules.length_advantage) {
                for id in ids {
                    planned
                        .get_mut(&id)
                        .expect("plan exists")
                        .death
                        .get_or_insert(DeathReason::HeadCollision { position });
                }
            } else {
                let winner = leaders[0];
                for id in ids.into_iter().filter(|id| *id != winner) {
                    planned
                        .get_mut(&id)
                        .expect("plan exists")
                        .death
                        .get_or_insert(DeathReason::HeadCollision { position });
                }
            }
        }
    }

    // Обмен клетками двух голов также считается столкновением.
    fn mark_head_swaps(
        &self,
        active_ids: &[SnakeId],
        planned: &mut BTreeMap<SnakeId, PlannedMove>,
    ) {
        for (index, left_id) in active_ids.iter().enumerate() {
            for right_id in active_ids.iter().skip(index + 1) {
                let (Some(left), Some(right)) =
                    (self.snake_by_id(*left_id), self.snake_by_id(*right_id))
                else {
                    continue;
                };
                if planned[left_id].target == right.head()
                    && planned[right_id].target == left.head()
                {
                    // Both comparisons use pre-step lengths. Do not clear any
                    // independent death already set (e.g. a third head at the target).
                    let advantage = self.rules.is_some_and(|rules| rules.length_advantage);
                    if !advantage || left.len() <= right.len() {
                        planned
                            .get_mut(left_id)
                            .expect("plan exists")
                            .death
                            .get_or_insert(DeathReason::HeadSwap { other: *right_id });
                    }
                    if !advantage || right.len() <= left.len() {
                        planned
                            .get_mut(right_id)
                            .expect("plan exists")
                            .death
                            .get_or_insert(DeathReason::HeadSwap { other: *left_id });
                    }
                }
            }
        }
    }

    // A tail assumed free during planning only vacates if its owner actually moves.
    // Recompute until no newly failed snake can invalidate another move.
    fn mark_nonvacating_tail_collisions(
        &self,
        moving_ids: &[SnakeId],
        planned: &mut BTreeMap<SnakeId, PlannedMove>,
    ) {
        loop {
            let stationary_tails: HashMap<_, _> = moving_ids
                .iter()
                .filter(|id| planned[id].death.is_some() && !planned[id].grows)
                .filter_map(|id| {
                    self.snake_by_id(*id)?
                        .segments
                        .back()
                        .map(|&tail| (tail, *id))
                })
                .collect();
            let failed: Vec<_> = moving_ids
                .iter()
                .filter(|id| planned[id].death.is_none())
                .filter_map(|id| {
                    let target = planned[id].target;
                    stationary_tails
                        .get(&target)
                        .map(|&owner| (*id, target, owner))
                })
                .collect();
            if failed.is_empty() {
                break;
            }
            for (id, position, owner) in failed {
                planned.get_mut(&id).expect("plan exists").death =
                    Some(DeathReason::SnakeBody { position, owner });
            }
        }
    }

    fn refill_food(&mut self) {
        let target = match self.rules {
            Some(rules) => rules.food.initial,
            None if self.config.auto_spawn_food => self.config.food_count,
            None => return,
        };
        while self.food.len() < target {
            let mut occupied: HashSet<_> = self.food.iter().map(|food| food.position).collect();
            for snake in self
                .snakes
                .iter()
                .filter(|snake| matches!(&snake.status, SnakeStatus::Alive))
            {
                occupied.extend(snake.segments.iter().copied());
            }
            let Some(food) = spawn_food(&self.board, &occupied, &mut self.rng) else {
                break;
            };
            self.food.push(food);
            self.emit(GameEvent::FoodSpawned(food));
        }
        self.food.sort_by_key(|item| item.position);
    }

    // Возвращает ожидающих возрождения змеек, если доступно безопасное место.
    fn respawn_ready(&mut self, report: &mut StepReport) {
        let mut due: Vec<_> = self
            .snakes
            .iter()
            .filter_map(|snake| {
                let at = snake.respawn_at?;
                (at <= self.logical_step).then_some((
                    at,
                    snake.start,
                    snake.id,
                    snake.initial_length,
                ))
            })
            .collect();
        if due.is_empty() {
            return;
        }
        due.sort_unstable();
        let mut occupied: HashSet<_> = self.food.iter().map(|food| food.position).collect();
        occupied.extend(
            self.snakes
                .iter()
                .filter(|snake| snake.status == SnakeStatus::Alive)
                .flat_map(|snake| snake.segments.iter().copied()),
        );
        for (_, start, id, length) in due {
            let mut positions: Vec<_> = self.board.all_positions().collect();
            positions.sort_unstable_by_key(|position| {
                (
                    start.x.abs_diff(position.x) + start.y.abs_diff(position.y),
                    *position,
                )
            });
            let slot = positions.into_iter().find_map(|head| {
                Direction::ALL.into_iter().find_map(|direction| {
                    let exit = head.stepped(direction)?;
                    if !self.board.is_free(exit, &occupied) {
                        return None;
                    }
                    let candidate = SnakeConfig::straight("", head, length, direction)?;
                    candidate
                        .segments
                        .iter()
                        .all(|cell| self.board.is_free(*cell, &occupied))
                        .then_some((candidate, exit))
                })
            });
            if let Some((candidate, exit)) = slot {
                occupied.extend(candidate.segments.iter().copied());
                occupied.insert(exit);
                let snake = self
                    .snake_by_id_mut(id)
                    .expect("respawn ID belongs to arena");
                snake.segments = candidate.segments.into();
                snake.direction = candidate.direction;
                snake.status = SnakeStatus::Alive;
                snake.respawn_at = None;
                snake.respawns = snake.respawns.saturating_add(1);
                report.respawned.push(id);
            }
        }
    }

    // Проверяет цель, число выживших и лимит шагов в зависимости от режима игры.
    fn update_match_end(&mut self) {
        let alive = self.active_ids();
        if let Some(rules) = self.rules {
            let reason = if rules
                .food_goal
                .is_some_and(|goal| self.snakes.iter().any(|snake| snake.food_eaten() >= goal))
            {
                Some(MatchEndReason::ObjectiveCompleted)
            } else if alive.is_empty() && !self.snakes.iter().any(Snake::awaiting_respawn) {
                Some(MatchEndReason::AllEliminated)
            } else if rules.mode != CompetitionMode::FoodHunt
                && (self.snakes.len() > 1 || self.config.end_when_one_snake_remains)
                && alive.len() == 1
            {
                Some(MatchEndReason::OneSurvivor)
            } else if self.config.max_steps > 0 && self.logical_step >= self.config.max_steps {
                Some(MatchEndReason::StepLimit)
            } else {
                None
            };
            if let Some(reason) = reason {
                self.finish(reason, None);
            }
            return;
        }
        if alive.is_empty() {
            self.finish(MatchEndReason::AllEliminated, None);
            return;
        }
        if let Some(winner) = self.objective_winner(&alive) {
            self.finish(MatchEndReason::ObjectiveCompleted, winner);
            return;
        }
        if self.config.end_when_one_snake_remains && self.snakes.len() > 1 && alive.len() == 1 {
            self.finish(MatchEndReason::OneSurvivor, Some(alive[0]));
            return;
        }
        if self.config.max_steps > 0 && self.logical_step >= self.config.max_steps {
            self.finish(MatchEndReason::StepLimit, None);
        }
    }

    fn objective_winner(&self, alive: &[SnakeId]) -> Option<Option<SnakeId>> {
        let objective = self.config.training_objective.as_ref()?;
        if let TrainingObjective::Steps(limit) = objective {
            if self.logical_step < *limit {
                return None;
            }
            return Some(self.best_ranked(alive));
        }
        let qualified: Vec<_> = alive
            .iter()
            .copied()
            .filter(|id| {
                let Some(snake) = self.snake_by_id(*id) else {
                    return false;
                };
                match objective {
                    TrainingObjective::ScoreAtLeast(score) => snake.score >= *score,
                    TrainingObjective::EatFood(count) => snake.food_eaten >= *count,
                    TrainingObjective::Reach(position) => snake.head() == *position,
                    TrainingObjective::Steps(_) => false,
                }
            })
            .collect();
        if qualified.is_empty() {
            None
        } else {
            Some(self.best_ranked(&qualified))
        }
    }

    fn best_ranked(&self, candidates: &[SnakeId]) -> Option<SnakeId> {
        let snakes = candidates.iter().filter_map(|id| self.snake_by_id(*id));
        let best = snakes
            .clone()
            .max_by_key(|snake| (snake.score, snake.len()))?;
        let tied = snakes
            .filter(|snake| (snake.score, snake.len()) == (best.score, best.len()))
            .count();
        (tied == 1).then_some(best.id)
    }

    // Фиксирует итог матча. При равной лучшей оценке единственного победителя нет.
    fn finish(&mut self, reason: MatchEndReason, winner: Option<SnakeId>) {
        if self.state == MatchState::Finished {
            return;
        }
        let resolved_winner = if let Some(rules) = self.rules {
            let mut ranked = self
                .snakes
                .iter()
                .filter(|snake| {
                    snake.status == SnakeStatus::Alive
                        && snake.death_reason() != Some(&DeathReason::BotFailure)
                })
                .map(|snake| (rules.ranking(snake), snake.id))
                .collect::<Vec<_>>();
            ranked.sort_unstable_by_key(|(key, _)| std::cmp::Reverse(*key));
            ranked
                .first()
                .filter(|first| ranked.get(1).map(|second| second.0) != Some(first.0))
                .map(|(_, id)| *id)
        } else {
            match reason {
                MatchEndReason::OneSurvivor | MatchEndReason::ObjectiveCompleted => winner,
                MatchEndReason::AllEliminated => None,
                MatchEndReason::StepLimit | MatchEndReason::Manual => {
                    self.best_ranked(&self.active_ids())
                }
            }
        };
        let mut final_standings: Vec<_> = self
            .snakes
            .iter()
            .map(|snake| Standing {
                snake_id: snake.id,
                name: snake.name.clone(),
                score: snake.score,
                length: snake.len(),
                alive: matches!(&snake.status, SnakeStatus::Alive),
            })
            .collect();
        final_standings.sort_by_key(|standing| standing.snake_id);
        let result = MatchResult {
            reason,
            winner: resolved_winner,
            final_standings,
        };
        self.state = MatchState::Finished;
        self.accumulator = Duration::ZERO;
        self.result = Some(result.clone());
        self.emit(GameEvent::MatchFinished { result });
    }

    fn emit(&mut self, event: GameEvent) {
        if self.events.len() == MAX_PENDING_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }
}

impl From<&Snake> for SnakeSnapshot {
    fn from(snake: &Snake) -> Self {
        let segments: Vec<_> = snake.segments.iter().copied().collect();
        Self {
            id: snake.id,
            name: snake.name.clone(),
            head: snake.head(),
            length: segments.len(),
            segments,
            direction: snake.direction,
            score: snake.score,
            food_eaten: snake.food_eaten,
            steps_alive: snake.steps_alive,
            status: snake.status.clone(),
        }
    }
}
