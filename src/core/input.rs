use super::direction::Direction;

/// Команды ядра, не привязанные к физическим клавишам или устройству ввода.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputCommand {
    /// Начать игру из состояния `Ready`.
    Start,
    /// Переключить между состояниями `Running` и `Paused`.
    TogglePause,
    /// Приостановить активную игру.
    Pause,
    /// Возобновить приостановленную игру.
    Resume,
    /// Сбросить сессию и вернуться к ожиданию.
    Restart,
    /// Запросить поворот змейки в заданном направлении.
    ChangeDirection(Direction),
}

