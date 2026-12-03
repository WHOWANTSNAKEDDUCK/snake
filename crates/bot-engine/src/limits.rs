use std::time::Duration;

/// Централизованные ограничения локальной компиляции и исполнения одного бота.
#[derive(Clone, Debug)]
pub struct BotLimits {
    /// Предельный размер UTF-8 исходника.
    pub max_source_bytes: usize,
    /// Предельный размер собранного модуля WASM.
    pub max_wasm_bytes: usize,
    /// Предельный размер сериализованного наблюдения для ABI v2.
    pub max_observation_bytes: usize,
    /// Максимальный размер одной линейной памяти WASM.
    pub max_linear_memory_bytes: usize,
    /// Максимальное число элементов одной таблицы WASM.
    pub max_table_elements: usize,
    /// Максимальный бюджет fuel для одного вызова decide и инициализации.
    pub fuel_per_call: u64,
    /// Верхняя граница стека wasm-вызовов.
    pub max_wasm_stack_bytes: usize,
    /// Максимальное время локальной работы rustc.
    pub compilation_timeout: Duration,
    /// Максимальное число байтов stdout/stderr, сохраняемых для диагностики.
    pub max_compiler_output_bytes: usize,
}

impl Default for BotLimits {
    fn default() -> Self {
        Self {
            max_source_bytes: 64 * 1024,
            max_wasm_bytes: 2 * 1024 * 1024,
            max_observation_bytes: 256 * 1024,
            max_linear_memory_bytes: 16 * 1024 * 1024,
            max_table_elements: 1024,
            // Достаточно для ограниченного BFS небольшого учебного поля; бесконечные циклы
            // по-прежнему завершаются после конечного числа инструкций Wasmtime.
            fuel_per_call: 1_000_000,
            max_wasm_stack_bytes: 512 * 1024,
            compilation_timeout: Duration::from_secs(30),
            max_compiler_output_bytes: 1024 * 1024,
        }
    }
}

impl BotLimits {
    pub(crate) fn validate(&self) -> bool {
        self.max_source_bytes > 0
            && self.max_wasm_bytes > 0
            && self.max_observation_bytes > 0
            && self.max_linear_memory_bytes > 0
            && self.fuel_per_call > 0
            && self.max_wasm_stack_bytes > 0
            && !self.compilation_timeout.is_zero()
            && self.max_compiler_output_bytes > 0
    }
}
