// Сначала продолжаем движение. Если это небезопасно, пробуем повороты.
fn decide(state: &GameState) -> Direction {
    let choices = [
        state.direction,
        state.direction.turn_right(),
        state.direction.turn_left(),
        state.direction.opposite(),
    ];

    for direction in choices {
        if state.is_safe(direction) {
            return direction;
        }
    }

    state.direction
}
