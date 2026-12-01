use super::{board::Board, direction::Direction, position::Position, snake::Snake};

/// Причина столкновения, передаваемая режимам и внешним подписчикам.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionKind {
    /// Голова вышла за границы поля.
    Wall,
    /// Голова попала в сегмент собственного тела.
    SelfCollision,
    /// Голова попала в статическое или режимное препятствие.
    Obstacle,
}

/// Данные обнаруженного столкновения.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionReport {
    /// Классификация столкновения.
    pub kind: CollisionKind,
    /// Клетка, в которой произошло столкновение.
    pub position: Position,
}

/// Проверяет столкновение с полем, телом и препятствиями.
/// Клетка хвоста свободна в этот шаг, если змейка не растёт.
pub fn detect_collision(
    target: Position,
    board: &Board,
    snake: &Snake,
    growing: bool,
) -> Option<CollisionReport> {
    if !board.contains(target) {
        return Some(CollisionReport { kind: CollisionKind::Wall, position: target });
    }
    if board.has_obstacle(target) {
        return Some(CollisionReport { kind: CollisionKind::Obstacle, position: target });
    }
    let tail = snake.tail();
    if snake.segments().iter().skip(1).any(|segment| {
        *segment == target && (growing || *segment != tail)
    }) {
        return Some(CollisionReport { kind: CollisionKind::SelfCollision, position: target });
    }
    None
}

/// Вычисляет следующую координату с учётом направления.
pub fn next_position(head: Position, direction: Direction) -> Option<Position> {
    head.stepped(direction)
}

