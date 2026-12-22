//! Разбирает русский текст программы и подготавливает внутренние инструкции.

use arena_core::Direction;

use crate::{Diagnostic, ErrorKind, Features, Limits, Location, Program};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Cell {
    Free,
    Wall,
    Obstacle,
    Food,
    Snake,
    Opponent,
    NearestFood,
    Danger,
    Heading,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Comparison {
    Less,
    Greater,
    Equal,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Op {
    Move(Direction),
    Test(Direction, Cell),
    Energy(Comparison, u32),
    Not,
    And,
    Or,
    Jump(usize),
    JumpUnless(usize),
    Repeat { count: u32, exit: usize },
    RepeatNext(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Instruction {
    pub op: Op,
    pub location: Location,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    word: &'a str,
    location: Location,
}

struct Line<'a> {
    tokens: Vec<Token<'a>>,
    end: Location,
}

// Разделяет текст на слова и строки, сохраняя координаты символов для сообщений об ошибках.
fn lex(source: &str) -> (Vec<Line<'_>>, Location) {
    let start = Location { line: 1, column: 1 };
    let mut end = start;
    let lines = source
        .split('\n')
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = index + 1;
            end = Location {
                line,
                column: raw.trim_end_matches('\r').chars().count() + 1,
            };
            let code = raw.split('#').next().unwrap_or_default();
            let mut rest = code;
            let mut column = 1;
            let tokens: Vec<_> = code
                .split_whitespace()
                .map(|word| {
                    let offset = rest.find(word).expect("слово получено из этой строки");
                    column += rest[..offset].chars().count();
                    let token = Token {
                        word,
                        location: Location { line, column },
                    };
                    column += word.chars().count();
                    rest = &rest[offset + word.len()..];
                    token
                })
                .collect();
            (!tokens.is_empty()).then_some(Line {
                tokens,
                end: Location {
                    line,
                    column: code.chars().count() + 1,
                },
            })
        })
        .collect();
    (lines, end)
}

struct Words<'a> {
    tokens: std::slice::Iter<'a, Token<'a>>,
    end: Location,
}

impl<'a> Words<'a> {
    fn location(&self) -> Location {
        self.tokens
            .as_slice()
            .first()
            .map_or(self.end, |token| token.location)
    }

    fn take(&mut self, word: &str) -> Option<Location> {
        let token = self.tokens.as_slice().first()?;
        (token.word == word).then(|| self.tokens.next().expect("токен проверен").location)
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(ErrorKind::Syntax, self.location(), message)
    }

    fn expect(&mut self, word: &str) -> Result<(), Diagnostic> {
        self.take(word)
            .map(|_| ())
            .ok_or_else(|| self.error(format!("Здесь нужно написать «{word}».")))
    }

    fn finish(&self) -> Result<(), Diagnostic> {
        if self.tokens.len() == 0 {
            Ok(())
        } else {
            Err(self.error("Лишние слова. Начни следующую команду с новой строки."))
        }
    }
}

pub(crate) fn prepare(
    source: &str,
    features: Features,
    limits: Limits,
) -> Result<Program, Diagnostic> {
    let start = Location { line: 1, column: 1 };
    if source.len() > limits.source_bytes {
        return Err(Diagnostic::new(
            ErrorKind::Limit,
            start,
            format!(
                "Исходник слишком большой. Максимум — {} байт.",
                limits.source_bytes
            ),
        ));
    }
    let (lines, end) = lex(source);
    if lines.is_empty() {
        return Err(Diagnostic::new(
            ErrorKind::Syntax,
            start,
            "Программа пуста. Добавь команду движения.",
        ));
    }
    let mut parser = Parser {
        lines: lines.iter(),
        code: Vec::new(),
        limits,
        features,
    };
    parser.block(0)?;
    if let Some(line) = parser.lines.next() {
        let token = line.tokens[0];
        return Err(Diagnostic::new(
            ErrorKind::Syntax,
            token.location,
            format!("Для слова «{}» нет открытого блока.", token.word),
        ));
    }
    Ok(Program {
        code: parser.code.into(),
        end,
        budget: limits.operations_per_step,
    })
}

struct Parser<'a> {
    lines: std::slice::Iter<'a, Line<'a>>,
    code: Vec<Instruction>,
    limits: Limits,
    features: Features,
}

impl<'a> Parser<'a> {
    fn emit(&mut self, op: Op, location: Location) -> Result<usize, Diagnostic> {
        let index = self.code.len();
        if index >= self.limits.instructions {
            return Err(Diagnostic::new(
                ErrorKind::Limit,
                location,
                format!(
                    "Программа слишком сложная. Максимум — {} инструкций.",
                    self.limits.instructions
                ),
            ));
        }
        self.code.push(Instruction { op, location });
        Ok(index)
    }

    // Адрес перехода становится известен после разбора всего соответствующего блока.
    fn patch(&mut self, index: usize) {
        let target = self.code.len();
        match &mut self.code[index].op {
            Op::Jump(exit) | Op::JumpUnless(exit) | Op::Repeat { exit, .. } => *exit = target,
            _ => unreachable!("исправляются только переходы"),
        }
    }

    fn peek(&self) -> Option<&'a str> {
        self.lines
            .as_slice()
            .first()
            .map(|line| line.tokens[0].word)
    }

    fn take_line(&mut self) -> (Token<'a>, Words<'a>) {
        let line = self.lines.next().expect("строка проверена");
        (
            line.tokens[0],
            Words {
                tokens: line.tokens[1..].iter(),
                end: line.end,
            },
        )
    }

    // Рекурсивный разбор блока позволяет вкладывать циклы и условия друг в друга.
    fn block(&mut self, depth: usize) -> Result<(), Diagnostic> {
        while let Some(word) = self.peek() {
            if matches!(word, "конец" | "иначе") {
                break;
            }
            let (token, mut words) = self.take_line();
            if let Some(direction) = movement(word) {
                words.finish()?;
                self.emit(Op::Move(direction), token.location)?;
                continue;
            }
            let (allowed, construct) = match word {
                "если" => (self.features.conditions, "условия"),
                "пока" => (
                    self.features.loops && self.features.conditions,
                    "условные циклы",
                ),
                "повторить" | "повторять" => (self.features.loops, "циклы"),
                _ => return Err(unknown_command(token)),
            };
            require(allowed, token.location, construct)?;
            let max_depth = self.limits.nesting.min(64);
            if depth >= max_depth {
                return Err(Diagnostic::new(
                    ErrorKind::Limit,
                    token.location,
                    format!("Слишком много вложенных блоков. Максимум — {max_depth}."),
                ));
            }
            if word == "если" {
                self.branches(token.location, words, depth + 1)?;
            } else {
                self.cycle(token, &mut words, depth + 1)?;
            }
        }
        Ok(())
    }

    fn end_block(&mut self, opening: Location, kind: &str) -> Result<(), Diagnostic> {
        if self.peek() == Some("конец") {
            self.take_line().1.finish()
        } else {
            Err(Diagnostic::new(
                ErrorKind::Syntax,
                opening,
                format!("Не найдено слово «конец» для завершения {kind}."),
            ))
        }
    }

    fn cycle(
        &mut self,
        token: Token<'a>,
        words: &mut Words<'a>,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let start = self.code.len();
        let exit = match token.word {
            "повторить" => {
                let location = words.location();
                let count = words.tokens.next().filter(|token| token.word.bytes().all(|byte| byte.is_ascii_digit()))
                    .ok_or_else(|| Diagnostic::new(ErrorKind::Syntax, location, "После слова «повторить» нужно указать количество повторений целым числом."))?;
                let count = count
                    .word
                    .parse::<u32>()
                    .ok()
                    .filter(|&value| value <= self.limits.repetitions)
                    .ok_or_else(|| {
                        Diagnostic::new(
                            ErrorKind::Limit,
                            location,
                            format!(
                                "Слишком много повторений. Максимум — {}.",
                                self.limits.repetitions
                            ),
                        )
                    })?;
                words.expect("раз")?;
                Some(self.emit(Op::Repeat { count, exit: 0 }, token.location)?)
            }
            "пока" => {
                self.expression(words)?;
                Some(self.emit(Op::JumpUnless(0), token.location)?)
            }
            _ => {
                words.expect("всегда")?;
                None
            }
        };
        words.finish()?;
        self.block(depth)?;
        self.end_block(token.location, "цикла")?;
        let back = if token.word == "повторить" {
            Op::RepeatNext(start + 1)
        } else {
            Op::Jump(start)
        };
        self.emit(back, token.location)?;
        if let Some(exit) = exit {
            self.patch(exit);
        }
        Ok(())
    }

    fn branches(
        &mut self,
        opening: Location,
        mut words: Words<'a>,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let mut end_jumps = Vec::new();
        let mut location = opening;
        loop {
            self.expression(&mut words)?;
            words.finish()?;
            let skip = self.emit(Op::JumpUnless(0), location)?;
            self.block(depth)?;
            if self.peek() != Some("иначе") {
                self.patch(skip);
                break;
            }
            let (alternative, mut tail) = self.take_line();
            end_jumps.push(self.emit(Op::Jump(0), alternative.location)?);
            self.patch(skip);
            if let Some(next) = tail.take("если") {
                location = next;
                words = tail;
            } else {
                tail.finish()?;
                self.block(depth)?;
                break;
            }
        }
        self.end_block(opening, "условия")?;
        for jump in end_jumps {
            self.patch(jump);
        }
        Ok(())
    }

    // Логические выражения разбираются по приоритету: отрицание, «и», затем «или».
    fn expression(&mut self, words: &mut Words<'a>) -> Result<(), Diagnostic> {
        self.conjunction(words)?;
        while let Some(location) = words.take("или") {
            require(self.features.logic, location, "логические операции")?;
            self.conjunction(words)?;
            self.emit(Op::Or, location)?;
        }
        Ok(())
    }

    fn conjunction(&mut self, words: &mut Words<'a>) -> Result<(), Diagnostic> {
        self.predicate(words)?;
        while let Some(location) = words.take("и") {
            require(self.features.logic, location, "логические операции")?;
            self.predicate(words)?;
            self.emit(Op::And, location)?;
        }
        Ok(())
    }

    fn predicate(&mut self, words: &mut Words<'a>) -> Result<(), Diagnostic> {
        let mut negations = Vec::new();
        while let Some(location) = words.take("не") {
            require(self.features.logic, location, "логические операции")?;
            negations.push(location);
        }
        let location = words.location();
        let first = words.tokens.next().map(|token| token.word);
        if matches!(first, Some("движусь" | "энергия")) {
            require(
                self.features.advanced,
                location,
                "условия соревновательной арены",
            )?;
            let op = if first == Some("движусь") {
                let direction = words
                    .tokens
                    .next()
                    .and_then(|token| movement(token.word))
                    .ok_or_else(|| words.error("После «движусь» укажи направление."))?;
                Op::Test(direction, Cell::Heading)
            } else {
                require(self.features.energy, location, "проверка энергии")?;
                let comparison = match words.tokens.next().map(|token| token.word) {
                    Some("меньше") => Comparison::Less,
                    Some("больше") => Comparison::Greater,
                    Some("равна") => Comparison::Equal,
                    _ => {
                        return Err(
                            words.error("После «энергия» укажи «меньше», «больше» или «равна».")
                        );
                    }
                };
                let limit = words
                    .tokens
                    .next()
                    .and_then(|token| token.word.parse().ok())
                    .ok_or_else(|| words.error("Укажи целое неотрицательное число."))?;
                Op::Energy(comparison, limit)
            };
            self.emit(op, location)?;
            for location in negations.into_iter().rev() {
                self.emit(Op::Not, location)?;
            }
            return Ok(());
        }
        let direction = match first {
            Some("сверху") => Direction::Up,
            Some("справа") => Direction::Right,
            Some("снизу") => Direction::Down,
            Some("слева") => Direction::Left,
            _ => {
                return Err(Diagnostic::new(
                    ErrorKind::Syntax,
                    location,
                    "Укажи, где проверять клетку: «сверху», «справа», «снизу» или «слева».",
                ));
            }
        };
        let cell_location = words.location();
        let cell = match words.tokens.next().map(|token| token.word) {
            Some("свободно") => Cell::Free,
            Some("стена") => Cell::Wall,
            Some("препятствие") => Cell::Obstacle,
            Some("еда") => Cell::Food,
            Some("змейка") => Cell::Snake,
            Some("соперник") => Cell::Opponent,
            Some("опасно") => Cell::Danger,
            Some("ближайшая") => {
                words.expect("еда")?;
                Cell::NearestFood
            }
            _ => {
                return Err(Diagnostic::new(
                    ErrorKind::Syntax,
                    cell_location,
                    "Укажи, что искать: «свободно», «стена», «препятствие», «еда» или «змейка».",
                ));
            }
        };
        if matches!(cell, Cell::Opponent | Cell::NearestFood | Cell::Danger) {
            require(
                self.features.advanced,
                location,
                "условия соревновательной арены",
            )?;
        }
        self.emit(Op::Test(direction, cell), location)?;
        for location in negations.into_iter().rev() {
            self.emit(Op::Not, location)?;
        }
        Ok(())
    }
}

fn require(allowed: bool, location: Location, construct: &str) -> Result<(), Diagnostic> {
    if allowed {
        Ok(())
    } else {
        Err(Diagnostic::new(
            ErrorKind::ForbiddenConstruct,
            location,
            format!("На этом уровне нельзя использовать {construct}."),
        ))
    }
}

fn movement(word: &str) -> Option<Direction> {
    match word {
        "вверх" => Some(Direction::Up),
        "вправо" => Some(Direction::Right),
        "вниз" => Some(Direction::Down),
        "влево" => Some(Direction::Left),
        _ => None,
    }
}

fn unknown_command(token: Token<'_>) -> Diagnostic {
    let mut message = format!("Неизвестная команда «{}».", token.word);
    let words = [
        "вверх",
        "вниз",
        "влево",
        "вправо",
        "повторить",
        "повторять",
        "пока",
        "если",
    ];
    if let Some(suggestion) = words.into_iter().find(|word| one_typo(token.word, word)) {
        message.push_str(&format!(" Возможно, ты имел в виду «{suggestion}»."));
    }
    Diagnostic::new(ErrorKind::Syntax, token.location, message)
}

fn one_typo(input: &str, word: &str) -> bool {
    let input: Vec<_> = input.chars().take(12).collect();
    let word: Vec<_> = word.chars().collect();
    let (short, long) = if input.len() <= word.len() {
        (&input, &word)
    } else {
        (&word, &input)
    };
    match long.len() - short.len() {
        0 => {
            let differences: Vec<_> = short
                .iter()
                .zip(long)
                .filter(|(left, right)| left != right)
                .collect();
            matches!(differences.as_slice(), [_])
                || matches!(differences.as_slice(), [(a, b), (c, d)] if a == d && b == c)
        }
        1 => (0..long.len()).any(|i| short[..i] == long[..i] && short[i..] == long[i + 1..]),
        _ => false,
    }
}
