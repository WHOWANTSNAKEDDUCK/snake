import { requestJson, type Command, type Session } from "./api";

export type DemoConfig = {
  width: number; height: number; food_count: number; vision_size: number; max_steps: number; seed: number;
};
export type DemoDefaults = { config: DemoConfig; sources: string[]; commands: Command[] };
export type DemoView = Pick<Session, "id" | "board" | "observation" | "decision" | "finished" | "diagnostic" | "effect" | "placements"> & {
  config: DemoConfig; selected_id: number; sources: string[];
};
const root = "/api/demo";
function call<T>(path: string, method = "GET", data?: unknown, signal?: AbortSignal) {
  return requestJson<T>(root + path, method, data, false, false, signal);
}
export const demoApi = {
  defaults: (signal?: AbortSignal) => call<DemoDefaults>("/defaults", "GET", undefined, signal),
  create: (config: DemoConfig, sources: string[]) => call<DemoView>("/sessions", "POST", { config, sources }),
  focus: (id: string, snake: number, signal?: AbortSignal) => call<DemoView>("/sessions/" + id + "?snake_id=" + snake, "GET", undefined, signal),
  advance: (id: string, snake: number, code: boolean, signal?: AbortSignal) =>
    call<DemoView>("/sessions/" + id + (code ? "/code-step" : "/step"), "POST", { snake_id: snake }, signal),
  apply: (id: string, snake: number, source: string, signal?: AbortSignal) =>
    call<DemoView>("/sessions/" + id + "/programs/" + snake, "PUT", { source }, signal),
  finish: (id: string) => call<void>("/sessions/" + id, "DELETE"),
};
