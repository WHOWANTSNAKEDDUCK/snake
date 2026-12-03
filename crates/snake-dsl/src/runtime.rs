use std::collections::{BTreeMap, HashMap};

use arena_core::{
    ActionError, Arena, ArenaError, BotAction, BotObservation, CellState, Direction, MatchState,
    Position, SnakeId, SnakeSnapshot, SnakeStatus, StepReport,
};

use crate::{
    Diagnostic, ErrorKind, Location, Program,
    parser::{Cell, Op},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionState {
    Ready,
    Suspended,
    Finished,
    Failed(Diagnostic),
}

/// Состояние исполнения одной змейки.
#[derive(Debug)]
pub struct Interpreter {
    program: Program,
    pc: usize,
    last_move: Option<Location>,
    repeats: Vec<u32>,
    conditions: Vec<bool>,
    state: ExecutionState,
}

impl Interpreter {
    pub(crate) fn new(program: Program) -> Self {
        Self {
            program,
            pc: 0,
            last_move: None,
            repeats: Vec::new(),
            conditions: Vec::new(),
            state: ExecutionState::Ready,
        }
    }

    pub fn state(&self) -> &ExecutionState {
        &self.state
    }

    /// Позиция следующей инструкции или место окончания программы.
    pub fn location(&self) -> Location {
        self.program
            .code
            .get(self.pc)
            .map_or(self.program.end, |instruction| instruction.location)
    }

    pub fn restart(&mut self) {
        self.pc = 0;
        self.last_move = None;
        self.repeats.clear();
        self.conditions.clear();
        self.state = ExecutionState::Ready;
    }

    /// Позиция последней выданной команды движения.
    pub fn last_move(&self) -> Option<Location> {
        self.last_move
    }

    /// Принимает решение по одному наблюдению и останавливается после команды движения.
    pub fn decide(&mut self, observation: &BotObservation) -> Result<Direction, Diagnostic> {
        self.decide_from(&observation.own_snake, |position| {
            observation.cell_at(position)
        })
    }

    fn decide_from(
        &mut self,
        snake: &SnakeSnapshot,
        cell_at: impl Fn(Position) -> CellState,
    ) -> Result<Direction, Diagnostic> {
        match &self.state {
            ExecutionState::Failed(error) => return Err(error.clone()),
            ExecutionState::Finished => return Err(self.ended()),
            _ => {}
        }

        let mut neighbors = [None; 4];
        for _ in 0..self.program.budget {
            let Some(&instruction) = self.program.code.get(self.pc) else {
                self.state = ExecutionState::Finished;
                return Err(self.ended());
            };
            self.pc += 1;
            match instruction.op {
                Op::Move(direction) => {
                    self.last_move = Some(instruction.location);
                    self.state = ExecutionState::Suspended;
                    return Ok(direction);
                }
                Op::Test(direction, cell) => {
                    let index = match direction {
                        Direction::Up => 0,
                        Direction::Right => 1,
                        Direction::Down => 2,
                        Direction::Left => 3,
                    };
                    let observed = *neighbors[index].get_or_insert_with(|| {
                        snake
                            .head
                            .stepped(direction)
                            .map_or(CellState::OutOfBounds, &cell_at)
                    });
                    self.conditions.push(match cell {
                        Cell::Free => {
                            matches!(observed, CellState::Empty | CellState::Food)
                                && (snake.length <= 1 || direction != snake.direction.opposite())
                        }
                        Cell::Wall => observed == CellState::OutOfBounds,
                        Cell::Obstacle => observed == CellState::Obstacle,
                        Cell::Food => observed == CellState::Food,
                        Cell::Snake => matches!(
                            observed,
                            CellState::OwnHead
                                | CellState::OwnBody
                                | CellState::OtherSnakeHead(_)
                                | CellState::OtherSnakeBody(_)
                        ),
                    });
                }
                Op::Not => {
                    let value = self
                        .conditions
                        .last_mut()
                        .expect("операнд проверен парсером");
                    *value = !*value;
                }
                Op::And | Op::Or => {
                    let right = self.pop_condition();
                    let left = self
                        .conditions
                        .last_mut()
                        .expect("операнд проверен парсером");
                    *left = if matches!(instruction.op, Op::And) {
                        *left && right
                    } else {
                        *left || right
                    };
                }
                Op::Jump(target) => self.pc = target,
                Op::JumpUnless(target) => {
                    if !self.pop_condition() {
                        self.pc = target;
                    }
                }
                Op::Repeat { count: 0, exit } => self.pc = exit,
                Op::Repeat { count, .. } => self.repeats.push(count),
                Op::RepeatNext(target) => {
                    let remaining = self.repeats.last_mut().expect("цикл открыт парсером");
                    *remaining -= 1;
                    if *remaining == 0 {
                        self.repeats.pop();
                    } else {
                        self.pc = target;
                    }
                }
            }
        }
        if self.pc == self.program.code.len() {
            self.state = ExecutionState::Finished;
            return Err(self.ended());
        }
        let error = Diagnostic::new(
            ErrorKind::OperationBudget,
            self.location(),
            "Алгоритм выполняет слишком много операций, не перемещая змейку.",
        );
        self.state = ExecutionState::Failed(error.clone());
        Err(error)
    }

    fn pop_condition(&mut self) -> bool {
        self.conditions
            .pop()
            .expect("условие подготовлено парсером")
    }

    fn ended(&self) -> Diagnostic {
        Diagnostic::new(
            ErrorKind::ProgramEnded,
            self.program.end,
            "Команды закончились. Добавь движение или цикл, чтобы змейка могла ходить дальше.",
        )
    }
}

/// Результат общего шага и диагностика исключённых в этом шаге участников.
#[derive(Debug)]
pub struct TickReport {
    pub step: StepReport,
    pub failures: BTreeMap<SnakeId, Diagnostic>,
}

/// Собирает решения до изменения арены. Активная змейка без программы исключается.
///
/// Для ручного шага разрешена пауза, как в игровом ядре.
pub fn step_arena(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
) -> Result<TickReport, ActionError> {
    match arena.state() {
        MatchState::Ready => return Err(ArenaError::MatchNotRunning),
        MatchState::Finished => return Err(ArenaError::MatchFinished),
        MatchState::Running | MatchState::Paused => {}
    }
    // Один индекс клеток для всего тика, без копирования соперников для каждого бота.
    let snapshot = arena.snapshot();
    let mut snakes: Vec<_> = snapshot
        .snakes
        .iter()
        .filter(|snake| snake.status == SnakeStatus::Alive)
        .collect();
    snakes.sort_unstable_by_key(|snake| snake.id);
    let mut cells = HashMap::new();
    for snake in &snakes {
        for &position in &snake.segments {
            let cell = if position == snake.head {
                CellState::OtherSnakeHead(snake.id)
            } else {
                CellState::OtherSnakeBody(snake.id)
            };
            cells.insert(position, cell);
        }
    }
    cells.extend(
        snapshot
            .food
            .iter()
            .map(|food| (food.position, CellState::Food)),
    );
    cells.extend(
        snapshot
            .obstacles
            .iter()
            .map(|&position| (position, CellState::Obstacle)),
    );
    let cell_at = |position: Position| {
        if (0..i32::from(snapshot.board_width)).contains(&position.x)
            && (0..i32::from(snapshot.board_height)).contains(&position.y)
        {
            cells.get(&position).copied().unwrap_or(CellState::Empty)
        } else {
            CellState::OutOfBounds
        }
    };
    let mut actions = Vec::new();
    let mut failures = BTreeMap::new();
    for snake in snakes {
        let id = snake.id;
        let decision = interpreters.get_mut(&id).map_or_else(
            || {
                Err(Diagnostic::new(
                    ErrorKind::MissingProgram,
                    Location { line: 1, column: 1 },
                    "У змейки нет программы.",
                ))
            },
            |interpreter| interpreter.decide_from(snake, cell_at),
        );
        match decision {
            Ok(direction) => actions.push(BotAction {
                snake_id: id,
                direction,
            }),
            Err(error) => {
                failures.insert(id, error);
            }
        }
    }
    let disqualified: Vec<_> = failures.keys().copied().collect();
    let step = arena.step_with_disqualified(&actions, &disqualified)?;
    Ok(TickReport { step, failures })
}
