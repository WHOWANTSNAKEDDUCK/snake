use std::alloc::Layout;

use crate::{Direction, GameState};

/// Декодирует состояние из JSON ABI v2.
pub fn decode_state(bytes: &[u8]) -> Result<GameState, serde_json::Error> {
    serde_json::from_slice(bytes)
}

/// Код направления ABI v2, отделённый от представления Rust enum.
pub const fn direction_to_abi(direction: Direction) -> i32 {
    match direction {
        Direction::Up => 0,
        Direction::Right => 1,
        Direction::Down => 2,
        Direction::Left => 3,
    }
}

/// Выделяет точный буфер под байты, которые запишет хост.
/// Возвращает отрицательное значение при ошибке выделения или неподдерживаемой длине.
pub fn allocate_input_buffer(length: i32) -> i32 {
    let Ok(length) = usize::try_from(length) else {
        return -1;
    };
    if length == 0 {
        return -1;
    }
    let Ok(layout) = Layout::array::<u8>(length) else {
        return -1;
    };
    // SAFETY: layout рассчитан по проверенному ненулевому размеру; хост запишет не более
    // length байт и передаст те же ptr/length функции освобождения.
    let pointer = unsafe { std::alloc::alloc(layout) };
    if pointer.is_null() {
        return -1;
    }
    let Ok(address) = i32::try_from(pointer as usize) else {
        // SAFETY: pointer был выделен выше с тем же layout и ещё не передан хосту.
        unsafe { std::alloc::dealloc(pointer, layout) };
        return -1;
    };
    address
}

/// Освобождает точный буфер, ранее возвращённый `allocate_input_buffer`.
pub fn release_input_buffer(pointer: i32, length: i32) {
    let (Ok(pointer), Ok(length)) = (usize::try_from(pointer), usize::try_from(length)) else {
        return;
    };
    let Ok(layout) = Layout::array::<u8>(length) else {
        return;
    };
    if length == 0 || pointer == 0 {
        return;
    }
    // SAFETY: ABI-хост вызывает функцию только с парой значений из успешного alloc.
    unsafe { std::alloc::dealloc(pointer as *mut u8, layout) };
}

/// Декодирует состояние по указателю, выделенному ABI `alloc`.
///
/// # Safety
/// `pointer..pointer + length` должен обозначать читаемый диапазон линейной памяти текущего
/// WASM-экземпляра на протяжении вызова. Хост SDK проверяет это до записи и передачи аргументов.
pub unsafe fn decode_state_from_ptr(pointer: i32, length: i32) -> Option<GameState> {
    let (Ok(pointer), Ok(length)) = (usize::try_from(pointer), usize::try_from(length)) else {
        return None;
    };
    if length == 0 {
        return None;
    }
    // SAFETY: условия документированного ABI-контракта проверяются хостом до decide.
    // SAFETY: указатель и диапазон валидны по условиям этой функции.
    let bytes = unsafe { std::slice::from_raw_parts(pointer as *const u8, length) };
    decode_state(bytes).ok()
}
