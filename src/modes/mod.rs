//! Контракты правил игровых режимов. По умолчанию используется классическая змейка.

use std::time::Duration;

use crate::core::{
    collision::detect_collision, Board, CollisionKind, CollisionReport, Food, FoodKind,
    GameStats, Position, Snake,
};

/// Результат проверки границы поля режимом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryResolution {
    /// Разрешить шаг по переданной координате (в том числе после телепортации).
    MoveTo(Position),
    /// Завершить обработку шага столкновением со стеной.
    Collision,
}

/// Реакция режима на обнаруженное столкновение.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionResponse {
    /// Перевести сессию в `GameOver`.
    EndGame,
    /// Оставить сессию активной; столкнувшийся шаг не перемещает змею.
    KeepPlaying,
}

/// Изменяемые правила режима; все методы по умолчанию задают классическую игру.
pub trait GameRules {
    /// Сбрасывает динамическое состояние режима при перезапуске сессии.
    fn reset(&mut self) {}

    /// Можно переопределить для телепортации через границу поля.
    fn resolve_boundary(&self, target: Position, board: &Board) -> BoundaryResolution {
        if board.contains(target) { BoundaryResolution::MoveTo(target) }
        else { BoundaryResolution::Collision }
    }

    /// Определяет последствие столкновения.
    fn collision_response(&self, _kind: CollisionKind) -> CollisionResponse {
        CollisionResponse::EndGame
    }

    /// Переопределяется для иных правил столкновений или динамических опасностей.
    fn collision_at(
        &self,
        target: Position,
        board: &Board,
        snake: &Snake,
        growing: bool,
    ) -> Option<CollisionReport> {
        detect_collision(target, board, snake, growing).or_else(|| {
            self.additional_obstacles(board)
                .contains(&target)
                .then_some(CollisionReport { kind: CollisionKind::Obstacle, position: target })
        })
    }

    /// Дополнительные препятствия режима, включаемые в снимок для renderer.
    fn additional_obstacles(&self, _board: &Board) -> Vec<Position> { Vec::new() }

    /// Тип новой еды; участник режима может расширить `FoodKind` согласованно с ядром.
    fn food_kind(&self, _food_count: u32) -> FoodKind { FoodKind::Normal }

    /// Возвращает начисляемые за еду очки.
    fn score_for_food(&self, _food: &Food, configured_points: u32) -> u32 {
        configured_points
    }

    /// Позволяет менять интервал движения во время сессии.
    fn movement_interval(&self, base_interval: Duration, _stats: &GameStats) -> Duration {
        base_interval
    }

    /// Дополнительное условие победы режима.
    fn additional_victory(&self, _board: &Board, _snake: &Snake, _stats: &GameStats) -> bool {
        false
    }

    /// Дополнительное условие поражения, не связанное с обычным столкновением.
    fn additional_game_over(&self, _board: &Board, _snake: &Snake, _stats: &GameStats) -> bool {
        false
    }

}

/// Неизменённые классические правила.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClassicRules;

impl GameRules for ClassicRules {}

