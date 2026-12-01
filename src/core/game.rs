use std::{collections::{HashSet, VecDeque}, time::Duration};

use super::{
    board::Board,
    collision::{CollisionKind, CollisionReport},
    config::{ConfigError, GameConfig},
    direction::Direction,
    events::GameEvent,
    food::{spawn_food, Food, SeededRng},
    input::InputCommand,
    position::Position,
    snake::Snake,
    state::GameState,
};
use crate::modes::{BoundaryResolution, ClassicRules, CollisionResponse, GameRules};

/// Максимум шагов симуляции за один кадр отрисовки.
pub const MAX_STEPS_PER_FRAME: usize = 8;
const MAX_PENDING_EVENTS: usize = 256;

/// Статистика текущей игровой сессии.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameStats {
    /// Накопленные очки.
    pub score: u32,
    /// Число съеденных объектов еды.
    pub food_eaten: u32,
    /// Текущая длина змейки в сегментах.
    pub snake_length: usize,
    /// Число выполненных фиксированных шагов, включая шаг со столкновением.
    pub logical_steps: u64,
    /// Время, проведённое в активной игре; пауза не учитывается.
    pub active_time: Duration,
}

/// Неизменяемая копия данных, необходимых отрисовке и UI.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSnapshot {
    /// Ширина поля в клетках.
    pub board_width: u16,
    /// Высота поля в клетках.
    pub board_height: u16,
    /// Текущие сегменты от головы к хвосту.
    pub snake_segments: Vec<Position>,
    /// Предыдущие позиции сегментов, согласованные по длине с `snake_segments`.
    pub previous_snake_segments: Vec<Position>,
    /// Текущее логическое направление змейки.
    pub direction: Direction,
    /// Еда, либо `None`, если игровое поле заполнено.
    pub food: Option<Food>,
    /// Препятствия основы и активного игрового режима.
    pub obstacles: Vec<Position>,
    /// Состояние игровой сессии.
    pub state: GameState,
    /// Копия статистики сессии.
    pub stats: GameStats,
    /// Доля времени, накопленная до следующего логического шага, в диапазоне 0..=1.
    pub interpolation_alpha: f32,
    /// Скорость режима в клетках в секунду.
    /// Фактическая скорость режима в клетках в секунду.
    pub speed_cells_per_second: f64,
}

/// Игровая сессия. Все изменяемые данные доступны только через контролируемый API.
pub struct Game {
    config: GameConfig,
    seed: u64,
    rng: SeededRng,
    board: Board,
    initial_board: Board,
    snake: Snake,
    initial_snake: Snake,
    previous_segments: Vec<Position>,
    food: Option<Food>,
    state: GameState,
    stats: GameStats,
    direction_commands: VecDeque<Direction>,
    accumulator: Duration,
    events: VecDeque<GameEvent>,
    rules: Box<dyn GameRules>,
}

impl Game {
    /// Создаёт классическую игру с воспроизводимым seed.
    pub fn new(config: GameConfig, seed: u64) -> Result<Self, ConfigError> {
        Self::new_with_rules(config, seed, ClassicRules)
    }

    /// Создаёт сессию с пользовательским контрактом правил игрового режима.
    pub fn new_with_rules<R: GameRules + 'static>(
        config: GameConfig,
        seed: u64,
        rules: R,
    ) -> Result<Self, ConfigError> {
        config.validate()?;
        let board = Board::new(config.width, config.height, &config.obstacles).map_err(|error| match error {
            super::board::BoardError::InvalidDimensions => ConfigError::InvalidDimensions,
            super::board::BoardError::ObstacleOutOfBounds(position) => ConfigError::ObstacleOutOfBounds(position),
            super::board::BoardError::DuplicateObstacle(position) => ConfigError::DuplicateObstacle(position),
        })?;
        let head_x = (i32::from(config.width) + config.initial_snake_length as i32 - 2) / 2;
        let head = Position::new(head_x, i32::from(config.height) / 2);
        let snake = Snake::new(head, config.initial_snake_length, Direction::Right)
            .map_err(|_| ConfigError::InvalidSnakeLength)?;
        let mut rng = SeededRng::new(seed);
        let rules: Box<dyn GameRules> = Box::new(rules);
        let mode_obstacles = rules.additional_obstacles(&board);
        let mut food = spawn_food(&board, &occupied_positions(&snake, &mode_obstacles), &mut rng)
            .ok_or(ConfigError::NoFreeCell)?;
        food.kind = rules.food_kind(0);
        let previous_segments: Vec<_> = snake.segments().iter().copied().collect();
        let initial_length = snake.len();
        let initial_board = board.clone();
        let initial_snake = snake.clone();
        let mut game = Self {
            config,
            seed,
            rng,
            board,
            initial_board,
            snake,
            initial_snake,
            previous_segments,
            food: Some(food),
            state: GameState::Ready,
            stats: GameStats { snake_length: initial_length, ..GameStats::default() },
            direction_commands: VecDeque::new(),
            accumulator: Duration::ZERO,
            events: VecDeque::new(),
            rules,
        };
        game.emit(GameEvent::FoodSpawned { position: food.position });
        Ok(game)
    }

    /// Централизованная конфигурация текущей сессии.
    pub fn config(&self) -> &GameConfig { &self.config }
    /// Текущее состояние конечного автомата.
    pub const fn state(&self) -> GameState { self.state }
    /// Текущая статистика сессии.
    pub const fn stats(&self) -> GameStats { self.stats }
    /// Возвращает число команд направления, ожидающих логического шага.
    pub fn queued_direction_count(&self) -> usize { self.direction_commands.len() }

    /// Обрабатывает абстрактную команду и сообщает, была ли она принята.
    pub fn handle_command(&mut self, command: InputCommand) -> bool {
        match command {
            InputCommand::Start if self.state == GameState::Ready => {
                self.change_state(GameState::Running);
                self.emit(GameEvent::GameStarted);
                true
            }
            InputCommand::Pause if self.state == GameState::Running => {
                self.pause();
                true
            }
            InputCommand::Resume if self.state == GameState::Paused => {
                self.resume();
                true
            }
            InputCommand::TogglePause if self.state == GameState::Running => {
                self.pause();
                true
            }
            InputCommand::TogglePause if self.state == GameState::Paused => {
                self.resume();
                true
            }
            InputCommand::Restart => {
                self.restart();
                true
            }
            InputCommand::ChangeDirection(direction) if self.state == GameState::Running => {
                self.queue_direction(direction)
            }
            _ => false,
        }
    }

    /// Накопливает время кадра и выполняет фиксированные логические шаги.
    /// Возвращает число выполненных шагов; избыток большого кадра отбрасывается.
    pub fn advance(&mut self, frame_delta: Duration) -> usize {
        if self.state != GameState::Running {
            self.accumulator = Duration::ZERO;
            return 0;
        }
        let maximum_delta = self.current_interval().saturating_mul(MAX_STEPS_PER_FRAME as u32);
        self.accumulator = self.accumulator.saturating_add(frame_delta.min(maximum_delta));
        let mut steps = 0;
        while steps < MAX_STEPS_PER_FRAME {
            let interval = self.current_interval();
            if self.accumulator < interval { break; }
            self.accumulator -= interval;
            self.logical_step(interval);
            steps += 1;
            if self.state != GameState::Running {
                self.accumulator = Duration::ZERO;
                break;
            }
        }
        steps
    }

    /// Возвращает снимок для отрисовки. Изменение снимка не меняет сессию.
    pub fn snapshot(&self) -> GameSnapshot {
        let interval = self.current_interval();
        let alpha = (self.accumulator.as_secs_f64() / interval.as_secs_f64()).clamp(0.0, 1.0) as f32;
        let mut obstacles = self.board.obstacles();
        obstacles.extend(self.rules.additional_obstacles(&self.board));
        obstacles.sort_unstable();
        obstacles.dedup();
        GameSnapshot {
            board_width: self.board.width(),
            board_height: self.board.height(),
            snake_segments: self.snake.segments().iter().copied().collect(),
            previous_snake_segments: self.previous_segments.clone(),
            direction: self.snake.direction(),
            food: self.food,
            obstacles,
            state: self.state,
            stats: self.stats,
            interpolation_alpha: alpha,
            speed_cells_per_second: 1.0 / interval.as_secs_f64(),
        }
    }

    /// Извлекает одно ожидающее событие.
    pub fn pop_event(&mut self) -> Option<GameEvent> { self.events.pop_front() }

    /// Извлекает все ожидающие события в порядке возникновения.
    pub fn drain_events(&mut self) -> Vec<GameEvent> { self.events.drain(..).collect() }

    /// Количество событий, ожидающих обработки подписчиками.
    pub fn pending_event_count(&self) -> usize { self.events.len() }

    fn queue_direction(&mut self, direction: Direction) -> bool {
        let projected = self.direction_commands.back().copied().unwrap_or(self.snake.direction());
        if direction == projected || direction == projected.opposite()
            || self.direction_commands.len() >= self.config.max_direction_buffer
        {
            return false;
        }
        self.direction_commands.push_back(direction);
        true
    }

    fn logical_step(&mut self, interval: Duration) {
        let direction = self.direction_commands.pop_front().unwrap_or(self.snake.direction());
        let from = self.snake.head();
        let Some(raw_target) = from.stepped(direction) else {
            self.resolve_collision(CollisionReport { kind: CollisionKind::Wall, position: from }, direction);
            self.finish_tick(interval);
            return;
        };
        let target = match self.rules.resolve_boundary(raw_target, &self.board) {
            BoundaryResolution::MoveTo(position) => position,
            BoundaryResolution::Collision => {
                self.resolve_collision(CollisionReport { kind: CollisionKind::Wall, position: raw_target }, direction);
                self.finish_tick(interval);
                return;
            }
        };
        let growing = self.food.is_some_and(|food| food.position == target);
        if let Some(collision) = self.rules.collision_at(target, &self.board, &self.snake, growing) {
            self.resolve_collision(collision, direction);
            self.finish_tick(interval);
            return;
        }

        let old_segments: Vec<_> = self.snake.segments().iter().copied().collect();
        self.snake.advance(target, direction, growing);
        let mut previous = old_segments;
        if growing {
            if let Some(&old_tail) = previous.last() { previous.push(old_tail); }
        }
        self.previous_segments = previous;
        self.stats.logical_steps = self.stats.logical_steps.saturating_add(1);
        self.stats.snake_length = self.snake.len();
        self.emit(GameEvent::SnakeMoved { from, to: target, direction, grew: growing });

        if growing {
            let eaten = self.food.take();
            if let Some(food) = eaten {
                let old_score = self.stats.score;
                let points = self.rules.score_for_food(&food, self.config.points_per_food);
                self.stats.score = self.stats.score.saturating_add(points);
                self.stats.food_eaten = self.stats.food_eaten.saturating_add(1);
                self.emit(GameEvent::FoodEaten {
                    position: food.position,
                    points,
                    total_score: self.stats.score,
                    food_count: self.stats.food_eaten,
                });
                if self.stats.score != old_score {
                    self.emit(GameEvent::ScoreChanged { old_score, new_score: self.stats.score });
                }
            }
            let mode_obstacles = self.rules.additional_obstacles(&self.board);
            let occupied = occupied_positions(&self.snake, &mode_obstacles);
            self.food = spawn_food(&self.board, &occupied, &mut self.rng);
            if let Some(food) = &mut self.food { food.kind = self.rules.food_kind(self.stats.food_eaten); }
            if let Some(food) = self.food {
                self.emit(GameEvent::FoodSpawned { position: food.position });
            } else {
                self.change_state(GameState::Victory);
                self.emit(GameEvent::Victory);
            }
        }
        if self.state == GameState::Running
            && self.rules.additional_victory(&self.board, &self.snake, &self.stats)
        {
            self.change_state(GameState::Victory);
            self.emit(GameEvent::Victory);
        }
        if self.state == GameState::Running
            && self.rules.additional_game_over(&self.board, &self.snake, &self.stats)
        {
            self.change_state(GameState::GameOver);
            self.emit(GameEvent::GameOver { reason: None });
        }
        self.finish_tick(interval);
    }

    fn resolve_collision(&mut self, collision: CollisionReport, direction: Direction) {
        self.stats.logical_steps = self.stats.logical_steps.saturating_add(1);
        self.snake.set_direction(direction);
        self.emit(GameEvent::CollisionOccurred { kind: collision.kind, position: collision.position });
        if self.rules.collision_response(collision.kind) == CollisionResponse::EndGame {
            self.direction_commands.clear();
            self.change_state(GameState::GameOver);
            self.emit(GameEvent::GameOver { reason: Some(collision.kind) });
        }
    }

    fn finish_tick(&mut self, interval: Duration) {
        self.stats.active_time = self.stats.active_time.saturating_add(interval);
    }

    fn pause(&mut self) {
        self.change_state(GameState::Paused);
        self.direction_commands.clear();
        self.accumulator = Duration::ZERO;
        self.emit(GameEvent::GamePaused);
    }

    fn resume(&mut self) {
        self.accumulator = Duration::ZERO;
        self.change_state(GameState::Running);
        self.emit(GameEvent::GameResumed);
    }

    fn restart(&mut self) {
        self.rules.reset();
        self.board = self.initial_board.clone();
        self.snake = self.initial_snake.clone();
        self.previous_segments = self.snake.segments().iter().copied().collect();
        self.rng = SeededRng::new(self.seed);
        let mode_obstacles = self.rules.additional_obstacles(&self.board);
        self.food = spawn_food(&self.board, &occupied_positions(&self.snake, &mode_obstacles), &mut self.rng);
        if let Some(food) = &mut self.food { food.kind = self.rules.food_kind(0); }
        self.stats = GameStats { snake_length: self.snake.len(), ..GameStats::default() };
        self.direction_commands.clear();
        self.accumulator = Duration::ZERO;
        self.change_state(GameState::Ready);
        self.emit(GameEvent::GameRestarted);
        if let Some(food) = self.food { self.emit(GameEvent::FoodSpawned { position: food.position }); }
        else {
            self.change_state(GameState::Victory);
            self.emit(GameEvent::Victory);
        }
    }

    fn change_state(&mut self, next: GameState) {
        if self.state != next {
            let previous = self.state;
            self.state = next;
            if next != GameState::Running {
                self.previous_segments = self.snake.segments().iter().copied().collect();
            }
            self.emit(GameEvent::StateChanged { from: previous, to: next });
        }
    }

    fn emit(&mut self, event: GameEvent) {
        if self.events.len() == MAX_PENDING_EVENTS { self.events.pop_front(); }
        self.events.push_back(event);
    }

    fn base_interval(&self) -> Duration {
        Duration::from_secs_f64(1.0 / self.config.speed_cells_per_second)
    }

    fn current_interval(&self) -> Duration {
        self.rules.movement_interval(self.base_interval(), &self.stats).max(Duration::from_millis(1))
    }
}

fn occupied_positions(snake: &Snake, additional_obstacles: &[Position]) -> HashSet<Position> {
    let mut occupied: HashSet<_> = snake.segments().iter().copied().collect();
    occupied.extend(additional_obstacles.iter().copied());
    occupied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::GameRules;

    struct OneModeObstacle;

    impl GameRules for OneModeObstacle {
        fn additional_obstacles(&self, _board: &Board) -> Vec<Position> {
            vec![Position::new(3, 2)]
        }
    }

    fn test_game(config: GameConfig, seed: u64) -> Game {
        match Game::new(config, seed) {
            Ok(game) => game,
            Err(error) => panic!("test configuration must be valid: {error}"),
        }
    }

    fn tick(game: &mut Game) {
        game.advance(Duration::from_millis(150));
    }

    #[test]
    fn eating_food_grows_snake_and_emits_score_events() {
        let config = GameConfig { width: 9, height: 7, initial_snake_length: 3, ..GameConfig::default() };
        let mut game = test_game(config, 10);
        game.snake = Snake::from_test_segments(
            vec![Position::new(2, 2), Position::new(1, 2), Position::new(0, 2)],
            Direction::Right,
        );
        game.previous_segments = game.snake.segments().iter().copied().collect();
        game.food = Some(Food { position: Position::new(3, 2), kind: super::super::food::FoodKind::Normal });
        game.handle_command(InputCommand::Start);
        tick(&mut game);

        assert_eq!(game.stats.score, 10);
        assert_eq!(game.stats.food_eaten, 1);
        assert_eq!(game.stats.snake_length, 4);
        let events = game.drain_events();
        assert!(events.iter().any(|event| matches!(event, GameEvent::FoodEaten { points: 10, total_score: 10, .. })));
        assert!(events.iter().any(|event| matches!(event, GameEvent::ScoreChanged { old_score: 0, new_score: 10 })));
        assert_eq!(game.snapshot().previous_snake_segments.len(), game.snapshot().snake_segments.len());
    }

    #[test]
    fn moving_into_tail_cell_is_allowed_when_tail_moves() {
        let config = GameConfig { width: 6, height: 6, initial_snake_length: 4, ..GameConfig::default() };
        let mut game = test_game(config, 11);
        game.snake = Snake::from_test_segments(
            vec![Position::new(2, 2), Position::new(2, 3), Position::new(1, 3), Position::new(1, 2)],
            Direction::Up,
        );
        game.previous_segments = game.snake.segments().iter().copied().collect();
        game.food = Some(Food { position: Position::new(5, 5), kind: super::super::food::FoodKind::Normal });
        game.handle_command(InputCommand::Start);
        game.handle_command(InputCommand::ChangeDirection(Direction::Left));
        tick(&mut game);

        assert_eq!(game.state, GameState::Running);
        assert_eq!(game.snake.head(), Position::new(1, 2));
        assert_eq!(game.snake.len(), 4);
    }

    #[test]
    fn self_collision_detects_body_but_not_just_the_vacating_tail() {
        let config = GameConfig { width: 10, height: 8, initial_snake_length: 5, ..GameConfig::default() };
        let mut game = test_game(config, 13);
        game.snake = Snake::from_test_segments(
            vec![Position::new(4, 4), Position::new(3, 4), Position::new(2, 4), Position::new(1, 4), Position::new(0, 4)],
            Direction::Right,
        );
        game.previous_segments = game.snake.segments().iter().copied().collect();
        game.food = Some(Food { position: Position::new(9, 7), kind: super::super::food::FoodKind::Normal });
        game.handle_command(InputCommand::Start);

        for direction in [Direction::Up, Direction::Left, Direction::Down] {
            game.handle_command(InputCommand::ChangeDirection(direction));
            tick(&mut game);
        }
        assert_eq!(game.state, GameState::GameOver);
        assert!(game.drain_events().iter().any(|event| matches!(event,
            GameEvent::CollisionOccurred { kind: CollisionKind::SelfCollision, .. }
        )));
    }

    #[test]
    fn consuming_last_free_cell_causes_victory() {
        let config = GameConfig { width: 5, height: 1, initial_snake_length: 4, ..GameConfig::default() };
        let mut game = test_game(config, 14);
        game.snake = Snake::from_test_segments(
            vec![Position::new(1, 0), Position::new(2, 0), Position::new(3, 0), Position::new(4, 0)],
            Direction::Left,
        );
        game.previous_segments = game.snake.segments().iter().copied().collect();
        game.food = Some(Food { position: Position::new(0, 0), kind: super::super::food::FoodKind::Normal });
        game.handle_command(InputCommand::Start);
        tick(&mut game);

        assert_eq!(game.state, GameState::Victory);
        assert_eq!(game.stats.snake_length, 5);
        assert!(game.food.is_none());
        assert!(game.drain_events().iter().any(|event| matches!(event, GameEvent::Victory)));
    }

    #[test]
    fn event_queue_discards_oldest_events_at_its_capacity() {
        let mut game = test_game(GameConfig::default(), 15);
        for _ in 0..300 { game.emit(GameEvent::GameStarted); }
        assert_eq!(game.pending_event_count(), MAX_PENDING_EVENTS);
        assert!(game.drain_events().iter().all(|event| matches!(event, GameEvent::GameStarted)));
    }

    #[test]
    fn restart_clears_counters_commands_accumulator_and_restores_world() {
        let mut game = test_game(GameConfig::default(), 16);
        let initial = game.snapshot();
        game.stats.score = 80;
        game.stats.food_eaten = 8;
        game.stats.logical_steps = 24;
        game.stats.active_time = Duration::from_secs(12);
        game.direction_commands.push_back(Direction::Up);
        game.accumulator = Duration::from_millis(80);
        game.restart();

        assert_eq!(game.stats, GameStats { snake_length: 4, ..GameStats::default() });
        assert_eq!(game.direction_commands.len(), 0);
        assert_eq!(game.accumulator, Duration::ZERO);
        assert_eq!(game.snapshot().snake_segments, initial.snake_segments);
        assert_eq!(game.snapshot().food, initial.food);
        assert_eq!(game.state, GameState::Ready);
    }

    #[test]
    fn mode_obstacles_are_snapshotted_block_movement_and_exclude_food() {
        let config = GameConfig { width: 5, height: 4, initial_snake_length: 2, ..GameConfig::default() };
        let mut game = Game::new_with_rules(config, 17, OneModeObstacle)
            .unwrap_or_else(|error| panic!("test configuration must be valid: {error}"));
        let snapshot = game.snapshot();
        assert!(snapshot.obstacles.contains(&Position::new(3, 2)));
        assert_ne!(snapshot.food.map(|food| food.position), Some(Position::new(3, 2)));

        game.handle_command(InputCommand::Start);
        tick(&mut game);
        assert_eq!(game.state, GameState::GameOver);
    }
}

