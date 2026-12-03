// Берём ближайшую еду и выбираем безопасный шаг по одной оси за раз.
fn decide(state: &GameState) -> Direction {
    let Some(food) = state.nearest_food() else {
        return state.direction;
    };

    let head = state.head;
    let preferred = if food.x > head.x {
        Direction::Right
    } else if food.x < head.x {
        Direction::Left
    } else if food.y > head.y {
        Direction::Down
    } else {
        Direction::Up
    };

    if state.is_safe(preferred) {
        preferred
    } else {
        state
            .safe_directions()
            .into_iter()
            .next()
            .unwrap_or(state.direction)
    }
}
