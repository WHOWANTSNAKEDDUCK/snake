#[unsafe(no_mangle)]
pub extern "C" fn abi_version() -> i32 { 1 }

#[unsafe(no_mangle)]
pub extern "C" fn decide(
    _head_x: i32,
    _head_y: i32,
    _food_x: i32,
    _food_y: i32,
    current_direction: i32,
    allowed_moves: i32,
) -> i32 {
    if allowed_moves & (1 << 1) != 0 { return 1; }
    if (0..4).contains(&current_direction)
        && allowed_moves & (1 << current_direction) != 0
    {
        return current_direction;
    }
    for direction in 0..4 {
        if allowed_moves & (1 << direction) != 0 { return direction; }
    }
    current_direction
}
