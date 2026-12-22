//! Тело змейки, направление, очки, энергия и состояние участия в матче.

use std::collections::VecDeque;

use crate::{Direction, Position};

/// Уникальный в пределах матча номер участника.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnakeId(
    /// Числовая часть идентификатора, назначенная ареной.
    pub u32,
);

/// Причина гибели змейки на текущем или предыдущем шаге.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeathReason {
    /// Голова вышла за пределы поля.
    Wall {
        position: Position,
    },
    /// Голова пересекла неподвижное препятствие.
    Obstacle {
        position: Position,
    },
    /// Голова пересекла собственное тело.
    OwnBody {
        position: Position,
    },
    /// Голова пересекла тело участника `owner`.
    SnakeBody {
        position: Position,
        owner: SnakeId,
    },
    /// Головы столкнулись в одной клетке.
    HeadCollision {
        position: Position,
    },
    /// Две головы обменялись клетками за один шаг.
    HeadSwap {
        other: SnakeId,
    },
    /// Алгоритм не вернул допустимое решение или завершился с runtime-ошибкой.
    BotFailure,
    Starvation,
}

/// Текущий статус участника.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnakeStatus {
    /// Змейка участвует в дальнейших шагах.
    Alive,
    /// Змейка выбыла по указанной причине.
    Dead(DeathReason),
}

/// Проверяемая стартовая конфигурация змейки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnakeConfig {
    /// Имя алгоритма или участника; не должно быть пустым.
    pub name: String,
    /// Сегменты от головы к хвосту; соседние сегменты должны соприкасаться.
    pub segments: Vec<Position>,
    /// Направление первого логического шага.
    pub direction: Direction,
}

impl SnakeConfig {
    /// Создаёт прямую змейку заданной длины позади указанной головы.
    pub fn straight(
        name: impl Into<String>,
        head: Position,
        length: usize,
        direction: Direction,
    ) -> Option<Self> {
        if length == 0 {
            return None;
        }
        let mut segments = Vec::with_capacity(length);
        let mut position = head;
        segments.push(position);
        for _ in 1..length {
            position = position.stepped(direction.opposite())?;
            segments.push(position);
        }
        Some(Self {
            name: name.into(),
            segments,
            direction,
        })
    }
}

/// Состояние участника арены. Поля изменяются только игровым ядром.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snake {
    pub(crate) id: SnakeId,
    pub(crate) name: String,
    pub(crate) segments: VecDeque<Position>,
    pub(crate) direction: Direction,
    pub(crate) score: u32,
    pub(crate) food_eaten: u32,
    pub(crate) steps_alive: u64,
    pub(crate) status: SnakeStatus,
    pub(crate) energy: Option<u32>,
    pub(crate) initial_length: usize,
    pub(crate) max_length: usize,
    pub(crate) successful_steps: u64,
    pub(crate) deaths: u32,
    pub(crate) respawns: u32,
    pub(crate) respawn_at: Option<u64>,
    pub(crate) start: Position,
}

impl Snake {
    pub(crate) fn from_config(id: SnakeId, config: SnakeConfig) -> Self {
        let initial_length = config.segments.len();
        let start = config.segments[0];
        Self {
            id,
            name: config.name,
            segments: config.segments.into(),
            direction: config.direction,
            score: 0,
            food_eaten: 0,
            steps_alive: 0,
            status: SnakeStatus::Alive,
            energy: None,
            initial_length,
            max_length: initial_length,
            successful_steps: 0,
            deaths: 0,
            respawns: 0,
            respawn_at: None,
            start,
        }
    }

    /// Уникальный идентификатор участника.
    pub const fn id(&self) -> SnakeId {
        self.id
    }
    /// Имя участника или демонстрационного алгоритма.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Координаты сегментов от головы к хвосту.
    pub fn segments(&self) -> &VecDeque<Position> {
        &self.segments
    }
    /// Координата головы.
    pub fn head(&self) -> Position {
        self.segments[0]
    }
    /// Текущее направление движения.
    pub const fn direction(&self) -> Direction {
        self.direction
    }
    /// Длина змейки в клетках.
    pub fn len(&self) -> usize {
        self.segments.len()
    }
    /// Всегда ложно для корректно созданной змейки.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
    /// Набранные очки.
    pub const fn score(&self) -> u32 {
        self.score
    }
    /// Число поглощённых объектов еды.
    pub const fn food_eaten(&self) -> u32 {
        self.food_eaten
    }
    /// Число шагов, в которых змейка участвовала.
    pub const fn steps_alive(&self) -> u64 {
        self.steps_alive
    }
    /// Текущий статус и причина гибели.
    pub const fn status(&self) -> &SnakeStatus {
        &self.status
    }
    /// Возвращает причину гибели, если участник уже выбыл.
    pub fn death_reason(&self) -> Option<&DeathReason> {
        match &self.status {
            SnakeStatus::Alive => None,
            SnakeStatus::Dead(reason) => Some(reason),
        }
    }

    pub fn energy(&self) -> Option<u32> {
        self.energy
    }
    pub fn initial_length(&self) -> usize {
        self.initial_length
    }
    pub fn max_length(&self) -> usize {
        self.max_length
    }
    pub fn successful_steps(&self) -> u64 {
        self.successful_steps
    }
    pub fn deaths(&self) -> u32 {
        self.deaths
    }
    pub fn respawns(&self) -> u32 {
        self.respawns
    }
    pub fn awaiting_respawn(&self) -> bool {
        self.respawn_at.is_some()
    }

    pub(crate) fn die(&mut self, reason: DeathReason, respawn_at: Option<u64>) {
        self.deaths = self.deaths.saturating_add(1);
        self.respawn_at = respawn_at;
        self.status = SnakeStatus::Dead(reason);
    }

    pub(crate) fn move_to(&mut self, position: Position, direction: Direction, grow: bool) {
        self.direction = direction;
        self.segments.push_front(position);
        if !grow {
            self.segments.pop_back();
        }
        self.max_length = self.max_length.max(self.segments.len());
        self.successful_steps = self.successful_steps.saturating_add(1);
    }
}
