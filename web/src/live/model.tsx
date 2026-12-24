// Клиентские модели соревнования, получение снимков и отображение серверного таймера.

import { useEffect, useState } from "react";
import { requestJson, RequestError, type Board, type LevelDetail, type Point, type Session, type TrainingClient } from "../api";

export type Phase = "draft" | "lobby" | "writing" | "frozen" | "countdown" | "match" | "results" | "finished";
export type Draft = { revision: number; source: string | null; saved_ms: number | null; ready: boolean; error: string | null };
export type Player = { id: number; name: string; connected: boolean; ready: boolean; status: string; saved_ms: number | null };
export type ResultRow = { contestant_id: number; name: string; place: number | null; score: number; length: number; food: number; steps: number; reason: string; algorithm_error: boolean; winner: boolean; tournament_points?: number | null; details?: { mode: string; rules_version?: number; alive?: boolean; initial_length: number; max_length: number; deaths: number; respawns: number; occupied_cells: number | null } | null };
export function resultStatus(row: ResultRow) {
  if (row.algorithm_error || row.place === null) return "Не допущен";
  if (row.details?.alive === true) return "Жив";
  if (row.details?.alive === false) return "Погиб";
  return "—";
}
export function canonicalResult(row: ResultRow) { return (row.details?.rules_version ?? 0) >= 2; }
export type Snapshot = {
  event: { id: number; code: string; title: string; description: string; players: number; phase: Phase; ordinal: number; round_count: number;
    deadline_ms: number | null; paused_ms: number | null; interrupted: boolean };
  round: { title: string; description: string; seconds: number; vision_size: number; hz: number; mode?: string; max_steps?: number; goal: Point | null } | null;
  participants: Player[]; ready: number; me: number | null; draft: Draft | null; own_error: string | null;
  arena: Board | null; results: ResultRow[]; totals: { name: string; points: number; place: number }[]; server_ms: number; join_origin?: string | null;
};
export const phaseLabel: Record<Phase, string> = {
  draft: "Черновик", lobby: "Ожидание участников", writing: "Подготовка алгоритмов к раунду",
  frozen: "Проверка решений", countdown: "До старта матча", match: "Матч",
  results: "Результаты раунда", finished: "Соревнование завершено",
};
export const playerStatus: Record<string, string> = {
  empty: "Нет черновика", saved: "Черновик сохранён", ready: "Готово", pending: "Проверяется",
  eligible: "Допущен", invalid: "Ошибка исходника", missing: "Нет решения",
};
export const persona = {
  join: (code: string, name: string) => requestJson<{ id: number }>("/api/contest/join", "POST", { code, name }, false, true),
  work: (id: string) => requestJson<LevelDetail>(`/api/contest/${id}/work`),
  save: (id: string, ordinal: number, revision: number, source: string, submit: boolean) =>
    requestJson<Draft>(`/api/contest/${id}/draft`, "PUT", { ordinal, revision, source, submit }, false, true),
};
export function practiceClient(id: string, ordinal: number): TrainingClient {
  const root = `/api/contest/${id}/practice`;
  const sessions = "/api/contest/practice/sessions/";
  return {
    check: (_level, source) => requestJson(root + "/check", "POST", { ordinal, source }, false, true),
    create: (_level, source) => requestJson<Session>(root + "/sessions", "POST", { ordinal, source }, false, true),
    current: (id, signal) => requestJson<Session>(sessions + id, "GET", undefined, false, true, signal),
    step: (id, signal) => requestJson<Session>(sessions + id + "/step", "POST", undefined, false, true, signal),
    codeStep: (id, signal) => requestJson<Session>(sessions + id + "/code-step", "POST", undefined, false, true, signal),
    restart: (id, source) => requestJson<Session>(sessions + id + "/restart", "POST", { source }, false, true),
    finish: id => requestJson<void>(sessions + id, "DELETE", undefined, false, true),
  };
}
// Получает начальное состояние по HTTP и дальнейшие обновления по WebSocket с переподключением.
export function useLive(path: string, websocket: string) {
  // Binding: новое состояние сервера автоматически обновляет экран React.
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [received, setReceived] = useState(0);
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    let live = false;
    let terminal = false;
    let socket: WebSocket | undefined;
    let retry = 0;
    const accept = (data: Snapshot) => {
      setSnapshot(previous => previous?.arena && data.arena && previous.event.ordinal === data.event.ordinal
        && previous.arena.tick === data.arena.tick ? { ...data, arena: previous.arena, round: previous.round } : data);
      setReceived(performance.now()); setError("");
    };
    async function read() {
      try {
        const data = await requestJson<Snapshot>(path);
        if (active && !live) accept(data);
      } catch (failure) {
        if (!active || live) return;
        terminal = failure instanceof RequestError && [401, 403, 404].includes(failure.status);
        if (terminal) setSnapshot(undefined);
        setError((failure as Error).message);
      }
    }
    function connect() {
      if (!active || terminal) return;
      const url = new URL(websocket, location.href);
      url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      socket = new WebSocket(url);
      socket.onmessage = event => {
        if (!active) return;
        try { const data = JSON.parse(event.data) as Snapshot; live = true; setConnected(true); accept(data); } catch { socket?.close(); }
      };
      socket.onclose = () => {
        if (!active) return;
        live = false; setConnected(false);
        void read();
        retry = window.setTimeout(connect, 1200);
      };
    }
    setSnapshot(undefined); setConnected(false);
    void read();
    connect();
    return () => { active = false; clearTimeout(retry); socket?.close(); };
  }, [path, websocket]);
  return { snapshot, received, connected, error };
}
// Вычисляет видимый остаток времени по серверному дедлайну и времени получения снимка.
export function Clock({ snapshot, received }: { snapshot: Snapshot; received: number }) {
  const [now, setNow] = useState(performance.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(performance.now()), 100);
    return () => window.clearInterval(timer);
  }, []);
  const { deadline_ms, paused_ms, phase } = snapshot.event;
  const millis = paused_ms ?? (deadline_ms === null ? 0 : deadline_ms - snapshot.server_ms - Math.max(now - received, 0));
  const seconds = Math.max(0, Math.ceil(millis / 1000));
  return <span className="competition-clock" aria-label="Оставшееся время">{phase === "countdown" ? Math.max(1, seconds)
    : `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`}</span>;
}
