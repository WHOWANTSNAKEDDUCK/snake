//! Deterministic adversarial regression suite: malformed text never panics or hangs.
use arena_core::{CellState, Direction, Position, RelativeObservation, SnakeId, VisibleOpponent};
use snake_dsl::{Diagnostic, ErrorKind, Features, Limits, Location, Program};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn observation() -> RelativeObservation {
    RelativeObservation {
        size: 5,
        direction: Direction::Right,
        cells: vec![vec![CellState::Empty; 5]; 5],
        food: vec![Position::new(0, 1), Position::new(-1, 2)],
        own_body: vec![Position::new(0, -1)],
        opponents: vec![VisibleOpponent {
            id: SnakeId(2),
            head: None,
            body: vec![Position::new(2, 1)],
        }],
    }
}
fn prepare(src: &str) -> Result<Program, Diagnostic> {
    Program::prepare(src, Features::ADVANCED, Limits::default())
}
fn checked_location(src: &str, d: &Diagnostic) {
    let cleaned = src.strip_prefix('\u{feff}').unwrap_or(src);
    let lines = cleaned.split('\n').collect::<Vec<_>>();
    assert!(
        (1..=lines.len()).contains(&d.location.line),
        "bad line for {src:?}: {d}"
    );
    let width = lines[d.location.line - 1]
        .trim_end_matches('\r')
        .chars()
        .count();
    assert!(
        (1..=width + 1).contains(&d.location.column),
        "bad column in {src:?}: {d}"
    );
}
fn run_case(src: &str, v: &RelativeObservation, limits: Limits) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        match Program::prepare(src, Features::ADVANCED, limits) {
            Err(e) => checked_location(src, &e),
            Ok(p) => {
                let mut vm = p.instantiate();
                let frame = vm.debug_step(v, usize::MAX);
                assert!(frame.terminal);
                let actual = vm.decide(v);
                match actual {
                    Ok(dir) => {
                        assert_eq!(frame.decision.unwrap().direction, dir);
                        assert!(frame.error.is_none());
                    }
                    Err(e) => {
                        checked_location(src, &e);
                        assert_eq!(frame.error.as_ref(), Some(&e));
                        assert!(frame.decision.is_none());
                    }
                }
                let shown = frame
                    .variables
                    .iter()
                    .map(|(name, val)| (name.clone(), val.short_display()))
                    .collect::<std::collections::BTreeMap<_, _>>();
                assert_eq!(&shown, vm.variables());
            }
        }
    }));
    assert!(result.is_ok(), "panic or divergence for source: {src:?}");
}
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 as usize) % n
    }
    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.next(values.len())]
    }
}

#[test]
fn legacy_absolute_directions_are_rejected_even_unreachable() {
    for command in ["Вправо", "вправо", "ВПРАВО", "Влево", "вверх", "вниз"]
    {
        let d = prepare(command).unwrap_err();
        assert_eq!(d.kind, ErrorKind::Syntax);
        assert!(d.message.starts_with("Неизвестная команда"));
        assert_eq!(d.location, Location { line: 1, column: 1 });
        let after = format!("вперед\n  {command}");
        let d = prepare(&after).unwrap_err();
        assert_eq!(d.location, Location { line: 2, column: 3 });
    }
    let old = "Вправо\nвправо\nВправо\nВлево\nВправо";
    assert!(prepare(old).is_err());
    let mut vm = prepare("НаПрАвО\nНаЛеВо\nвперЁд").unwrap().instantiate();
    for d in Direction::ALL {
        let mut v = observation();
        v.direction = d;
        assert_eq!(vm.decide(&v).unwrap(), d.right());
    }
    assert!(prepare("вперед\nесли ложь\n  направо\n  ошибка\nконец").is_err());
}
#[test]
fn unicode_bom_case_whitespace_and_character_columns() {
    let src = "\u{feff}# BOM file\r\n\t ЧИСЛО\u{a0}= 7\r\n  ВПЕРЁД # move";
    let mut vm = prepare(src).unwrap().instantiate();
    assert_eq!(vm.decide(&observation()).unwrap(), Direction::Right);
    assert_eq!(vm.variables()["число"], "7");
    assert_eq!(vm.last_move(), Some(Location { line: 3, column: 3 }));
    for src in [
        "Bперед",
        "впeред",
        "направо\u{200b}",
        "впер\u{feff}ед",
        "а=1\u{0000}",
        "вперёд😀",
        "а\u{0301} = 1",
    ] {
        let d = prepare(src).unwrap_err();
        checked_location(src, &d);
    }
    let incomplete = prepare("если ложь\nиначе если").unwrap_err();
    assert_eq!(
        incomplete.location,
        Location {
            line: 2,
            column: 11
        }
    );
    let ending = prepare("İ = 1\nx = модуль(İ").unwrap_err();
    assert_eq!(
        ending.location,
        Location {
            line: 2,
            column: 13
        }
    );
    let expanded = prepare("а = İ").unwrap_err();
    assert_eq!(expanded.location, Location { line: 1, column: 5 });
    let d = prepare("а = модуль(1 + İ").unwrap_err();
    checked_location("а = модуль(1 + İ", &d);
    let d = prepare("повторить 1 + раз\nконец").unwrap_err();
    assert_eq!(
        d.location,
        Location {
            line: 1,
            column: 15
        }
    );
}
#[test]
fn min_i64_and_overflow_boundaries() {
    let mut vm =
        prepare("минимум = -9223372036854775808\nмаксимум = 9223372036854775807\nа = минимум + 1")
            .unwrap()
            .instantiate();
    vm.decide(&observation()).unwrap();
    assert_eq!(vm.variables()["минимум"], i64::MIN.to_string());
    assert_eq!(vm.variables()["максимум"], i64::MAX.to_string());
    assert_eq!(vm.variables()["а"], (i64::MIN + 1).to_string());
    for src in ["x = -9223372036854775809", "x = 9223372036854775808"] {
        assert!(prepare(src).is_err());
    }
    for src in [
        "x = -(-9223372036854775808)",
        "x = -9223372036854775808 / -1",
        "x = -9223372036854775808 % -1",
        "x = модуль(-9223372036854775808)",
        "x = 9223372036854775807 + 1",
        "x = -9223372036854775808 - 1",
        "x = 9223372036854775807 * 9",
        "x = 1/0",
        "x = 1%0",
    ] {
        let d = prepare(src)
            .unwrap()
            .instantiate()
            .decide(&observation())
            .unwrap_err();
        assert_eq!(d.kind, ErrorKind::Runtime);
        checked_location(src, &d);
    }
}
#[test]
fn malformed_blocks_expressions_types_and_unknown_functions() {
    let cases = [
        "иначе",
        "конец",
        "если",
        "если истина",
        "если истина\nиначе",
        "если истина\nиначе иначе\nконец",
        "если истина\nиначе\nиначе\nконец",
        "если истина\nконец еще",
        "если 1\nконец",
        "если еда\nконец",
        "повторить раз\nконец",
        "повторить 2\nконец",
        "повторить 2 раз",
        "повторить ложь раз\nконец",
        "для каждый а из еда\nконец",
        "для каждого а из\nконец",
        "для каждого а из 1\nконец",
        "а =",
        "а = 1 +",
        "а = ()",
        "а = (1",
        "а = 1)",
        "а = еда[]",
        "а = еда[1",
        "а = еда[ложь]",
        "а = соперники[0].",
        "а = соперники[0].foo",
        "а = еда.x",
        "а = клетка()",
        "а = клетка(1)",
        "а = клетка(1,2,3)",
        "а = клетка(1,)",
        "а = клетка(,1)",
        "а = клетка(ложь,1)",
        "а = модуль(истина)",
        "а = количество(0)",
        "а = есть_голова(еда[0])",
        "а = еда = еда",
        "а = еда + 1",
        "а = ложь + 1",
        "а = 1 и истина",
        "а = не 123",
        "а = неизвестная(1)",
        "а = ближайшая_еда()",
        "а = мир.x",
        "а = истина\nа = 1",
        "еда = 9",
        "для каждого если из еда\nконец",
        "вперед налево",
    ];
    for src in cases {
        let d = prepare(src).unwrap_err();
        checked_location(src, &d);
    }
}
#[test]
fn short_circuit_zero_negative_and_dynamic_loop_resources() {
    let v = observation();
    let mut vm=prepare("а = ложь и (1/0 = 0)\nб = истина или (еда[-1].x = 2)\nв = 0\nповторить 0 раз\n в = 1/0\nконец\nесли а или не б\n налево\nконец").unwrap().instantiate();
    assert_eq!(vm.decide(&v).unwrap(), v.direction);
    assert_eq!(vm.variables()["в"], "0");
    for src in [
        "а = еда[-1]",
        "а = еда[2]",
        "а = соперники[0].голова.y",
        "повторить -1 раз\nконец",
        "n = 1001\nповторить n раз\nконец",
        "если ложь\n a = 1\nконец\n b = a",
    ] {
        let d = prepare(src).unwrap().instantiate().decide(&v).unwrap_err();
        assert!(matches!(d.kind, ErrorKind::Runtime | ErrorKind::Limit));
        checked_location(src, &d);
    }
    let d = prepare("повторить 1001 раз\nконец").unwrap_err();
    assert_eq!(d.kind, ErrorKind::Limit);
    let budget = prepare("повторить 1000 раз\n повторить 1000 раз\n конец\nконец")
        .unwrap()
        .instantiate()
        .decide(&v)
        .unwrap_err();
    assert_eq!(budget.kind, ErrorKind::OperationBudget);
    for s in ["", "\u{feff}", "\r\n# пустая программа", "а = 2"] {
        let mut vm = prepare(s).unwrap().instantiate();
        assert_eq!(vm.decide(&v).unwrap(), v.direction);
    }
}
#[test]
fn hard_limits_reject_long_or_deep_inputs_without_stack_exhaustion() {
    let cases = [
        format!("{}1{}", "(".repeat(60), ")".repeat(60)),
        format!("x = {}1{}", "(".repeat(60), ")".repeat(60)),
        format!(
            "{}вперед\n{}",
            "если истина\n".repeat(34),
            "конец\n".repeat(34)
        ),
        format!("x = 1{}", " + 1".repeat(90)),
        "#".repeat(16_385),
        "вперед\n".repeat(1_025),
        (0..129).map(|i| format!("v{i} = 1\n")).collect::<String>(),
    ];
    for (i, s) in cases.iter().enumerate() {
        let d = prepare(s).unwrap_err();
        if i != 0 {
            assert_eq!(d.kind, ErrorKind::Limit, "{s}");
        }
        checked_location(s, &d);
    }
    let s = format!(
        "{}x = {}1{}\n{}",
        "если истина\n".repeat(31),
        "(".repeat(39),
        ")".repeat(39),
        "конец\n".repeat(31)
    );
    run_case(&s, &observation(), Limits::default());
}
#[test]
fn deterministic_fuzz_6000_raw_unicode_inputs() {
    let mut rng = Rng(0xa21745ea49);
    let chars = [
        'а', 'А', 'x', '0', '1', '9', 'я', 'é', 'İ', 'ё', '_', '+', '-', '*', '/', '(', ')', '[',
        ']', '.', ',', '<', '>', '=', '!', '\n', '\r', '\t', '\u{00a0}', '\u{202e}', '\u{feff}',
        '\u{0000}', '😀', '#', ' ',
    ];
    let v = observation();
    for _ in 0..6000 {
        let len = rng.next(160);
        let src = (0..len).map(|_| rng.pick(&chars)).collect::<String>();
        run_case(&src, &v, Limits::default());
    }
}
#[test]
fn deterministic_fuzz_6000_mutated_programs_and_1000_valid_generated_sources() {
    let mut rng = Rng(0x736e616b6544534c);
    let seeds = [
        "x = 1\nесли x < 5\n направо\nиначе\n налево\nконец",
        "для каждого плод из еда\n x = плод.x + модуль(плод.y)\nконец\nвперед",
        "счет = 0\nповторить 3 раз\n счет = счет + 1\nконец\nвперед",
        "если есть_голова(соперники[0]) и соперники[0].голова.x = 2\n направо\nконец",
        "x = клетка(0,1) = свободно\nесли x\nвперед\nконец",
    ];
    let fragments = [
        "(",
        "}",
        ")",
        "[",
        "]",
        "!",
        "/0",
        "\nиначе\n",
        " = ",
        "\u{feff}",
        "\u{200b}",
        "9",
        ".x",
        "\nдля каждого",
        "\nконец",
        "\r\n",
        " #",
        "😀",
        "-",
        "\t",
        "не ",
        "истина",
        "вправо",
    ];
    let v = observation();
    let limits = Limits {
        operations_per_step: 300,
        ..Limits::default()
    };
    for _ in 0..6000 {
        let mut src = rng.pick(&seeds).chars().collect::<Vec<_>>();
        let count = 1 + rng.next(5);
        for _ in 0..count {
            let at = rng.next(src.len() + 1);
            if rng.next(2) == 0 && at < src.len() {
                src.remove(at);
            } else {
                let fragment = rng.pick(&fragments);
                src.splice(at..at, fragment.chars());
            }
        }
        let src = src.iter().collect::<String>();
        run_case(&src, &v, limits);
    }
    let ops = ["+", "-", "*", "/", "%"];
    let cmp = ["=", "!=", "<", ">", "<=", ">="];
    for _ in 0..1000 {
        let a = rng.next(30) as i32 - 15;
        let b = rng.next(30) as i32 - 15;
        let c = rng.next(30) as i32 - 15;
        let n = rng.next(8);
        let expr = format!(
            "x = {a} {} {b}\nповторить {n} раз\n x = x {} {c}\nконец\nесли x {} 0\n налево\nиначе если количество(еда) > 0\n направо\nконец",
            rng.pick(&ops),
            rng.pick(&ops),
            rng.pick(&cmp)
        );
        assert!(
            Program::check(&expr, Features::ADVANCED, limits).is_ok(),
            "{expr}"
        );
        run_case(&expr, &v, limits);
    }
}

#[test]
fn combinatorial_1536_nested_valid_program_executions_all_headings() {
    // 4 directions × 4 repeat counts × 4 apple counts × 2 head states ×
    // 2 body lengths × 2 early exit policies × 3 relative decisions. Each case is executed
    // twice normally and as a full terminal trace on the same input.
    let points = [
        Position::new(-1, 2),
        Position::new(1, -2),
        Position::new(0, 2),
        Position::new(2, 0),
    ];
    let directions = [
        ("налево", Direction::left as fn(Direction) -> Direction),
        ("направо", Direction::right as fn(Direction) -> Direction),
        ("вперед", |d| d),
    ];
    let mut cases = 0;
    for heading in Direction::ALL {
        for repeat in [0, 1, 2, 5] {
            for food_count in [0, 1, 2, 4] {
                for head_visible in [false, true] {
                    for body_len in [1, 2] {
                        for early in [false, true] {
                            for (command, turn) in directions {
                                let mut v = observation();
                                v.direction = heading;
                                v.food = points[..food_count].to_vec();
                                v.opponents[0].head = head_visible.then_some(Position::new(2, 0));
                                v.opponents[0].body =
                                    (1..=body_len).map(|y| Position::new(2, y)).collect();
                                v.cells[3][2] = if food_count > 0 {
                                    CellState::Food
                                } else {
                                    CellState::Empty
                                };
                                let source = format!(
                                    r#"сумма = 0
копия = еда
коротко = ложь и (1 / 0 = 0)
безопасно = истина или (еда[-1].x = 0)
повторить {repeat} раз
  для каждого яблоко из копия
    если яблоко.x < 0
      сумма = сумма + модуль(яблоко.x)
    иначе если яблоко.y < 0
      сумма = сумма + модуль(яблоко.y)
    иначе
      сумма = сумма + 1
    конец
    если {early_literal} и сумма >= 2
      {command}
      сумма = 99999
    конец
  конец
  для каждого соперник из соперники
    если есть_голова(соперник)
      сумма = сумма + соперник.голова.x
    иначе
      для каждого сегмент из соперник.тело
        сумма = сумма + сегмент.y
      конец
    конец
  конец
конец
если клетка(0,1) = пища и безопасно и не коротко
  если сумма % 2 = 0
    направо
  иначе
    налево
  конец
иначе
  вперед
конец
сумма = 99999"#,
                                    early_literal = if early { "истина" } else { "ложь" }
                                );
                                let mut expected = 0i64;
                                let mut expected_dir = None;
                                'rounds: for _ in 0..repeat {
                                    for p in &v.food {
                                        expected += if p.x < 0 {
                                            i64::from(p.x).abs()
                                        } else if p.y < 0 {
                                            i64::from(p.y).abs()
                                        } else {
                                            1
                                        };
                                        if early && expected >= 2 {
                                            expected_dir = Some(turn(heading));
                                            break 'rounds;
                                        }
                                    }
                                    expected += if head_visible {
                                        2
                                    } else {
                                        v.opponents[0].body.iter().map(|p| i64::from(p.y)).sum()
                                    };
                                }
                                let expected_dir = expected_dir.unwrap_or_else(|| {
                                    if food_count > 0 {
                                        if expected % 2 == 0 {
                                            heading.right()
                                        } else {
                                            heading.left()
                                        }
                                    } else {
                                        heading
                                    }
                                });
                                let p =
                                    prepare(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
                                let mut vm = p.instantiate();
                                let frame = vm.debug_step(&v, usize::MAX);
                                assert_eq!(frame.decision.unwrap().direction, expected_dir);
                                assert_eq!(
                                    frame.variables["сумма"].short_display(),
                                    expected.to_string()
                                );
                                assert_eq!(frame.variables["коротко"].short_display(), "ложь");
                                assert_eq!(frame.variables["безопасно"].short_display(), "истина");
                                for _ in 0..2 {
                                    assert_eq!(vm.decide(&v).unwrap(), expected_dir);
                                    assert_eq!(vm.variables()["сумма"], expected.to_string());
                                    assert_eq!(frame, vm.debug_step(&v, usize::MAX));
                                    let shown = frame
                                        .variables
                                        .iter()
                                        .map(|(name, val)| (name.clone(), val.short_display()))
                                        .collect::<std::collections::BTreeMap<_, _>>();
                                    assert_eq!(&shown, vm.variables());
                                }
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 1536);
}
#[test]
fn runtime_operation_limit_is_deterministic_after_every_restart() {
    let source =
        "счет = 0\nповторить 1000 раз\n повторить 1000 раз\n счет = счет + 1\n конец\nконец";
    let p = Program::prepare(
        source,
        Features::ADVANCED,
        Limits {
            operations_per_step: 150,
            ..Limits::default()
        },
    )
    .unwrap();
    let mut vm = p.instantiate();
    let v = observation();
    let first = vm.debug_step(&v, usize::MAX);
    assert_eq!(
        first.error.as_ref().unwrap().kind,
        ErrorKind::OperationBudget
    );
    for _ in 0..8 {
        vm.restart();
        assert_eq!(first, vm.debug_step(&v, usize::MAX));
        assert_eq!(vm.decide(&v).unwrap_err(), *first.error.as_ref().unwrap());
        assert_eq!(
            vm.variables()["счет"],
            first.variables["счет"].short_display()
        );
    }
}
