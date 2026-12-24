use arena_core::{
    Arena, ArenaConfig, ArenaSnapshot, BotAction, CellState, DeathReason, Direction, Food,
    FoodKind, MatchState, Position, RelativeObservation, SnakeConfig, SnakeId, SnakeSnapshot,
    SnakeStatus, DEFAULT_VISION_SIZE,
};

fn pos(x: i32, y: i32) -> Position {
    Position::new(x, y)
}
fn snake(id: u32, direction: Direction, segments: Vec<Position>) -> SnakeSnapshot {
    SnakeSnapshot {
        id: SnakeId(id),
        name: format!("bot{id}"),
        head: segments[0],
        direction,
        length: segments.len(),
        segments,
        score: 0,
        food_eaten: 0,
        steps_alive: 0,
        status: SnakeStatus::Alive,
    }
}
fn field(snakes: Vec<SnakeSnapshot>) -> ArenaSnapshot {
    ArenaSnapshot {
        board_width: 32,
        board_height: 32,
        survivors: snakes.len(),
        snakes,
        food: vec![],
        obstacles: vec![],
        logical_step: 0,
        state: MatchState::Running,
        result: None,
        interpolation_alpha: 0.0,
    }
}
fn food(p: Position) -> Food {
    Food {
        position: p,
        kind: FoodKind::Normal,
    }
}
fn view(s: &ArenaSnapshot, id: u32, size: u16) -> RelativeObservation {
    RelativeObservation::from_snapshot(s, SnakeId(id), size, false).unwrap()
}

#[test]
fn forward_and_right_rotate_for_all_headings() {
    // World positions for one cell forward and one cell to the right, by compass heading.
    for (heading, forward, right) in [
        (Direction::Up, pos(10, 9), pos(11, 10)),
        (Direction::Right, pos(11, 10), pos(10, 11)),
        (Direction::Down, pos(10, 11), pos(9, 10)),
        (Direction::Left, pos(9, 10), pos(10, 9)),
    ] {
        let mut s = field(vec![snake(1, heading, vec![pos(10, 10)])]);
        s.food = vec![food(forward)];
        s.obstacles = vec![right];
        let v = view(&s, 1, 3);
        assert_eq!(v.food, [pos(0, 1)]);
        assert_eq!(v.cell_at(pos(0, 1)), Some(CellState::Food));
        assert_eq!(v.cells[2][1], CellState::Food);
        assert_eq!(v.cell_at(pos(1, 0)), Some(CellState::Obstacle));
        assert_eq!(v.cell_at(pos(0, 0)), Some(CellState::OwnHead));
    }
}

#[test]
fn square_clips_all_entities_and_never_uses_hidden_head_as_a_fragment() {
    let own = snake(
        1,
        Direction::Up,
        vec![pos(5, 5), pos(5, 6), pos(5, 7), pos(5, 8)],
    );
    let cross = snake(
        2,
        Direction::Left,
        vec![pos(8, 4), pos(7, 4), pos(6, 4), pos(6, 3), pos(6, 2)],
    );
    let hidden = snake(3, Direction::Up, vec![pos(20, 20)]);
    let mut s = field(vec![own, cross, hidden]);
    s.food = vec![food(pos(3, 3)), food(pos(7, 7)), food(pos(8, 7))];
    let v = view(&s, 1, 5);
    assert_eq!(v.food, [pos(2, -2), pos(-2, 2)]);
    assert_eq!(v.own_body, [pos(0, -2), pos(0, -1)]);
    assert_eq!(v.opponents.len(), 1);
    let enemy = &v.opponents[0];
    assert_eq!(enemy.id, SnakeId(2));
    assert_eq!(enemy.head, None);
    assert_eq!(enemy.body, [pos(1, 1), pos(2, 1), pos(1, 2)]);
    assert_eq!(
        v.cell_at(pos(2, 1)),
        Some(CellState::OtherSnakeBody(SnakeId(2)))
    );
    // Moving hidden pieces or changing invisible metadata must leave the entire view identical.
    s.snakes[1].segments.push(pos(7, 2));
    s.snakes[1].length += 1;
    s.snakes[2].name = "hidden name".into();
    s.food.push(food(pos(10, 15)));
    s.obstacles.push(pos(10, 7));
    assert_eq!(v, view(&s, 1, 5));
}

#[test]
fn retains_territory_but_drops_removed_snakes() {
    let mut dead = snake(2, Direction::Left, vec![pos(4, 4), pos(5, 4)]);
    dead.status = SnakeStatus::Dead(DeathReason::Starvation);
    let s = field(vec![snake(1, Direction::Up, vec![pos(4, 5)]), dead]);
    assert!(view(&s, 1, 3).opponents.is_empty());
    let v = RelativeObservation::from_snapshot(&s, SnakeId(1), 3, true).unwrap();
    assert_eq!(v.opponents[0].head, None);
    assert_eq!(v.opponents[0].body, [pos(0, 1), pos(1, 1)]);
    assert_eq!(
        v.cell_at(pos(0, 1)),
        Some(CellState::OtherSnakeBody(SnakeId(2)))
    );
    assert_eq!(
        v.cell_at(pos(1, 1)),
        Some(CellState::OtherSnakeBody(SnakeId(2)))
    );
    assert!(RelativeObservation::from_snapshot(&s, SnakeId(2), 3, true).is_none());
    // A snapshot may still hold a stale head coordinate with no occupied segments.
    let mut empty = s.clone();
    empty.snakes[1].segments.clear();
    let v = RelativeObservation::from_snapshot(&empty, SnakeId(1), 3, true).unwrap();
    assert!(v.opponents.is_empty());
    assert_eq!(v.cell_at(pos(0, 1)), Some(CellState::Empty));
}

#[test]
fn boundary_is_known_only_within_view_and_invalid_config_is_rejected() {
    let s = field(vec![snake(1, Direction::Left, vec![pos(0, 0)])]);
    assert_eq!(DEFAULT_VISION_SIZE, 11);
    for size in [3, 5, 11, 39, 41] {
        let v = view(&s, 1, size);
        assert_eq!(v.cells.len(), usize::from(size));
        assert!(v.cells.iter().all(|row| row.len() == usize::from(size)));
        assert_eq!(v.cell_at(pos(1, 0)), Some(CellState::OutOfBounds));
        assert_eq!(v.cell_at(pos(0, 1)), Some(CellState::OutOfBounds));
        assert_eq!(v.cell_at(pos(-1, -1)), Some(CellState::Empty));
        assert_eq!(v.cell_at(pos(0, i32::from(size) / 2 + 1)), None);
        assert_eq!(v.cell_at(pos(i32::MAX, i32::MIN)), None);
    }
    for size in [0, 1, 2, 4, 40, 42, 43, u16::MAX] {
        assert!(RelativeObservation::from_snapshot(&s, SnakeId(1), size, false).is_none());
    }
    assert!(RelativeObservation::from_snapshot(&s, SnakeId(99), 11, false).is_none());
}

#[test]
fn same_pre_step_snapshot_for_both_and_auto_forward_even_for_length_one() {
    let config = ArenaConfig {
        auto_spawn_food: false,
        food_count: 0,
        starting_snakes: vec![
            SnakeConfig::straight("a", pos(4, 4), 1, Direction::Right).unwrap(),
            SnakeConfig::straight("b", pos(6, 4), 1, Direction::Up).unwrap(),
        ],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config, 1).unwrap();
    arena.start().unwrap();
    let before = arena.snapshot();
    assert_eq!(view(&before, 1, 5).opponents[0].head, Some(pos(0, 2)));
    assert_eq!(view(&before, 2, 5).opponents[0].head, Some(pos(-2, 0)));
    arena
        .step(&[BotAction {
            snake_id: SnakeId(1),
            direction: Direction::Left,
        }])
        .unwrap();
    let after = arena.snapshot();
    assert_eq!(after.snakes[0].head, pos(5, 4)); // ignored reverse, not a skipped tick
    assert_eq!(after.snakes[1].head, pos(6, 3)); // absent program defaults forward
    assert_eq!(view(&before, 1, 5).opponents[0].head, Some(pos(0, 2)));
}

#[test]
fn visible_fragments_and_matrix_are_identical_under_rotation_and_translation() {
    // All four observers see the same geometry from four distinct world positions.
    // Transform via an independent explicit rotation table rather than core Direction helpers.
    for (heading, center) in [
        (Direction::Up, pos(10, 12)),
        (Direction::Right, pos(18, 11)),
        (Direction::Down, pos(14, 20)),
        (Direction::Left, pos(21, 21)),
    ] {
        let world = |p: Position| {
            let (dx, dy) = match heading {
                Direction::Up => (p.x, -p.y),
                Direction::Right => (p.y, p.x),
                Direction::Down => (-p.x, p.y),
                Direction::Left => (-p.y, -p.x),
            };
            pos(center.x + dx, center.y + dy)
        };
        let segments =
            |local: &[(i32, i32)]| local.iter().map(|&(x, y)| world(pos(x, y))).collect();
        let own = snake(1, heading, segments(&[(0, 0), (0, -1), (0, -2), (0, -3)]));
        // Visible head, visible and hidden body.
        let a = snake(
            2,
            Direction::Up,
            segments(&[(2, 1), (2, 0), (2, -1), (3, -1), (4, -1)]),
        );
        // Entire visible part belongs to one enemy despite a hidden head.
        let b = snake(
            3,
            Direction::Left,
            segments(&[(3, 2), (2, 2), (1, 2), (1, 3), (0, 3)]),
        );
        let hidden = snake(5, Direction::Down, segments(&[(3, 4), (4, 4)]));
        let mut dead = snake(4, Direction::Down, segments(&[(-2, -1), (-2, -2)]));
        dead.status = SnakeStatus::Dead(DeathReason::BotFailure);
        let mut s = field(vec![own, a, hidden, b, dead]);
        s.food = vec![
            food(world(pos(-2, 2))),
            food(world(pos(1, -1))),
            food(world(pos(3, 3))),
        ];
        s.obstacles = vec![world(pos(-1, 1)), world(pos(-3, 0))];
        let v = view(&s, 1, 5);
        assert_eq!(v.direction, heading);
        assert_eq!(v.food, [pos(1, -1), pos(-2, 2)]);
        assert_eq!(v.own_body, [pos(0, -2), pos(0, -1)]);
        assert_eq!(v.opponents.len(), 2);
        assert_eq!(v.opponents[0].id, SnakeId(2));
        assert_eq!(v.opponents[0].head, Some(pos(2, 1)));
        assert_eq!(v.opponents[0].body, [pos(2, -1), pos(2, 0)]);
        assert_eq!(v.opponents[1].id, SnakeId(3));
        assert_eq!(v.opponents[1].head, None);
        assert_eq!(v.opponents[1].body, [pos(1, 2), pos(2, 2)]);
        let e = CellState::Empty;
        let f = CellState::Food;
        let o = CellState::OwnBody;
        let b = CellState::OtherSnakeBody(SnakeId(2));
        let c = CellState::OtherSnakeBody(SnakeId(3));
        let h = CellState::OtherSnakeHead(SnakeId(2));
        assert_eq!(
            v.cells,
            [
                [e, e, o, e, e],
                [e, e, o, f, b],
                [e, e, CellState::OwnHead, e, b],
                [e, CellState::Obstacle, e, e, h],
                [f, e, e, c, c],
            ]
        );
        assert_eq!(v.cell_at(pos(3, 3)), None);
        // Increasing global dimensions or changing hidden statistics/IDs must not
        // change what the program can see within this entirely on-board window.
        s.board_width += 5;
        s.board_height += 7;
        s.logical_step += 1000;
        s.snakes[1].name = "private name".into();
        s.snakes[1].score += 100;
        s.snakes[1].steps_alive += 200;
        s.snakes[1].food_eaten += 8;
        s.snakes[1].segments.push(world(pos(5, -1)));
        s.snakes[1].length += 1;
        s.snakes[2].id = SnakeId(1234);
        assert_eq!(v, view(&s, 1, 5));
    }
}

#[test]
fn real_turn_rebuilds_local_coordinates_from_the_next_immutable_snapshot() {
    let config = ArenaConfig {
        auto_spawn_food: false,
        food_count: 0,
        starting_snakes: vec![
            SnakeConfig::straight("turner", pos(5, 5), 2, Direction::Right).unwrap(),
        ],
        initial_food: vec![pos(6, 4)],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config, 7).unwrap();
    arena.start().unwrap();
    let before = arena.snapshot();
    let previous = view(&before, 1, 5);
    assert_eq!(previous.food, [pos(-1, 1)]);
    assert_eq!(previous.own_body, [pos(0, -1)]);
    arena
        .step(&[BotAction {
            snake_id: SnakeId(1),
            direction: Direction::Up,
        }])
        .unwrap();
    let turned = arena.snapshot();
    let next = view(&turned, 1, 5);
    assert_eq!(next.direction, Direction::Up);
    assert_eq!(next.food, [pos(1, 0)]);
    assert_eq!(next.own_body, [pos(0, -1)]);
    assert_eq!(next.cell_at(pos(-1, 1)), Some(CellState::Empty));
    arena
        .step(&[BotAction {
            snake_id: SnakeId(1),
            direction: Direction::Right,
        }])
        .unwrap();
    let grown = view(&arena.snapshot(), 1, 5);
    assert_eq!(grown.direction, Direction::Right);
    assert!(grown.food.is_empty());
    assert_eq!(grown.own_body, [pos(0, -1), pos(1, -1)]);
    // Source snapshots and previously constructed local views are immutable.
    assert_eq!(previous, view(&before, 1, 5));
    assert_eq!(next, view(&turned, 1, 5));
}

#[test]
fn real_wall_step_changes_boundary_and_eliminated_observer_has_no_view() {
    let config = ArenaConfig {
        width: 8,
        height: 8,
        auto_spawn_food: false,
        food_count: 0,
        starting_snakes: vec![SnakeConfig::straight("edge", pos(1, 2), 2, Direction::Left).unwrap()],
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new(config, 13).unwrap();
    arena.start().unwrap();
    let before = arena.snapshot();
    assert_eq!(
        view(&before, 1, 3).cell_at(pos(0, 1)),
        Some(CellState::Empty)
    );
    arena.step(&[]).unwrap();
    let edge = arena.snapshot();
    let v = view(&edge, 1, 3);
    assert_eq!(v.cell_at(pos(0, 1)), Some(CellState::OutOfBounds));
    assert_eq!(v.cell_at(pos(-1, 1)), Some(CellState::OutOfBounds));
    assert_eq!(v.cell_at(pos(0, 2)), None);
    arena.step(&[]).unwrap();
    let after = arena.snapshot();
    assert_eq!(after.survivors, 0);
    assert!(RelativeObservation::from_snapshot(&after, SnakeId(1), 3, false).is_none());
    assert_eq!(v, view(&edge, 1, 3));
}
