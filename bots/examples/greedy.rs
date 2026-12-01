#[unsafe(no_mangle)]
pub extern "C" fn abi_version() -> i32 { 1 }

#[unsafe(no_mangle)]
pub extern "C" fn decide(
    head_x: i32,
    head_y: i32,
    food_x: i32,
    food_y: i32,
    current_direction: i32,
    allowed_moves: i32,
) -> i32 {
    let preferred = if food_x == -1 && food_y == -1 {
        current_direction
    } else if food_x > head_x {
        1
    } else if food_x < head_x {
        3
    } else if food_y > head_y {
        2
    } else if food_y < head_y {
        0
    } else {
        current_direction
    };

    if (0..4).contains(&preferred) && allowed_moves & (1 << preferred) != 0 {
        return preferred;
    }
    for direction in 0..4 {
        if allowed_moves & (1 << direction) != 0 { return direction; }
    }
    current_direction
}
