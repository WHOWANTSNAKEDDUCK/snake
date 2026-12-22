// Каталог тренировок и общее рабочее место с редактором, справочником и ареной.

import { useMemo, useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, BookOpen, Check, ChevronDown, CheckCircle2, CodeXml, Flag, Gauge, Play, Pause, RotateCcw, SkipForward, Square } from "lucide-react";
import { api, requestJson, RequestError, type Command, type Diagnostic, type Level, type LevelDetail, type Session, type TrainingClient } from "./api";
import { Brand } from "./Brand";
import { ArenaCanvas } from "./Canvas";
import { Editor, type EditorHandle } from "./Editor";

export function Training() {
  const [levels, setLevels] = useState<Level[]>([]);
  const [id, setId] = useState("first");
  const [level, setLevel] = useState<LevelDetail>();
  const [error, setError] = useState("");
  const [retry, setRetry] = useState(0);
  const [opponents, setOpponents] = useState(0);
  const [botSources, setBotSources] = useState<[string, string][]>([]);
  const [examplesError, setExamplesError] = useState("");
  const heading = useRef<HTMLHeadingElement>(null);
  const focusLesson = useRef(false);
  const nextLevel = levels[levels.findIndex(item => item.id === id) + 1];
  const competitive = id.startsWith("contest-");
  const client = useMemo(() => ({
    ...api, create: (levelId: string, source: string) => requestJson<Session>(
      "/api/training/levels/" + levelId + "/sessions", "POST", { source, opponents }),
  }), [opponents]);
  useEffect(() => {
    let active = true;
    setError("");
    Promise.all([api.levels(), api.level(id)]).then(([all, detail]) => {
      if (active) { setLevels(all); setLevel(detail); }
    }).catch((failure: Error) => { if (active) setError(failure.message); });
    return () => { active = false; };
  }, [id, retry]);

  useEffect(() => {
    if (level && focusLesson.current) {
      focusLesson.current = false;
      heading.current?.focus();
    }
  }, [level]);

  function selectLevel(nextId: string) {
    if (nextId === id) return;
    focusLesson.current = true;
    setLevel(undefined);
    setId(nextId);
  }

  return <>
    <header className="top"><div className="shell top-inner">
      <Brand />
      <a className="link-button" href="/join">К соревнованию</a>
    </div></header>
    <main className="shell">
      <div className="lesson">
        <div>
          <div className="breadcrumb">Тренировка <span>/</span> {level?.difficulty ?? "Уровни"}</div>
          <h1 ref={heading} tabIndex={-1}>{level?.title ?? "Тренировка"}</h1>
          {level && <p>{level.description}</p>}
        </div>
        <label className="level-select"><span>Уровень</span><span className="select-wrap">
          <select value={id} onChange={event => selectLevel(event.target.value)} disabled={!levels.length}>
            {levels.map(item => <option value={item.id} key={item.id}>{item.difficulty} · {item.title}</option>)}
          </select><ChevronDown size={16} aria-hidden="true" />
        </span></label>
      </div>
      {error ? <div className="load-error" role="alert">{error} <button onClick={() => setRetry(retry + 1)}>Повторить</button></div>
        : level ? <>
          {competitive && <div className="training-opponents">
            <label>Соперники <input type="number" min={0} max={29} value={opponents}
              onChange={event => setOpponents(Math.max(0, Math.min(29, Math.trunc(Number(event.target.value)) || 0)))} list="opponent-counts" /></label>
            <datalist id="opponent-counts">{[0, 1, 3, 7, 15, 29].map(count => <option key={count} value={count} />)}</datalist>
            <details onToggle={event => { if (event.currentTarget.open && !botSources.length) void api.opponents().then(sources => { setBotSources(sources); setExamplesError(""); }).catch(() => setExamplesError("Не удалось загрузить примеры. Открой список ещё раз.")); }}>
              <summary>Алгоритмы соперников</summary>
              {examplesError && <p role="status">{examplesError}</p>}
              {botSources.map(([title, source]) => <details key={title}><summary>{title}</summary><pre>{source}</pre></details>)}
            </details>
          </div>}
          <Workspace key={competitive ? level.id + ":" + opponents : level.id} level={level} client={competitive ? client : api} onNext={nextLevel ? () => selectLevel(nextLevel.id) : undefined} />
        </> : <p role="status">Загружаем тренировку…</p>}
    </main>
  </>;
}

function readDraft(level: LevelDetail) {
  try { return localStorage.getItem("arena-draft:" + level.id) ?? level.starter; }
  catch { return level.starter; }
}

// Один компонент используется в тренировке, соревновании и предпросмотре карты.
export function Workspace({ level, client = api, localDraft = true, sourceChanged, draftStatus, submission, onNext }: {
  level: LevelDetail; client?: TrainingClient; localDraft?: boolean;
  sourceChanged?: (source: string) => void; draftStatus?: React.ReactNode; submission?: React.ReactNode; onNext?: () => void;
}) {
  // Binding: состояние текста связывает редактор, кнопки и отображение диагностики.
  const [code, setCode] = useState(() => localDraft ? readDraft(level) : level.starter);
  const [saved, setSaved] = useState(true);
  const [session, setSession] = useState<Session>();
  const [runSource, setRunSource] = useState("");
  const [playing, setPlaying] = useState(false);
  const [busy, setBusy] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [message, setMessage] = useState("");
  const [diagnostic, setDiagnostic] = useState<Diagnostic>();
  const [notice, setNotice] = useState<"info" | "error" | "success">("info");
  const [needsSync, setNeedsSync] = useState(false);
  const [runNumber, setRunNumber] = useState(0);
  const editor = useRef<EditorHandle>(null);
  const currentSource = useRef(code);
  const sessionId = useRef<string | undefined>(undefined);
  const alive = useRef(true);
  const locked = useRef(false);
  const stale = Boolean(session && code !== runSource);
  const delay = (level.ticks_per_second ? 1000 / level.ticks_per_second : 540) / speed;

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (sessionId.current) void client.finish(sessionId.current).catch(() => undefined);
    };
  }, []);

  function changeCode(value: string) {
    currentSource.current = value;
    sourceChanged?.(value);
    setCode(value);
    setDiagnostic(undefined);
    setMessage("");
    setPlaying(false);
    if (!localDraft) return;
    try { localStorage.setItem("arena-draft:" + level.id, value); setSaved(true); }
    catch { setSaved(false); }
  }

  // Блокирует параллельные запросы к одной тренировочной сессии и показывает ошибки.
  async function perform(action: () => Promise<void>, mayHaveStepped = false, source?: string) {
    // Синхронизация: у одной тренировки одновременно выполняется только один запрос.
    if (locked.current) return;
    locked.current = true;
    setBusy(true);
    try { await action(); }
    catch (error) {
      if (!alive.current) return;
      setPlaying(false);
      if (error instanceof RequestError && error.status === 404) {
        sessionId.current = undefined;
        setSession(undefined);
        setNeedsSync(false);
      } else if (mayHaveStepped) setNeedsSync(true);
      if (source !== undefined && source !== currentSource.current) return;
      const issue = error instanceof RequestError ? error.diagnostic : undefined;
      setDiagnostic(issue);
      setMessage(issue ? "" : error instanceof Error ? error.message : "Не удалось выполнить действие.");
      setNotice("error");
    } finally {
      locked.current = false;
      if (alive.current) setBusy(false);
    }
  }

  function apply(next: Session, source: string) {
    if (!alive.current) return;
    setSession(next);
    if (next.finished) setPlaying(false);
    if (source !== currentSource.current) return;
    setDiagnostic(next.diagnostic ?? undefined);
    const scored = level.score_mode && next.finished && !next.diagnostic;
    setNotice(next.success ? "success" : next.finished && !scored ? "error" : "info");
    const winner = next.board.snakes.find(snake => snake.id === next.board.winner);
    const result = winner ? `Победитель: ${winner.name}.` : "Без победителя.";
    setMessage(next.success ? "Задание выполнено!" : scored ? `Матч завершён. ${result}` : next.collision ?? (next.finished && !next.diagnostic ? "Шаги закончились. Попробуй изменить маршрут." : ""));
  }

  // Запускает новую версию программы или перезапускает существующую сессию.
  function start(mode: "play" | "reset" | "step") {
    const source = currentSource.current;
    setPlaying(false);
    void perform(async () => {
      const existing = sessionId.current;
      const next = existing ? await client.restart(existing, source) : await client.create(level.id, source);
      if (!alive.current) { void client.finish(next.id).catch(() => undefined); return; }
      sessionId.current = next.id;
      setRunSource(source);
      setRunNumber(number => number + 1);
      setNeedsSync(false);
      apply(next, source);
      if (source !== currentSource.current) return;
      if (mode === "step") apply(await client.step(next.id), source);
      if (mode === "play" && !next.finished) setPlaying(true);
    }, mode === "step", source);
  }

  function advance() {
    if (!session) { start("step"); return; }
    void perform(async () => apply(await client.step(session.id), runSource), true);
  }

  useEffect(() => {
    if (!playing || !session || session.finished || busy || stale || needsSync) return;
    const timer = window.setTimeout(advance, delay);
    return () => window.clearTimeout(timer);
  }, [playing, session, busy, stale, delay, needsSync]);

  const board = session?.board ?? level.board;
  const snake = board.snakes[0];
  const primary = playing ? "Пауза" : session && !session.finished && !stale ? "Продолжить" : "Запустить";
  const report = diagnostic ? `Строка ${diagnostic.line}, столбец ${diagnostic.column}. ${diagnostic.message}` : message;
  const passed = session?.success && !stale;
  return <div className="workspace">
    <section className="panel editor-panel" aria-label="Редактор">
      <div className="panel-heading"><h2><CodeXml size={18} /> Алгоритм</h2></div>
      <div className="editor-surface">
        <Editor initial={code} onChange={changeCode} editorRef={editor} marks={{ error: diagnostic?.line, move: stale ? undefined : session?.move_line ?? undefined }} />
      </div>
      <div className="editor-toolbar">
        {(draftStatus || (localDraft && !saved)) && <span className="save-status">{draftStatus ?? "Черновик не сохранился"}</span>}
        <button disabled={busy || playing} onClick={() => {
          const source = currentSource.current;
          void perform(async () => {
            await client.check(level.id, source);
            if (alive.current && currentSource.current === source) { setDiagnostic(undefined); setNotice("success"); setMessage("Ошибок нет. Можно запускать алгоритм."); }
          }, false, source);
        }}><Check size={16} /> Проверить</button>
        {submission}
      </div>
      <div role="status" className={"report " + notice}>
        {!passed && (diagnostic
          ? <button className="diagnostic" onClick={() => editor.current?.focusAt(diagnostic.line, diagnostic.column)}>{report}</button>
          : report)}
      </div>
    </section>
    <section className="panel arena-panel" aria-label="Тренировочная арена">
      <div className="panel-heading"><h2><Flag size={17} /> Арена</h2>
        {playing && <span className="pill active">Идёт прогон</span>}
      </div>
      <div className="arena-content">
        {passed && <TrainingSuccess key={runNumber} onNext={onNext} />}
        <div className="goal"><Flag size={16} /><span>{level.criterion}</span></div>
        <div className="controls">
          <button className="primary" disabled={!playing && (busy || (needsSync && !stale))} onClick={() => {
            if (playing) setPlaying(false);
            else if (session && !session.finished && !stale) { setMessage(""); setPlaying(true); }
            else start("play");
          }}>{playing ? <Pause size={17} /> : <Play size={17} />} {primary}</button>
          <button disabled={busy || playing || stale || needsSync || session?.finished} onClick={advance}><SkipForward size={17} /> Шаг</button>
          <button disabled={busy || !session} onClick={() => start("reset")} aria-label="Перезапустить" title="Перезапустить"><RotateCcw size={17} /></button>
          <button disabled={busy || !session} aria-label="Завершить тренировку" title="Завершить тренировку" onClick={() => {
            setPlaying(false);
            void perform(async () => {
              if (!session) return;
              await client.finish(session.id);
              if (!alive.current) return;
              sessionId.current = undefined; setSession(undefined); setNeedsSync(false); setDiagnostic(undefined);
              setNotice("info"); setMessage("Тренировка завершена.");
            });
          }}><Square size={15} /></button>
        </div>
        <div className="board-frame"><ArenaCanvas board={board} goal={level.goal} duration={Math.min(340, delay * .8)} effect={session?.effect ?? null} runId={String(runNumber)} /></div>
        <div className="legend"><span><i className="dot snake" /> Змейка</span>{level.goal && <span><i className="dot target" /> Цель</span>}
          {level.id === "food" && <><span><i className="dot berry" /> Ягода</span><span><i className="dot obstacle" /> Препятствие</span></>}</div>
        <dl className="stats">
          <div><dt>Шаги</dt><dd>{board.tick}<small> / {level.max_steps}</small></dd></div>
          <div><dt>Длина</dt><dd>{snake?.segments.length ?? 0}</dd></div>
          {(level.id === "food" || level.score_mode) && <div><dt>Ягоды</dt><dd>{snake?.food_eaten ?? 0}</dd></div>}
          {snake?.energy !== undefined && <div><dt>Энергия</dt><dd>{snake.energy}</dd></div>}
        </dl>
        {board.snakes.length > 1 && <ul className="preview-scores">{board.snakes.map(item => {
          const place = session?.placements.find(row => row.snake_id === item.id)?.place;
          return <li key={item.id}>{place ? `Место ${place} · ` : ""}{item.name}: {item.score} очк. {!item.alive && "· выбыла"}</li>;
        })}</ul>}
        {stale && <p className="stale" role="status">Код изменился. Перезапусти тренировку, чтобы применить изменения.</p>}
        {needsSync && session && <button className="sync" disabled={busy} onClick={() => void perform(async () => {
          const next = await client.current(session.id);
          if (alive.current) { apply(next, runSource); setNeedsSync(false); }
        })}>Обновить состояние</button>}
        <label className="speed"><Gauge size={17} /> Скорость <select aria-label="Скорость" value={speed} onChange={event => setSpeed(Number(event.target.value))}>
          {[.25, .5, 1, 2, 4].map(rate => <option key={rate} value={rate}>{rate.toLocaleString("ru")}×</option>)}
        </select></label>
      </div>
    </section>
    <Reference commands={level.commands} insert={command => editor.current?.insert(command)} />
  </div>;
}

type ConfettiStyle = React.CSSProperties & { "--travel-x": string; "--travel-y": string; "--turn": string };

const confetti = [
  [-54, -44, -80], [-37, -37, 60], [-36, 16, -100], [-21, -54, -30],
  [-14, 33, -120], [0, -49, 45], [11, 33, 75], [17, -40, 100],
  [30, 22, -85], [35, -48, 125], [47, -17, 72], [56, 9, 140],
];

function TrainingSuccess({ onNext }: { onNext?: () => void }) {
  return <div className="training-success">
    <span className="success-icon" aria-hidden="true">
      <CheckCircle2 size={26} />
      <span className="confetti">{confetti.map(([x, y, angle]) => <i key={x}
        style={{ "--travel-x": x + "px", "--travel-y": y + "px", "--turn": angle + "deg" } as ConfettiStyle} />)}</span>
    </span>
    <strong role="status">Задание выполнено!</strong>
    {onNext && <button className="live-primary" onClick={onNext}>Следующее задание <ArrowRight size={16} /></button>}
  </div>;
}

const arrows = { вверх: ArrowUp, вправо: ArrowRight, вниз: ArrowDown, влево: ArrowLeft };

function Reference({ commands, insert }: { commands: Command[]; insert: (command: Command) => void }) {
  const [selected, setSelected] = useState<Command | null>(null);
  return <details className="panel reference">
    <summary className="panel-heading"><span><BookOpen size={17} /> Справочник команд</span><ChevronDown size={16} aria-hidden="true" /></summary>
    <div className="reference-body">
      {[...new Set(commands.map(command => command.category))].map(category => <div className="category" key={category}>
        <h3>{category}</h3>
        <div className={category === "Движение" ? "command-list movements" : "command-list"}>
          {commands.filter(command => command.category === category).map(command => {
            const Icon = arrows[command.name as keyof typeof arrows];
            return <button key={command.name} className={selected === command ? "chosen" : ""} aria-pressed={selected === command}
              onClick={() => setSelected(command)}>{Icon && <Icon size={15} />}{command.name}</button>;
          })}
        </div>
        {selected?.category === category && <div className="command-detail"><p>{selected.description} {selected.fragment && "Добавь в условие."}</p>
          <pre>{selected.example}</pre><button onClick={() => insert(selected)}>Вставить в код</button>
        </div>}
      </div>)}
    </div>
  </details>;
}

