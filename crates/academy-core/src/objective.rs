use serde::{Deserialize, Serialize};

use crate::ScenarioPosition;

/// Типизированное, проверяемое условие прохождения урока.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CriterionRule {
    /// Продвинуть симуляцию как минимум на указанное число тиков.
    SurviveSteps { minimum: u64 },
    /// Съесть не меньше заданного числа объектов еды.
    FoodEaten { minimum: u32 },
    /// Набрать указанный счёт.
    ScoreAtLeast { minimum: u32 },
    /// Вырасти до указанной длины.
    LengthAtLeast { minimum: usize },
    /// Достичь клетки поля.
    ReachCell { position: ScenarioPosition },
    /// Не погибнуть за время выполнения сценария.
    StayAlive,
    /// Исполнение не вызвало runtime-ошибку или дисквалификацию.
    ValidExecution,
    /// Победить участников данного сценария.
    WinMatch,
}

/// Подпись результата, связывающая критерий с одним сценарием.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionSpec {
    /// Стабильный ID внутри урока.
    pub id: String,
    /// Пояснение, показываемое ученику.
    pub description: String,
    /// Сценарий, на котором измеряется критерий.
    pub scenario_id: String,
    /// Типизированное условие.
    pub rule: CriterionRule,
}
