"""Создаёт стартовый JSON-контент курса Rust Arena.

После первого запуска JSON-файлы являются источником учебного контента.
Скрипт оставлен как воспроизводимый инструмент сборки исходной версии курса.
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "content" / "academy"

LESSONS = [
    ("Функция decide и возвращаемое направление", "decide получает снимок игры и возвращает Direction.", "Напишите decide и запустите змейку.", ["fn", "аргумент", "Direction"]),
    ("Переменные и let", "let связывает имя со значением, которое можно использовать дальше.", "Назовите выбранное направление переменной и верните её.", ["let", "имя", "значение"]),
    ("Типы данных и изменяемость mut", "Rust выводит тип выражения; mut разрешает менять значение.", "Измените локальную переменную до возврата.", ["тип", "mut", "присваивание"]),
    ("Арифметика и координаты", "Координаты — целые числа; их разность показывает смещение.", "Сопоставьте координаты головы и еды.", ["i32", "арифметика", "координата"]),
    ("Булевы значения и сравнения", "Сравнение возвращает bool: true или false.", "Используйте сравнение для выбора хода.", ["bool", "сравнение", "условие"]),
    ("Условия if и else", "if выбирает ветку программы по условию.", "Добавьте альтернативное действие через else.", ["if", "else", "ветка"]),
    ("Логические операторы", "&& и || объединяют проверки, ! меняет логическое значение.", "Сочетайте цель и безопасность хода.", ["&&", "||", "логика"]),
    ("Конструкция match", "match явно разбирает варианты перечисления.", "Разберите Direction и задайте запасной вариант.", ["match", "enum", "варианты"]),
    ("Массив направлений", "Массив хранит значения одного типа фиксированной длины.", "Проверьте несколько направлений в заданном порядке.", ["массив", "индекс", "Direction"]),
    ("Цикл for", "for по очереди обрабатывает элементы набора.", "Переберите допустимые ходы.", ["for", "итерация", "коллекция"]),
    ("Цикл while", "while повторяет блок, пока условие истинно.", "Завершите перебор после окончания списка.", ["while", "условие", "выход"]),
    ("loop, break и continue", "loop повторяется явно; break завершает его, continue пропускает итерацию.", "Завершите поиск после подходящего хода.", ["loop", "break", "continue"]),
    ("Собственные функции", "Функция даёт имя отдельной части алгоритма.", "Вынесите вычисление оценки в помощник.", ["fn", "вызов", "возврат"]),
    ("Параметры и возвращаемые значения", "Параметры передают данные, возвращаемое значение — результат.", "Передайте состояние помощнику параметром.", ["параметр", "сигнатура", "результат"]),
    ("Option, Some, None и if let", "Option означает, что значение может отсутствовать.", "Обработайте отсутствие еды без паники.", ["Option", "Some", "None"]),
    ("Result, Ok и Err", "Result явно представляет успех или ошибку.", "Верните Result из помощника и обработайте обе ветви.", ["Result", "Ok", "Err"]),
    ("Struct и поля структур", "struct объединяет связанные данные.", "Опишите направление и стоимость как поля Candidate.", ["struct", "поле", "тип"]),
    ("Методы и impl", "impl добавляет типу методы, self обозначает текущий объект.", "Добавьте метод оценки к Candidate.", ["impl", "метод", "self"]),
    ("Enum и типизированное состояние", "enum ограничивает набор возможных состояний.", "Опишите план движения перечислением и разберите его.", ["enum", "match", "состояние"]),
    ("Анализ GameState и Cell", "SDK-типы описывают снимок поля и содержимое клетки.", "Не выбирайте клетку, занятую телом или препятствием.", ["GameState", "Cell", "наблюдение"]),
    ("Владение и перемещение значений", "У каждого значения есть владелец; передача владения перемещает его.", "Передайте коллекцию помощнику и учтите её перемещение.", ["владение", "перемещение", "значение"]),
    ("Copy и Clone", "Copy копирует простые значения, Clone создаёт явную копию.", "Сравните копирование Position и клонирование Vec.", ["Copy", "Clone", "копия"]),
    ("Ссылки и заимствование", "Ссылка даёт временный доступ без передачи владения.", "Передайте наблюдение помощнику через &GameState.", ["ссылка", "заимствование", "&"]),
    ("Срезы и коллекции по ссылке", "Срез — ссылка на часть последовательности.", "Примите позиции как &[Position].", ["срез", "&[T]", "коллекция"]),
    ("Vec и динамические списки", "Vec — список, размер которого меняется во время работы.", "Соберите допустимые ходы в Vec.", ["Vec", "push", "список"]),
    ("Итераторы и методы коллекций", "Итераторы преобразуют, фильтруют и выбирают данные.", "Найдите ход с минимальной оценкой.", ["итератор", "filter", "min_by_key"]),
    ("VecDeque, HashSet и обход графа", "Очередь и множество помогают обходить клетки без повторов.", "Обойдите клетки и отмечайте посещённые позиции.", ["VecDeque", "HashSet", "граф"]),
    ("BFS: кратчайший путь к еде", "BFS обходит граф слоями и находит кратчайший путь.", "Найдите безопасный маршрут до еды.", ["BFS", "очередь", "маршрут"]),
    ("Flood Fill и свободное пространство", "Flood Fill считает размер доступной области.", "Оцените свободное место после каждого хода.", ["Flood Fill", "очередь", "область"]),
    ("Анализ противников и опасных клеток", "Снимок показывает соперников сейчас, но не их будущие ходы.", "Учитывайте близость противника и оставьте запасной ход.", ["противник", "снимок", "опасность"]),
    ("Комбинирование стратегий и оптимизация", "Надёжная стратегия оценивает безопасность, еду и свободное место.", "Сочетайте несколько критериев детерминированно.", ["оценка", "стратегия", "детерминизм"]),
    ("Итоговое соревнование", "Стратегию проверяют на фиксированных картах и в матче.", "Проверьте итоговый алгоритм на всех сценариях.", ["интеграция", "проверка", "оптимизация"]),
]

GREEDY = '''fn decide(state: &GameState) -> Direction {
    let Some(food) = state.nearest_food() else { return state.direction(); };
    let mut best = state.direction();
    let mut best_distance = u64::MAX;
    for direction in state.safe_directions() {
        if let Some(next) = state.head().stepped(direction) {
            let distance = next.manhattan_distance(food);
            if distance < best_distance { best = direction; best_distance = distance; }
        }
    }
    best
}'''

BFS = '''fn decide(state: &GameState) -> Direction {
    use std::collections::{HashSet, VecDeque};
    let start = state.head();
    let goals = state.food.iter().copied().collect::<HashSet<_>>();
    let safe = state.safe_directions();
    if goals.is_empty() { return safe.first().copied().unwrap_or(state.direction()); }
    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    for direction in Direction::all() {
        if safe.contains(&direction) {
            if let Some(next) = start.stepped(direction) {
                if visited.insert(next) { queue.push_back((next, direction)); }
            }
        }
    }
    while let Some((position, first_step)) = queue.pop_front() {
        if goals.contains(&position) { return first_step; }
        for direction in Direction::all() {
            if let Some(next) = position.stepped(direction) {
                let open = matches!(state.get_cell(next), Some(Cell::Empty) | Some(Cell::Food));
                if state.is_inside(next) && open && visited.insert(next) {
                    queue.push_back((next, first_step));
                }
            }
        }
    }
    safe.first().copied().unwrap_or(state.direction())
}'''

def solution(order: int) -> str:
    if order >= 27:
        return BFS
    if order == 1:
        return "fn decide(_state: &GameState) -> Direction { Direction::Right }"
    if order == 2:
        return "fn decide(state: &GameState) -> Direction { let chosen = Direction::Right; let _ = state; chosen }"
    if order == 3:
        return "fn decide(state: &GameState) -> Direction { let mut chosen = state.direction(); if state.is_safe(Direction::Right) { chosen = Direction::Right; } chosen }"
    if order == 4:
        return "fn decide(s: &GameState) -> Direction { let x=s.nearest_food().map(|p|p.x).unwrap_or(s.head().x); if x>s.head().x && s.is_safe(Direction::Right) { Direction::Right } else { s.direction() } }"
    if order == 5:
        return "fn decide(s:&GameState)->Direction{let food=s.nearest_food();let is_right=food.is_some_and(|p|p.x>s.head().x);if is_right&&s.is_safe(Direction::Right){Direction::Right}else if food.is_some_and(|p|p.y>s.head().y)&&s.is_safe(Direction::Down){Direction::Down}else{s.direction()}}"
    if order == 6:
        return "fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};if food.x>s.head().x&&s.is_safe(Direction::Right){Direction::Right}else if food.y>s.head().y&&s.is_safe(Direction::Down){Direction::Down}else{s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}}"
    if order == 7:
        return "fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};let right=food.x>s.head().x&&s.is_safe(Direction::Right);let down=food.y>s.head().y&&s.is_safe(Direction::Down);if right{Direction::Right}else if down{Direction::Down}else{s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}}"
    if order == 8:
        return "fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};let target=match(food.x>s.head().x,food.y>s.head().y){(true,_)=>Direction::Right,(false,true)=>Direction::Down,(false,false)=>s.direction()};if s.is_safe(target){target}else{s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}}"
    if order == 9:
        return "fn decide(s:&GameState)->Direction{let order=[Direction::Up,Direction::Right,Direction::Down,Direction::Left];let Some(f)=s.nearest_food()else{return s.direction();};let mut b=s.direction();let mut score=i32::MAX;for d in order{if s.is_safe(d){if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}}b}"
    if order == 10:
        return "fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};let mut best=s.direction();let mut distance=u64::MAX;for direction in Direction::all(){if s.is_safe(direction){if let Some(next)=s.head().stepped(direction){let candidate=next.manhattan_distance(food);if candidate<distance{distance=candidate;best=direction;}}}}best}"
    if order == 11:
        return "fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};let v=s.safe_directions();let mut i=0;let mut b=s.direction();let mut score=i32::MAX;while i<v.len(){let d=v[i];if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}i+=1;}b}"
    if order == 12:
        return "fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};let mut b=s.direction();let mut score=i32::MAX;for d in Direction::all(){if !s.is_safe(d){continue;}if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}b}"
    if order == 13:
        return "fn distance(a:Position,b:Position)->u64{a.manhattan_distance(b)}fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};let mut best=s.direction();let mut score=u64::MAX;for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let value=distance(p,food);if value<score{score=value;best=d;}}}best}"
    if order == 14:
        return "fn closer(s:&GameState,d:Direction,f:Position)->bool{s.head().stepped(d).is_some_and(|p|p.manhattan_distance(f)<s.head().manhattan_distance(f))}fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};for d in s.safe_directions(){if closer(s,d,f){return d;}}s.direction()}"
    if order == 15:
        return "fn decide(s:&GameState)->Direction{let mut target=None;if let Some(food)=s.nearest_food(){target=Some(food);}let Some(food)=target else{return s.direction();};s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}"
    if order == 16:
        return "fn choose(s:&GameState)->Result<Direction,&'static str>{let f=s.nearest_food().ok_or(\"Нет еды\")?;Ok(s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(f)).unwrap_or(u64::MAX)).unwrap_or(s.direction()))}fn decide(s:&GameState)->Direction{choose(s).unwrap_or(s.direction())}"
    if order == 17:
        return "struct Candidate{direction:Direction,distance:i32}fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};let mut b=Candidate{direction:s.direction(),distance:i32::MAX};for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let c=Candidate{direction:d,distance:p.manhattan_distance(f)};if c.distance<b.distance{b=c;}}}b.direction}"
    if order == 18:
        return "struct Candidate{direction:Direction,distance:i32}impl Candidate{fn beats(&self,o:&Self)->bool{self.distance<o.distance}}fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};let mut b=Candidate{direction:s.direction(),distance:i32::MAX};for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let c=Candidate{direction:d,distance:p.manhattan_distance(f)};if c.beats(&b){b=c;}}}b.direction}"
    if order == 19:
        return "enum Plan{Seek(Position),Continue}fn decide(s:&GameState)->Direction{let plan=match s.nearest_food(){Some(p)=>Plan::Seek(p),None=>Plan::Continue};let f=match plan{Plan::Seek(p)=>p,Plan::Continue=>return s.direction()};let mut b=s.direction();let mut score=i32::MAX;for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}b}"
    if order == 20:
        return "fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};let mut b=s.direction();let mut score=i32::MAX;for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){if matches!(s.get_cell(p),Some(Cell::Empty)|Some(Cell::Food)){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}}b}"
    if order == 21:
        return "fn closest_owned(foods:Vec<Position>,head:Position)->Option<Position>{foods.into_iter().min_by_key(|food|head.manhattan_distance(*food))}fn decide(s:&GameState)->Direction{let Some(food)=closest_owned(s.food.clone(),s.head())else{return s.direction();};s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}"
    if order == 22:
        return "fn decide(s:&GameState)->Direction{let foods=s.food.clone();let Some(f)=foods.iter().copied().min_by_key(|p|s.head().manhattan_distance(*p))else{return s.direction();};let mut b=s.direction();let mut score=i32::MAX;for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}b}"
    if order == 23:
        return "fn closest(items:&[Position],head:Position)->Option<Position>{items.iter().copied().min_by_key(|p|head.manhattan_distance(*p))}fn decide(s:&GameState)->Direction{let Some(f)=closest(&s.food,s.head())else{return s.direction();};let mut b=s.direction();let mut score=u64::MAX;for d in s.safe_directions(){if let Some(p)=s.head().stepped(d){let x=p.manhattan_distance(f);if x<score{score=x;b=d;}}}b}"
    if order == 24:
        return "fn decide(s:&GameState)->Direction{let Some(f)=s.nearest_food()else{return s.direction();};s.safe_directions().into_iter().filter_map(|d|s.head().stepped(d).map(|p|(d,p.manhattan_distance(f)))).min_by_key(|(d,x)|(*x,rank(*d))).map(|(d,_)|d).unwrap_or(s.direction())}fn rank(d:Direction)->u8{match d{Direction::Up=>0,Direction::Right=>1,Direction::Down=>2,Direction::Left=>3}}"
    if order == 25:
        return "fn decide(s:&GameState)->Direction{let Some(food)=s.nearest_food()else{return s.direction();};let mut candidates=Vec::new();for direction in s.legal_directions(){if s.is_safe(direction){if let Some(next)=s.head().stepped(direction){candidates.push((direction,next.manhattan_distance(food)));}}}candidates.into_iter().min_by_key(|item|item.1).map(|item|item.0).unwrap_or(s.direction())}"
    if order == 26:
        return "fn nearest(items:&[Position],head:Position)->Option<Position>{items.iter().copied().min_by_key(|food|head.manhattan_distance(*food))}fn decide(s:&GameState)->Direction{let foods:&[Position]=&s.food;let Some(food)=nearest(foods,s.head())else{return s.direction();};s.safe_directions().into_iter().min_by_key(|d|s.head().stepped(*d).map(|p|p.manhattan_distance(food)).unwrap_or(u64::MAX)).unwrap_or(s.direction())}"

def solution_explanation(order: int, title: str) -> str:
    if order == 1:
        return ("Функция принимает ссылку на состояние, но в этом вводном примере параметр назван `_state`, потому что он пока не используется. "
                "Она возвращает `Direction::Right`. Это показывает точку входа и тип результата; постоянное направление подходит только для простой карты урока, а не для произвольной арены. "
                "Просмотр ответа отмечается отдельно и не завершает урок.")
    if order == 2:
        return ("`let chosen` создаёт неизменяемую переменную с направлением, а последним выражением функции возвращает это значение. "
                "Состояние здесь намеренно не анализируется: урок сосредоточен на имени и значении переменной. "
                "Просмотр ответа отмечается отдельно и не завершает урок.")
    return (f"Эталон применяет тему «{title}» в функции decide. Он читает GameState, проверяет допустимые ходы и возвращает Direction. "
            "Посмотрите, как изучаемая конструкция участвует в выборе направления. Просмотр ответа отмечается отдельно и не завершает урок.")

def scenario(identifier, title, description, seed, steps, arena):
    return {"id": identifier, "title": title, "description": description, "seed": seed, "max_steps": steps, "arena": arena}

catalog = {"version": 1, "scenarios": [
    scenario("demo-line", "Короткий прямой путь", "Еда находится прямо перед головой.", 101, 1, {"width": 12, "height": 8, "learner_head": {"x": 2, "y": 3}, "learner_direction": "right", "learner_length": 2, "food": [{"x": 3, "y": 3}], "obstacles": [], "opponents": []}),
    scenario("open-main", "Еда на прямой", "Основная проверка: безопасный коридор к еде.", 201, 12, {"width": 14, "height": 10, "learner_head": {"x": 2, "y": 3}, "learner_direction": "right", "learner_length": 3, "food": [{"x": 5, "y": 3}], "obstacles": [], "opponents": []}),
    scenario("open-alt", "Еда ниже", "Дополнительная карта проверяет выбор другого направления.", 202, 12, {"width": 14, "height": 10, "learner_head": {"x": 6, "y": 3}, "learner_direction": "down", "learner_length": 3, "food": [{"x": 6, "y": 5}], "obstacles": [], "opponents": []}),
    scenario("obstacle-route", "Обход стенки", "Обойдите три препятствия и доберитесь до еды.", 301, 30, {"width": 14, "height": 12, "learner_head": {"x": 2, "y": 5}, "learner_direction": "right", "learner_length": 3, "food": [{"x": 8, "y": 5}], "obstacles": [{"x": 4, "y": 4}, {"x": 4, "y": 5}, {"x": 4, "y": 6}], "opponents": []}),
    scenario("maze-route", "Проход в лабиринте", "Найдите путь через два коридора к еде.", 302, 45, {"width": 16, "height": 12, "learner_head": {"x": 2, "y": 5}, "learner_direction": "right", "learner_length": 3, "food": [{"x": 12, "y": 5}], "obstacles": [{"x": 5, "y": 2}, {"x": 5, "y": 3}, {"x": 5, "y": 4}, {"x": 5, "y": 6}, {"x": 5, "y": 7}, {"x": 5, "y": 8}, {"x": 9, "y": 3}, {"x": 9, "y": 4}, {"x": 9, "y": 5}, {"x": 9, "y": 7}, {"x": 9, "y": 8}, {"x": 9, "y": 9}], "opponents": []}),
    scenario("native-match", "Итоговый матч", "Матч с одним доверенным Native-соперником.", 501, 80, {"width": 20, "height": 14, "learner_head": {"x": 2, "y": 3}, "learner_direction": "right", "learner_length": 3, "food": [{"x": 3, "y": 3}], "obstacles": [{"x": 9, "y": 4}, {"x": 9, "y": 5}, {"x": 9, "y": 6}, {"x": 9, "y": 7}], "opponents": [{"name": "Native Greedy", "head": {"x": 18, "y": 10}, "direction": "right", "length": 3, "strategy": "greedy"}]})
]}

CHAPTERS = [
    ("Первые строки Rust", "Соберите первый алгоритм и прочитайте его вход и результат."),
    ("Принятие решений", "Свяжите сравнения и ветвление с выбором хода."),
    ("Циклы и массивы", "Перебирайте допустимые направления и завершайте поиск."),
    ("Функции и обработка результатов", "Разбивайте логику и обрабатывайте отсутствие данных."),
    ("Структуры и перечисления", "Читайте состояние арены через типы SDK."),
    ("Владение и заимствование", "Работайте с наблюдением без лишних копий."),
    ("Коллекции и поиск маршрута", "Используйте коллекции для графового поиска."),
    ("Искусство соревнования", "Объедините поиск еды, безопасность и оценку ситуации."),
]
OUTCOMES = [
    "Пользователь понимает структуру простого Rust-алгоритма.", "Змейка выбирает ход по положению еды.",
    "Алгоритм перебирает допустимые направления циклом.", "Алгоритм разбивает задачу и обрабатывает Option/Result.",
    "Пользователь читает состояние через типы SDK.", "Алгоритм работает с данными через владение и заимствование.",
    "Змейка ищет путь и оценивает пространство.", "Пользователь проверяет соревновательную стратегию.",
]
THEORY = [
    "`fn` объявляет функцию, `decide` — имя точки входа, а `-> Direction` задаёт тип результата. `&GameState` означает, что алгоритм читает снимок поля; игровое ядро вызывает функцию на каждом шаге. В теле функции последним выражением без `;` возвращают направление. Частая ошибка — поставить `;` после `Direction::Right`: тогда функция вернёт `()` вместо Direction.",
    "`let` создаёт имя для значения: `let chosen = Direction::Right;`. Привязка по умолчанию неизменяема, поэтому её удобно использовать для решения, которое не меняется. Затем верните `chosen` последним выражением функции. Частая ошибка — ожидать, что Rust автоматически разрешит позже присвоить новое значение.",
    "Типом переменной Rust обычно управляет по контексту: `Direction::Right` имеет тип Direction. Добавьте `mut`, если значение нужно заменить: `let mut chosen = state.direction();`. Меняйте его только после проверки хода. Частая ошибка — писать `mut` везде; изменяемость нужна лишь там, где действительно есть присваивание.",
    "Координаты `Position.x` и `.y` — знаковые числа `i32`. Разность `food.x - head.x` показывает направление и величину смещения по горизонтали; аналогично для Y. Положение клетки после хода можно получить через `head().stepped(direction)`, потому что граница возвращает `None`. Частая ошибка — считать, что X и Y меняются в одном и том же направлении.",
    "Сравнение `a > b`, `a == b` или `a != b` создаёт булево значение типа `bool`: `true` либо `false`. Например, `food.x > head.x` проверяет, находится ли еда правее головы. Храните такое условие в переменной и используйте при выборе хода. Частая ошибка — сравнивать числа знаком `=`: одиночный `=` присваивает значение.",
    "`if условие { ... } else { ... }` выбирает одну из ветвей. В Rust `if` — выражение: обе ветви могут вернуть Direction, если их типы совпадают. Для змейки сначала проверьте, где еда, затем проверьте `state.is_safe(direction)`. Частая ошибка — забыть `else` там, где результат ветвления должен быть значением.",
    "Оператор `&&` означает «и», `||` — «или», `!` — отрицание. Например, ход вправо подходит, если еда правее головы **и** клетка безопасна: `food.x > head.x && state.is_safe(Direction::Right)`. Проверки выполняются слева направо и могут останавливаться раньше. Частая ошибка — использовать `&` вместо логического `&&`.",
    "`match` разбирает варианты значения и требует покрыть их все. Можно сопоставить направление или пару сравнений: `match (dx > 0, dy > 0) { ... }`. Каждая ветвь выражения должна возвращать одинаковый тип, здесь Direction. Частая ошибка — забыть вариант; запасной шаблон `_` покрывает остальные случаи.",
    "Массив `[a, b, c, d]` содержит фиксированное число значений одного типа. Массив направлений задаёт порядок проверки и делает выбор воспроизводимым. Его можно пройти циклом `for direction in directions`. Частая ошибка — индексировать массив вне диапазона; прямой перебор безопаснее.",
    "`for item in items` запускает тело для каждого элемента последовательности, после чего завершается сам. Перебирайте `Direction::all()` и пропускайте небезопасные варианты через `continue`. Для каждого безопасного хода сравните расстояние до еды. Частая ошибка — забыть пропустить опасный ход и случайно выбрать его.",
    "`while условие` повторяет блок, пока условие истинно. Индекс нужно обновлять внутри цикла, иначе он может не измениться и цикл станет бесконечным. При переборе направлений ограничьте индекс длиной массива или вектора. Каждый вызов `decide` имеет конечный бюджет Wasmtime, поэтому бесконечный цикл будет остановлен, но решение будет дисквалифицировано.",
    "`loop` повторяется без условия; `break` завершает его, а `continue` сразу начинает следующую итерацию. Удобно искать первый ход, который одновременно безопасен и приближает к цели. Цикл внутри `decide` не делает несколько игровых ходов: ядро всё равно применит только одно возвращённое направление. Частая ошибка — выйти на первом безопасном ходе, не сравнив остальные.",
    "Объявите помощника отдельно: `fn distance(a: Position, b: Position) -> u64 { ... }`. Функция упрощает `decide`, если повторяется одно вычисление. Вызов функции передаёт аргументы и получает результат. Частая ошибка — написать `let` перед именем функции: функции объявляются через `fn`.",
    "Параметр — имя входного значения в заголовке функции, например `direction: Direction`; после `->` указан возвращаемый тип. Можно передать ссылку на состояние, чтобы помощник прочитал его без владения всем объектом. Используйте параметры для небольших независимых вычислений. Частая ошибка — перепутать порядок аргументов при вызове.",
    "`Option<T>` описывает значение, которое может отсутствовать: `Some(value)` или `None`. Метод `nearest_food()` возвращает Option, потому что на поле может не быть еды. Запишите `if let Some(food) = ...` и предусмотрите запасной ход для `None`. Частая ошибка — сразу обращаться к значению, не проверив отсутствие.",
    "`Result<T, E>` описывает успех `Ok(value)` или ошибку `Err(error)`. Помощник может вернуть `Result<Direction, &'static str>`, если без еды он не может выполнить свою задачу; `?` передаёт ошибку выше. Точка входа всё равно должна вернуть Direction и решить, как восстановиться. Частая ошибка — считать `Err` направлением или игнорировать его без запасного поведения.",
    "`struct` группирует связанные значения под именем типа: `struct Candidate { direction: Direction, distance: u64 }`. Создавая значение, укажите все поля. Это полезно, когда алгоритм сравнивает несколько свойств хода вместе. Частая ошибка — пропустить поле или присвоить ему значение другого типа.",
    "Блок `impl Candidate` добавляет методы к структуре. Метод `fn beats(&self, other: &Self) -> bool` читает текущего кандидата через `&self` и сравнивает его с другим. Вызов выглядит как `candidate.beats(&best)`. Частая ошибка — забыть параметр `self` у метода или передать ссылку там, где ожидается значение.",
    "`enum` задаёт ограниченный набор вариантов, например `Plan::Seek(food)` или `Plan::Continue`. В `match` каждый вариант превращается в явную ветвь. Это помогает представить планы алгоритма и не смешивать состояние с координатами. Частая ошибка — пытаться получить координаты из варианта, который их не содержит.",
    "`GameState` — независимый снимок доступной алгоритму арены. `get_cell(position)` возвращает `Option<Cell>`: за пределами поля будет `None`, внутри — типизированное содержимое клетки. `Cell` отличает еду, препятствие, голову и тело. `is_safe` оценивает ближайший ход по текущему снимку, но не предсказывает одновременные решения соперников.",
    "У каждого значения есть владелец. Передача `Vec<Position>` по значению перемещает вектор в функцию, и прежняя переменная больше недоступна. Когда данные принадлежат `GameState`, который только заимствован, можно создать собственную копию через `.clone()`, но это требует времени и памяти. Частая ошибка — использовать перемещённое значение снова.",
    "Малые типы вроде `Position` и `Direction` реализуют Copy: присваивание копирует их значение. `Vec` не Copy, потому что владеет динамической памятью; для отдельной копии используют `clone()`. Выбирайте копирование осознанно и не клонируйте большие коллекции без необходимости. Частая ошибка — ожидать, что любой тип автоматически копируется.",
    "Ссылка `&T` даёт временно прочитать значение, не забирая владение. Алгоритм получает `&GameState`, потому что поле должно остаться у ядра; пользовательский код не может изменить его напрямую. Ссылка `&mut T` нужна для временного изменения принадлежащего вам значения, но здесь она не требуется. Частая ошибка — пытаться вернуть ссылку на временную локальную переменную.",
    "Срез `&[T]` — ссылка на часть последовательности без передачи владения. Параметр `items: &[Position]` принимает разные векторы и массивы как только читаемый список. Используйте `.iter()` для последовательного просмотра. Частая ошибка — пытаться добавлять элементы в срез: размером владеет исходная коллекция.",
    "`Vec<T>` — растущий список. Создайте `let mut moves = Vec::new()`, добавляйте безопасные ходы методом `push`, затем просмотрите их. Вектор полезен, когда количество кандидатов заранее неизвестно. Частая ошибка — изменять вектор, пока по нему активно проходит заимствованный итератор.",
    "Итераторы позволяют преобразовать, отфильтровать и выбрать данные без ручного индекса. Например, `safe_directions().into_iter().min_by_key(...)` ищет лучший безопасный ход. Задайте дополнительный порядок для равных оценок, если нужна воспроизводимость. Частая ошибка — забыть, что многие методы возвращают Option, когда подходящих элементов нет.",
    "Поле можно представить графом: каждая свободная клетка — вершина, а соседние клетки соединены ребром. BFS использует `VecDeque` как очередь и расширяет сначала клетки с меньшим числом шагов; `HashSet` не даёт посещать одну клетку снова. Порядок соседей задавайте явно. Частая ошибка — добавлять посещённую клетку в очередь повторно.",
    "BFS ищет кратчайший путь в невзвешенной сетке. Когда впервые обнаружили клетку еды, сохранённый первый шаг пути — направление, которое нужно вернуть. В очередь кладите только клетки внутри поля и проходимые по `get_cell`; проверяйте посещённость до добавления. При отсутствии еды или пути используйте безопасный запасной ход. Частая ошибка — возвращать последний шаг маршрута вместо первого.",
    "Flood Fill похож на обход графа, но цель — посчитать, сколько клеток доступно после предполагаемого хода. Запустите очередь от соседней клетки и считайте только свободную область, не заходя в препятствия и тела. Сравните площадь среди безопасных первых ходов. Это эвристика по текущему снимку, а не гарантия выживания.",
    "Снимок `state.enemies()` показывает текущее положение и тело соперников, но не раскрывает их будущие решения. Добавьте занятые клетки и соседство с вражеской головой к оценке риска, сохранив запасной безопасный ход. Проверяйте `Cell::SnakeHead`/`SnakeBody` и принадлежность поля. Частая ошибка — считать наблюдение прогнозом следующего тика.",
    "Стратегия может сравнивать несколько факторов: безопасность, расстояние до еды и свободную площадь. Запишите их в оценку кандидата и задайте стабильное разрешение равенств, например порядок Direction. Ограничивайте размер поиска игровым полем и помните о бюджете fuel. Частая ошибка — складывать несопоставимые оценки без ясного приоритета.",
    "В финальном задании объедините поиск цели, проверку свободного пространства и сведения о соперниках. Один и тот же алгоритм запускается на нескольких фиксированных картах, включая матч с Native-соперником; оцениваются наблюдаемые очки, еда, выживание и исполнение. Победа не гарантируется на всех картах, и это локальная учебная проверка, а не защищённый турнир. Частая ошибка — настраивать стратегию под одну начальную позицию.",
]

def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

def main():
    manifest = {"version": 1, "id": "rust-arena-foundations", "title": "Rust для алгоритмов змейки", "description": "32 практических урока — от первой функции decide до самостоятельной стратегии на арене.", "scenarios_file": "scenarios.json", "chapters": [{"id": f"chapter-{i:02}", "file": f"chapters/chapter-{i:02}.json"} for i in range(1, 9)]}
    write_json(ROOT / "course.json", manifest)
    write_json(ROOT / "scenarios.json", catalog)
    chapter_documents = [
        {"id": f"chapter-{i:02}", "order": i, "title": title, "description": description,
         "outcome": OUTCOMES[i - 1], "lessons": []}
        for i, (title, description) in enumerate(CHAPTERS, 1)
    ]
    for order, (title, description, goal, concepts) in enumerate(LESSONS, 1):
        chapter = (order - 1) // 4 + 1
        chapter_id = f"chapter-{chapter:02}"
        lesson_id = f"rust-{order:02}-{['start', 'let', 'types', 'coordinates'][(order - 1) % 4]}"
        scenario_refs = [{"scenario_id": "demo-line", "role": "demonstration"}, {"scenario_id": "open-main", "role": "primary"}]
        if 5 <= order <= 26 or order == 32:
            scenario_refs.append({"scenario_id": "open-alt", "role": "additional"})
        if 27 <= order <= 31:
            scenario_refs += [{"scenario_id": "obstacle-route", "role": "additional"}, {"scenario_id": "maze-route", "role": "additional"}]
        if order == 32:
            scenario_refs += [{"scenario_id": x, "role": "additional"} for x in ("obstacle-route", "maze-route", "native-match")]
        assessed = ["open-main"]
        if 5 <= order <= 26:
            assessed.append("open-alt")
        if 27 <= order <= 31:
            assessed += ["obstacle-route", "maze-route"]
        if order == 32:
            assessed += ["open-alt", "obstacle-route", "maze-route", "native-match"]
        criteria = []
        for scenario_id in assessed:
            criteria += [
                {"id": f"{scenario_id}-runs", "description": "Алгоритм исполняется без runtime-ошибки.", "scenario_id": scenario_id, "rule": {"type": "valid_execution"}},
                {"id": f"{scenario_id}-food", "description": "Змейка получает не менее одного объекта еды.", "scenario_id": scenario_id, "rule": {"type": "food_eaten", "minimum": 1}},
            ]
        if order == 32:
            criteria += [
                {"id": "final-score", "description": "В итоговом матче набрано не менее 10 очков.", "scenario_id": "native-match", "rule": {"type": "score_at_least", "minimum": 10}},
                {"id": "final-win", "description": "Победа в фиксированном итоговом матче.", "scenario_id": "native-match", "rule": {"type": "win_match"}},
            ]
        if order >= 29:
            criteria.append({"id": "survive-main", "description": "Змейка остаётся активной на основной карте.", "scenario_id": "open-main", "rule": {"type": "stay_alive"}})
        previous = [] if order == 1 else [f"rust-{order - 1:02}-{['start', 'let', 'types', 'coordinates'][(order - 2) % 4]}"]
        code = solution(order).replace("i32::MAX", "u64::MAX").replace(
            "distance:i32", "distance:u64"
        )
        theory = THEORY[order - 1]
        task = (f"Измените настоящий Rust-исходник так, чтобы выполнить цель: {goal} "
                "Скомпилируйте код, понаблюдайте за змейкой и нажмите «Проверить решение». "
                "Проверка оценивает фактическое движение, а не сравнивает исходник с эталоном.")
        hints = [
            {"level": 1, "text": f"{description} {goal}"},
            {"level": 2, "text": "Используйте ближайшую еду и проверьте ход через state.is_safe(direction)."},
            {"level": 3, "text": "Сравните расстояние от следующей клетки до еды; head().stepped(direction) возвращает Option<Position>."},
            {"level": 4, "text": "Среди безопасных ходов выберите ход с минимальным расстоянием до еды; без еды продолжайте текущее направление."},
        ]
        lesson = {
            "id": lesson_id, "order": order, "chapter_id": chapter_id, "title": title,
            "description": description, "learning_goal": goal, "theory": theory,
            "example_code": code, "task": task,
            "starter_code": f"fn decide(state: &GameState) -> Direction {{\n    // {goal}\n    state.direction()\n}}",
            "scenarios": scenario_refs, "criteria": criteria, "hints": hints,
            "solution_code": code,
            "solution_explanation": solution_explanation(order, title),
            "concepts": concepts, "prerequisites": previous,
            "estimated_minutes": 45 if order == 32 else 12 + order // 5,
        }
        chapter_documents[chapter - 1]["lessons"].append(lesson)
    for chapter_data in chapter_documents:
        write_json(ROOT / "chapters" / f"{chapter_data['id']}.json", chapter_data)
    print(f"Создан курс: {len(LESSONS)} уроков, {len(CHAPTERS)} глав, {len(catalog['scenarios'])} фиксированных сценариев.")

if __name__ == "__main__":
    main()
