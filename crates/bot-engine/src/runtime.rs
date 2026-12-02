use arena_core::BotObservation;
use wasmtime::{
    Config, Engine, ExternType, FuncType, Instance, Module, Store, StoreLimits, StoreLimitsBuilder,
    Trap, TypedFunc, ValType,
};

use crate::{ABI_VERSION, BotDecision, BotError, BotInput, BotLimits, abi::direction_from_abi};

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
}

/// Изолированный экземпляр одного алгоритма на всю жизнь змейки в одном матче.
pub struct WasmBot {
    store: Store<StoreData>,
    abi_version: i32,
    decide: TypedFunc<(i32, i32, i32, i32, i32, i32), i32>,
    limits: BotLimits,
    attempted_calls: u64,
    successful_calls: u64,
    poisoned: Option<String>,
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

    /// Проверяет байты модуля, его импорты и сигнатуры обязательных экспортов.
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
        validate_function(
            &module,
            "decide",
            &[const { ValType::I32 }; 6],
            &[ValType::I32],
        )?;
        Ok(CompiledBot {
            engine: self.engine.clone(),
            module,
            limits: self.limits.clone(),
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
        )
    }
}

impl WasmBot {
    fn instantiate(engine: Engine, module: Module, limits: BotLimits) -> Result<Self, BotError> {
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
        let abi_version = instance
            .get_typed_func::<(), i32>(&mut store, "abi_version")
            .map_err(|_| BotError::InvalidFunctionSignature {
                name: "abi_version",
            })?;
        let decide = instance
            .get_typed_func::<(i32, i32, i32, i32, i32, i32), i32>(&mut store, "decide")
            .map_err(|_| BotError::InvalidFunctionSignature { name: "decide" })?;

        store
            .set_fuel(limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        let found = abi_version
            .call(&mut store, ())
            .map_err(|error| map_runtime_error(error, limits.fuel_per_call))?;
        if found != ABI_VERSION {
            return Err(BotError::UnsupportedAbiVersion {
                found,
                expected: ABI_VERSION,
            });
        }

        Ok(Self {
            store,
            abi_version: found,
            decide,
            limits,
            attempted_calls: 0,
            successful_calls: 0,
            poisoned: None,
        })
    }

    /// Вызывает пользовательский алгоритм один раз с фиксированным fuel-бюджетом.
    pub fn decide(&mut self, input: BotInput) -> Result<BotDecision, BotError> {
        if let Some(reason) = &self.poisoned {
            return Err(BotError::PoisonedInstance(reason.clone()));
        }
        input.validate()?;
        self.store
            .set_fuel(self.limits.fuel_per_call)
            .map_err(|error| map_runtime_error(error, self.limits.fuel_per_call))?;
        self.attempted_calls = self.attempted_calls.saturating_add(1);
        let result = self.decide.call(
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

    /// Строит ABI-ввод из копии наблюдения и вызывает алгоритм.
    pub fn decide_observation(
        &mut self,
        observation: &BotObservation,
    ) -> Result<BotDecision, BotError> {
        self.decide(BotInput::from_observation(observation))
    }

    /// Число успешных вызовов решения, включая повторные тики.
    pub const fn successful_calls(&self) -> u64 {
        self.successful_calls
    }

    /// Число попыток вызвать экспорт `decide`, включая вызовы с trap или неверным ответом.
    pub const fn calls(&self) -> u64 {
        self.attempted_calls
    }

    /// Информация о последней ошибке, после которой экземпляр отключён.
    pub fn failure(&self) -> Option<&str> {
        self.poisoned.as_deref()
    }

    /// Возвращает версию ABI, проверенную при создании изолированного экземпляра.
    pub const fn abi_version(&self) -> i32 {
        self.abi_version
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
