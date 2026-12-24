// Каталог тренировок и общее рабочее место с редактором, справочником и ареной.

import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, ArrowUp, BookOpen, Check, ListOrdered, ChevronDown, CheckCircle2, CodeXml, Flag, Gauge, Play, Pause, RotateCcw, SkipForward, SlidersHorizontal, Square, X } from "lucide-react";
import { api, RequestError, type Command, type Diagnostic, type Level, type LevelDetail, type Session, type TrainingClient } from "./api";
import "./training-v2.css";
import "./training-compact.css";
import { Brand } from "./Brand";
import { ArenaCanvas } from "./Canvas";
import { Editor, type EditorHandle } from "./Editor";
import { ArenaSettingsPanel, VisionPanel, VariablesPanel, defaultArenaSettings, type ArenaSettings } from "./VisionPanel";
import { trainingLessons } from "./trainingLessons";
import { trainingTaskText } from "./trainingTaskText";
import { LessonTutorialDialog, TrainingProgressBar } from "./TrainingTutorial";
import { markTrainingProgress, readTrainingProgress, writeTrainingProgress, type TrainingProgress } from "./trainingProgress";

// Полный текст задания всегда доступен, но не занимает весь экран отладчика.
export function CompactDescription({ text }: { text?: string }) {
  if (!text) return null;
  if (text.length <= 135) return <p className="compact-description">{text}</p>;
  return <details className="compact-description description-disclosure">
    <summary><span className="description-preview">{text}</span><span className="description-more">Описание задания</span></summary>
    <p>{text}</p>
  </details>;
}

export function Training() {
  const [levels, setLevels] = useState<Level[]>([]);
  const [id, setId] = useState("first");
  const [level, setLevel] = useState<LevelDetail>();
  const [error, setError] = useState("");
  const [retry, setRetry] = useState(0);
  const [tutorialOpen, setTutorialOpen] = useState(false);
  const [progressOpen, setProgressOpen] = useState(false);
  const [progress, setProgress] = useState(readTrainingProgress);
  const heading = useRef<HTMLHeadingElement>(null);
  const focusLesson = useRef(false);
  const nextLevel = id === "lab" ? undefined : levels[levels.findIndex(item => item.id === id) + 1];
  const nextId = id === "lab" ? undefined : nextLevel?.id ?? (levels.some(item => item.id === id) ? "lab" : undefined);
  const tutorial = trainingLessons[id];
  const task = trainingTaskText[id];
  const lessonIndex = levels.findIndex(item => item.id === id);
  const titleFor = (lesson: Level) => {
    const item = trainingTaskText[lesson.id];
    const index = levels.findIndex(entry => entry.id === lesson.id);
    return item && index >= 0 ? String(index + 1).padStart(2, "0") + " · " + item.title : item?.title ?? lesson.title;
  };
  const completedPractices = levels.filter(item => progress.practices.includes(item.id)).length;
  const completedQuizzes = levels.filter(item => progress.quizzes.includes(item.id)).length;
  function mark(kind: keyof TrainingProgress, lessonId: string) {
    setProgress(current => {
      const updated = markTrainingProgress(current, kind, lessonId);
      writeTrainingProgress(updated);
      return updated;
    });
  }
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
    setTutorialOpen(false);
    setProgressOpen(false);
    setLevel(undefined);
    setId(nextId);
  }

  return <>
    <header className="top workspace-top"><div className="shell top-inner">
      <Brand />
      <nav className="workspace-header-links" aria-label="Разделы"><a className="link-button" href="/textbook" target="_blank" rel="noopener noreferrer"><BookOpen size={16}/> Учебник</a><a className="link-button" href="/join">К соревнованию</a></nav>
    </div></header>
    <main className="shell training-page training-compact">
      <div className="lesson workspace-lesson compact-lesson-heading">
        <div className="training-lesson-intro">
          <div className="breadcrumb">{id === "lab" ? "Свободная практика" : "Тренировка"} <span>/</span> {level?.difficulty ?? "Уровни"}</div>
          <h1 ref={heading} tabIndex={-1}>{level ? id === "lab" && task ? "Практикум · " + task.title : (task && lessonIndex >= 0 ? String(lessonIndex + 1).padStart(2, "0") + " · " + task.title : level.title) : "Тренировка"}</h1>
          {level && <div className="training-goal"><Flag size={16}/><span><strong>Задача: </strong>{task?.goal ?? level.criterion}</span></div>}
          {level && task && <p className="training-rule"><strong>Условие: </strong>{task.rules}</p>}
          {level?.description && !task && level.description !== level.criterion && <details className="training-description"><summary>Подробнее о задании</summary><p>{level.description}</p></details>}
        </div>
        <div className="training-lesson-tools"><label className="level-select"><span>Уровень</span><span className="select-wrap">
          <select value={id} onChange={event => selectLevel(event.target.value)} disabled={!levels.length}>
            <optgroup label="Одиночные задания">{levels.map(item => <option value={item.id} key={item.id}>{titleFor(item)}{progress.practices.includes(item.id) ? " ✓" : ""}</option>)}</optgroup>
            <optgroup label="Свободная практика"><option value="lab">Практикум · {trainingTaskText.lab?.title ?? "Матч с двумя ботами"}</option></optgroup>
          </select><ChevronDown size={16} aria-hidden="true" />
        </span></label>
          {tutorial && level && <button className="training-open-tutorial" aria-label="Открыть мини-урок" onClick={() => setTutorialOpen(true)}><BookOpen size={16}/> <span>Разобрать урок</span></button>}
          <button type="button" className="training-progress-menu" aria-haspopup="dialog" onClick={() => setProgressOpen(true)}><span>Прогресс</span><strong>Практика {completedPractices}/{levels.length || 10} · Квизы {completedQuizzes}/{levels.length || 10}</strong><ChevronDown size={15}/></button>
          {progressOpen && <TrainingDialog title="Прогресс обучения" close={() => setProgressOpen(false)}><TrainingProgressBar ids={levels.map(item => item.id)} progress={progress} selected={id} /></TrainingDialog>}
        </div>
      </div>
      {error ? <div className="load-error" role="alert">{error} <button onClick={() => setRetry(retry + 1)}>Повторить</button></div>
        : level ? <>
          <Workspace key={level.id} level={level} standaloneTraining onNext={nextId ? () => selectLevel(nextId) : undefined} onComplete={() => mark("practices", level.id)} />
          {tutorialOpen && tutorial && <LessonTutorialDialog key={id} id={id} lesson={tutorial} passedBefore={progress.quizzes.includes(id)}
            close={() => setTutorialOpen(false)} completeQuiz={() => mark("quizzes", id)} />}
        </> : <p role="status">Загружаем тренировку…</p>}
    </main>
  </>;
}

function readDraft(level: LevelDetail, blank: boolean) {
  const initial = blank ? "" : level.starter;
  try { return localStorage.getItem("arena-draft:v2:" + level.id) ?? initial; }
  catch { return initial; }
}

// Быстрые переходы на небольшом экране, без размонтирования редактора или арены.
export function MobileWorkspaceNav({ status }: { status?: React.ReactNode }) {
  const jump = (id: string) => document.getElementById(id)?.scrollIntoView({ block: "start" });
  return <nav className="mobile-workspace-nav" aria-label="Навигация по рабочему месту">
    {status}
    <button type="button" onClick={() => jump("workspace-editor")}><CodeXml size={16} /> Код</button>
    <button type="button" onClick={() => jump("workspace-arena")}><Flag size={16} /> Арена</button>
  </nav>;
}

// Один компонент используется в тренировке, соревновании и предпросмотре карты.
export function Workspace({ level, client = api, localDraft = true, sourceChanged, draftStatus, submission, onNext, onComplete, standaloneTraining = false }: {
  level: LevelDetail; client?: TrainingClient; localDraft?: boolean; standaloneTraining?: boolean;
  sourceChanged?: (source: string) => void; draftStatus?: React.ReactNode; submission?: React.ReactNode; onNext?: () => void; onComplete?: () => void;
}) {
  // Binding: состояние текста связывает редактор, кнопки и отображение диагностики.
  const [code, setCode] = useState(() => localDraft ? readDraft(level, standaloneTraining) : standaloneTraining ? "" : level.starter);
  const [saved, setSaved] = useState(true);
  const [session, setSession] = useState<Session>();
  const [runSource, setRunSource] = useState("");
  const [playing, setPlaying] = useState(false);
  const [busy, setBusy] = useState(false);
  const [settings, setSettings] = useState<ArenaSettings>(defaultArenaSettings);
  const [viewTab, setViewTab] = useState<"arena" | "vision" | "variables">("arena");
  const [split, setSplit] = useState(52);
  const [accessory, setAccessory] = useState<"reference" | "solution" | "settings" | null>(null);
  const workspace = useRef<HTMLDivElement>(null);
  const viewBody = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => { if (viewBody.current) viewBody.current.scrollTop = 0; }, [viewTab]);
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
  const activeRequest = useRef<AbortController | null>(null);
  const stale = Boolean(session && code !== runSource);
  const delay = (level.ticks_per_second ? 1000 / level.ticks_per_second : 540) / speed;

  // Высота двух панелей определяется реально доступным пространством под шапкой страницы.
  useLayoutEffect(() => {
    const element = workspace.current;
    if (!element) return;
    function fit() {
      if (!element) return;
      const available = Math.max(standaloneTraining ? 540 : 360, Math.floor(window.innerHeight - Math.max(0, element.getBoundingClientRect().top + window.scrollY) - 16));
      if (element.style.getPropertyValue("--workspace-height") !== available + "px") element.style.setProperty("--workspace-height", available + "px");
    }
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(standaloneTraining ? element.previousElementSibling ?? document.body : document.body);
    window.addEventListener("resize", fit);
    return () => { observer.disconnect(); window.removeEventListener("resize", fit); };
  }, []);

  // Отмена отделяет поколения прогонов. Ответ старой сессии не может обновить новую доску.
  function cancelRequest() {
    activeRequest.current?.abort();
    activeRequest.current = null;
  }

  function retireSession() {
    cancelRequest();
    const previous = sessionId.current;
    sessionId.current = undefined;
    if (previous) void client.finish(previous).catch(() => undefined);
  }

  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; retireSession(); };
  }, []);

  function changeCode(value: string) {
    if (value === currentSource.current) return;
    currentSource.current = value;
    sourceChanged?.(value);
    setCode(value);
    const hadSession = !!sessionId.current || !!activeRequest.current;
    retireSession();
    setSession(undefined); setRunNumber(number => number + 1); setNeedsSync(false);
    setBusy(false); setDiagnostic(undefined); setNotice("info");
    setMessage(hadSession ? "Код изменился. Запусти новую тренировку." : "");
    setPlaying(false);
    if (!localDraft) return;
    try { localStorage.setItem("arena-draft:v2:" + level.id, value); setSaved(true); }
    catch { setSaved(false); }
  }

  // Один запрос на поколение. Изменение кода, reset и stop аннулируют предыдущий результат.
  async function perform(action: (signal: AbortSignal, active: () => boolean) => Promise<void>, mayHaveStepped = false, source?: string) {
    if (activeRequest.current) return;
    const controller = new AbortController();
    activeRequest.current = controller;
    const active = () => alive.current && activeRequest.current === controller && !controller.signal.aborted;
    setBusy(true);
    try { await action(controller.signal, active); }
    catch (error) {
      if (!active()) return;
      setPlaying(false);
      if (error instanceof RequestError && error.status === 404) {
        sessionId.current = undefined;
        setSession(undefined);
        setNeedsSync(false);
      } else if (mayHaveStepped && sessionId.current) setNeedsSync(true);
      if (source !== undefined && source !== currentSource.current) return;
      const issue = error instanceof RequestError ? error.diagnostic : undefined;
      setDiagnostic(issue);
      setMessage(issue ? "" : error instanceof Error ? error.message : "Не удалось выполнить действие.");
      setNotice("error");
    } finally {
      if (active()) { activeRequest.current = null; setBusy(false); }
    }
  }

  function completed(next: Session) {
    return next.success || Boolean(standaloneTraining && level.score_mode && next.finished && !next.diagnostic &&
      !next.collision && next.board.snakes.length === 1 && next.board.snakes[0].alive && next.board.tick >= level.max_steps);
  }

  function apply(next: Session, source: string) {
    if (!alive.current) return;
    setSession(next);
    if (next.finished) setPlaying(false);
    if (source !== currentSource.current) return;
    setDiagnostic(next.diagnostic ?? undefined);
    const scored = level.score_mode && next.finished && !next.diagnostic;
    if (standaloneTraining && next.finished && completed(next)) onComplete?.();
    setNotice(completed(next) ? "success" : next.finished && !scored ? "error" : "info");
    const winner = next.board.snakes.find(snake => snake.id === next.board.winner);
    const result = winner ? `Победитель: ${winner.name}.` : "Без победителя.";
    setMessage(completed(next) ? "Задание выполнено!" : scored ? (next.board.snakes.length === 1 ? "Тренировка завершена." : `Матч завершён. ${result}`) : next.collision ?? (next.finished && !next.diagnostic ? "Лимит шагов исчерпан." : ""));
  }

  // Начальная сессия создаётся без abort: если пользователь отменил её, полученный ID сразу освобождаем.
  function start(mode: "play" | "reset" | "step" | "codeStep") {
    const source = currentSource.current;
    retireSession();
    setPlaying(false); setSession(undefined); setNeedsSync(false);
    setMessage(""); setDiagnostic(undefined); setNotice("info");
    setRunSource(source); setRunNumber(number => number + 1);
    void perform(async (signal, active) => {
      const next = await client.create(level.id, source);
      if (!active()) { void client.finish(next.id).catch(() => undefined); return; }
      sessionId.current = next.id;
      apply(next, source);
      if (next.finished) return;
      if (mode === "step" || mode === "codeStep") {
        const stepped = await client[mode](next.id, signal);
        if (active()) apply(stepped, source);
      }
      if (mode === "play" && active()) setPlaying(true);
    }, mode === "step" || mode === "codeStep", source);
  }

  function advance(mode: "step" | "codeStep" = "step") {
    if (!session) { start(mode); return; }
    void perform(async (signal, active) => {
      const next = await client[mode](session.id, signal);
      if (active()) apply(next, runSource);
    }, true, runSource);
  }

  function stop() {
    retireSession(); setSession(undefined); setBusy(false); setPlaying(false); setNeedsSync(false);
    setDiagnostic(undefined); setNotice("info"); setMessage("Тренировка завершена.");
    setRunNumber(number => number + 1);
  }

  useEffect(() => {
    if (!playing || !session || session.finished || busy || stale || needsSync) return;
    const timer = window.setTimeout(() => advance("step"), delay);
    return () => window.clearTimeout(timer);
  }, [playing, session, busy, stale, delay, needsSync]);

  const board = session?.board ?? level.board;
  const snake = board.snakes[0];
  const observation = session ? session.observation : level.observation;
  const decision = session?.decision;
  // Начальная карта сохраняет легенду и счётчик даже после сбора последней ягоды.
  const hasFood = level.board.food.length > 0 || board.food.length > 0 || board.snakes.some(item => item.food_eaten > 0);
  const hasObstacles = level.board.obstacles.length > 0 || board.obstacles.length > 0;
  const primary = playing ? "Пауза" : session && !session.finished && !stale ? "Продолжить" : "Запустить";
  const report = diagnostic ? `Строка ${diagnostic.line}, столбец ${diagnostic.column}. ${diagnostic.message}` : message;
  const passed = session && completed(session) && !stale;
  // Результат прогона на телефоне виден у поля, а проверка синтаксиса остаётся у кода.
  const arenaReport = (standaloneTraining || sourceChanged) && session && !stale && !passed
    ? session.collision ?? (session.finished
      ? session.diagnostic ? `Строка ${session.diagnostic.line}, столбец ${session.diagnostic.column}: ${session.diagnostic.message}`
        : level.score_mode ? message : "Лимит шагов исчерпан."
      : "") : "";
  const moveReport = Boolean(arenaReport && !diagnostic && report === arenaReport);
  const showEditorReport = !standaloneTraining || Boolean(!passed && report && !moveReport);
  const showDecision = Boolean(decision && (!standaloneTraining || decision.complete === false));
  const arenaLegend = <div className="legend"><span><i className="dot snake" /> Змейка</span>{level.goal && <span><i className="dot target" /> Цель</span>}
    {hasFood && <span><i className="dot berry" /> Ягода</span>}{hasObstacles && <span><i className="dot obstacle" /> Препятствие</span>}</div>;
  return <div className={"workspace workspace-debug" + (standaloneTraining ? " workspace-standalone" : "")} ref={workspace} style={{ "--workspace-split": split + "%" } as React.CSSProperties}>
    {standaloneTraining && <MobileWorkspaceNav />}
    <section id="workspace-editor" className="panel editor-panel" aria-label="Редактор">
      <div className="panel-heading"><h2><CodeXml size={18} /> Алгоритм</h2></div>
      <div className="editor-surface">
        <Editor initial={code} onChange={changeCode} editorRef={editor} commands={level.commands} marks={{ error: diagnostic?.line, column: diagnostic?.column, move: stale ? undefined : decision?.line ?? session?.move_line ?? undefined }} />
      </div>
      <div className="editor-toolbar">
        {(draftStatus || (localDraft && !saved)) && <span className="save-status">{draftStatus ?? "Черновик не сохранился"}</span>}
        <button disabled={busy || playing} onClick={() => {
          const source = currentSource.current;
          void perform(async (_signal, active) => {
            await client.check(level.id, source);
            if (active() && currentSource.current === source) { setDiagnostic(undefined); setNotice("success"); setMessage("Синтаксических ошибок не найдено."); }
          }, false, source);
        }}><Check size={16} /> Проверить</button>
        {submission}
      </div>
      {standaloneTraining && <div className="training-editor-extras">
        <button type="button" className="training-inline-reference" aria-haspopup="dialog" onClick={() => setAccessory("reference")}><BookOpen size={16}/> Справочник команд</button>
        {level.solution && <button type="button" className="training-solution" aria-haspopup="dialog" onClick={() => setAccessory("solution")}>Подглядеть решение</button>}
      </div>}
      {showEditorReport && <div role="status" className={"report " + notice + (moveReport ? " report-at-arena" : "")}>
        {!passed && (diagnostic
          ? <button className="diagnostic" onClick={() => editor.current?.focusAt(diagnostic.line, diagnostic.column)}>{report}</button>
          : report)}
      </div>}
    </section>
    <div role="separator" aria-label="Ширина редактора и арены" aria-orientation="vertical" aria-valuemin={30} aria-valuemax={65} aria-valuenow={Math.round(split)}
      tabIndex={0} className="workspace-divider"
      onKeyDown={event => {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault(); setSplit(value => Math.min(65, Math.max(30, value + (event.key === "ArrowLeft" ? -3 : 3))));
        }
      }}
      onPointerDown={event => event.currentTarget.setPointerCapture(event.pointerId)}
      onPointerMove={event => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        const bounds = workspace.current?.getBoundingClientRect();
        if (bounds?.width) setSplit(Math.min(65, Math.max(30, (event.clientX - bounds.left) / bounds.width * 100)));
      }} />
    <section id="workspace-arena" className="panel arena-panel" aria-label="Тренировочная арена">
      <div className="panel-heading workspace-view-tabs" role="group" aria-label="Вид отладки">
        {([["arena", "Арена"], ["vision", "Глазами змейки"], ["variables", "Переменные"]] as const).map(([id, title]) =>
          <button type="button" key={id} aria-pressed={viewTab === id} onClick={() => setViewTab(id)}>{title}</button>)}
      </div>
      <div className="arena-content">
        {!standaloneTraining && <div className="goal"><Flag size={16} /><span>{level.criterion}</span></div>}
        <div className="controls">
          <button className="primary" disabled={!playing && (busy || (needsSync && !stale))} onClick={() => {
            if (playing) setPlaying(false);
            else if (session && !session.finished && !stale) { setMessage(""); setPlaying(true); }
            else start("play");
          }}>{playing ? <Pause size={17} /> : <Play size={17} />} {primary}</button>
          <button disabled={busy || playing || stale || needsSync || session?.finished} onClick={() => advance("step")}><SkipForward size={17} /> Шаг игры</button>
          <button disabled={busy || playing || stale || needsSync || session?.finished || snake?.alive === false} onClick={() => advance("codeStep")}><ListOrdered size={17} /> Шаг кода</button>
          <button disabled={!session && !busy} onClick={() => start("reset")} aria-label="Перезапустить" title="Перезапустить"><RotateCcw size={17} /></button>
          <button disabled={!session && !busy} aria-label="Завершить тренировку" title="Завершить тренировку" onClick={stop}><Square size={15} /></button>
          <label className="speed"><Gauge size={17} /> <span>Скорость</span><select aria-label="Скорость" value={speed} onChange={event => setSpeed(Number(event.target.value))}>
            {[.25, .5, 1, 2, 4].map(rate => <option key={rate} value={rate}>{rate.toLocaleString("ru")}×</option>)}
          </select></label>
        </div>
        <p className="workspace-tick" role="status">Тик: {board.tick} / {level.max_steps}{standaloneTraining && <> · Длина {snake?.length ?? snake?.segments.length ?? 0}{(hasFood || level.score_mode) && " · Ягоды " + (snake?.food_eaten ?? 0)}</>}
          {showDecision && decision && <> · Инструкция {decision.instruction ?? 0}{decision.line ? " · строка " + decision.line : ""}{decision.default_forward ? " · вперёд по умолчанию" : decision.movement ? " · " + decision.movement : ""}{decision.condition != null && " · условие" + (decision.condition_line ? " (стр. " + decision.condition_line + ")" : "") + ": " + (decision.condition ? "истина" : "ложь")}{decision.complete === false && " · тик ещё не завершён"}</>}
          {standaloneTraining && !showDecision && decision && <>{decision.line ? " · строка " + decision.line : ""}{decision.default_forward ? " · вперёд по умолчанию" : decision.movement ? " · " + decision.movement : ""}</>}
        </p>
        {standaloneTraining && moveReport && <p className={"training-arena-status " + notice} role="status">{arenaReport}</p>}
        {passed && <TrainingSuccess key={runNumber} onNext={onNext} />}
        <div className="workspace-view-body" ref={viewBody}>
          <div hidden={viewTab !== "arena"} className={standaloneTraining ? "training-arena-view" : undefined}>
            {standaloneTraining ? <button type="button" className="training-arena-settings" aria-haspopup="dialog" onClick={() => setAccessory("settings")}><SlidersHorizontal size={15}/> Настройки вида</button> : <ArenaSettingsPanel settings={settings} onChange={setSettings} />}
            <div className={standaloneTraining ? "training-board-space" : "board-space-legacy"}><div className="board-frame" style={{ "--board-aspect": board.width / board.height } as React.CSSProperties}><ArenaCanvas board={board} goal={level.goal} duration={playing ? Math.max(1, delay) : 160} effect={session?.effect ?? null} runId={String(runNumber)} observation={observation} settings={settings} /></div></div>
          </div>
          <div hidden={viewTab !== "vision"}><VisionPanel current={observation} previous={decision?.observation} boardTick={board.tick} alive={snake?.alive !== false} subjectKey={String(runNumber)} /></div>
          <div hidden={viewTab !== "variables"}><VariablesPanel decision={decision} currentTick={board.tick} runId={String(runNumber)} /></div>
        {!standaloneTraining && arenaReport && <p role="status" className={"mobile-arena-report " + (session?.collision || session?.diagnostic || !level.score_mode ? "error" : "info")}>{arenaReport}</p>}
        <div hidden={viewTab !== "arena"}>
        {!standaloneTraining && <>{arenaLegend}
        <dl className="stats">
          <div><dt>Шаги</dt><dd>{board.tick}<small> / {level.max_steps}</small></dd></div>
          <div><dt>Длина</dt><dd>{snake?.length ?? snake?.segments.length ?? 0}</dd></div>
          {(hasFood || level.score_mode) && <div><dt>Ягоды</dt><dd>{snake?.food_eaten ?? 0}</dd></div>}
        </dl></>}
        {board.snakes.length > 1 && <ul className="preview-scores">{board.snakes.map(item => {
          const place = session?.placements.find(row => row.snake_id === item.id)?.place;
          return <li key={item.id}>{place ? `Место ${place} · ` : ""}{item.name}: длина {item.length ?? item.segments.length} {!item.alive && "· выбыла"}</li>;
        })}</ul>}
        </div>
        {stale && <p className="stale" role="status">Код изменился. Перезапусти тренировку, чтобы применить изменения.</p>}
        {needsSync && session && <button className="sync" disabled={busy} onClick={() => void perform(async (signal, active) => {
          const next = await client.current(session.id, signal);
          if (active()) { apply(next, runSource); setNeedsSync(false); }
        })}>Обновить состояние</button>}
        </div>
      </div>
    </section>
    {!standaloneTraining && <Reference commands={level.commands} insert={command => editor.current?.insert(command)} />}
    {standaloneTraining && accessory === "reference" && <TrainingDialog title="Справочник команд" close={() => setAccessory(null)}>
      <ReferenceBody commands={level.commands} insert={command => { setAccessory(null); requestAnimationFrame(() => editor.current?.insert(command)); }} />
    </TrainingDialog>}
    {standaloneTraining && accessory === "solution" && <TrainingDialog title="Подглядеть решение" close={() => setAccessory(null)}>
      <div className="training-solution-content"><p>Один из возможных вариантов. Твой алгоритм не изменится.</p><pre><code>{level.solution}</code></pre></div>
    </TrainingDialog>}
    {standaloneTraining && accessory === "settings" && <TrainingDialog title="Настройки вида" close={() => setAccessory(null)}>
      <ArenaSettingsPanel settings={settings} onChange={setSettings} />{arenaLegend}
    </TrainingDialog>}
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

const arrows = { вперед: ArrowUp, направо: ArrowRight, налево: ArrowLeft };

/** Диалог не изменяет размеры рабочего пространства при открытии. */
function TrainingDialog({ title, close, children }: { title: string; close: () => void; children: React.ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => { if (element?.open) element.close(); };
  }, []);
  return <dialog className="training-accessory-dialog" ref={dialog} aria-labelledby={titleId}
    onCancel={event => { event.preventDefault(); close(); }}
    onClick={event => { if (event.target === event.currentTarget) close(); }}>
    <section className="training-accessory-panel">
      <header><h2 id={titleId}>{title}</h2><button type="button" aria-label="Закрыть" onClick={close}><X size={20}/></button></header>
      <div className="training-accessory-content">{children}</div>
    </section>
  </dialog>;
}

function Reference({ commands, insert }: { commands: Command[]; insert: (command: Command) => void }) {
  return <details className="panel reference">
    <summary className="panel-heading"><span><BookOpen size={17} /> Справочник команд</span><ChevronDown size={16} aria-hidden="true" /></summary>
    <ReferenceBody commands={commands} insert={insert} />
  </details>;
}
function ReferenceBody({ commands, insert }: { commands: Command[]; insert: (command: Command) => void }) {
  const [selected, setSelected] = useState<Command | null>(null);
  return <div className="reference-body">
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
    </div>;
}

