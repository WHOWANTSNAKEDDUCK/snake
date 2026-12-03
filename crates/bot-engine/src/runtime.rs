use std::io::{self, Write};

use arena_core::{BotObservation, Direction as ArenaDirection, SnakeSnapshot, SnakeStatus};
use snake_sdk::{Direction, GameState, Position, Snake};
use wasmtime::{
    Config, Engine, ExternType, FuncType, Instance, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, Trap, TypedFunc, ValType,
};

use crate::{
    ABI_VERSION, BotDecision, BotError, BotInput, BotLimits, SDK_ABI_VERSION,
    abi::direction_from_abi,
};

/// Конфигурация Wasmtime и загрузчик проверенных WASM-модулей.
#[derive(Clone)]
pub struct BotEngine {
    engine: Engine,
    limits: BotLimits,
}

/// Проверенный и скомпилированный Wasmtime модуль; его можно инстанцировать заново.
#[derive(Clone)]
pub struct CompiledBot {
    engine: Engine,
    module: Module,
    limits: BotLimits,
    abi: AbiKind,
}

/// Изолированный экземпляр одного алгоритма на всю жизнь змейки в одном матче.
pub struct WasmBot {
    store: Store<StoreData>,
    abi_version: i32,
    abi: BotAbi,
    limits: BotLimits,
    attempted_calls: u64,
    successful_calls: u64,
    poisoned: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AbiKind {
    LegacyV1,
    SnakeSdkV2,
}

impl AbiKind {
    const fn version(self) -> i32 {
        match self {
            Self::LegacyV1 => ABI_VERSION,
            Self::SnakeSdkV2 => SDK_ABI_VERSION,
        }
    }
}

enum BotAbi {
    LegacyV1 {
        decide: TypedFunc<(i32, i32, i32, i32, i32, i32), i32>,
    },
    SnakeSdkV2 {
        allocate: TypedFunc<i32, i32>,
        deallocate: TypedFunc<(i32, i32), ()>,
        decide: TypedFunc<(i32, i32), i32>,
        memory: Memory,
    },
}

struct StoreData {
    limits: StoreLimits,
}

impl BotEngine {
    /// Создаёт Wasmtime Engine с фиксированным стеком и включённым fuel.
    pub fn new(limits: BotLimits) -> Result<Self, BotError> {
        if !limits.validate() {
            return Err(BotError::InvalidLimits);
        }
        let mut config = Config::new();
        config.consume_fuel(true);
        config.max_wasm_stack(limits.max_wasm_stack_bytes);
        let engine =
            Engine::new(&config).map_err(|error| BotError::RuntimeTrap(error.to_string()))?;
        Ok(Self { engine, limits })
    }

    /// Проверяет размер модуля, импорты и сигнатуру ABI v1 или ABI v2.
    pub fn load_module(&self, wasm: &[u8]) -> Result<CompiledBot, BotError> {
        if wasm.len() > self.limits.max_wasm_bytes {
            return Err(BotError::WasmTooLarge {
                actual: wasm.len(),
                maximum: self.limits.max_wasm_bytes,
            });
        }
        let module = Module::new(&self.engine, wasm)
            .map_err(|error| BotError::InvalidWasm(error.to_string()))?;
        if let Some(import) = module.imports().next() {
            return Err(BotError::UnsupportedImport {
                module: import.module().to_owned(),
                name: import.name().to_owned(),
            });
        }
        validate_function(&module, "abi_version", &[], &[ValType::I32])?;
        let abi = classify_abi(&module)?;
        if abi == AbiKind::SnakeSdkV2 {
            validate_function(&module, "alloc", &[ValType::I32], &[ValType::I32])?;
            validate_function(&module, "dealloc", &[ValType::I32, ValType::I32], &[])?;
            validate_memory(&module, "memory")?;
        }
        Ok(CompiledBot {
            engine: self.engine.clone(),
            module,
            limits: self.limits.clone(),
            abi,
        })
    }
}

impl CompiledBot {
    /// Создаёт новое изолированное состояние модуля для участника или нового матча.
    pub fn instantiate(&self) -> Result<WasmBot, BotError> {
        WasmBot::instantiate(
            self.engine.clone(),
            self.module.clone(),
            self.limits.clone(),
            self.abi,
        )
    }

    /// Версия ABI, определённая при проверке экспортов.
    pub const fn abi_version(&self) -> i32 {
        self.abi.version()
    }
}

impl WasmBot {
    fn instantiate(
        engine: Engine,
        module: Module,
        limits: BotLimits,
        abi_kind: AbiKind,
    ) -> Result<Self, BotError> {
        let store_limits = StoreLimitsBuilder::new()
            .memory_size(limits.max_linear_memory_bytes)
            .table_elements(limits.max_table_elements)
            .instances(1)
            .tables(1)
            .memories(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            &engine,
            StoreData {
                limits: store_limits,
            },
        );
        store.limiter(|data| &mut data.limits);
        store
            .set_fuel(limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        let instance = Instance::new(&mut store, &module, &[])
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        let abi_version_func = instance
            .get_typed_func::<(), i32>(&mut store, "abi_version")
            .map_err(|_| BotError::InvalidFunctionSignature {
                name: "abi_version",
            })?;
        store
            .set_fuel(limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        let found = abi_version_func
            .call(&mut store, ())
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        if found != abi_kind.version() {
            return Err(BotError::UnsupportedAbiVersion {
                found,
                expected: abi_kind.version(),
            });
        }

        let abi = match abi_kind {
            AbiKind::LegacyV1 => BotAbi::LegacyV1 {
                decide: instance
                    .get_typed_func::<(i32, i32, i32, i32, i32, i32), i32>(&mut store, "decide")
                    .map_err(|_| BotError::InvalidFunctionSignature { name: "decide" })?,
            },
            AbiKind::SnakeSdkV2 => BotAbi::SnakeSdkV2 {
                allocate: instance
                    .get_typed_func::<i32, i32>(&mut store, "alloc")
                    .map_err(|_| BotError::InvalidFunctionSignature { name: "alloc" })?,
                deallocate: instance
                    .get_typed_func::<(i32, i32), ()>(&mut store, "dealloc")
                    .map_err(|_| BotError::InvalidFunctionSignature { name: "dealloc" })?,
                decide: instance
                    .get_typed_func::<(i32, i32), i32>(&mut store, "decide")
                    .map_err(|_| BotError::InvalidFunctionSignature { name: "decide" })?,
                memory: instance
                    .get_memory(&mut store, "memory")
                    .ok_or(BotError::InvalidMemoryExport("memory"))?,
            },
        };

        Ok(Self {
            store,
            abi_version: found,
            abi,
            limits,
            attempted_calls: 0,
            successful_calls: 0,
            poisoned: None,
        })
    }

    /// Вызывает legacy-алгоритм ABI v1 с компактным набором чисел.
    ///
    /// Для SDK ABI v2 используйте `decide_observation` или `decide_state`.
    pub fn decide(&mut self, input: BotInput) -> Result<BotDecision, BotError> {
        if let Some(reason) = &self.poisoned {
            return Err(BotError::PoisonedInstance(reason.clone()));
        }
        let BotAbi::LegacyV1 { decide } = &self.abi else {
            return Err(BotError::ObservationRequired);
        };
        input.validate()?;
        self.store
            .set_fuel(self.limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, self.limits.fuel_per_call))?;
        self.attempted_calls = self.attempted_calls.saturating_add(1);
        let result = decide.call(
            &mut self.store,
            (
                input.head_x,
                input.head_y,
                input.food_x,
                input.food_y,
                input.current_direction,
                input.allowed_moves,
            ),
        );
        let raw_direction = match result {
            Ok(direction) => direction,
            Err(error) => {
                let error = map_runtime_error(error, self.limits.fuel_per_call);
                self.poisoned = Some(error.to_string());
                return Err(error);
            }
        };
        let Some(direction) = direction_from_abi(raw_direction) else {
            let error = BotError::InvalidDirection(raw_direction);
            self.poisoned = Some(error.to_string());
            return Err(error);
        };
        if !input.is_allowed(direction)
            && !(input.allowed_moves == 0
                && raw_direction == input.current_direction
                && direction_from_abi(input.current_direction) == Some(direction))
        {
            let error = BotError::DisallowedDirection {
                direction: raw_direction,
                allowed_moves: input.allowed_moves,
            };
            self.poisoned = Some(error.to_string());
            return Err(error);
        }
        self.successful_calls = self.successful_calls.saturating_add(1);
        Ok(BotDecision {
            direction,
            successful_calls: self.successful_calls,
        })
    }

    /// Строит SDK-состояние из копии наблюдения и вызывает алгоритм выбранного ABI.
    pub fn decide_observation(
        &mut self,
        observation: &BotObservation,
    ) -> Result<BotDecision, BotError> {
        if self.abi_version == ABI_VERSION {
            return self.decide(BotInput::from_observation(observation));
        }
        let state = game_state_from_observation(observation);
        self.decide_state(&state)
    }

    /// Вызывает SDK ABI v2 с полной read-only копией игрового состояния.
    pub fn decide_state(&mut self, state: &GameState) -> Result<BotDecision, BotError> {
        if let Some(reason) = &self.poisoned {
            return Err(BotError::PoisonedInstance(reason.clone()));
        }
        let BotAbi::SnakeSdkV2 {
            allocate,
            deallocate,
            decide,
            memory,
        } = &self.abi
        else {
            return Err(BotError::InvalidBotInput(
                "decide_state поддерживает только ABI v2",
            ));
        };

        let input = serialize_observation(state, self.limits.max_observation_bytes)?;
        let input_len = i32::try_from(input.len()).map_err(|_| BotError::ObservationTooLarge {
            maximum: self.limits.max_observation_bytes,
        })?;
        self.store
            .set_fuel(self.limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, self.limits.fuel_per_call))?;
        self.attempted_calls = self.attempted_calls.saturating_add(1);

        let pointer = match allocate.call(&mut self.store, input_len) {
            Ok(pointer) if pointer >= 0 => pointer,
            Ok(_) => {
                let error = BotError::InputBufferAllocationFailed;
                self.poisoned = Some(error.to_string());
                return Err(error);
            }
            Err(error) => {
                let error = map_runtime_error(error, self.limits.fuel_per_call);
                self.poisoned = Some(error.to_string());
                return Err(error);
            }
        };
        let Some(end) = usize::try_from(pointer)
            .ok()
            .and_then(|offset| offset.checked_add(input.len()))
        else {
            let error = BotError::InvalidInputBufferRange;
            self.poisoned = Some(error.to_string());
            return Err(error);
        };
        let start = pointer as usize;
        if end > memory.data_size(&self.store) {
            let error = BotError::InvalidInputBufferRange;
            self.poisoned = Some(error.to_string());
            return Err(error);
        }
        if let Err(error) = memory.write(&mut self.store, start, &input) {
            let error = BotError::RuntimeTrap(error.to_string());
            self.poisoned = Some(error.to_string());
            return Err(error);
        }

        let result = decide.call(&mut self.store, (pointer, input_len));
        let raw_direction = match result {
            Ok(direction) => direction,
            Err(error) => {
                let error = map_runtime_error(error, self.limits.fuel_per_call);
                self.poisoned = Some(error.to_string());
                return Err(error);
            }
        };
        if let Err(error) = deallocate.call(&mut self.store, (pointer, input_len)) {
            let error = map_runtime_error(error, self.limits.fuel_per_call);
            self.poisoned = Some(error.to_string());
            return Err(error);
        }
        let Some(direction) = direction_from_abi(raw_direction) else {
            let error = BotError::InvalidDirection(raw_direction);
            self.poisoned = Some(error.to_string());
            return Err(error);
        };
        self.successful_calls = self.successful_calls.saturating_add(1);
        Ok(BotDecision {
            direction,
            successful_calls: self.successful_calls,
        })
    }

    /// Число успешных вызовов решения, включая повторные тики.
    pub const fn successful_calls(&self) -> u64 {
        self.successful_calls
    }

    /// Число попыток выполнить решение, включая вызовы с trap или неверным ответом.
    pub const fn calls(&self) -> u64 {
        self.attempted_calls
    }

    /// Информация о последней ошибке, после которой экземпляр отключён.
    pub fn failure(&self) -> Option<&str> {
        self.poisoned.as_deref()
    }

    /// Версия ABI, проверенная при создании изолированного экземпляра.
    pub const fn abi_version(&self) -> i32 {
        self.abi_version
    }
}

fn classify_abi(module: &Module) -> Result<AbiKind, BotError> {
    let export = module
        .exports()
        .find(|export| export.name() == "decide")
        .ok_or(BotError::MissingExport("decide"))?;
    let ExternType::Func(function) = export.ty() else {
        return Err(BotError::InvalidFunctionSignature { name: "decide" });
    };
    if func_type_matches(&function, &[const { ValType::I32 }; 6], &[ValType::I32]) {
        Ok(AbiKind::LegacyV1)
    } else if func_type_matches(&function, &[ValType::I32, ValType::I32], &[ValType::I32]) {
        Ok(AbiKind::SnakeSdkV2)
    } else {
        Err(BotError::InvalidFunctionSignature { name: "decide" })
    }
}

fn validate_function(
    module: &Module,
    name: &'static str,
    expected_params: &[ValType],
    expected_results: &[ValType],
) -> Result<(), BotError> {
    let export = module
        .exports()
        .find(|export| export.name() == name)
        .ok_or(BotError::MissingExport(name))?;
    let ExternType::Func(function) = export.ty() else {
        return Err(BotError::InvalidFunctionSignature { name });
    };
    if !func_type_matches(&function, expected_params, expected_results) {
        return Err(BotError::InvalidFunctionSignature { name });
    }
    Ok(())
}

fn validate_memory(module: &Module, name: &'static str) -> Result<(), BotError> {
    let export = module
        .exports()
        .find(|export| export.name() == name)
        .ok_or(BotError::InvalidMemoryExport(name))?;
    if !matches!(export.ty(), ExternType::Memory(_)) {
        return Err(BotError::InvalidMemoryExport(name));
    }
    Ok(())
}

fn func_type_matches(
    function: &FuncType,
    expected_params: &[ValType],
    expected_results: &[ValType],
) -> bool {
    let params: Vec<_> = function.params().collect();
    let results: Vec<_> = function.results().collect();
    val_types_equal(&params, expected_params) && val_types_equal(&results, expected_results)
}

fn val_types_equal(actual: &[ValType], expected: &[ValType]) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| ValType::eq(actual, expected))
}

fn game_state_from_observation(observation: &BotObservation) -> GameState {
    GameState {
        board_width: observation.board_width,
        board_height: observation.board_height,
        own_snake: sdk_snake(&observation.own_snake),
        food: observation
            .food
            .iter()
            .map(|food| sdk_position(food.position))
            .collect(),
        obstacles: observation
            .obstacles
            .iter()
            .copied()
            .map(sdk_position)
            .collect(),
        enemies: observation.other_snakes.iter().map(sdk_snake).collect(),
        logical_step: observation.logical_step,
    }
}

fn sdk_snake(snake: &SnakeSnapshot) -> Snake {
    Snake {
        id: snake_sdk::SnakeId(snake.id.0),
        name: snake.name.clone(),
        head: sdk_position(snake.head),
        body: snake
            .segments
            .iter()
            .skip(1)
            .copied()
            .map(sdk_position)
            .collect(),
        direction: sdk_direction(snake.direction),
        score: snake.score,
        active: matches!(snake.status, SnakeStatus::Alive),
    }
}

const fn sdk_position(position: arena_core::Position) -> Position {
    Position::new(position.x, position.y)
}

const fn sdk_direction(direction: ArenaDirection) -> Direction {
    match direction {
        ArenaDirection::Up => Direction::Up,
        ArenaDirection::Right => Direction::Right,
        ArenaDirection::Down => Direction::Down,
        ArenaDirection::Left => Direction::Left,
    }
}

struct LimitedWriter {
    bytes: Vec<u8>,
    maximum: usize,
    exceeded: bool,
}

impl LimitedWriter {
    fn new(maximum: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(maximum.min(4096)),
            maximum,
            exceeded: false,
        }
    }
}

impl Write for LimitedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let Some(new_len) = self.bytes.len().checked_add(buffer.len()) else {
            self.exceeded = true;
            return Err(io::Error::other("serialized observation exceeds limit"));
        };
        if new_len > self.maximum {
            self.exceeded = true;
            return Err(io::Error::other("serialized observation exceeds limit"));
        }
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn serialize_observation(state: &GameState, maximum: usize) -> Result<Vec<u8>, BotError> {
    let mut writer = LimitedWriter::new(maximum);
    match serde_json::to_writer(&mut writer, state) {
        Ok(()) => Ok(writer.bytes),
        Err(_) if writer.exceeded => Err(BotError::ObservationTooLarge { maximum }),
        Err(error) => Err(BotError::ObservationSerialization(error)),
    }
}

fn map_runtime_error(error: wasmtime::Error, fuel_limit: u64) -> BotError {
    if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
        return BotError::ExecutionBudgetExceeded(fuel_limit);
    }
    let message = error.to_string();
    let lower = message.to_ascii_lowercase();
    if lower.contains("memory")
        && (lower.contains("limit")
            || lower.contains("grow")
            || lower.contains("size")
            || lower.contains("maximum"))
    {
        BotError::MemoryLimitExceeded(message)
    } else if lower.contains("table")
        && (lower.contains("limit")
            || lower.contains("grow")
            || lower.contains("size")
            || lower.contains("element")
            || lower.contains("maximum"))
    {
        BotError::TableLimitExceeded(message)
    } else {
        BotError::RuntimeTrap(message)
    }
}
