// Вход школьника, рабочее место соревнования, экран проектора и итоговые таблицы.

import { useEffect, useRef, useState } from "react";
import { ArrowRight, Maximize, Send } from "lucide-react";
import { Brand } from "../Brand";
import { ArenaCanvas, colorForSnake } from "../Canvas";
import QRCode from "qrcode";
import { CompactDescription, MobileWorkspaceNav, Workspace } from "../Training";
import { RequestError, type LevelDetail } from "../api";
import { Clock, persona, phaseLabel, practiceClient, useLive, canonicalResult, resultStatus, type Draft, type Snapshot } from "./model";
import { draftRecovery, keepRoundDraft, readRoundDraft, roundDraftKey, type LocalRoundDraft } from "./localDraft";
import "./live.css";

export function Join({ initialCode = "" }: { initialCode?: string }) {
  const [code, setCode] = useState(initialCode);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  return <><header className="top"><div className="shell top-inner"><Brand /><a className="link-button" href="/admin">Преподавателю</a></div></header>
    <main className="shell entry-content">
      <section className="panel entry-card"><h1>Присоединиться</h1>
        <p>Введи код, который дал преподаватель.</p>
        <form className="live-form" noValidate onSubmit={event => {
          event.preventDefault();
          if (busy) return;
          if ([...code].length !== 10) { setError("Код должен содержать ровно 10 знаков."); return; }
          if (!/^[0-9A-F]{10}$/.test(code)) { setError("Используй только цифры 0–9 и латинские буквы A–F в коде."); return; }
          if (![...name.trim()].length || [...name.trim()].length > 28 || /[\u0000-\u001f\u007f-\u009f]/.test(name.trim())) {
            setError("Введи имя или псевдоним от 1 до 28 символов без управляющих знаков."); return;
          }
          setBusy(true); setError("");
          persona.join(code, name).then(answer => {
            try { localStorage.setItem("arena-contest", String(answer.id)); } catch { /* Сессия остаётся в cookie. */ }
            location.assign("/join/" + answer.id);
          }).catch(failure => setError(failure.message)).finally(() => setBusy(false));
        }}>
          <label>Код соревнования<input required value={code}
            autoComplete="off" autoCapitalize="characters" spellCheck={false} aria-describedby="join-code-hint"
            onChange={event => { setCode(event.target.value.trim().toUpperCase()); setError(""); }} />
            <small id="join-code-hint">10 знаков: цифры 0–9 и латинские буквы A–F.</small></label>
          <label>Имя или псевдоним<input required maxLength={28} value={name} onChange={event => { setName(event.target.value); setError(""); }} /></label>
          {error && <p role="alert" className="live-error">{error}</p>}
          <button className="live-primary" disabled={busy}>{busy ? "Подключаемся…" : "Войти в соревнование"} <ArrowRight size={17} /></button>
        </form>
        <ReturnLink />
      </section>
    </main></>;
}

export function ReturnLink() {
  let saved: string | null = null;
  try { saved = localStorage.getItem("arena-contest"); } catch { /* Хранилище недоступно. */ }
  return saved && /^\d+$/.test(saved) ? <a className="return-link" href={"/join/" + saved}>Вернуться в своё соревнование</a> : null;
}

export function Participant({ id }: { id: string }) {
  const path = "/api/contest/" + id;
  const { snapshot, received, connected, error } = useLive(path + "/state", path + "/ws");
  const phase = snapshot?.event.phase;
  const name = snapshot?.participants.find(person => person.id === snapshot.me)?.name;
  return <><header className={"top" + (phase === "writing" ? " workspace-top" : "")}><div className="shell top-inner"><Brand /><span className="top-mode">{name ?? "Участник"}</span></div></header>
    <main className={phase === "writing" ? "shell live-main live-workspace-page" : phase === "results" || phase === "finished" ? "shell live-main" : "shell live-main live-narrow"}>
      {!snapshot ? <div className="panel live-card" role="status">{error || "Подключаемся к соревнованию…"} {error && <a href="/join">Ввести код</a>}</div> : <>
        <div className={"live-heading" + (phase === "writing" ? " live-writing" : "")}>
          <div><div className="breadcrumb">{snapshot.event.title}{snapshot.round && " · Раунд " + (snapshot.event.ordinal + 1) + " из " + snapshot.event.round_count}</div>
            <h1>{phase === "writing" ? snapshot.round?.title : phaseLabel[snapshot.event.phase]}</h1>
            {phase === "writing" ? <CompactDescription text={snapshot.round?.description} /> : <p>{snapshot.event.description}</p>}</div>
          {(phase === "writing" || phase === "countdown") && <div className="timer-block"><Clock snapshot={snapshot} received={received} />
            {snapshot.event.paused_ms !== null && <small>Таймер на паузе</small>}</div>}
        </div>
        {phase === "writing" && <MobileWorkspaceNav status={<div className="mobile-round-time">
          <small>{snapshot.event.paused_ms !== null ? "Пауза" : "Осталось"}</small>
          <Clock snapshot={snapshot} received={received} />
        </div>} />}
        {!connected && <p role="status" className="live-connection">Восстанавливаем соединение…</p>}
        {phase === "lobby" && <section className="panel live-card">
          <h2>{name}, ты в зале ожидания</h2><p>Подключено {snapshot.participants.filter(person => person.connected).length} из {snapshot.event.players}. Перед каждым раундом будет время написать или изменить алгоритм.</p>
        </section>}
        {phase === "writing" && snapshot.event.ordinal >= 0 && <ParticipantWork key={snapshot.event.ordinal} id={id} snapshot={snapshot} connected={connected} />}
        {(phase === "frozen" || phase === "countdown" || phase === "match") && <section className="panel live-card">
          <h2>Раунд {snapshot.event.ordinal + 1} · {snapshot.round?.title}</h2>
          <p>Приём решений на этот раунд закрыт.{snapshot.event.ordinal + 1 < snapshot.event.round_count && " Изменить алгоритм можно будет на этапе подготовки следующего раунда."}</p>
          {snapshot.own_error ? <p role="alert" className="live-error">{snapshot.own_error}</p>
            : snapshot.draft?.source == null && <p>На момент окончания приёма сданного решения не было.</p>}
          <FrozenSource draft={snapshot.draft} />
          <a href={"/display/" + id}>Смотреть общую арену</a>
        </section>}
        {(phase === "results" || phase === "finished") && <><Results snapshot={snapshot} mobileCards />
          {snapshot.draft?.source != null && <section className="panel live-card"><FrozenSource draft={snapshot.draft} /></section>}</>}
      </>}
    </main></>;
}

function FrozenSource({ draft }: { draft: Draft | null }) {
  if (draft?.source == null) return null;
  return <details className="frozen-source"><summary>Посмотреть сданный алгоритм</summary>
    <pre className="view-source">{draft.source || "(пустой алгоритм)"}</pre></details>;
}

function ParticipantWork({ id, snapshot, connected }: { id: string; snapshot: Snapshot; connected: boolean }) {
  const [level, setLevel] = useState<LevelDetail>();
  const [loadError, setLoadError] = useState("");
  const [retry, setRetry] = useState(0);
  const ordinal = snapshot.event.ordinal;
  useEffect(() => {
    let active = true;
    setLoadError("");
    persona.work(id).then(detail => { if (active) setLevel(detail); })
      .catch(error => { if (active) setLoadError(error.message); });
    return () => { active = false; };
  }, [ordinal, id, retry]);
  if (!level) return <p role="status">{loadError || "Загружаем задание…"} {loadError && <button onClick={() => setRetry(value => value + 1)}>Повторить</button>}</p>;
  return <DraftWorkspace id={id} participant={snapshot.me} ordinal={ordinal} level={level} incoming={snapshot.draft} hasSubmission={snapshot.participants.some(person => person.id === snapshot.me && person.ready)} connected={connected} />;
}

// Согласует локальный текст с последней подтверждённой сервером редакцией исходника.
function DraftWorkspace({ id, participant, ordinal, level, incoming, hasSubmission, connected }: { id: string; participant: number | null; ordinal: number; level: LevelDetail; incoming: Draft | null; hasSubmission: boolean; connected: boolean }) {
  const storageKey = participant === null ? null : roundDraftKey(id, participant, ordinal);
  const [recovered] = useState(() => draftRecovery(readRoundDraft(storageKey), incoming?.source ?? level.starter, incoming?.revision ?? 0));
  const [recovery, setRecovery] = useState<LocalRoundDraft | null>(recovered.conflict);
  const [ack, setAck] = useState<Draft | null>(incoming);
  const [initial, setInitial] = useState(recovered.initial);
  const [source, setSource] = useState(initial);
  const [version, setVersion] = useState(0);
  const [dirty, setDirty] = useState(recovered.dirty);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(recovered.dirty ? "" : incoming?.error ?? "");
  const current = useRef(source);
  const accepted = useRef(ack);
  const working = useRef(false);
  const queued = useRef(false);
  const active = useRef(true);
  const retryable = useRef(false);
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);

  function setAccepted(draft: Draft) { accepted.current = draft; setAck(draft); }

  function storeLocal(value: string) {
    const remote = accepted.current;
    keepRoundDraft(storageKey, value === (remote?.source ?? level.starter) && !working.current
      ? null : { source: value, baseRevision: remote?.revision ?? 0 });
  }
  function loadCode(value: string) {
    setInitial(value); current.current = value; setSource(value); setVersion(n => n + 1);
  }

  useEffect(() => {
    if (working.current || !incoming || incoming.revision <= (accepted.current?.revision ?? 0)) return;
    if (incoming.source === current.current) {
      setAccepted(incoming); setDirty(false); setError(incoming.error ?? ""); keepRoundDraft(storageKey, null);
    } else if (!dirty) {
      setAccepted(incoming); loadCode(incoming.source ?? level.starter); setDirty(false); setError(incoming.error ?? "");
      if (!recovery) keepRoundDraft(storageKey, null);
    } else {
      setError("На сервере появилась другая сохранённая версия. Выбери, какой черновик оставить.");
    }
  }, [incoming, busy, dirty]);

  async function send(submit: boolean) {
    if (working.current) { if (submit) queued.current = true; return; }
    working.current = true; setBusy(true); setError("");
    retryable.current=false;
    const sent = current.current;
    try {
      const saved = await persona.save(id, ordinal, accepted.current?.revision ?? 0, sent, submit);
      if (!active.current) return;
      setAccepted(saved);
      setDirty(current.current !== sent);
      keepRoundDraft(storageKey, current.current !== sent ? { source: current.current, baseRevision: saved.revision } : null);
      setError(saved.error ?? "");
    } catch (failure) {
      retryable.current = failure instanceof RequestError && (failure.status === 0 || failure.status === 503);
      if (active.current) setError(failure instanceof RequestError && failure.diagnostic
        ? "Строка " + failure.diagnostic.line + ", столбец " + failure.diagnostic.column + ". " + failure.diagnostic.message
        : (failure as Error).message);
    } finally {
      working.current = false;
      if (active.current) {
        setBusy(false);
        if (queued.current) { queued.current = false; void send(true); }
      }
    }
  }

  useEffect(() => {
    function recovered() { if (retryable.current) { retryable.current=false;setError(""); } }
    if (connected) recovered();
    window.addEventListener("online",recovered);
    return ()=>window.removeEventListener("online",recovered);
  },[connected]);

  useEffect(() => {
    if (!dirty || busy || error) return;
    const timer = window.setTimeout(() => void send(false), 500);
    return () => window.clearTimeout(timer);
  }, [source, dirty, busy, error, connected]);

  const confirmed = dirty ? null : ack;
  const newer = incoming && incoming.revision > (ack?.revision ?? 0);
  return <>
    <details className="strategy-note compact-strategy"><summary>Раунд {ordinal + 1} · {hasSubmission ? "Сданный алгоритм принят, его можно изменить" : "Черновик нужно сдать"}</summary><p>Перед каждым раундом можно изменить и пересдать алгоритм. Если не сдашь новую корректную версию, будет использована последняя принятая. Черновики сохраняются автоматически, но не заменяют сданный код.</p></details>
    {recovery && <p className="live-error" role="status">Найден локальный черновик, сохранённый до другой серверной версии.
      <button onClick={() => {
        loadCode(recovery.source); storeLocal(recovery.source); setDirty(true); setError(""); setRecovery(null);
      }}>Восстановить локальный черновик</button><button onClick={() => {
        keepRoundDraft(storageKey, null); setRecovery(null);
      }}>Оставить серверный</button></p>}
    {error && <p role="alert" className="live-error">{error} {dirty && !newer && <button onClick={() => void send(false)}>Повторить сохранение</button>}
      {newer && <><button onClick={() => {
        if (!window.confirm("Заменить текст последней сохранённой версией?")) return;
        const code = incoming.source ?? level.starter;
        setAccepted(incoming); loadCode(code); setDirty(false); setError(""); keepRoundDraft(storageKey, null);
      }}>Загрузить сохранённую версию</button><button onClick={() => {
        // Явное решение оставить свой текст как черновик, не пересдавая его автоматически.
        setAccepted(incoming); storeLocal(current.current); setDirty(true); setError("");
      }}>Оставить мой черновик</button></>}</p>}
    <Workspace key={version} level={{ ...level, starter: initial }} client={practiceClient(id, ordinal)} localDraft={false}
      sourceChanged={value => {
        current.current = value; setSource(value);
        setDirty(value !== (accepted.current?.source ?? level.starter) || working.current);
        storeLocal(value); setError(""); setRecovery(null);
      }}
      draftStatus={<span role="status">{busy ? "Сохраняем…" : dirty ? "Изменения не сохранены" :
        confirmed?.saved_ms ? `${confirmed.ready ? "Решение сдано" : "Черновик сохранён"} в ${new Date(confirmed.saved_ms).toLocaleTimeString("ru")}` : "Черновик ещё не сохранён"}{hasSubmission && !confirmed?.ready && " · В этом раунде принята ранее сданная версия."}</span>}
      submission={<button className="live-primary" disabled={busy} onClick={() => void send(true)}><Send size={16} /> Сдать решение</button>} />
  </>;
}

export function Results({ snapshot, mobileCards = false }: { snapshot: Snapshot; mobileCards?: boolean }) {
  const competitive = snapshot.results.some(row => row.details);
  const canonical = snapshot.results.some(canonicalResult);
  const winners = snapshot.results.filter(row => row.winner && (!canonical || row.details?.alive === true)).map(row => row.name);
  const tied = snapshot.results.filter(row => row.place === 1 && (!canonical || row.details?.alive === true)).map(row => row.name);
  const draw = tied.length > 1;
  return <section className={"panel live-results" + (mobileCards ? " results-responsive" : "")}>
    {snapshot.event.interrupted ? <h2>Раунд прерван. Результаты не начислены.</h2>
      : <><h2>{draw || winners.length > 1 ? "Ничья — " + (draw ? tied : winners).join(", ") : winners.length === 1 ? "Победитель: " + winners[0] : "Без победителя"}</h2>
        <div className="results-table"><table><thead><tr><th>Место</th><th>Участник</th>{!canonical && <th>Игровые очки</th>}{competitive && <th>Турнирные баллы</th>}{canonical && <th>Статус</th>}<th>Длина</th><th>Еда</th><th>{canonical ? "Прожитые тики" : "Шаги"}</th><th>Причина завершения</th></tr></thead>
          <tbody>{snapshot.results.map(row => <tr key={row.contestant_id}><td>{row.place ?? "—"}</td><td>{row.name}</td>{!canonical && <td>{row.score}</td>}{competitive && <td>{row.tournament_points ?? 0}</td>}{canonical && <td>{resultStatus(row)}</td>}<td>{row.length}</td>
            <td>{row.food}</td><td>{row.steps}</td><td>{row.reason}</td></tr>)}</tbody></table></div>
        {mobileCards && <div className="result-cards">{snapshot.results.map(row => <article key={row.contestant_id} className="result-card">
          <h3>{row.name}</h3>
          <dl>
            <div><dt>Место</dt><dd>{row.place ?? "—"}</dd></div>
            {!canonical && <div><dt>Игровые очки</dt><dd>{row.score}</dd></div>}
            {competitive && <div><dt>Турнирные баллы</dt><dd>{row.tournament_points ?? 0}</dd></div>}
            {canonical && <div><dt>Статус</dt><dd>{resultStatus(row)}</dd></div>}
            <div><dt>Длина</dt><dd>{row.length}</dd></div>
            <div><dt>Еда</dt><dd>{row.food}</dd></div>
            <div><dt>{canonical ? "Прожитые тики" : "Шаги"}</dt><dd>{row.steps}</dd></div>
            <div className="result-reason"><dt>Причина завершения</dt><dd>{row.reason}</dd></div>
          </dl>
        </article>)}</div>}</>}
    <h2>Общий зачёт</h2>
    <ol className="overall">{snapshot.totals.map(row => <li key={row.name}><strong>{row.place}. {row.name}</strong><span>{row.points} б.</span></li>)}</ol>
    {snapshot.event.phase !== "finished" && snapshot.event.ordinal + 1 < snapshot.event.round_count && <p>Следующий раунд №{snapshot.event.ordinal + 2} откроет преподаватель. Во время подготовки сможешь изменить и пересдать код.</p>}
    {snapshot.own_error && <p className="live-error">{snapshot.own_error}</p>}
  </section>;
}

export function Display({ id }: { id: string }) {
  const ref = useRef<HTMLElement>(null);
  const [fullscreenError, setFullscreenError] = useState("");
  const path = `/api/contest/${id}/display`;
  const { snapshot, connected, received, error } = useLive(path, path + "/ws");
  const phase = snapshot?.event.phase;
  return <main className="projector" ref={ref}>
    <header className="display-top"><Brand /><strong>{snapshot?.event.title ?? "Трансляция"}</strong>
      <button title="Полноэкранный режим" aria-label="Полноэкранный режим" onClick={() => {
        const request = document.fullscreenElement ? document.exitFullscreen() : ref.current?.requestFullscreen();
        request?.catch(() => setFullscreenError("Браузер не включил полноэкранный режим."));
      }}><Maximize size={20} /></button></header>
    {fullscreenError && <p role="alert">{fullscreenError}</p>}
    {!snapshot ? <h1>{error || "Подключаемся…"}</h1> : <>
      {!connected && <p className="display-connection">Восстанавливаем трансляцию…</p>}
      {phase === "lobby" && <section className="display-stage"><h1>Подключайтесь к соревнованию</h1>
        <div className="join-key"><div className="projector-code">{snapshot.event.code}</div><JoinQr code={snapshot.event.code} origin={snapshot.join_origin} /></div>
        <p>{snapshot.participants.filter(person => person.connected).length} / {snapshot.event.players} подключено</p>
        <ul className="display-names">{snapshot.participants.map(person => <li key={person.id}>{person.name}</li>)}</ul></section>}
      {phase === "writing" && <section className="display-stage"><h1>Подготовка к раунду {snapshot.event.ordinal + 1}</h1><p>{snapshot.round?.title}</p><Clock snapshot={snapshot} received={received} />
        <p>{snapshot.event.paused_ms !== null ? "Таймер на паузе · " : ""}Принято решений: {snapshot.ready} / {snapshot.participants.length}</p>
        <progress max={Math.max(snapshot.participants.length, 1)} value={snapshot.ready} /></section>}
      {(phase === "frozen" || phase === "countdown") && <section className="display-stage"><h1>Раунд {snapshot.event.ordinal + 1} · Приём решений завершён</h1>
        {phase === "countdown" ? <Clock snapshot={snapshot} received={received} /> : <p>Готовим матч со сданными алгоритмами…</p>}</section>}
      {phase === "match" && snapshot.arena && <ProjectorMatch key={snapshot.event.ordinal} snapshot={snapshot} />}
      {(phase === "results" || phase === "finished") && <><h1>{phaseLabel[phase]}</h1><Results snapshot={snapshot} mobileCards /></>}
    </>}
  </main>;
}

function JoinQr({ code, origin }: { code: string; origin?: string | null }) {
  const local = /^(localhost|127(?:\.\d+){3}|\[::1\]|0\.0\.0\.0)$/.test(location.hostname);
  const address = origin ?? (local ? undefined : location.origin);
  const url = address ? new URL("/join/" + encodeURIComponent(code),address).href : "";
  const [qr, setQr] = useState("");
  useEffect(() => {
    let active = true;
    setQr("");
    if (url) void QRCode.toDataURL(url,{ width:256, margin:2, errorCorrectionLevel:"M" })
      .then(data => { if (active) setQr(data); }).catch(() => undefined);
    return () => { active=false; };
  },[url]);
  return url ? <figure className="join-qr">{qr && <img src={qr} alt="QR-код для входа в соревнование" width={142} height={142} />}
    <figcaption>{new URL(url).host}</figcaption></figure> : null;
}



function ProjectorMatch({ snapshot }: { snapshot: Snapshot }) {
  const arena = snapshot.arena!;
  const previous = useRef<typeof arena | undefined>(undefined);
  const [events, setEvents] = useState<string[]>([]);
  useEffect(() => {
    const prior = previous.current;
    previous.current = arena;
    if (!prior || prior.tick >= arena.tick) return;
    const changes = arena.snakes.flatMap(snake => {
      const before = prior.snakes.find(item => item.id === snake.id);
      if (!before) return [];
      const notes = [];
      if (snake.food_eaten > before.food_eaten) notes.push(`${snake.name} · еда +${snake.food_eaten - before.food_eaten}`);
      if ((snake.deaths ?? 0) > (before.deaths ?? 0)) notes.push(`${snake.name} · ${snake.death_reason ?? "Столкновение"}`);
      if ((snake.respawns ?? 0) > (before.respawns ?? 0)) notes.push(`${snake.name} · возрождение`);
      return notes;
    });
    if (changes.length) setEvents(items => [...changes, ...items].slice(0, 5));
  }, [arena]);
  const live = arena.snakes.filter(snake => snake.alive).length;
  const mode = snapshot.round?.mode;
  const key = (snake: typeof arena.snakes[number]) => mode === "Выживание"
    ? [Number(snake.alive), snake.alive ? (snake.length ?? snake.segments.length) : (snake.steps_alive ?? 0), snake.alive ? 0 : (snake.length ?? snake.segments.length)]
    : mode === "Охота за едой"
    ? [snake.food_eaten, -(snake.deaths ?? 0), (snake.steps_alive ?? 0) - (snake.deaths ?? 0)]
    : mode === "Захват пространства"
      ? [Number(snake.alive), snake.alive ? snake.segments.length : snake.steps_alive ?? 0]
      : [Number(snake.alive), snake.alive ? snake.food_eaten : snake.steps_alive ?? 0, snake.segments.length];
  const leaders = [...arena.snakes].sort((a, b) => {
    const left = key(a);
    const right = key(b);
    return left.reduce((order, value, index) => order || right[index] - value, 0);
  });
  return <div className="display-match">
    <div className="display-board" style={{ maxWidth: `min(100%, ${68 * arena.width / arena.height}vh)` }}>
      <ArenaCanvas board={arena} goal={snapshot.round?.goal ?? null} effect={null}
        duration={1000 / (snapshot.round?.hz ?? 5)} runId={String(snapshot.event.ordinal)} projector />
    </div>
    <aside><h2>{mode ?? snapshot.round?.title}</h2>
      <p>Раунд {snapshot.event.ordinal + 1} из {snapshot.event.round_count} · шаг {arena.tick}
        {snapshot.round?.max_steps && ` · осталось ${Math.max(0, snapshot.round.max_steps - arena.tick)}`}</p>
      <p>На поле {live} · выбыли {arena.snakes.filter(snake => !snake.alive && !snake.waiting_respawn).length}
        {arena.snakes.some(snake => snake.waiting_respawn) && ` · ждут ${arena.snakes.filter(snake => snake.waiting_respawn).length}`}</p>
      <div className="display-leaders">{leaders.slice(0, 10).map(snake => <div key={snake.id}>
        <span style={{ borderInlineStart: "3px solid " + colorForSnake(snake.id - 1), paddingInlineStart: 6 }}>{snake.name}{!snake.alive && <small>{snake.waiting_respawn ? "Ждёт возрождения" : "Погибла"}</small>}</span>
        <strong>{mode === "Выживание" ? "Длина: " + (snake.length ?? snake.segments.length) + " · " + (snake.steps_alive ?? 0) + " т." : mode === "Захват пространства" ? (snake.alive || snake.retained ? snake.segments.length : 0) : snake.score}
          {snake.alive && snake.energy !== undefined && ` · ⚡ ${snake.energy}`}</strong></div>)}</div>
      {arena.snakes.length > 10 && <p>Ещё {arena.snakes.length - 10} участников</p>}
      {events.length > 0 && <ul className="display-events">{events.map((event, index) => <li key={index}>{event}</li>)}</ul>}
    </aside>
  </div>;
}
