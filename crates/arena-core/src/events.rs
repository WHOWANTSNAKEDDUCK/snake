//! События симуляции и итоговый результат матча.

use crate::{DeathReason, Direction, Food, Position, SnakeId};

/// Типизированное событие симуляции для клиента, сервера и инструментов.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameEvent {
    /// Матч переведён в состояние `Running`.
    MatchStarted,
    /// Матч приостановлен.
    MatchPaused,
    /// Матч продолжен.
    MatchResumed,
    /// Живая змейка переместилась на одну клетку.
    SnakeMoved {
        snake_id: SnakeId,
        from: Position,
        to: Position,
        direction: Direction,
    },
    /// Живая змейка поглотила еду и получила очки.
    FoodEaten {
        snake_id: SnakeId,
        food: Food,
        points: u32,
        total_score: u32,
    },
    /// На арене появилась еда.
    FoodSpawned(Food),
    /// Участник выбыл.
    SnakeDied {
        snake_id: SnakeId,
        reason: DeathReason,
    },
    /// Все действия очередного тика разрешены.
    StepCompleted { step: u64 },
    /// Матч завершился и зафиксирован результат.
    MatchFinished { result: MatchResult },
}

/// Почему завершился матч.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchEndReason {
    /// В соревновании выжил один участник.
    OneSurvivor,
    /// На арене не осталось выживших.
    AllEliminated,
    /// Достигнут лимит логических шагов.
    StepLimit,
    /// Выполнено учебное условие.
    ObjectiveCompleted,
    /// Матч остановлен через публичный API.
    Manual,
}

/// Результат завершённого матча. `winner == None` обозначает ничью или отсутствие выживших.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchResult {
    /// Причина завершения матча.
    pub reason: MatchEndReason,
    /// Единственный победитель или `None` при ничьей/отсутствии выживших.
    pub winner: Option<SnakeId>,
    /// Итоговые строки в порядке `SnakeId`.
    pub final_standings: Vec<Standing>,
}

/// Итоговая строка участника, отсортированная по идентификатору.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// Идентификатор участника.
    pub snake_id: SnakeId,
    /// Имя участника.
    pub name: String,
    /// Итоговые очки.
    pub score: u32,
    /// Итоговая длина.
    pub length: usize,
    /// Остался ли участник жив к концу матча.
    pub alive: bool,
}
