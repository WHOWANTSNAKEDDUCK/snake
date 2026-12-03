use std::collections::VecDeque;

// Для выживания достаточно найти небольшую область, вмещающую змею.
// Ограничение также удерживает стоимость алгоритма в пределах бюджета fuel.
const MAX_CHECKED_CELLS: usize = 8;

// Оцениваем размер связной свободной области после первого хода.
fn reachable_space(state: &GameState, start: Position) -> usize {
    let (width, height) = state.board_size();
    let Some(cell_count) = usize::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(height).ok().and_then(|height| width.checked_mul(height)))
    else {
        return 0;
    };
    let Some(start_index) = cell_index(start, width, height, cell_count) else {
        return 0;
    };

    let mut visited = vec![false; cell_count];
    let mut queue = VecDeque::new();
    visited[start_index] = true;
    let mut reached_count = 1;
    queue.push_back(start);

    while let Some(position) = queue.pop_front() {
        if reached_count >= MAX_CHECKED_CELLS {
            break;
        }
        for neighbor in position.neighbors() {
            let Some(index) = cell_index(neighbor, width, height, cell_count) else {
                continue;
            };
            if visited[index] {
                continue;
            }
            if matches!(state.get_cell(neighbor), Some(Cell::Empty | Cell::Food)) {
                visited[index] = true;
                reached_count += 1;
                queue.push_back(neighbor);
                if reached_count >= MAX_CHECKED_CELLS {
                    break;
                }
            }
        }
    }

    reached_count
}

fn cell_index(position: Position, width: u16, height: u16, cell_count: usize) -> Option<usize> {
    let x = usize::try_from(position.x).ok()?;
    let y = usize::try_from(position.y).ok()?;
    if x >= usize::from(width) || y >= usize::from(height) {
        return None;
    }
    let index = y.checked_mul(usize::from(width))?.checked_add(x)?;
    (index < cell_count).then_some(index)
}

fn decide(state: &GameState) -> Direction {
    let mut best = None;
    for direction in Direction::all() {
        if !state.is_safe(direction) {
            continue;
        }
        let Some(next) = state.head.stepped(direction) else {
            continue;
        };
        let space = reachable_space(state, next);
        if best.is_none_or(|(_, best_space)| space > best_space) {
            best = Some((direction, space));
        }
    }

    best.map(|(direction, _)| direction)
        .unwrap_or(state.direction)
}
