// Независимая демонстрационная арена: отдельный алгоритм у каждой змейки.
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { BookOpen, Check, Gauge, ListOrdered, Pause, Play, RotateCcw, SkipForward } from "lucide-react";
import { Brand } from "./Brand";
import { ArenaCanvas, colorForSnake } from "./Canvas";
import { Editor, type EditorHandle } from "./Editor";
import { ArenaSettingsPanel, VisionPanel, VariablesPanel, defaultArenaSettings, type ArenaSettings } from "./VisionPanel";
import { RequestError, type Board, type Diagnostic } from "./api";
import { demoApi, type DemoConfig, type DemoDefaults, type DemoView } from "./demoApi";
import "./training-v2.css";
import "./demo.css";

const preset: DemoConfig = { width: 30, height: 30, food_count: 10, vision_size: 11, max_steps: 500, seed: 42 };
const number = (value: number) => Number.isNaN(value) ? "" : value;
type ViewTab = "arena" | "vision" | "variables";
type Busy = "" | "create" | "focus" | "step" | "apply";

function configError(config: DemoConfig, count: number) {
  const valid = (value: number, min: number, max: number) => Number.isInteger(value) && value >= min && value <= max;
  if (!valid(config.width, 4, 40) || !valid(config.height, 4, 40)) return "Размер поля: целые числа от 4 до 40.";
  if (!valid(count, 1, 8)) return "На арене может быть от 1 до 8 змеек.";
  if (config.width * config.height < 4 * count) return "Не хватает клеток для тел и безопасных первых ходов змеек.";
  if (!valid(config.vision_size, 3, 41) || config.vision_size % 2 !== 1) return "Обзор: нечётное число от 3 до 41.";
  if (!valid(config.food_count, 0, Math.min(100, config.width * config.height - 3 * count))) return "Количество яблок не должно превышать число свободных клеток (максимум 100).";
  return "";
}

function snakeStatus(item: Board["snakes"][number]) {
  if (item.alive) return "Жива";
  return item.death_reason === "BotFailure" || item.death_reason === "Алгоритм не выдал допустимый ход." ? "Ошибка алгоритма" : "Погибла";
}

export default function Demo() {
  const [defaults, setDefaults] = useState<DemoDefaults>();
  const [config, setConfig] = useState<DemoConfig>(preset);
  const [count, setCount] = useState(4);
  const [drafts, setDrafts] = useState<string[]>([]);
  const [view, setView] = useState<DemoView>();
  const [selected, setSelected] = useState(1);
  const [playing, setPlaying] = useState(false);
  const [busy, setBusy] = useState<Busy>("");
  const [speed, setSpeed] = useState(1);
  const [tab, setTab] = useState<ViewTab>("arena");
  const [settings, setSettings] = useState<ArenaSettings>({ ...defaultArenaSettings, mode: "whole" });
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [diagnostics, setDiagnostics] = useState<Record<number, Diagnostic | undefined>>({});
  const [syncNeeded, setSyncNeeded] = useState(false);
  const [retry, setRetry] = useState(0);
  const selectedRef = useRef(1);
  const applied = useRef<string[]>([]);
  const sessionId = useRef<string | undefined>(undefined);
  const request = useRef<AbortController | null>(null);
  const alive = useRef(true);
  const editor = useRef<EditorHandle>(null);
  const workspace = useRef<HTMLDivElement>(null);
  const viewBody = useRef<HTMLDivElement>(null);
  const delay = 250 / speed;

  function cancel() {
    request.current?.abort();
    request.current = null;
  }

  function retire() {
    cancel();
    const id = sessionId.current;
    sessionId.current = undefined;
    if (id) void demoApi.finish(id).catch(() => undefined);
  }

  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; retire(); };
  }, []);

  useLayoutEffect(() => {
    const element = workspace.current;
    if (!element) return;
    const fit = () => element.style.setProperty("--workspace-height", Math.max(360, Math.floor(window.innerHeight - Math.max(0, element.getBoundingClientRect().top + window.scrollY) - 16)) + "px");
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(document.body);
    window.addEventListener("resize", fit);
    return () => { observer.disconnect(); window.removeEventListener("resize", fit); };
  }, [Boolean(view)]);

  useLayoutEffect(() => {
    if (viewBody.current) viewBody.current.scrollTop = 0;
  }, [tab]);

  async function perform(kind: Exclude<Busy, "">, action: (signal: AbortSignal, active: () => boolean) => Promise<void>, snake?: number) {
    if (request.current) return;
    const controller = new AbortController();
    request.current = controller;
    const active = () => alive.current && request.current === controller && !controller.signal.aborted;
    setBusy(kind);
    setError("");
    try { await action(controller.signal, active); }
    catch (failure) {
      if (!active()) return;
      setPlaying(false);
      if (kind === "focus" || kind === "step" || (kind === "apply" && failure instanceof RequestError && failure.status === 0)) setSyncNeeded(true);
      const diagnostic = failure instanceof RequestError ? failure.diagnostic : undefined;
      if (snake && diagnostic) setDiagnostics(previous => ({ ...previous, [snake]: diagnostic }));
      setError(diagnostic ? "Строка " + diagnostic.line + ", столбец " + diagnostic.column + ": " + diagnostic.message : (failure as Error).message);
    } finally {
      if (active()) { request.current = null; setBusy(""); }
    }
  }

  function rebuild(nextConfig: DemoConfig, sources: string[], nextSelected: number) {
    const issue = configError(nextConfig, sources.length);
    if (issue) { setError(issue); return; }
    if (request.current) return;
    const previous = sessionId.current;
    setPlaying(false); setMessage("");
    // Сохраняем старое поле до подтверждённого создания нового. Неподходящий размер не сбросит матч.
    void perform("create", async (_signal, active) => {
      const next = await demoApi.create(nextConfig, sources);
      if (!active()) { void demoApi.finish(next.id).catch(() => undefined); return; }
      sessionId.current = next.id;
      if (previous && previous !== next.id) void demoApi.finish(previous).catch(() => undefined);
      selectedRef.current = nextSelected;
      setSelected(nextSelected);
      setSyncNeeded(false); setDiagnostics({});
      next.sources.forEach((source, i) => { applied.current[i] = source; });
      setView(next);
      setMessage("Арена готова. У каждой змейки свой алгоритм.");
    });
  }

  useEffect(() => {
    if (defaults) return;
    const controller = new AbortController();
    demoApi.defaults(controller.signal).then(result => {
      if (!alive.current || controller.signal.aborted) return;
      setDefaults(result);
      setConfig(result.config);
      setDrafts(result.sources);
      applied.current = [...result.sources];
      rebuild(result.config, result.sources.slice(0, 4), 1);
    }).catch(failure => { if (!controller.signal.aborted && alive.current) setError(failure.message); });
    return () => controller.abort();
  }, [retry]);

  // Любой запрос завершается атомарно. Выбор новой змейки обновляет панель через GET,
  // не изменяя доску и не запускает лишний игровой шаг.
  useEffect(() => {
    if (!view || busy || syncNeeded || view.selected_id === selected) return;
    const id = view.id, snake = selected;
    void perform("focus", async (signal, active) => {
      const next = await demoApi.focus(id, snake, signal);
      if (active()) setView(next);
    }, snake);
  }, [view, selected, busy, syncNeeded]);

  function advance(code: boolean) {
    if (!view || view.finished || view.selected_id !== selectedRef.current || syncNeeded) return;
    const snake = selectedRef.current, id = view.id;
    void perform("step", async (signal, active) => {
      const next = await demoApi.advance(id, snake, code, signal);
      if (!active()) return;
      setView(next);
      if (next.finished) setPlaying(false);
    }, snake);
  }

  useEffect(() => {
    if (!playing || !view || view.finished || busy || syncNeeded || view.selected_id !== selected) return;
    const timer = window.setTimeout(() => advance(false), delay);
    return () => window.clearTimeout(timer);
  }, [playing, view, busy, selected, syncNeeded, delay]);

  function choose(id: number) {
    if (id === selectedRef.current) return;
    selectedRef.current = id;
    setSelected(id);
    setError(""); setMessage("");
  }

  function applyCode() {
    if (!view || playing || busy) return;
    const snake = selectedRef.current, source = drafts[snake - 1] ?? "";
    void perform("apply", async (signal, active) => {
      const next = await demoApi.apply(view.id, snake, source, signal);
      if (!active()) return;
      next.sources.forEach((value, i) => { applied.current[i] = value; });
      setView(next);
      setDiagnostics(previous => ({ ...previous, [snake]: undefined }));
      setMessage("Алгоритм змейки №" + snake + " применён. Тик не изменился.");
    }, snake);
  }

  function updateArena() {
    if (!defaults || busy) return;
    const issue = configError(config, count);
    if (issue) { setError(issue); return; }
    // Черновики не теряются: имеющиеся применённые решения сохраняются, новые змейки получают примеры.
    const sources = Array.from({ length: count }, (_, index) => applied.current[index] ?? defaults.sources[index]);
    rebuild(config, sources, Math.min(selected, count));
  }

  function sync() {
    if (!view) return;
    void perform("focus", async (signal, active) => {
      const next = await demoApi.focus(view.id, selectedRef.current, signal);
      if (active()) { setView(next); setSyncNeeded(false); }
    });
  }

  const focused = view?.selected_id === selected ? view : undefined;
  const snake = view?.board.snakes.find(item => item.id === selected);
  const decision = focused?.decision;
  const observation = focused?.observation;
  const edited = (drafts[selected - 1] ?? "") !== (view?.sources[selected - 1] ?? "");
  const unApplied = view?.sources.some((source, i) => drafts[i] !== source) ?? false;
  const diagnostic = diagnostics[selected] ?? (edited ? undefined : focused?.diagnostic ?? undefined);
  const configChanged = view && (count !== view.sources.length || Object.keys(config).some(key => config[key as keyof DemoConfig] !== view.config[key as keyof DemoConfig]));
  const leaders = view ? [...view.board.snakes].sort((a,b) => {
    const rank = (id: number) => view.placements.find(row => row.snake_id === id)?.place ?? 99;
    return rank(a.id) - rank(b.id);
  }) : [];
  const winners = view?.finished ? leaders.filter(item => item.alive && view.placements.find(row => row.snake_id === item.id)?.place === 1) : [];
  return <>
    <header className="top workspace-top"><div className="shell top-inner"><Brand /><nav className="workspace-header-links" aria-label="Разделы"><a className="link-button" href="/textbook" target="_blank" rel="noopener noreferrer"><BookOpen size={16}/> Учебник</a><a className="link-button" href="/">На главную</a></nav></div></header>
    <main className="shell demo-page">
      <div className="demo-heading"><div><div className="breadcrumb">Независимый демонстрационный режим</div><h1>Демо-арена</h1></div><p>Настрой поле и сравни алгоритмы до восьми змеек.</p></div>
      <section className="panel demo-config" aria-label="Настройки демонстрационной арены">
        {([["width", "Ширина", 4, 40, 1], ["height", "Высота", 4, 40, 1], ["food_count", "Яблоки", 0, 100, 1], ["vision_size", "Обзор", 3, 41, 2]] as const).map(([field, label, min, max, step]) =>
          <label key={field}>{label}<input type="number" min={min} max={max} step={step} value={number(config[field])}
            onChange={event => setConfig(previous => ({ ...previous, [field]: event.target.valueAsNumber }))} /></label>)}
        <label>Змейки<input type="number" min={1} max={8} step={1} value={number(count)} onChange={event => setCount(event.target.valueAsNumber)} /></label>
        <div className="demo-config-hint">{configChanged ? "Новые параметры сбросят матч. Черновики сохранятся." : "Яблоки появляются на свободных клетках."}</div>
        <button className="demo-primary" disabled={!defaults || !!busy} onClick={updateArena}>Создать / обновить арену</button>
      </section>
      {error && <p className="demo-alert" role="alert">{error}{!defaults && <button onClick={() => setRetry(n => n + 1)}>Повторить</button>}</p>}
      {!view ? <div className="panel demo-loading" role="status">{busy === "create" || !defaults && !error ? "Создаём арену…" : "Укажи параметры и создай арену."}</div> : <>
        <div className="demo-snakes" role="group" aria-label="Выбрать змейку">
          {view.board.snakes.map(item => <button key={item.id} type="button" onClick={() => choose(item.id)} disabled={busy === "create"} aria-pressed={selected === item.id}
            aria-label={"Змейка №" + item.id} style={{ "--snake-color": colorForSnake(item.id - 1) } as CSSProperties}>
            <i aria-hidden="true"/><strong>Змейка {item.id}</strong> <small>{snakeStatus(item)} · {item.length ?? item.segments.length}</small>
            {drafts[item.id - 1] !== view.sources[item.id - 1] && <span className="demo-unsaved" title="Есть неприменённые изменения">●</span>}
          </button>)}
        </div>
        <div ref={workspace} className="workspace workspace-debug demo-workspace">
          <section className="panel editor-panel" aria-label="Код выбранной змейки">
            <div className="panel-heading"><h2><i className="demo-color" style={{ backgroundColor: colorForSnake(selected - 1) }} /> Алгоритм змейки {selected}</h2><small>{playing ? "Только чтение" : edited ? "Черновик" : "Применён"}</small></div>
            <div className="editor-surface">
              <Editor key={selected} initial={drafts[selected - 1] ?? ""} editorRef={editor} commands={defaults?.commands} readOnly={playing || busy === "apply" || busy === "create"}
                marks={{ error: diagnostic?.line, column: diagnostic?.column, move: edited ? undefined : decision?.line ?? undefined }}
                onChange={value => {
                  setDrafts(all => all.map((old, i) => i === selected - 1 ? value : old));
                  setDiagnostics(previous => ({ ...previous, [selected]: undefined }));
                  setMessage(""); setError("");
                }} />
            </div>
            <div className="editor-toolbar">
              <span className="save-status">{playing ? "Поставь на паузу, чтобы изменить код." : edited ? "Черновик пока не участвует в матче." : "Текущий алгоритм применяется."}</span>
              <button disabled={playing || !!busy || syncNeeded} onClick={applyCode}><Check size={16}/> Проверить и применить</button>
            </div>
            {diagnostic && <div className="report error"><button className="diagnostic" onClick={() => editor.current?.focusAt(diagnostic.line, diagnostic.column)}>Строка {diagnostic.line}, столбец {diagnostic.column}: {diagnostic.message}</button></div>}
            {message && <div className="report info" role="status">{message}</div>}
          </section>
          <section className="panel arena-panel" aria-label="Общая демонстрационная арена">
            <div className="panel-heading workspace-view-tabs" role="group" aria-label="Вид отладки">
              {([["arena", "Арена"], ["vision", "Глазами змейки"], ["variables", "Переменные"]] as const).map(([id,title]) => <button key={id} type="button" aria-pressed={tab === id} onClick={() => setTab(id)}>{title}</button>)}
            </div>
            <div className="arena-content">
              <div className="controls">
                <button className="primary" disabled={!playing && (!!busy || view.finished || syncNeeded)} onClick={() => setPlaying(value => !value)}>
                  {playing ? <Pause size={17}/> : <Play size={17}/>} {playing ? "Пауза" : view.board.tick > 0 ? "Продолжить" : "Запустить"}</button>
                <button disabled={playing || !!busy || view.finished || !focused || syncNeeded} onClick={() => advance(false)}><SkipForward size={16}/> Шаг игры</button>
                <button disabled={playing || !!busy || view.finished || !snake?.alive || !focused || syncNeeded} onClick={() => advance(true)}><ListOrdered size={16}/> Шаг кода</button>
                <button disabled={!!busy} aria-label="Перезапустить все" title="Перезапустить все" onClick={() => rebuild(view.config, view.sources, selected)}><RotateCcw size={16}/></button>
                <label className="speed"><Gauge size={16}/><span>Скорость</span><select aria-label="Скорость" value={speed} onChange={e => setSpeed(Number(e.target.value))}>
                  {[.25,.5,1,2,4].map(rate => <option key={rate} value={rate}>{rate.toLocaleString("ru")}×</option>)}</select></label>
              </div>
              <p className="workspace-tick" role="status">Тик: {view.board.tick} / {view.config.max_steps}{decision && <> · Инструкция {decision.instruction ?? 0}{decision.line ? " · строка " + decision.line : ""}{decision.default_forward ? " · вперёд по умолчанию" : decision.movement ? " · " + decision.movement : ""}{decision.complete === false && " · тик не завершён"}</>}
                {busy === "create" && " · Создаём новую арену…"}{unApplied && <span className="demo-unsaved"> · Есть неприменённые черновики</span>}{!focused && " · Обновляем обзор…"}</p>
              {syncNeeded && <button className="sync" disabled={!!busy} onClick={sync}>Обновить состояние</button>}
              {view.finished && <div className="demo-result"><strong>{winners && winners.length > 1 ? "Ничья: " + winners.map(item => "№" + item.id).join(", ") : winners?.length === 1 ? "Победила змейка №" + winners[0].id : "Матч завершён без победителя"}</strong>
                <details><summary>Итоги матча</summary><ul>{leaders.map(item => <li key={item.id}>Место {view.placements.find(row => row.snake_id === item.id)?.place ?? "—"} · №{item.id} · {snakeStatus(item)} · длина {item.length ?? item.segments.length} · тики {item.steps_alive ?? 0}</li>)}</ul></details></div>}
              <div className="workspace-view-body" ref={viewBody}>
                <div hidden={tab !== "arena"}>
                  <ArenaSettingsPanel settings={settings} onChange={setSettings}/>
                  <div className="board-frame" style={{ "--board-aspect": view.board.width / view.board.height } as CSSProperties}>
                    <ArenaCanvas board={view.board} goal={null} effect={view.effect} duration={playing ? delay : 160} runId={view.id} observation={observation} settings={settings} selectedSnakeId={selected}/>
                  </div>
                </div>
                <div hidden={tab !== "vision"}><VisionPanel current={observation} previous={decision?.observation} boardTick={view.board.tick} alive={snake?.alive !== false} subjectKey={view.id + ":" + selected}/></div>
                <div hidden={tab !== "variables"}><VariablesPanel decision={decision} currentTick={view.board.tick} runId={view.id + ":" + selected}/></div>
              </div>
            </div>
          </section>
        </div>
      </>}
    </main>
  </>;
}
