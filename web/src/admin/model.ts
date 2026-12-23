// Модели административных форм и предварительная проверка карт в браузере.

import { requestJson, type LevelDetail, type Point, type Session, type TrainingClient } from "../api";

export type Heading = "up" | "right" | "down" | "left";
export type Start = { cell: Point; direction: Heading };
export type Objective = { kind: "score" } | { kind: "reach"; cell: Point | null } | { kind: "food"; count: number };
export type Mode = "food_hunt" | "survival" | "territory";
export type CompetitionRules = {
  mode: Mode; length_advantage: boolean; food_initial: number; food_minimum: number;
  food_maximum: number; food_period: number; energy: number | null;
  respawn_delay: number | null; food_goal: number | null;
};
export const competitionModes = {
  food_hunt: ["Охота за едой", "Побеждает тот, кто собрал больше еды."],
  survival: ["Последний выживший", "Останься последней живой змейкой. Еда восстанавливает энергию."],
  territory: ["Захват пространства", "Расти каждый ход. Тела выбывших змей остаются на поле."],
} as const;

export type Draft = {
  competition?: CompetitionRules | null;
  title: string; description: string; difficulty: "beginner" | "intermediate" | "advanced";
  loops: boolean; conditions: boolean; logic: boolean; starter: string; writing_seconds: number;
  width: number; height: number; players: number; length: number; max_steps: number;
  ticks_per_second: number; food_target: number; refill_food: boolean; seed: number;
  last_survivor: boolean; objective: Objective; obstacles: Point[]; food: Point[]; starts: Start[];
};
export type SavedLevel = Draft & { id: number; template_key?: string };
export type Round = { level_id: number; writing_seconds: number; title?: string };
export type CompetitionDraft = { title: string; description: string; players: number; ready: boolean; rounds: Round[] };
export type Competition = Omit<CompetitionDraft, "ready"> & { id: number; code: string; status: "draft" | "ready" | "archived" };
export const headingVectors = { up: [0, -1], right: [1, 0], down: [0, 1], left: [-1, 0] } as const;
export const headingLabels = { up: "Вверх", right: "Вправо", down: "Вниз", left: "Влево" };
export const difficulties = { beginner: "Начальный", intermediate: "Средний", advanced: "Продвинутый" };
export const statusLabels = { draft: "Черновик", ready: "Готово", archived: "Архив" };
export const MAX_PLAYERS = 30;
export const isCompetitionMap = (level: Draft) => !!level.competition &&
  Number.isInteger(level.players) && level.players >= 2 && level.players <= MAX_PLAYERS &&
  level.starts.length === level.players;

export function defaultRules(mode: Mode, freeCells: number, placedFood = 0): CompetitionRules {
  const capacity = Math.max(0, Math.min(100, freeCells));
  const initial = mode === "territory" ? 0 : Math.min(capacity, Math.max(placedFood, mode === "food_hunt" ? 8 : 6));
  return { mode, length_advantage: true, food_initial: initial, food_minimum: Math.floor(initial / 2),
    food_maximum: mode === "territory" ? 0 : Math.min(capacity, initial + 4), food_period: mode === "territory" ? 0 : 8,
    energy: mode === "survival" ? 100 : null, respawn_delay: mode === "food_hunt" ? 5 : null, food_goal: null };
}

export const blankLevel = (): Draft => ({
  title: "", description: "", difficulty: "beginner", loops: false, conditions: false, logic: false,
  starter: "", writing_seconds: 120, width: 12, height: 10, players: 2, length: 2, max_steps: 100,
  ticks_per_second: 4, food_target: 0, refill_food: false, seed: 42, last_survivor: false,
  competition: defaultRules("food_hunt", 116),
  objective: { kind: "score" }, obstacles: [], food: [],
  starts: [{ cell: { x: 2, y: 2 }, direction: "right" }, { cell: { x: 9, y: 7 }, direction: "left" }],
});

export const key = ({ x, y }: Point) => x + "," + y;
export const inside = (draft: Draft, { x, y }: Point) => x >= 0 && y >= 0 && x < draft.width && y < draft.height;
export function body(start: Start, length: number) {
  const [dx, dy] = headingVectors[start.direction];
  return Array.from({ length }, (_, i) => ({ x: start.cell.x - dx * i, y: start.cell.y - dy * i }));
}

function firstCell(start: Start) {
  const [dx, dy] = headingVectors[start.direction];
  return { x: start.cell.x + dx, y: start.cell.y + dy };
}

export function mapIssue(draft: Draft): string {
  if (!Number.isInteger(draft.width) || !Number.isInteger(draft.height) ||
      draft.width < 4 || draft.width > 40 || draft.height < 4 || draft.height > 40) return "Размер поля должен быть от 4 до 40 клеток.";
  const minPlayers = draft.competition ? 2 : 1;
  if (!Number.isInteger(draft.players) || draft.players < minPlayers || draft.players > MAX_PLAYERS)
    return `Количество участников должно быть от ${minPlayers} до ${MAX_PLAYERS}.`;
  if (draft.starts.length !== draft.players) return `Нужно ${draft.players} стартов. Сейчас: ${draft.starts.length}. Расставь старты на карте.`;
  if (!Number.isInteger(draft.length) || draft.length < 1 || draft.length > 12) return "Начальная длина должна быть от 1 до 12.";
  const bodies = draft.starts.flatMap(start => body(start, draft.length));
  const objects = [...draft.obstacles, ...draft.food, ...bodies];
  if (objects.some(p => !inside(draft, p))) return "Объект или часть тела за границей поля.";
  if (new Set(objects.map(key)).size !== objects.length) return "Еда, препятствия и тела змеек должны занимать разные клетки.";
  const goal = draft.objective.kind === "reach" ? draft.objective.cell : undefined;
  if (goal === null) return "Поставь цель на карте.";
  if (goal && (!inside(draft, goal) || objects.some(p => key(p) === key(goal)))) return "Цель должна быть в свободной клетке внутри поля.";
  const targets = draft.starts.map(firstCell);
  if (targets.some(p => !inside(draft, p) || draft.obstacles.some(wall => key(p) === key(wall)))) return "Первый ход ведёт за границу или в препятствие.";
  if (new Set(targets.map(key)).size !== targets.length) return "Несколько стартов ведут в одну клетку.";
  if (targets.some((target, i) => draft.starts.some((other, j) =>
    i !== j && key(target) === key(other.cell) && key(targets[j]) === key(draft.starts[i].cell)))) return "Стартовые головы меняются клетками.";
  if (targets.some(target => draft.starts.some((other, j) => {
    const segments = body(other, draft.length);
    const growing = draft.food.some(food => key(food) === key(targets[j]));
    return segments.some((segment, i) => i > 0 && key(target) === key(segment) && (growing || i < segments.length - 1));
  }))) return "Первый ход ведёт в стартовое тело.";
  const free = draft.width * draft.height - bodies.length - draft.obstacles.length;
  if (free <= 0 || (!draft.competition && draft.food_target > free)) return "На карте мало свободных клеток.";
  const rules = draft.competition;
  const validNumber = (value: number, min: number, max: number) => Number.isInteger(value) && value >= min && value <= max;
  if (!validNumber(draft.max_steps, 1, 5000) || !validNumber(draft.ticks_per_second, 1, 20) ||
      !validNumber(draft.writing_seconds, 10, 7200)) return "Проверь лимит шагов, скорость и время задания.";
  if (rules && rules.mode !== "territory") {
    if (!validNumber(rules.food_maximum, 0, Math.min(100, free)) ||
        !validNumber(rules.food_initial, draft.food.length, rules.food_maximum) ||
        !validNumber(rules.food_minimum, 0, rules.food_maximum) ||
        !validNumber(rules.food_period, 0, 5000)) return "Проверь количество еды: минимум и старт не больше максимума, а максимум не больше свободных клеток.";
    if (rules.mode === "survival" && rules.energy !== null && !validNumber(rules.energy, 1, 5000))
      return "Энергия должна быть от 1 до 5000.";
    if (rules.mode === "food_hunt" && ((rules.respawn_delay !== null && !validNumber(rules.respawn_delay, 1, 5000)) ||
        (rules.food_goal !== null && !validNumber(rules.food_goal, 1, draft.max_steps)))) return "Проверь задержку возрождения и цель по еде.";
  }
  if (goal && draft.starts.some(start => !reachesGoal(draft, start.cell, goal))) {
    return "От одного из стартов нет геометрического пути к цели за заданное число шагов.";
  }
  return "";
}

function reachesGoal(draft: Draft, start: Point, goal: Point): boolean {
  const blocked = new Set(draft.obstacles.map(key));
  const visited = new Set([key(start)]);
  const queue = [{ ...start, distance: 0 }];
  for (let i = 0; i < queue.length; i++) {
    const cell = queue[i];
    if (key(cell) === key(goal)) return true;
    if (cell.distance >= draft.max_steps) continue;
    for (const [dx, dy] of Object.values(headingVectors)) {
      const neighbor = { x: cell.x + dx, y: cell.y + dy };
      const id = key(neighbor);
      if (!inside(draft, neighbor) || blocked.has(id) || visited.has(id)) continue;
      visited.add(id);
      queue.push({ ...neighbor, distance: cell.distance + 1 });
    }
  }
  return false;
}

// Подбирает разнесённые старты, резервируя клетки тела и первого хода каждой змейки.
export function placeStarts(draft: Draft): Start[] {
  if (!Number.isInteger(draft.length) || draft.length < 1 || draft.length > 12 ||
      !Number.isInteger(draft.players) || draft.players < 1 || draft.players > MAX_PLAYERS) return [];
  const blocked = new Set([...draft.food, ...draft.obstacles].map(key));
  if (draft.objective.kind === "reach" && draft.objective.cell) blocked.add(key(draft.objective.cell));
  const candidates: Start[] = [];
  for (let y = 0; y < draft.height; y++) for (let x = 0; x < draft.width; x++) {
    const horizontal: Heading[] = x < draft.width / 2 ? ["right", "left"] : ["left", "right"];
    const vertical: Heading[] = y < draft.height / 2 ? ["down", "up"] : ["up", "down"];
    for (const direction of [...horizontal, ...vertical]) candidates.push({ cell: { x, y }, direction });
  }
  const starts: Start[] = [];
  while (starts.length < draft.players) {
    let best: { start: Start; spread: number } | undefined;
    for (const start of candidates) {
      const reserved = [...body(start, draft.length), firstCell(start)];
      if (reserved.some(p => !inside(draft, p) || blocked.has(key(p)))) continue;
      const spread = starts.length ? Math.min(...starts.map(other =>
        Math.abs(start.cell.x - other.cell.x) + Math.abs(start.cell.y - other.cell.y))) : 0;
      if (!best || spread > best.spread) best = { start, spread };
    }
    if (!best) return [];
    starts.push(best.start);
    for (const cell of [...body(best.start, draft.length), firstCell(best.start)]) blocked.add(key(cell));
  }
  return starts;
}

export function adminRequest<T>(path: string, method = "GET", data?: unknown): Promise<T> {
  return requestJson("/api/admin" + path, method, data, true);
}

export function previewClient(level: Draft): TrainingClient {
  const sessionPath = (id: string) => "/preview/sessions/" + id;
  return {
    check: (_id, source) => adminRequest<{ valid: true }>("/preview/check", "POST", { level, source }),
    create: (_id, source) => adminRequest<Session>("/preview/sessions", "POST", { level, source }),
    current: id => adminRequest<Session>(sessionPath(id)),
    step: id => adminRequest<Session>(sessionPath(id) + "/step", "POST"),
    restart: (id, source) => adminRequest<Session>(sessionPath(id) + "/restart", "POST", { source }),
    finish: id => adminRequest<void>(sessionPath(id), "DELETE"),
  };
}

export const previewDetail = (level: Draft) => adminRequest<LevelDetail>("/preview", "POST", level);
