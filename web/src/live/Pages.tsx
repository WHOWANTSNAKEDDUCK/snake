import { useEffect, useRef, useState } from "react";
import { ArrowRight, Flag, Maximize, Play, Send, Sprout } from "lucide-react";
import { ArenaCanvas, colorForSnake } from "../Canvas";
import QRCode from "qrcode";
import { Workspace } from "../Training";
import { RequestError, type LevelDetail } from "../api";
import { Clock, persona, phaseLabel, practiceClient, useLive, type Draft, type Snapshot } from "./model";
import "./live.css";

export function Brand() {
  return <a className="brand live-brand" href="/"><span className="brand-icon"><Sprout size={20} /></span>Алгоритм<span className="brand-accent">.Арена</span></a>;
}

export function Home({ join = false, initialCode = "" }: { join?: boolean; initialCode?: string }) {
  const [code, setCode] = useState(initialCode);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  return <><header className="top"><div className="shell top-inner"><Brand /><a className="link-button" href="/admin">Преподавателю</a></div></header>
    <main className="shell home-content">
      {join ? <section className="panel home-card"><h1>Присоединиться</h1>
        <p>Попроси код у преподавателя и выбери псевдоним.</p>
        <form className="live-form" onSubmit={event => {
          event.preventDefault(); setBusy(true); setError("");
          persona.join(code, name).then(answer => {
            try { localStorage.setItem("arena-contest", String(answer.id)); } catch { /* Сессия остаётся в cookie. */ }
            location.assign("/join/" + answer.id);
          }).catch(failure => setError(failure.message)).finally(() => setBusy(false));
        }}>
          <label>Код соревнования<input required minLength={10} maxLength={10} value={code}
            autoCapitalize="characters" onChange={event => setCode(event.target.value.toUpperCase())} /></label>
          <label>Имя или псевдоним<input required maxLength={28} value={name} onChange={event => setName(event.target.value)} /></label>
          {error && <p role="alert" className="live-error">{error}</p>}
          <button className="live-primary" disabled={busy}>Войти в зал <ArrowRight size={17} /></button>
        </form></section> : <>
        <h1>Напиши алгоритм. Управляй змейкой.</h1>
        <p>Введи код от преподавателя, чтобы соревноваться с классом, или попробуй команды на тренировке.</p>
        <div className="home-actions"><a className="panel home-card" href="/join"><Flag size={24} /><h2>Присоединиться к соревнованию</h2><ArrowRight size={17} /></a>
          <a className="panel home-card" href="/training"><Play size={24} /><h2>Тренироваться самостоятельно</h2><ArrowRight size={17} /></a></div>
        <ReturnLink />
      </>}
    </main></>;
}

function ReturnLink() {
  let saved: string | null = null;
  try { saved = localStorage.getItem("arena-contest"); } catch { /* Хранилище недоступно. */ }
  return saved && /^\d+$/.test(saved) ? <a className="return-link" href={"/join/" + saved}>Вернуться в своё соревнование</a> : null;
}

export function Participant({ id }: { id: string }) {
  const path = "/api/contest/" + id;
  const { snapshot, received, connected, error } = useLive(path + "/state", path + "/ws");
  const phase = snapshot?.event.phase;
  const name = snapshot?.participants.find(person => person.id === snapshot.me)?.name;
  return <><header className="top"><div className="shell top-inner"><Brand /><span className="top-mode">{name ?? "Участник"}</span></div></header>
    <main className="shell live-main">
      {!snapshot ? <div className="panel live-card" role="status">{error || "Подключаемся к соревнованию…"} {error && <a href="/join">Ввести код</a>}</div> : <>
        <div className="live-heading">
          <div><p>{snapshot.event.title} · {phaseLabel[snapshot.event.phase]}</p>
            <h1>{phase === "writing" ? snapshot.round?.title : phaseLabel[snapshot.event.phase]}</h1>
            <p>{phase === "writing" ? snapshot.round?.description : snapshot.event.description}</p></div>
          {(phase === "writing" || phase === "countdown") && <div className="timer-block"><Clock snapshot={snapshot} received={received} />
            {snapshot.event.paused_ms !== null && <small>Таймер на паузе</small>}</div>}
        </div>
        {!connected && <p role="status" className="live-connection">Восстанавливаем соединение…</p>}
        {phase === "lobby" && <section className="panel live-card">
          <h2>{name}, ты в зале ожидания</h2><p>Подключено {snapshot.participants.filter(person => person.connected).length} из {snapshot.event.players}. Дождись, пока преподаватель откроет раунд.</p>
        </section>}
        {phase === "writing" && <ParticipantWork key={snapshot.event.ordinal} id={id} snapshot={snapshot} connected={connected} />}
        {(phase === "frozen" || phase === "countdown" || phase === "match") && <section className="panel live-card">
          <h2>Редактирование закрыто</h2><p>{snapshot.own_error ?? (snapshot.draft?.saved_ms ? "Твой сохранённый алгоритм зафиксирован. Теперь можно смотреть матч." : "Решение не было сохранено, поэтому змейка не участвует в матче.")}</p>
          <a href={"/display/" + id}>Смотреть общую арену</a>
        </section>}
        {(phase === "results" || phase === "finished") && <Results snapshot={snapshot} />}
      </>}
    </main></>;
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
  return <DraftWorkspace id={id} ordinal={ordinal} level={level} incoming={snapshot.draft} connected={connected} />;
}

function DraftWorkspace({ id, ordinal, level, incoming, connected }: { id: string; ordinal: number; level: LevelDetail; incoming: Draft | null; connected: boolean }) {
  const [ack, setAck] = useState<Draft | null>(incoming);
  const [initial, setInitial] = useState(incoming?.source ?? level.starter);
  const [source, setSource] = useState(initial);
  const [version, setVersion] = useState(0);
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(incoming?.error ?? "");
  const current = useRef(source);
  const accepted = useRef(ack);
  const working = useRef(false);
  const queued = useRef(false);
  const active = useRef(true);
  const retryable = useRef(false);
  useEffect(() => () => { active.current = false; }, []);

  function setAccepted(draft: Draft) { accepted.current = draft; setAck(draft); }

  useEffect(() => {
    if (!working.current && incoming && incoming.revision > (accepted.current?.revision ?? 0) && incoming.source === current.current) {
      setAccepted(incoming); setDirty(false); setError("");
    }
  }, [incoming]);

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
      setError(saved.error ?? "");
    } catch (failure) {
      retryable.current = failure instanceof RequestError && (failure.status === 0 || failure.status === 503);
      if (active.current) setError((failure as Error).message);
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
  }, [source, dirty, busy, error]);

  const confirmed = dirty ? null : ack;
  const newer = incoming && incoming.revision > (ack?.revision ?? 0);
  return <>
    {error && <p role="alert" className="live-error">{error} {dirty && !newer && <button onClick={() => void send(false)}>Повторить сохранение</button>}
      {newer && <button onClick={() => {
        if (!window.confirm("Заменить текст последней сохранённой версией?")) return;
        const code = incoming.source ?? level.starter;
        setAccepted(incoming); setInitial(code); current.current = code; setSource(code); setDirty(false); setError(""); setVersion(value => value + 1);
      }}>Загрузить сохранённую версию</button>}</p>}
    <Workspace key={version} level={{ ...level, starter: initial }} client={practiceClient(id, ordinal)} localDraft={false}
      sourceChanged={value => {
        current.current = value; setSource(value);
        setDirty(value !== (accepted.current?.source ?? level.starter) || working.current);
        setError("");
      }}
      draftStatus={<span role="status">{busy ? "Сохраняем…" : dirty ? "Изменения не сохранены" :
        confirmed?.saved_ms ? `${confirmed.ready ? "Решение сдано" : "Сохранено"} в ${new Date(confirmed.saved_ms).toLocaleTimeString("ru")}` : "Черновик ещё не сохранён"}</span>}
      submission={<button className="live-primary" onClick={() => void send(true)}><Send size={16} /> Сдать решение</button>} />
  </>;
}

export function Results({ snapshot }: { snapshot: Snapshot }) {
  const winners = snapshot.results.filter(row => row.winner).map(row => row.name);
  return <section className="panel live-results">
    {snapshot.event.interrupted ? <h2>Раунд прерван. Результаты не начислены.</h2>
      : <><h2>{winners.length > 1 ? "Ничья: " + winners.join(", ") : winners.length === 1 ? "Победитель: " + winners[0] : "Без победителя"}</h2>
        <div className="results-table"><table><thead><tr><th>Место</th><th>Участник</th><th>Очки</th><th>Длина</th><th>Еда</th><th>Шаги</th><th>Причина завершения</th></tr></thead>
          <tbody>{snapshot.results.map(row => <tr key={row.contestant_id}><td>{row.place ?? "—"}</td><td>{row.name}</td><td>{row.score}</td><td>{row.length}</td>
            <td>{row.food}</td><td>{row.steps}</td><td>{row.reason}</td></tr>)}</tbody></table></div></>}
    <h2>Общий зачёт</h2>
    <ol className="overall">{snapshot.totals.map(row => <li key={row.name}><strong>{row.place}. {row.name}</strong><span>{row.points} б.</span></li>)}</ol>
    {snapshot.event.phase !== "finished" && snapshot.event.ordinal + 1 < snapshot.event.round_count && <p>Следующий раунд №{snapshot.event.ordinal + 2} откроет преподаватель.</p>}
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
    <header className="display-top"><span>Алгоритм.Арена</span><strong>{snapshot?.event.title ?? "Трансляция"}</strong>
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
      {phase === "writing" && <section className="display-stage"><h1>{snapshot.round?.title}</h1><Clock snapshot={snapshot} received={received} />
        <p>{snapshot.event.paused_ms !== null ? "Таймер на паузе · " : ""}Готово решений: {snapshot.ready} / {snapshot.participants.length}</p>
        <progress max={Math.max(snapshot.participants.length, 1)} value={snapshot.ready} /></section>}
      {(phase === "frozen" || phase === "countdown") && <section className="display-stage"><h1>Приём решений завершён</h1>
        {phase === "countdown" ? <Clock snapshot={snapshot} received={received} /> : <p>Проверяем сохранённые алгоритмы…</p>}</section>}
      {phase === "match" && snapshot.arena && <div className="display-match">
        <div className="display-board" style={{ maxWidth: `min(100%, ${68 * snapshot.arena.width / snapshot.arena.height}vh)` }}>
          <ArenaCanvas board={snapshot.arena} goal={snapshot.round?.goal ?? null} effect={null} duration={Math.min(150, 1000 / (snapshot.round?.hz ?? 5))} runId={String(snapshot.event.ordinal)} projector />
        </div><aside><h2>{snapshot.round?.title}</h2><p>Шаг {snapshot.arena.tick}</p>
          <div className="display-leaders">{[...snapshot.arena.snakes].sort((a, b) => b.score - a.score || Number(b.alive)-Number(a.alive) || a.id - b.id).slice(0,10).map(snake =>
            <div key={snake.id}><span className="leader-dot" style={{ background: colorForSnake(snake.id - 1) }} />
              <span>{snapshot.arena!.snakes.length > 8 && `${snake.id}. `}{snake.name}{!snake.alive && <small>Выбыла</small>}</span><strong>{snake.score}</strong></div>)}</div>
          {snapshot.arena.snakes.length > 10 && <p>Ещё {snapshot.arena.snakes.length - 10} участников · полная таблица после матча</p>}
        </aside></div>}
      {(phase === "results" || phase === "finished") && <><h1>{phaseLabel[phase]}</h1><Results snapshot={snapshot} /></>}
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

