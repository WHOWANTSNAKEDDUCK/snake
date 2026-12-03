use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread::{self, JoinHandle},
};

use bot_engine::{
    BotCompiler, BotEngine, BotError, BotLimits, CompilationCancellation, CompiledBot,
    CompilerDiagnostic,
};

pub(super) struct CompileSuccess {
    pub program: CompiledBot,
    pub diagnostics: Vec<CompilerDiagnostic>,
}

pub(super) struct CompileFailure {
    pub message: String,
    pub diagnostics: Vec<CompilerDiagnostic>,
    pub cancelled: bool,
}

pub(super) struct CompileCompletion {
    pub revision: u64,
    pub result: Result<CompileSuccess, CompileFailure>,
}

pub(super) struct CompilationWorker {
    pub revision: u64,
    cancellation: CompilationCancellation,
    receiver: Receiver<CompileCompletion>,
    thread: Option<JoinHandle<()>>,
}

impl CompilationWorker {
    pub fn start(source_name: String, source: String, revision: u64) -> Result<Self, String> {
        let cancellation = CompilationCancellation::default();
        let worker_cancellation = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("rust-arena-compiler".to_owned())
            .spawn(move || {
                let compiler = BotCompiler::default();
                let result = compiler
                    .compile_sdk_source_cancellable(&source_name, &source, &worker_cancellation)
                    .and_then(|compilation| {
                        let engine = BotEngine::new(BotLimits::default())?;
                        let program = engine.load_module(&compilation.wasm)?;
                        Ok(CompileSuccess {
                            program,
                            diagnostics: compilation.diagnostics,
                        })
                    })
                    .map_err(CompileFailure::from);
                let _ = sender.send(CompileCompletion { revision, result });
            })
            .map_err(|error| format!("Не удалось запустить фоновую компиляцию: {error}"))?;
        Ok(Self {
            revision,
            cancellation,
            receiver,
            thread: Some(thread),
        })
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub fn poll(&mut self) -> Option<CompileCompletion> {
        match self.receiver.try_recv() {
            Ok(completion) => {
                if let Some(thread) = self.thread.take() {
                    let _ = thread.join();
                }
                Some(completion)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                if let Some(thread) = self.thread.take() {
                    let _ = thread.join();
                }
                Some(CompileCompletion {
                    revision: self.revision,
                    result: Err(CompileFailure {
                        message: "Поток компиляции завершился без результата".to_owned(),
                        diagnostics: Vec::new(),
                        cancelled: false,
                    }),
                })
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl From<BotError> for CompileFailure {
    fn from(error: BotError) -> Self {
        let diagnostics = match &error {
            BotError::CompilationFailed { diagnostics, .. } => diagnostics.clone(),
            _ => Vec::new(),
        };
        Self {
            message: error.to_string(),
            diagnostics,
            cancelled: matches!(error, BotError::CompilationCancelled),
        }
    }
}

pub(super) fn completion_is_current(completion_revision: u64, current_revision: u64) -> bool {
    completion_revision == current_revision
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use arena_core::{Direction, Position};
    use bot_engine::{BotCompiler, BotError};

    use super::{completion_is_current, CompilationWorker, CompileCompletion};

    #[test]
    fn old_compile_result_is_rejected_after_edit() {
        assert!(completion_is_current(7, 7));
        assert!(!completion_is_current(7, 8));
    }

    #[test]
    fn background_worker_compiles_sdk_and_training_session_steps_and_restarts() {
        if matches!(
            BotCompiler::default().check_environment(),
            Err(BotError::RustCompilerNotFound { .. } | BotError::WasmTargetMissing { .. })
        ) {
            eprintln!("SKIP: rustc или wasm32-unknown-unknown недоступны");
            return;
        }

        let source = "fn decide(_state: &GameState) -> Direction { Direction::Right }";
        let completion = finish_worker(
            CompilationWorker::start("worker-bot.rs".to_owned(), source.to_owned(), 11)
                .expect("compiler worker starts"),
        );
        assert_eq!(completion.revision, 11);
        let success = match completion.result {
            Ok(success) => success,
            Err(failure) => panic!("SDK source must compile and load: {}", failure.message),
        };

        let mut session = super::super::session::TrainingSession::new(
            super::super::session::Scenario::FreePractice,
            123,
            success.program,
            0,
        )
        .expect("compiled bot starts a training session");
        session.pause_or_resume();
        session
            .step_once()
            .expect("paused session advances exactly one step");
        assert_eq!(session.arena.snapshot().logical_step, 1);
        assert_eq!(session.bot_summary().1, 1);
        session
            .restart(123)
            .expect("session restarts with a fresh WASM instance");
        assert_eq!(session.arena.snapshot().logical_step, 0);
        assert_eq!(session.bot_summary().1, 0);
        assert_eq!(
            session.last_observation().unwrap().own_snake.direction,
            Direction::Right
        );
        assert_eq!(
            session.last_observation().unwrap().own_snake.head,
            Position::new(6, 10)
        );
    }

    #[test]
    fn background_worker_returns_user_compiler_diagnostics() {
        if matches!(
            BotCompiler::default().check_environment(),
            Err(BotError::RustCompilerNotFound { .. } | BotError::WasmTargetMissing { .. })
        ) {
            eprintln!("SKIP: rustc или wasm32-unknown-unknown недоступны");
            return;
        }

        let source =
            "fn decide(_state: &GameState) -> Direction { let value: u8 = true; Direction::Right }";
        let completion = finish_worker(
            CompilationWorker::start("invalid-user-bot.rs".to_owned(), source.to_owned(), 12)
                .expect("compiler worker starts"),
        );
        let failure = match completion.result {
            Ok(_) => panic!("invalid user source unexpectedly compiled"),
            Err(failure) => failure,
        };
        assert!(!failure.cancelled);
        assert!(!failure.diagnostics.is_empty());
        assert!(failure
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.level == "error"));
    }

    fn finish_worker(mut worker: CompilationWorker) -> CompileCompletion {
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            if let Some(completion) = worker.poll() {
                return completion;
            }
            if Instant::now() >= deadline {
                worker.shutdown();
                panic!("background compilation did not finish in 90 seconds");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
