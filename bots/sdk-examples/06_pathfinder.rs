use std::collections::VecDeque;

// Ищем кратчайший путь до еды. Порядок обхода направлений задаёт стабильный
// выбор, если несколько маршрутов имеют одинаковую длину.
const MAX_EXPLORED_CELLS: usize = 64;

fn cell_index(position: Position, width: u16, height: u16) -> Option<usize> {
    let x = usize::try_from(position.x).ok()?;
    let y = usize::try_from(position.y).ok()?;
    if x >= usize::from(width) || y >= usize::from(height) {
        return None;
    }
    y.checked_mul(usize::from(width))?.checked_add(x)
}

fn decide(state: &GameState) -> Direction {
    let (width, height) = state.board_size();
    let Some(cell_count) = usize::from(width).checked_mul(usize::from(height)) else {
        return state.direction;
    };
    let Some(head_index) = cell_index(state.head, width, height) else {
        return state.direction;
    };

    let mut queue = VecDeque::new();
    let mut visited = vec![false; cell_count];
    let mut first_step = vec![None; cell_count];
    visited[head_index] = true;

    for direction in Direction::all() {
        if !state.is_safe(direction) {
            continue;
        }
        let Some(next) = state.head.stepped(direction) else {
            continue;
        };
        let Some(index) = cell_index(next, width, height) else {
            continue;
        };
        if visited[index] {
            continue;
        }
        visited[index] = true;
        first_step[index] = Some(direction);
        queue.push_back(next);
    }

    let mut explored = queue.len();
    while let Some(position) = queue.pop_front() {
        let Some(index) = cell_index(position, width, height) else {
            continue;
        };
        if state.food.contains(&position) {
            if let Some(direction) = first_step[index] {
                return direction;
            }
        }

        for direction in Direction::all() {
            if explored >= MAX_EXPLORED_CELLS {
                break;
            }
            let Some(next) = position.stepped(direction) else {
                continue;
            };
            let Some(next_index) = cell_index(next, width, height) else {
                continue;
            };
            if visited[next_index]
                || !matches!(state.get_cell(next), Some(Cell::Empty | Cell::Food))
            {
                continue;
            }
            visited[next_index] = true;
            first_step[next_index] = first_step[index];
            queue.push_back(next);
            explored += 1;
        }
    }

    state
        .safe_directions()
        .into_iter()
        .next()
        .unwrap_or(state.direction)
}
