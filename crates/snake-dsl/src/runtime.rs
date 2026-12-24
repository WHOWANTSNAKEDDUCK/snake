//! На каждый тик создается новый кадр исполнения; наружу выходит только направление.
use crate::{
    Diagnostic, ErrorKind, Location, Program,
    parser::{Expr, Instruction, Kind, Op},
};
use arena_core::{
    ActionError, Arena, ArenaError, BotAction, CellState, ConfigError, DEFAULT_VISION_SIZE,
    Direction, MatchState, Position, RelativeObservation, SnakeId, SnakeStatus, StepReport,
    valid_vision_size,
};
use std::collections::BTreeMap;
type R<T> = Result<T, Diagnostic>;
fn invalid(at: Location, msg: &str) -> Diagnostic {
    Diagnostic::new(ErrorKind::Runtime, at, msg)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionState {
    Ready,
    Suspended,
    Finished,
    Failed(Diagnostic),
}

/// Значение из реального кадра исполнения. Коллекции неизменяемы и используют общую память.
/// Координаты всегда локальные; скрытая голова представлена None.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugValue {
    Number(i64),
    Bool(bool),
    Point(Position),
    Array(std::sync::Arc<[DebugValue]>),
    Opponent {
        id: SnakeId,
        head: Option<Position>,
        body: std::sync::Arc<[DebugValue]>,
    },
    Cell(&'static str),
    Null,
}
impl DebugValue {
    pub fn short_display(&self) -> String {
        match self {
            Self::Number(n) => n.to_string(),
            Self::Bool(b) => (if *b { "истина" } else { "ложь" }).into(),
            Self::Point(p) => format!("({}, {})", p.x, p.y),
            Self::Array(a) => format!("массив [{}]", a.len()),
            Self::Opponent { id, .. } => format!("соперник {}", id.0),
            Self::Cell(s) => (*s).into(),
            Self::Null => "нет".into(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugCondition {
    pub location: Location,
    pub value: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugDecision {
    pub relative: &'static str,
    pub direction: Direction,
    pub defaulted: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugFrame {
    pub cursor: usize,
    pub location: Option<Location>,
    pub variables: BTreeMap<String, DebugValue>,
    pub last_condition: Option<DebugCondition>,
    pub decision: Option<DebugDecision>,
    pub terminal: bool,
    pub error: Option<Diagnostic>,
}
/// Строгий пошаговый лимит событий (не заменяет бюджет выражений).
/// Никакого сохранения промежуточных кадров: повторное исполнение детерминировано.
#[derive(Default)]
struct Trace {
    limit: Option<usize>,
    count: usize,
    location: Option<Location>,
    last_condition: Option<DebugCondition>,
}
impl Trace {
    fn can_execute(&self) -> bool {
        self.limit.is_none_or(|n| self.count < n)
    }
    fn mark(&mut self, l: Location) {
        if self.limit.is_some() {
            self.count += 1;
            self.location = Some(l);
        }
    }
    fn condition(&mut self, l: Location, value: bool) {
        if self.limit.is_some() {
            self.last_condition = Some(DebugCondition { location: l, value });
        }
        self.mark(l);
    }
}
enum Flow {
    Continue,
    Pause,
    Move(&'static str, Location),
}
fn actual_direction(relative: &str, direction: Direction) -> Direction {
    match relative {
        "налево" => direction.left(),
        "направо" => direction.right(),
        _ => direction,
    }
}

#[derive(Debug)]
pub struct Interpreter {
    program: Program,
    state: ExecutionState,
    last_move: Option<Location>,
    vars: BTreeMap<String, String>,
    decision: &'static str,
}
impl Interpreter {
    pub(crate) fn new(program: Program) -> Self {
        Self {
            program,
            state: ExecutionState::Ready,
            last_move: None,
            vars: BTreeMap::new(),
            decision: "вперед",
        }
    }
    pub fn state(&self) -> &ExecutionState {
        &self.state
    }
    pub fn last_move(&self) -> Option<Location> {
        self.last_move
    }
    pub fn location(&self) -> Location {
        match &self.state {
            ExecutionState::Ready => self
                .program
                .code
                .first()
                .map_or(self.program.end, |s| s.location),
            ExecutionState::Failed(e) => e.location,
            _ => self.last_move.unwrap_or(self.program.end),
        }
    }
    pub fn variables(&self) -> &BTreeMap<String, String> {
        &self.vars
    }
    pub fn last_decision(&self) -> &'static str {
        self.decision
    }
    pub fn restart(&mut self) {
        self.state = ExecutionState::Ready;
        self.last_move = None;
        self.vars.clear();
        self.decision = "вперед";
    }
    pub fn decide(&mut self, v: &RelativeObservation) -> R<Direction> {
        self.restart();
        let mut frame = Frame {
            v,
            vars: BTreeMap::new(),
            fuel: self.program.budget,
            cap: self.program.repetitions,
            trace: Trace::default(),
        };
        let result = frame.run(&self.program.code);
        self.vars = frame
            .vars
            .iter()
            .map(|(k, v)| (k.to_string(), frame.display(*v)))
            .collect();
        match result {
            Ok(flow) => {
                match flow {
                    Flow::Move(s, l) => {
                        self.decision = s;
                        self.last_move = Some(l);
                        self.state = ExecutionState::Suspended;
                    }
                    Flow::Continue => self.state = ExecutionState::Finished,
                    Flow::Pause => unreachable!("ordinary execution has no trace limit"),
                }
                Ok(actual_direction(self.decision, v.direction))
            }
            Err(e) => {
                self.state = ExecutionState::Failed(e.clone());
                Err(e)
            }
        }
    }
    /// Выполняет один и тот же неизменный снимок до N-й инструкции; 0 — исходное состояние.
    /// На последней исполненной инструкции возвращает terminal, если код уже завершился.
    /// На движение или ошибку возвращает terminal немедленно.
    pub fn debug_step(&self, v: &RelativeObservation, cursor: usize) -> DebugFrame {
        let mut frame = Frame {
            v,
            vars: BTreeMap::new(),
            fuel: self.program.budget,
            cap: self.program.repetitions,
            trace: Trace {
                limit: Some(cursor),
                ..Trace::default()
            },
        };
        let result = if cursor == 0 {
            Ok(Flow::Pause)
        } else {
            frame.run(&self.program.code)
        };
        let (terminal, decision, error) = match result {
            Ok(Flow::Pause) => (false, None, None),
            Ok(Flow::Move(relative, l)) => {
                frame.trace.location = Some(l);
                (
                    true,
                    Some(DebugDecision {
                        relative,
                        direction: actual_direction(relative, v.direction),
                        defaulted: false,
                    }),
                    None,
                )
            }
            Ok(Flow::Continue) => (
                true,
                Some(DebugDecision {
                    relative: "вперед",
                    direction: v.direction,
                    defaulted: true,
                }),
                None,
            ),
            Err(error) => {
                frame.trace.mark(error.location);
                (true, None, Some(error))
            }
        };
        let mut arrays = BTreeMap::new();
        let variables = frame
            .vars
            .iter()
            .map(|(k, v)| (k.to_string(), frame.debug_value(*v, &mut arrays)))
            .collect();
        DebugFrame {
            cursor: frame.trace.count,
            location: frame.trace.location,
            variables,
            last_condition: frame.trace.last_condition,
            decision,
            terminal,
            error,
        }
    }
    /// Применяет только отладочное состояние доверенного кадра, не исполняя алгоритм второй раз.
    /// До terminal исходный исполнитель не меняется.
    pub fn apply_debug_frame(&mut self, frame: &DebugFrame) {
        if !frame.terminal {
            return;
        }
        self.restart();
        self.vars = frame
            .variables
            .iter()
            .map(|(k, v)| (k.clone(), v.short_display()))
            .collect();
        if let Some(error) = &frame.error {
            self.state = ExecutionState::Failed(error.clone());
        } else if let Some(decision) = frame.decision {
            self.decision = decision.relative;
            self.last_move = if decision.defaulted {
                None
            } else {
                frame.location
            };
            self.state = if decision.defaulted {
                ExecutionState::Finished
            } else {
                ExecutionState::Suspended
            };
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Array {
    Food,
    Own,
    Opponents,
    Body(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum V {
    Num(i64),
    Bool(bool),
    Point(Position),
    Opponent(usize),
    Arr(Array),
    Cell(&'static str),
    Null,
}
impl V {
    fn num(self, l: Location) -> R<i64> {
        if let V::Num(n) = self {
            Ok(n)
        } else {
            Err(invalid(l, "Ожидалось число."))
        }
    }
    fn boolean(self, l: Location) -> R<bool> {
        if let V::Bool(b) = self {
            Ok(b)
        } else {
            Err(invalid(l, "Ожидалось логическое значение."))
        }
    }
}
fn cell(c: Option<CellState>) -> V {
    V::Cell(match c {
        None => "невидимо",
        Some(CellState::Empty) => "свободно",
        Some(CellState::Obstacle | CellState::OutOfBounds) => "стена",
        Some(CellState::Food) => "яблоко",
        Some(CellState::OwnHead) => "своя_голова",
        Some(CellState::OwnBody) => "тело_свое",
        Some(CellState::OtherSnakeHead(_)) => "голова_соперника",
        Some(CellState::OtherSnakeBody(_)) => "тело_соперника",
    })
}
fn constant(s: &str) -> Option<V> {
    Some(match s {
        "еда" => V::Arr(Array::Food),
        "соперники" => V::Arr(Array::Opponents),
        "свое_тело" => V::Arr(Array::Own),
        "истина" => V::Bool(true),
        "ложь" => V::Bool(false),
        "нет" => V::Null,
        "свободно" => V::Cell("свободно"),
        "стена" => V::Cell("стена"),
        "пища" | "яблоко" => V::Cell("яблоко"),
        "своя_голова" => V::Cell("своя_голова"),
        "тело_свое" => V::Cell("тело_свое"),
        "голова_соперника" => V::Cell("голова_соперника"),
        "тело_соперника" => V::Cell("тело_соперника"),
        "невидимо" => V::Cell("невидимо"),
        _ => return None,
    })
}
struct Frame<'a> {
    v: &'a RelativeObservation,
    vars: BTreeMap<&'a str, V>,
    fuel: usize,
    cap: u32,
    trace: Trace,
}
impl<'a> Frame<'a> {
    fn charge(&mut self, l: Location) -> R<()> {
        self.fuel = self.fuel.checked_sub(1).ok_or_else(|| {
            Diagnostic::new(
                ErrorKind::OperationBudget,
                l,
                "Превышено число операций за один тик.",
            )
        })?;
        Ok(())
    }
    fn len(&self, a: Array) -> usize {
        match a {
            Array::Food => self.v.food.len(),
            Array::Own => self.v.own_body.len(),
            Array::Opponents => self.v.opponents.len(),
            Array::Body(i) => self.v.opponents[i].body.len(),
        }
    }
    fn item(&self, a: Array, i: usize, l: Location) -> R<V> {
        if i >= self.len(a) {
            return Err(invalid(
                l,
                "Индекс за границами массива. Первый индекс — 0.",
            ));
        }
        Ok(match a {
            Array::Food => V::Point(self.v.food[i]),
            Array::Own => V::Point(self.v.own_body[i]),
            Array::Opponents => V::Opponent(i),
            Array::Body(j) => V::Point(self.v.opponents[j].body[i]),
        })
    }
    fn display(&self, a: V) -> String {
        match a {
            V::Num(n) => n.to_string(),
            V::Bool(b) => (if b { "истина" } else { "ложь" }).into(),
            V::Point(p) => format!("({}, {})", p.x, p.y),
            V::Opponent(i) => format!("соперник {}", self.v.opponents[i].id.0),
            V::Arr(a) => format!("массив [{}]", self.len(a)),
            V::Cell(s) => s.into(),
            V::Null => "нет".into(),
        }
    }

    fn debug_array(
        &self,
        a: Array,
        cache: &mut BTreeMap<Array, std::sync::Arc<[DebugValue]>>,
    ) -> std::sync::Arc<[DebugValue]> {
        if let Some(existing) = cache.get(&a) {
            return existing.clone();
        }
        let values: std::sync::Arc<[DebugValue]> = match a {
            Array::Food => self.v.food.iter().map(|&p| DebugValue::Point(p)).collect(),
            Array::Own => self
                .v
                .own_body
                .iter()
                .map(|&p| DebugValue::Point(p))
                .collect(),
            Array::Opponents => (0..self.v.opponents.len())
                .map(|i| self.debug_value(V::Opponent(i), cache))
                .collect(),
            Array::Body(i) => self.v.opponents[i]
                .body
                .iter()
                .map(|&p| DebugValue::Point(p))
                .collect(),
        };
        cache.insert(a, values.clone());
        values
    }
    fn debug_value(
        &self,
        v: V,
        cache: &mut BTreeMap<Array, std::sync::Arc<[DebugValue]>>,
    ) -> DebugValue {
        match v {
            V::Num(n) => DebugValue::Number(n),
            V::Bool(b) => DebugValue::Bool(b),
            V::Point(p) => DebugValue::Point(p),
            V::Arr(a) => DebugValue::Array(self.debug_array(a, cache)),
            V::Opponent(i) => {
                let o = &self.v.opponents[i];
                DebugValue::Opponent {
                    id: o.id,
                    head: o.head,
                    body: self.debug_array(Array::Body(i), cache),
                }
            }
            V::Cell(s) => DebugValue::Cell(s),
            V::Null => DebugValue::Null,
        }
    }
    fn eval(&mut self, e: &Expr) -> R<V> {
        let l = e.at;
        self.charge(l)?;
        Ok(match &e.kind {
            Kind::Num(n) => V::Num(*n),
            Kind::Name(s) => {
                self.vars.get(s.as_str()).copied().ok_or_else(|| {
                    invalid(l, "Переменной ещё не присвоено значение на этом пути.")
                })?
            }
            Kind::Constant(s) => constant(s).ok_or_else(|| invalid(l, "Неизвестная константа."))?,
            Kind::Unary(o, b) => {
                let v = self.eval(b)?;
                match o.as_str() {
                    "не" => V::Bool(!v.boolean(l)?),
                    _ => V::Num(
                        v.num(l)?
                            .checked_neg()
                            .ok_or_else(|| invalid(l, "Переполнение целого числа."))?,
                    ),
                }
            }
            Kind::Binary(o, a, b) => {
                let a = self.eval(a)?;
                match o.as_str() {
                    "и" => V::Bool(a.boolean(l)? && self.eval(b)?.boolean(l)?),
                    "или" => V::Bool(a.boolean(l)? || self.eval(b)?.boolean(l)?),
                    _ => {
                        let b = self.eval(b)?;
                        match o.as_str() {
                            "=" | "==" => V::Bool(a == b),
                            "!=" => V::Bool(a != b),
                            op => {
                                let a = a.num(l)?;
                                let b = b.num(l)?;
                                match op {
                                    "<" => V::Bool(a < b),
                                    ">" => V::Bool(a > b),
                                    "<=" => V::Bool(a <= b),
                                    ">=" => V::Bool(a >= b),
                                    _ => {
                                        if b == 0 && matches!(op, "/" | "%") {
                                            return Err(invalid(l, "Деление на ноль."));
                                        }
                                        V::Num(
                                            match op {
                                                "+" => a.checked_add(b),
                                                "-" => a.checked_sub(b),
                                                "*" => a.checked_mul(b),
                                                "/" => a.checked_div(b),
                                                "%" => a.checked_rem(b),
                                                _ => unreachable!(),
                                            }
                                            .ok_or_else(|| {
                                                invalid(l, "Переполнение целого числа.")
                                            })?,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Kind::Field(a, s) => {
                let v = self.eval(a)?;
                match (v, s.as_str()) {
                    (V::Point(p), "x") => V::Num(i64::from(p.x)),
                    (V::Point(p), "y") => V::Num(i64::from(p.y)),
                    (V::Opponent(i), "id") => V::Num(i64::from(self.v.opponents[i].id.0)),
                    (V::Opponent(i), "тело") => V::Arr(Array::Body(i)),
                    (V::Opponent(i), "голова") => {
                        self.v.opponents[i].head.map_or(V::Null, V::Point)
                    }
                    (V::Null, _) => {
                        return Err(invalid(l, "Голова не видна: её координаты недоступны."));
                    }
                    _ => return Err(invalid(l, "Свойство недоступно для этого значения.")),
                }
            }
            Kind::Index(a, i) => {
                let V::Arr(a) = self.eval(a)? else {
                    return Err(invalid(l, "Ожидался массив."));
                };
                let i = usize::try_from(self.eval(i)?.num(l)?)
                    .map_err(|_| invalid(l, "Индекс за границами массива."))?;
                self.item(a, i, l)?
            }
            Kind::Call(s, args) => {
                let a = self.eval(&args[0])?;
                match (s.as_str(), a) {
                    ("количество", V::Arr(a)) => V::Num(self.len(a) as i64),
                    ("модуль", V::Num(n)) => V::Num(
                        n.checked_abs()
                            .ok_or_else(|| invalid(l, "Переполнение целого числа."))?,
                    ),
                    ("есть_голова", V::Opponent(i)) => {
                        V::Bool(self.v.opponents[i].head.is_some())
                    }
                    ("клетка", V::Num(x)) => {
                        let y = self.eval(&args[1])?.num(l)?;
                        cell(
                            i32::try_from(x)
                                .ok()
                                .zip(i32::try_from(y).ok())
                                .and_then(|(x, y)| self.v.cell_at(Position::new(x, y))),
                        )
                    }
                    _ => return Err(invalid(l, "Неподходящий аргумент функции.")),
                }
            }
        })
    }
    fn run(&mut self, code: &'a [Instruction]) -> R<Flow> {
        for s in code {
            if !self.trace.can_execute() {
                return Ok(Flow::Pause);
            }
            let l = s.location;
            self.charge(l)?;
            match &s.op {
                Op::Move(dir) => {
                    self.trace.mark(l);
                    return Ok(Flow::Move(dir, l));
                }
                Op::Set(name, e) => {
                    let value = self.eval(e)?;
                    self.vars.insert(name, value);
                    self.trace.mark(l);
                }
                Op::If(branches, alt) => {
                    let mut body = alt;
                    for (e, b) in branches {
                        if !self.trace.can_execute() {
                            return Ok(Flow::Pause);
                        }
                        let value = self.eval(e)?.boolean(e.at)?;
                        self.trace.condition(e.at, value);
                        if value {
                            body = b;
                            break;
                        }
                    }
                    match self.run(body)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                }
                Op::Loop(name, e, body) => {
                    let obj = self.eval(e)?;
                    let n = match obj {
                        V::Arr(a) => self.len(a),
                        V::Num(n) => usize::try_from(n).map_err(|_| {
                            invalid(e.at, "Число повторений должно быть неотрицательным.")
                        })?,
                        _ => return Err(invalid(e.at, "Неверный источник цикла.")),
                    };
                    if name.is_none() && n > self.cap as usize {
                        return Err(Diagnostic::new(
                            ErrorKind::Limit,
                            e.at,
                            "Превышено число повторений.",
                        ));
                    }
                    if n == 0 {
                        self.trace.mark(l);
                    }
                    for i in 0..n {
                        if !self.trace.can_execute() {
                            return Ok(Flow::Pause);
                        }
                        self.charge(l)?;
                        if let (Some(k), V::Arr(a)) = (name, obj) {
                            self.vars.insert(k, self.item(a, i, l)?);
                        }
                        self.trace.mark(l);
                        match self.run(body)? {
                            Flow::Continue => {}
                            flow => return Ok(flow),
                        }
                    }
                }
            }
        }
        Ok(Flow::Continue)
    }
}
#[derive(Debug)]
pub struct TickReport {
    pub step: StepReport,
    pub failures: BTreeMap<SnakeId, Diagnostic>,
}
pub fn step_arena(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
) -> Result<TickReport, ActionError> {
    step_arena_with_vision(arena, interpreters, DEFAULT_VISION_SIZE)
}
pub fn step_arena_with_vision(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
    vision_size: u16,
) -> Result<TickReport, ActionError> {
    step_arena_impl(arena, interpreters, vision_size, |_| None)
}
/// Выполняет финальный кадр отладки одним общим игровым тиком. Нетерминальный кадр ничего не изменяет.
/// Кадр должен принадлежать этому алгоритму и текущему неизменному снимку (проверяется вызывающей стороной).
pub fn step_arena_with_debug_frame(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
    vision_size: u16,
    snake_id: SnakeId,
    frame: &DebugFrame,
) -> Result<Option<TickReport>, ActionError> {
    if !frame.terminal {
        return Ok(None);
    }
    if !arena
        .snakes()
        .iter()
        .any(|s| s.id() == snake_id && s.status() == &SnakeStatus::Alive)
    {
        return Err(ArenaError::InactiveSnake(snake_id));
    }
    step_arena_impl(arena, interpreters, vision_size, |id| {
        (id == snake_id).then_some(frame)
    })
    .map(Some)
}
/// Пакетное применение финальных кадров, сформированных на одном снимке арены.
/// Если хотя бы один кадр нетерминален, шаг не происходит и все исполнители неизменны.
/// Идентификаторы терминальных кадров обязаны принадлежать живым змейкам.
/// Для участников без кадра решение вычисляется штатным способом на том же снимке.
/// Кадры доверенные: вызывающая сторона привязывает их к коду и текущему тику.
pub fn step_arena_with_debug_frames(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
    vision_size: u16,
    frames: &BTreeMap<SnakeId, DebugFrame>,
) -> Result<Option<TickReport>, ActionError> {
    if frames.values().any(|frame| !frame.terminal) {
        return Ok(None);
    }
    for &id in frames.keys() {
        let snake = arena
            .snakes()
            .iter()
            .find(|s| s.id() == id)
            .ok_or(ArenaError::UnknownSnake(id))?;
        if snake.status() != &SnakeStatus::Alive {
            return Err(ArenaError::InactiveSnake(id));
        }
    }
    step_arena_impl(arena, interpreters, vision_size, |id| frames.get(&id)).map(Some)
}
fn step_arena_impl<'a>(
    arena: &mut Arena,
    interpreters: &mut BTreeMap<SnakeId, Interpreter>,
    vision_size: u16,
    debug: impl Fn(SnakeId) -> Option<&'a DebugFrame>,
) -> Result<TickReport, ActionError> {
    match arena.state() {
        MatchState::Ready => return Err(ArenaError::MatchNotRunning),
        MatchState::Finished => return Err(ArenaError::MatchFinished),
        MatchState::Running | MatchState::Paused => {}
    }
    if !valid_vision_size(vision_size) {
        return Err(ArenaError::Config(ConfigError::InvalidVisionSize(
            vision_size,
        )));
    }
    let snapshot = arena.snapshot();
    let mut failures = BTreeMap::new();
    let mut actions = Vec::new();
    for snake in snapshot
        .snakes
        .iter()
        .filter(|s| s.status == SnakeStatus::Alive)
    {
        let id = snake.id;
        let l = Location { line: 1, column: 1 };
        let decision = interpreters
            .get_mut(&id)
            .ok_or_else(|| {
                Diagnostic::new(ErrorKind::MissingProgram, l, "У участника нет программы.")
            })
            .and_then(|vm| {
                if let Some(frame) = debug(id) {
                    vm.apply_debug_frame(frame);
                    if let Some(e) = &frame.error {
                        return Err(e.clone());
                    }
                    return frame
                        .decision
                        .map(|d| d.direction)
                        .ok_or_else(|| invalid(l, "Нет итогового решения отладчика."));
                }
                let v = RelativeObservation::from_snapshot(
                    &snapshot,
                    id,
                    vision_size,
                    arena.retains_bodies(),
                )
                .ok_or_else(|| invalid(l, "Не удалось сформировать область видимости."))?;
                vm.decide(&v)
            });
        match decision {
            Ok(direction) => actions.push(BotAction {
                snake_id: id,
                direction,
            }),
            Err(e) => {
                failures.insert(id, e);
            }
        }
    }
    let step =
        arena.step_with_disqualified(&actions, &failures.keys().copied().collect::<Vec<_>>())?;
    for id in &step.respawned {
        if let Some(vm) = interpreters.get_mut(id) {
            vm.restart()
        }
    }
    Ok(TickReport { step, failures })
}
