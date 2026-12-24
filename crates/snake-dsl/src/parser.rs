//! Строки разделяют команды; внутри строки выражения разбираются по приоритету.
use crate::{Diagnostic, ErrorKind, Features, Limits, Location, Program};
use std::collections::BTreeMap;

type R<T> = Result<T, Diagnostic>;
fn err(l: Location, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(ErrorKind::Syntax, l, msg)
}
fn limit(l: Location, msg: &str) -> Diagnostic {
    Diagnostic::new(ErrorKind::Limit, l, msg)
}
fn feature(ok: bool, l: Location, msg: &str) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(Diagnostic::new(ErrorKind::ForbiddenConstruct, l, msg))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Instruction {
    pub location: Location,
    pub op: Op,
}
#[derive(Debug, Clone)]
pub(crate) enum Op {
    Move(&'static str),
    Set(String, Expr),
    If(Vec<(Expr, Vec<Instruction>)>, Vec<Instruction>),
    Loop(Option<String>, Expr, Vec<Instruction>),
}
#[derive(Debug, Clone)]
pub(crate) struct Expr {
    pub at: Location,
    pub kind: Kind,
    pub ty: Ty,
}
#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Num(i64),
    Name(String),
    Constant(String),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ty {
    Num,
    Bool,
    Point,
    Opponent,
    Points,
    Opponents,
    Cell,
    Null,
    MaybePoint,
}
fn builtin(s: &str) -> Option<Ty> {
    Some(match s {
        "еда" | "свое_тело" => Ty::Points,
        "соперники" => Ty::Opponents,
        "истина" | "ложь" => Ty::Bool,
        "нет" => Ty::Null,
        "свободно"
        | "стена"
        | "яблоко"
        | "пища"
        | "своя_голова"
        | "тело_свое"
        | "голова_соперника"
        | "тело_соперника"
        | "невидимо" => Ty::Cell,
        _ => return None,
    })
}
fn element(ty: Ty, l: Location) -> R<Ty> {
    match ty {
        Ty::Points => Ok(Ty::Point),
        Ty::Opponents => Ok(Ty::Opponent),
        _ => Err(err(l, "Ожидался массив.")),
    }
}
fn want(e: &Expr, ty: Ty, msg: &str) -> R<()> {
    if e.ty == ty {
        Ok(())
    } else {
        Err(err(e.at, msg))
    }
}
#[derive(Debug, Clone)]
struct Tok {
    s: String,
    l: Location,
    width: usize,
}
impl Tok {
    fn end(&self) -> Location {
        Location {
            line: self.l.line,
            column: self.l.column + self.width,
        }
    }
}
fn ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_alphabetic() || c == '_')
}
fn lex(src: &str, limits: Limits) -> R<Vec<Vec<Tok>>> {
    let mut lines = Vec::new();
    for (row, line) in src.lines().enumerate() {
        let chars: Vec<_> = line.chars().collect();
        let mut i = 0;
        let mut t = Vec::new();
        while i < chars.len() {
            let c = chars[i];
            let start = i;
            i += 1;
            if c == '#' {
                break;
            }
            if c.is_whitespace() {
                continue;
            }
            if c.is_alphabetic() || c == '_' {
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1
                }
            } else if c.is_ascii_digit() {
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1
                }
            } else if "<>=!".contains(c) && chars.get(i) == Some(&'=') {
                i += 1
            } else if !"+-*/%()[]<>=.,".contains(c) {
                return Err(err(
                    Location {
                        line: row + 1,
                        column: start + 1,
                    },
                    format!("Неизвестный символ «{c}»."),
                ));
            }
            let l = Location {
                line: row + 1,
                column: start + 1,
            };
            if t.len() >= 160 {
                return Err(limit(l, "В строке больше 160 элементов синтаксиса."));
            }
            t.push(Tok {
                s: chars[start..i]
                    .iter()
                    .collect::<String>()
                    .to_lowercase()
                    .replace('ё', "е"),
                l,
                width: i - start,
            });
        }
        if !t.is_empty() {
            if lines.len() >= limits.instructions.min(4096) {
                return Err(limit(t[0].l, "Превышено число инструкций."));
            }
            lines.push(t)
        }
    }
    Ok(lines)
}
fn prec(s: &str) -> u8 {
    match s {
        "или" => 1,
        "и" => 2,
        "=" | "==" | "!=" | "<" | ">" | "<=" | ">=" => 3,
        "+" | "-" => 4,
        "*" | "/" | "%" => 5,
        _ => 0,
    }
}
struct Reader<'a> {
    t: &'a [Tok],
    i: usize,
    features: Features,
    names: &'a BTreeMap<String, Ty>,
    end: Location,
}
impl Reader<'_> {
    fn peek(&self) -> &str {
        self.t.get(self.i).map_or("", |t| &t.s)
    }
    fn take(&mut self) -> R<&Tok> {
        self.i += 1;
        self.t
            .get(self.i - 1)
            .ok_or_else(|| err(self.end, "Выражение не закончено."))
    }
    fn eat(&mut self, s: &str) -> R<()> {
        if self.peek() == s {
            self.i += 1;
            Ok(())
        } else {
            Err(err(
                self.t.get(self.i).map_or(self.end, |t| t.l),
                format!("Ожидалось «{s}»."),
            ))
        }
    }
    fn expr(&mut self, min: u8, depth: usize) -> R<Expr> {
        if depth > 40 {
            return Err(limit(
                self.t.get(self.i).map_or(self.end, |t| t.l),
                "Слишком глубокое выражение.",
            ));
        }
        let tok = self.take()?.clone();
        let at = tok.l;
        let s = tok.s;
        let mut e = match s.as_str() {
            "(" => {
                let v = self.expr(1, depth + 1)?;
                self.eat(")")?;
                v
            }
            "-" if self.peek().parse::<u64>().ok() == Some(i64::MAX as u64 + 1) => {
                self.take()?;
                Expr {
                    at,
                    ty: Ty::Num,
                    kind: Kind::Num(i64::MIN),
                }
            }
            "-" | "не" => {
                if s == "не" {
                    feature(self.features.logic, at, "Логика недоступна на этом уровне.")?
                }
                let v = self.expr(if s == "не" { 3 } else { 6 }, depth + 1)?;
                let ty = if s == "не" { Ty::Bool } else { Ty::Num };
                want(&v, ty, "Неподходящий операнд унарной операции.")?;
                Expr {
                    at,
                    ty,
                    kind: Kind::Unary(s, Box::new(v)),
                }
            }
            _ if s.as_bytes()[0].is_ascii_digit() => Expr {
                at,
                ty: Ty::Num,
                kind: Kind::Num(s.parse().map_err(|_| err(at, "Слишком большое число."))?),
            },
            _ if ident(&s) && self.peek() == "(" => {
                self.i += 1;
                let mut a = Vec::new();
                if self.peek() != ")" {
                    loop {
                        a.push(self.expr(1, depth + 1)?);
                        if self.peek() != "," {
                            break;
                        }
                        self.i += 1;
                    }
                }
                self.eat(")")?;
                let ty = match (s.as_str(), a.as_slice()) {
                    ("модуль", [v]) => {
                        want(v, Ty::Num, "Модуль принимает число.")?;
                        Ty::Num
                    }
                    ("количество", [v]) => {
                        element(v.ty, v.at)?;
                        Ty::Num
                    }
                    ("клетка", [x, y]) => {
                        want(x, Ty::Num, "Координата должна быть числом.")?;
                        want(y, Ty::Num, "Координата должна быть числом.")?;
                        Ty::Cell
                    }
                    ("есть_голова", [v]) => {
                        want(v, Ty::Opponent, "Ожидался видимый соперник.")?;
                        Ty::Bool
                    }
                    _ => {
                        return Err(err(
                            at,
                            format!("Неизвестная функция или неверное число аргументов: {s}."),
                        ));
                    }
                };
                Expr {
                    at,
                    ty,
                    kind: Kind::Call(s, a),
                }
            }
            _ if ident(&s) => {
                let ty = self
                    .names
                    .get(&s)
                    .copied()
                    .or_else(|| builtin(&s))
                    .ok_or_else(|| err(at, format!("Неизвестное имя «{s}».")))?;
                Expr {
                    at,
                    ty,
                    kind: if self.names.contains_key(&s) {
                        Kind::Name(s)
                    } else {
                        Kind::Constant(s)
                    },
                }
            }
            _ => return Err(err(at, "Ожидалось число, переменная или выражение.")),
        };
        loop {
            if self.peek() == "[" {
                let p = self.take()?.l;
                let idx = self.expr(1, depth + 1)?;
                self.eat("]")?;
                want(&idx, Ty::Num, "Индекс должен быть числом.")?;
                let ty = element(e.ty, p)?;
                e = Expr {
                    at: p,
                    ty,
                    kind: Kind::Index(Box::new(e), Box::new(idx)),
                };
                continue;
            }
            if self.peek() == "." {
                self.i += 1;
                let t = self.take()?.clone();
                let ty = match (e.ty, t.s.as_str()) {
                    (Ty::Point | Ty::MaybePoint, "x" | "y") | (Ty::Opponent, "id") => Ty::Num,
                    (Ty::Opponent, "голова") => Ty::MaybePoint,
                    (Ty::Opponent, "тело") => Ty::Points,
                    _ => return Err(err(t.l, format!("Нет такого свойства: {}.", t.s))),
                };
                e = Expr {
                    at: t.l,
                    ty,
                    kind: Kind::Field(Box::new(e), t.s),
                };
                continue;
            }
            let p = prec(self.peek());
            if p < min {
                break;
            }
            let o = self.take()?.clone();
            let b = self.expr(p + 1, depth + 1)?;
            let ty = match o.s.as_str() {
                "и" | "или" => {
                    feature(
                        self.features.logic,
                        o.l,
                        "Логика недоступна на этом уровне.",
                    )?;
                    want(&e, Ty::Bool, "Ожидалось условие.")?;
                    want(&b, Ty::Bool, "Ожидалось условие.")?;
                    Ty::Bool
                }
                "=" | "==" | "!=" => {
                    if matches!(e.ty, Ty::Points | Ty::Opponents) {
                        return Err(err(o.l, "Сравнение массивов целиком не поддерживается."));
                    }
                    if e.ty != b.ty
                        && !matches!(
                            (e.ty, b.ty),
                            (Ty::MaybePoint, Ty::Null | Ty::Point)
                                | (Ty::Null | Ty::Point, Ty::MaybePoint)
                        )
                    {
                        return Err(err(o.l, "Нельзя сравнить значения разных типов."));
                    }
                    Ty::Bool
                }
                _ => {
                    want(&e, Ty::Num, "Ожидалось число.")?;
                    want(&b, Ty::Num, "Ожидалось число.")?;
                    if p == 3 { Ty::Bool } else { Ty::Num }
                }
            };
            e = Expr {
                at: o.l,
                ty,
                kind: Kind::Binary(o.s, Box::new(e), Box::new(b)),
            };
        }
        Ok(e)
    }
}
struct Parser {
    lines: Vec<Vec<Tok>>,
    pos: usize,
    names: BTreeMap<String, Ty>,
    f: Features,
    limits: Limits,
    end: Location,
}
impl Parser {
    fn expression(&self, t: &[Tok], end: Location) -> R<Expr> {
        let mut r = Reader {
            t,
            i: 0,
            features: self.f,
            names: &self.names,
            end,
        };
        let e = r.expr(1, 0)?;
        if let Some(tok) = t.get(r.i) {
            return Err(err(tok.l, format!("Лишний текст: «{}».", tok.s)));
        }
        Ok(e)
    }
    fn block(&mut self, depth: usize) -> R<Vec<Instruction>> {
        let mut body = Vec::new();
        while self.pos < self.lines.len() {
            let t = self.lines[self.pos].clone();
            let at = t[0].l;
            if depth > self.limits.nesting.min(32) {
                return Err(limit(at, "Превышена глубина вложенности."));
            }
            if matches!(t[0].s.as_str(), "конец" | "иначе") {
                break;
            }
            self.pos += 1;
            let end = t.last().unwrap().end();
            let op = match t[0].s.as_str() {
                "вперед" | "налево" | "направо" if t.len() == 1 => {
                    Op::Move(match t[0].s.as_str() {
                        "налево" => "налево",
                        "направо" => "направо",
                        _ => "вперед",
                    })
                }
                "если" => {
                    feature(self.f.conditions, at, "Условия недоступны на этом уровне.")?;
                    let mut cond = self.expression(&t[1..], end)?;
                    let mut branches = Vec::new();
                    let mut alt = Vec::new();
                    loop {
                        want(&cond, Ty::Bool, "После «если» требуется условие.")?;
                        branches.push((cond, self.block(depth + 1)?));
                        let next = self
                            .lines
                            .get(self.pos)
                            .ok_or_else(|| err(at, "Не хватает «конец» для условия."))?
                            .clone();
                        if next[0].s != "иначе" {
                            break;
                        }
                        self.pos += 1;
                        if next.len() == 1 {
                            alt = self.block(depth + 1)?;
                            break;
                        }
                        if next[1].s != "если" {
                            return Err(err(next[1].l, "Ожидалось «иначе если»."));
                        }
                        cond = self.expression(&next[2..], next.last().unwrap().end())?;
                    }
                    self.close(at)?;
                    Op::If(branches, alt)
                }
                "повторить" | "для" => {
                    feature(self.f.loops, at, "Циклы недоступны на этом уровне.")?;
                    let (name, e) = if t[0].s == "повторить" {
                        if t.len() < 3 || t.last().unwrap().s != "раз" {
                            return Err(err(
                                at,
                                "Некорректный заголовок цикла «повторить»: ожидается выражение и слово «раз».",
                            ));
                        }
                        let e = self.expression(&t[1..t.len() - 1], t.last().unwrap().l)?;
                        want(&e, Ty::Num, "Число повторений должно быть целым.")?;
                        if let Kind::Num(n) = e.kind
                            && n > i64::from(self.limits.repetitions)
                        {
                            return Err(limit(e.at, "Превышено число повторений."));
                        }
                        (None, e)
                    } else {
                        if t.len() < 5 || t[1].s != "каждого" || !ident(&t[2].s) || t[3].s != "из"
                        {
                            return Err(err(
                                at,
                                "Некорректный заголовок цикла «для каждого»: ожидается имя переменной, слово «из» и массив.",
                            ));
                        }
                        let e = self.expression(&t[4..], end)?;
                        let ty = element(e.ty, e.at)?;
                        self.bind(&t[2], ty)?;
                        (Some(t[2].s.clone()), e)
                    };
                    let b = self.block(depth + 1)?;
                    self.close(at)?;
                    Op::Loop(name, e, b)
                }
                _ if t.get(1).is_some_and(|v| v.s == "=") && ident(&t[0].s) => {
                    let e = self.expression(&t[2..], end)?;
                    self.bind(&t[0], e.ty)?;
                    Op::Set(t[0].s.clone(), e)
                }
                _ => {
                    return Err(err(at, format!("Неизвестная команда «{}».", t[0].s)));
                }
            };
            body.push(Instruction { location: at, op });
        }
        Ok(body)
    }
    fn bind(&mut self, t: &Tok, ty: Ty) -> R<()> {
        if matches!(
            t.s.as_str(),
            "если"
                | "иначе"
                | "конец"
                | "для"
                | "каждого"
                | "из"
                | "и"
                | "или"
                | "не"
                | "вперед"
                | "налево"
                | "направо"
                | "повторить"
                | "раз"
                | "еда"
                | "соперники"
                | "свое_тело"
                | "истина"
                | "ложь"
                | "нет"
        ) {
            return Err(err(t.l, "Это имя зарезервировано."));
        }
        if let Some(old) = self.names.get(&t.s)
            && *old != ty
        {
            return Err(err(
                t.l,
                "Новый тип значения не совпадает с типом переменной.",
            ));
        }
        if self.names.len() >= 128 && !self.names.contains_key(&t.s) {
            return Err(limit(t.l, "Слишком много переменных."));
        }
        self.names.insert(t.s.clone(), ty);
        Ok(())
    }
    fn close(&mut self, at: Location) -> R<()> {
        match self.lines.get(self.pos) {
            Some(t) if t.len() == 1 && t[0].s == "конец" => {
                self.pos += 1;
                Ok(())
            }
            Some(t) => Err(err(t[0].l, "Ожидалось «конец».")),
            None => Err(err(at, "Не хватает «конец».")),
        }
    }
}
pub(crate) fn prepare(src: &str, f: Features, limits: Limits) -> R<Program> {
    let first = Location { line: 1, column: 1 };
    if src.len() > limits.source_bytes.min(65536) {
        return Err(limit(first, "Программа слишком длинная."));
    }
    // U+FEFF at the beginning is an encoding marker, not a source character.
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let end = Location {
        line: src.bytes().filter(|c| *c == b'\n').count() + 1,
        column: src.rsplit('\n').next().unwrap_or("").chars().count() + 1,
    };
    let mut p = Parser {
        lines: lex(src, limits)?,
        pos: 0,
        names: BTreeMap::new(),
        f,
        limits,
        end,
    };
    let code = p.block(0)?;
    if let Some(t) = p.lines.get(p.pos) {
        return Err(err(t[0].l, "Неожиданное окончание блока."));
    }
    Ok(Program {
        code: code.into(),
        end: p.end,
        budget: limits.operations_per_step.min(100_000),
        repetitions: limits.repetitions.min(10000),
    })
}
