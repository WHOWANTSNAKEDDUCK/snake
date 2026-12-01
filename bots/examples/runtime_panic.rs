#[unsafe(no_mangle)]
pub extern "C" fn abi_version() -> i32 { 1 }

#[unsafe(no_mangle)]
pub extern "C" fn decide(
    _head_x: i32,
    _head_y: i32,
    _food_x: i32,
    _food_y: i32,
    _current_direction: i32,
    _allowed_moves: i32,
) -> i32 {
    panic!("runtime trap demonstration");
}
