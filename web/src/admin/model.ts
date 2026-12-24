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
export function legacyRules(rules?: CompetitionRules | null) {
  return !!rules && (rules.mode !== "survival" || rules.energy !== null ||
    rules.respawn_delay !== null || rules.food_goal !== null || rules.length_advantage ||
    rules.food_initial !== rules.food_minimum || rules.food_initial !== rules.food_maximum || rules.food_period !== 0);
}
export function modeLabel(rules?: CompetitionRules | null) {
  if (!rules) return "Учебная карта";
  if (rules.mode === "food_hunt") return "Охота за едой · архивные правила";
  if (rules.mode === "territory") return "Захват пространства · архивные правила";
  return legacyRules(rules) ? "Выживание · архивные правила" : "Выживание";
}

export type Draft = {
  competition?: CompetitionRules | null;
  title: string; description: string; difficulty: "beginner" | "intermediate" | "advanced";
  loops: boolean; conditions: boolean; logic: boolean; starter: string; writing_seconds: number;
  vision_size: number; width: number; height: number; players: number; length: number; max_steps: number;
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
export const isCompetitionMap = (level: Draft) => level.competition?.mode === "survival" &&
  Number.isInteger(level.players) && level.players >= 2 && level.players <= MAX_PLAYERS &&
  level.starts.length === level.players;

export function defaultRules(freeCells: number, placedFood = 0): CompetitionRules {
  const capacity = Math.max(0, Math.min(100, freeCells));
  const initial = Math.min(capacity, Math.max(placedFood, 10));
  return { mode: "survival", length_advantage: false, food_initial: initial, food_minimum: initial,
    food_maximum: initial, food_period: 0,
    energy: null, respawn_delay: null, food_goal: null };
}

export function toSurvival(draft: Draft): Draft {
  const existing = draft.competition;
  const capacity = draft.width * draft.height - draft.obstacles.length - draft.players * draft.length;
  const rules = defaultRules(capacity, draft.food.length);
  const apples = existing && existing.mode === "survival"
    ? Math.max(draft.food.length, Math.min(existing.food_initial, Math.min(capacity, 100))) : rules.food_initial;
  return { ...draft, competition: { ...rules, food_initial: apples, food_minimum: apples, food_maximum: apples },
    objective: { kind: "score" }, food_target: 0, refill_food: false, last_survivor: false };
}

export const blankLevel = (): Draft => ({
  title: "", description: "", difficulty: "beginner", loops: false, conditions: false, logic: false,
  starter: "", vision_size: 11, writing_seconds: 120, width: 40, height: 40, players: 2, length: 3, max_steps: 500,
  ticks_per_second: 4, food_target: 0, refill_food: false, seed: 42, last_survivor: false,
  competition: defaultRules(1594),
  objective: { kind: "score" }, obstacles: [], food: [],
  starts: [{ cell: { x: 8, y: 8 }, direction: "right" }, { cell: { x: 31, y: 31 }, direction: "left" }],
});

export const key = ({ x, y }: Point) => x + "," + y;
export const inside = (draft: Draft, { x, y }: Point) => x >= 0 && y >= 0 && x < draft.width && y < draft.height;
export function body(start: Start, length: number) {
  const [dx, dy] = headingVectors[start.direction];
  return Array.from({ length }, (_, i) => ({ x: start.cell.x - dx * i, y: start.cell.y - dy * i }));
}

// При изменении размера ручная разметка сохраняется, а старты можно расставить заново отдельным действием.
export function resizeMap(draft: Draft, width: number, height: number) {
  if (![width, height].every(n => Number.isInteger(n) && n >= 4 && n <= 40))
    return { issue: "Ширина и высота должны быть целыми числами от 4 до 40.", startsOutside: 0 };
  const resized = { ...draft, width, height };
  const goal = draft.objective.kind === "reach" ? draft.objective.cell : null;
  if ([...draft.obstacles, ...draft.food, ...(goal ? [goal] : [])].some(p => !inside(resized, p)))
    return { issue: "Размер не изменён: за границей оказались бы препятствия, яблоки или цель. Перемести или удали их вручную и попробуй снова.", startsOutside: 0 };
  const startsOutside = draft.starts.filter(start => [...body(start, draft.length), firstCell(start)].some(p => !inside(resized, p))).length;
  return { issue: "", startsOutside };
}

function firstCell(start: Start) {
  const [dx, dy] = headingVectors[start.direction];
  return { x: start.cell.x + dx, y: start.cell.y + dy };
}

export function mapIssue(draft: Draft): string {
  if (!Number.isInteger(draft.width) || !Number.isInteger(draft.height) ||
      draft.width < 4 || draft.width > 40 || draft.height < 4 || draft.height > 40) return "Размер поля должен быть от 4 до 40 клеток.";
  if (!Number.isInteger(draft.vision_size) || draft.vision_size < 3 || draft.vision_size > 41 || draft.vision_size % 2 !== 1)
    return "Сторона квадрата обзора должна быть нечётным целым числом от 3 до 41.";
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
  if (rules) {
    if (legacyRules(rules)) return "Для новой карты доступны только правила выживания.";
    if (!validNumber(rules.food_initial, draft.food.length, Math.min(100, free)))
      return "Укажи общее количество яблок: не меньше размещённых на карте и не больше 100 или числа свободных клеток.";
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

export function adminRequest<T>(path: string, method = "GET", data?: unknown, signal?: AbortSignal): Promise<T> {
  return requestJson("/api/admin" + path, method, data, true, false, signal);
}

export function previewClient(level: Draft): TrainingClient {
  const sessionPath = (id: string) => "/preview/sessions/" + id;
  return {
    check: (_id, source) => adminRequest<{ valid: true }>("/preview/check", "POST", { level, source }),
    create: (_id, source) => adminRequest<Session>("/preview/sessions", "POST", { level, source }),
    current: (id, signal) => adminRequest<Session>(sessionPath(id), "GET", undefined, signal),
    step: (id, signal) => adminRequest<Session>(sessionPath(id) + "/step", "POST", undefined, signal),
    codeStep: (id, signal) => adminRequest<Session>(sessionPath(id) + "/code-step", "POST", undefined, signal),
    restart: (id, source) => adminRequest<Session>(sessionPath(id) + "/restart", "POST", { source }),
    finish: id => adminRequest<void>(sessionPath(id), "DELETE"),
  };
}

export const previewDetail = (level: Draft) => adminRequest<LevelDetail>("/preview", "POST", level);
