// Перебираем массив направлений и возвращаем первый безопасный ход.
fn decide(state: &GameState) -> Direction {
    let directions = Direction::all();
    for direction in directions {
        if state.is_safe(direction) {
            return direction;
        }
    }

    state.direction
}
