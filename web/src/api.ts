// Типы JSON-ответов сервера и функции HTTP-запросов веб-клиента.

export type Point = { x: number; y: number };
export type Board = {
  width: number; height: number; tick: number;
  obstacles: Point[]; food: Point[];
  winner?: number | null;
  snakes: { id: number; name: string; segments: Point[]; direction: "up" | "right" | "down" | "left"; score: number; food_eaten: number; alive: boolean; steps_alive?: number; energy?: number; deaths?: number; respawns?: number; death_reason?: string | null; retained?: boolean; waiting_respawn?: boolean }[];
};
export type Level = { id: string; title: string; difficulty: string; description: string; criterion: string; max_steps: number; starter: string };
export type Command = { category: string; name: string; description: string; example: string; fragment: boolean };
export type LevelDetail = Level & { commands: Command[]; goal: Point | null; board: Board; ticks_per_second?: number; score_mode?: boolean; solution?: string };
export type Diagnostic = { kind: string; line: number; column: number; message: string };
export type Session = {
  id: string; board: Board; finished: boolean; success: boolean;
  collision: string | null; diagnostic: Diagnostic | null;
  move_line: number | null; effect: "food" | "collision" | null;
  placements: { snake_id: number; place: number }[];
};

export class RequestError extends Error {
  constructor(message: string, readonly status: number, readonly diagnostic?: Diagnostic) { super(message); }
}

export async function requestJson<T>(path: string, method = "GET", payload?: unknown, admin = false, participant = false): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      headers: {
        ...(payload === undefined ? {} : { "Content-Type": "application/json" }),
        ...(admin ? { "x-arena-admin": "1" } : {}),
        ...(participant ? { "x-arena-participant": "1" } : {}),
      },
      body: payload === undefined ? undefined : JSON.stringify(payload),
      signal: AbortSignal.timeout(8000),
    });
  } catch {
    throw new RequestError("Нет связи с сервером. Проверь подключение и повтори попытку.", 0);
  }
  if (response.status === 204) return undefined as T;
  const data = await response.json().catch(() => null);
  if (!response.ok || !data) {
    throw new RequestError(data?.message ?? "Сервер тренировки недоступен. Повтори попытку.", response.status, data?.diagnostic);
  }
  return data as T;
}

function request<T>(path: string, method = "GET", source?: string): Promise<T> {
  return requestJson("/api/training" + path, method, source === undefined ? undefined : { source });
}

export const api = {
  levels: () => request<Level[]>("/levels"),
  level: (id: string) => request<LevelDetail>("/levels/" + id),
  check: (id: string, source: string) => request<{ valid: true }>(`/levels/${id}/check`, "POST", source),
  opponents: () => request<[string, string][]>("/opponents"),
  create: (id: string, source: string) => request<Session>(`/levels/${id}/sessions`, "POST", source),
  current: (id: string) => request<Session>(`/sessions/${id}`),
  step: (id: string) => request<Session>(`/sessions/${id}/step`, "POST"),
  restart: (id: string, source: string) => request<Session>(`/sessions/${id}/restart`, "POST", source),
  finish: (id: string) => request<void>(`/sessions/${id}`, "DELETE"),
};
export type TrainingClient = Pick<typeof api, "check" | "create" | "current" | "step" | "restart" | "finish">;
