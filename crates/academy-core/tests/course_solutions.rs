use academy_core::{AssessmentCancellation, Course, run_lesson_assessment};
use bot_engine::{BotCompiler, BotEngine, BotError, BotLimits};

fn compiler_available(compiler: &BotCompiler) -> bool {
    match compiler.check_environment() {
        Ok(()) => true,
        Err(BotError::RustCompilerNotFound { .. } | BotError::WasmTargetMissing { .. }) => {
            eprintln!(
                "SKIP: rustc или wasm32-unknown-unknown недоступны; решения курса не компилировались"
            );
            false
        }
        Err(error) => panic!("не удалось проверить окружение компилятора: {error}"),
    }
}

#[test]
fn all_thirty_two_rust_solutions_compile_and_pass_their_real_scenarios() {
    let compiler = BotCompiler::default();
    if !compiler_available(&compiler) {
        return;
    }
    let engine = BotEngine::new(BotLimits::default()).expect("Wasmtime engine initializes");
    let course = Course::builtin().expect("embedded course validates");
    let invalid_program = compiler
        .compile_sdk_source(
            "wrong-answer.rs",
            "fn decide(_state: &GameState) -> Direction { Direction::Up }",
        )
        .expect("the intentionally wrong answer is valid Rust")
        .wasm;
    let invalid_program = engine
        .load_module(&invalid_program)
        .expect("wrong answer still forms a valid WASM module");
    let right_program = compiler
        .compile_sdk_source(
            "constant-right.rs",
            "fn decide(_state: &GameState) -> Direction { Direction::Right }",
        )
        .expect("constant direction is valid Rust");
    let right_program = engine.load_module(&right_program.wasm).unwrap();
    let down_program = compiler
        .compile_sdk_source(
            "constant-down.rs",
            "fn decide(_state: &GameState) -> Direction { Direction::Down }",
        )
        .expect("constant direction is valid Rust");
    let down_program = engine.load_module(&down_program.wasm).unwrap();

    for lesson in course.lessons() {
        let compiled = compiler
            .compile_sdk_source(&format!("{}.rs", lesson.id), &lesson.solution_code)
            .unwrap_or_else(|error| panic!("{} solution failed to compile: {error:#?}", lesson.id));
        let program = engine.load_module(&compiled.wasm).unwrap_or_else(|error| {
            panic!("{} solution produced invalid WASM: {error}", lesson.id)
        });
        if lesson.order == 1 {
            let cancellation = AssessmentCancellation::default();
            let mut requested = false;
            let cancelled = run_lesson_assessment(
                lesson,
                &course.scenarios,
                &program,
                &cancellation,
                |_, _, _, step| {
                    if step == 1 && !requested {
                        requested = true;
                        cancellation.cancel();
                    }
                },
            );
            assert!(
                cancelled.is_err(),
                "assessment cancellation stops between steps"
            );
            assert!(
                requested,
                "the cancellation callback observed a simulation step"
            );
        }
        let success = run_lesson_assessment(
            lesson,
            &course.scenarios,
            &program,
            &AssessmentCancellation::default(),
            |_, _, _, _| {},
        )
        .unwrap_or_else(|error| panic!("{} assessment failed internally: {error}", lesson.id));
        assert!(
            success.passed,
            "{} reference solution did not pass: {:#?}; execution errors: {:#?}",
            lesson.id, success.criteria, success.execution_errors
        );

        let rejected = run_lesson_assessment(
            lesson,
            &course.scenarios,
            &invalid_program,
            &AssessmentCancellation::default(),
            |_, _, _, _| {},
        )
        .unwrap_or_else(|error| {
            panic!(
                "{} negative assessment failed internally: {error}",
                lesson.id
            )
        });
        assert!(
            !rejected.passed,
            "{} accepted a program that moves away from its food objective",
            lesson.id
        );
        if lesson.order >= 27 {
            for trivial in [&right_program, &down_program] {
                let report = run_lesson_assessment(
                    lesson,
                    &course.scenarios,
                    trivial,
                    &AssessmentCancellation::default(),
                    |_, _, _, _| {},
                )
                .expect("trivial solution assessment executes");
                assert!(
                    !report.passed,
                    "advanced lesson {} accepted a constant direction",
                    lesson.id
                );
            }
        }
    }
}
