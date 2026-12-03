use snake_sdk::prelude::*;

fn snake(id: u32, name: &str, head: Position, direction: Direction) -> Snake {
    Snake {
        id: SnakeId(id),
        name: name.to_owned(),
        head,
        body: Vec::new(),
        direction,
        score: 0,
        active: true,
    }
}

fn state() -> GameState {
    GameState {
        board_width: 7,
        board_height: 7,
        own_snake: Snake {
            id: SnakeId(1),
            name: "Learner".to_owned(),
            head: Position::new(2, 2),
            body: vec![
                Position::new(2, 1),
                Position::new(1, 1),
                Position::new(1, 2),
            ],
            direction: Direction::Down,
            score: 7,
            active: true,
        },
        food: vec![Position::new(3, 2), Position::new(2, 3)],
        obstacles: vec![Position::new(4, 4)],
        enemies: vec![snake(2, "Rival", Position::new(5, 5), Direction::Left)],
        logical_step: 12,
    }
}

#[test]
fn position_arithmetic_handles_neighbors_and_integer_boundaries() {
    let position = Position::new(3, 4);
    assert_eq!(position.offset(2, -1), Some(Position::new(5, 3)));
    assert_eq!(position.manhattan_distance(Position::new(0, 0)), 7);
    assert_eq!(
        position.neighbors().collect::<Vec<_>>(),
        vec![
            Position::new(3, 3),
            Position::new(4, 4),
            Position::new(3, 5),
            Position::new(2, 4),
        ]
    );
    assert_eq!(Position::new(i32::MAX, 0).offset(1, 0), None);
    assert_eq!(
        Position::new(i32::MIN, i32::MIN).manhattan_distance(Position::new(i32::MAX, i32::MAX)),
        u64::from(u32::MAX) * 2
    );
}

#[test]
fn directions_have_explicit_turn_and_delta_rules() {
    assert_eq!(
        Direction::all(),
        [
            Direction::Up,
            Direction::Right,
            Direction::Down,
            Direction::Left,
        ]
    );
    assert_eq!(Direction::Up.turn_left(), Direction::Left);
    assert_eq!(Direction::Up.turn_right(), Direction::Right);
    assert_eq!(Direction::Left.opposite(), Direction::Right);
    assert_eq!(Direction::Down.delta(), (0, 1));
    assert_eq!(snake_sdk::__private::direction_to_abi(Direction::Left), 3);
}

#[test]
fn state_returns_own_snake_enemies_food_and_deterministic_nearest_food() {
    let game = state();
    assert_eq!(game.snake_id(), SnakeId(1));
    assert_eq!(game.own_snake().name, "Learner");
    assert_eq!(game.head, Position::new(2, 2));
    assert_eq!(game.direction, Direction::Down);
    assert_eq!(game.score(), 7);
    assert_eq!(game.enemies().len(), 1);
    assert_eq!(game.enemies()[0].id, SnakeId(2));
    assert_eq!(game.nearest_food(), Some(Position::new(2, 3)));
    assert_eq!(game.logical_step, 12);
}

#[test]
fn cell_queries_are_typed_and_out_of_bounds_is_none() {
    let game = state();
    assert_eq!(
        game.get_cell(Position::new(2, 2)),
        Some(Cell::SnakeHead(SnakeId(1)))
    );
    assert_eq!(
        game.get_cell(Position::new(2, 1)),
        Some(Cell::SnakeBody(SnakeId(1)))
    );
    assert_eq!(
        game.get_cell(Position::new(5, 5)),
        Some(Cell::SnakeHead(SnakeId(2)))
    );
    assert_eq!(game.get_cell(Position::new(4, 4)), Some(Cell::Obstacle));
    assert_eq!(game.get_cell(Position::new(3, 2)), Some(Cell::Food));
    assert_eq!(game.get_cell(Position::new(0, 1)), Some(Cell::Empty));
    assert_eq!(game.get_cell(Position::new(-1, 0)), None);
    assert!(game.is_occupied(Position::new(-1, 0)));
}

#[test]
fn legal_moves_exclude_reverse_and_safe_moves_allow_a_vacating_own_tail() {
    let game = state();
    assert_eq!(
        game.legal_directions(),
        vec![Direction::Right, Direction::Down, Direction::Left,]
    );
    assert!(!game.is_safe(Direction::Up));
    assert!(game.is_safe(Direction::Left));
    assert!(game.is_safe(Direction::Right));

    let mut blocked = game.clone();
    blocked
        .food
        .retain(|position| *position != Position::new(3, 2));
    blocked.obstacles.push(Position::new(3, 2));
    assert!(!blocked.is_safe(Direction::Right));

    let mut growing_into_tail = game.clone();
    growing_into_tail.food.push(Position::new(1, 2));
    assert!(!growing_into_tail.is_safe(Direction::Left));
}

#[test]
fn legal_directions_allow_reverse_for_a_single_segment_snake() {
    let mut game = state();
    game.own_snake.body.clear();
    assert_eq!(game.legal_directions(), Direction::all());
}

#[test]
fn an_observation_without_food_returns_none() {
    let mut game = state();
    game.food.clear();
    assert_eq!(game.nearest_food(), None);
}

#[test]
fn game_state_json_round_trip_preserves_multiple_snakes_food_and_obstacles() {
    let game = state();
    let bytes = serde_json::to_vec(&game).unwrap();
    let decoded = snake_sdk::__private::decode_state(&bytes).unwrap();
    assert_eq!(decoded, game);
}
