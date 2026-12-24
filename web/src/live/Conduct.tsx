// Панель проведения раунда: подключение, таймер, участники и результаты.

import { useState } from "react";
import { Flag, Monitor, Pause, Play, Square, TimerReset } from "lucide-react";
import { adminRequest } from "../admin/model";
import { Clock, phaseLabel, playerStatus, useLive, type Draft } from "./model";
import { Results } from "./Pages";

export function Conduct({ id, close }: { id: number; close: () => void }) {
  const path = `/api/admin/live/${id}`;
  const { snapshot, received, connected, error } = useLive(path, path + "/ws");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [seconds, setSeconds] = useState(30);
  const [filter, setFilter] = useState("all");
  const [view, setView] = useState<{ name: string; draft: Draft; ordinal: number }>();
  const phase = snapshot?.event.phase;
  const canExclude = phase === "lobby" || phase === "writing";
  const visible = snapshot?.participants.filter(person => filter === "all" ||
    (filter === "offline" && !person.connected) || (filter === "ready" && person.ready) ||
    (filter === "writing" && person.connected && !person.ready && person.status !== "invalid") ||
    (filter === "errors" && (person.status === "invalid" || person.status === "missing"))) ?? [];
  function act(action: string, extra: Record<string, number> = {}) {
    setBusy(true); setMessage("");
    const roundCommand = action === "open" || action === "start" ? {} : { ordinal: snapshot?.event.ordinal };
    void adminRequest(`/live/${id}`, "POST", { action, ...roundCommand, ...extra })
      .catch(error => setMessage(error.message)).finally(() => setBusy(false));
  }
  return <section className="conduct">
    <div className="section-lead"><div><h1>{snapshot?.event.title ?? "Проведение соревнования"}</h1>
      {snapshot && <p>{phaseLabel[snapshot.event.phase]}{snapshot.round && ` · Раунд ${snapshot.event.ordinal + 1} из ${snapshot.event.round_count}`}</p>}</div>
      <div className="action-row"><button onClick={close}>К соревнованиям</button>
        {phase && phase !== "draft" && <a className="link-button" href={"/display/" + id} target="_blank" rel="noreferrer"><Monitor size={17} /> Открыть трансляцию</a>}</div></div>
    {(message || error) && <p role="alert" className="admin-alert">{message || error}</p>}
    {!connected && snapshot && <p className="live-connection">Восстанавливаем соединение…</p>}
    {snapshot && <>
      <div className="panel conduct-status">
        <div><small>Код подключения</small><code>{snapshot.event.code}</code></div>
        <div><small>Подключено</small><strong>{snapshot.participants.filter(person => person.connected).length} / {snapshot.event.players}</strong></div>
        {phase !== "lobby" && <div><small>Принято решений</small><strong>{snapshot.ready} / {snapshot.participants.length}</strong></div>}
        {(phase === "writing" || phase === "countdown") && <div><small>{snapshot.event.paused_ms === null ? "Осталось времени" : "Пауза"}</small><Clock snapshot={snapshot} received={received} /></div>}
      </div>
      {snapshot.round && <div className="conduct-round"><h2><Flag size={17} /> {snapshot.round.title}</h2><p>{snapshot.round.description} · Обзор: {snapshot.round.vision_size ?? 11} × {snapshot.round.vision_size ?? 11}</p></div>}
      {phase === "lobby" && <div className="panel lobby-instructions">
        <p>Поделись ссылкой или кодом с участниками. Приём и редактирование алгоритмов откроются перед каждым раундом.</p>
        <a className="link-button" href={"/join/" + encodeURIComponent(snapshot.event.code)} target="_blank" rel="noreferrer">Открыть вход участника</a>
      </div>}
      <div className="action-row conduct-controls">
        {phase === "draft" && <button className="admin-primary" disabled={busy} onClick={() => act("open")}><Flag size={17} /> Открыть подключение</button>}
        {phase === "lobby" && <button className="admin-primary" disabled={busy || snapshot.participants.length < 2} onClick={() => act("start")}><Play size={17} /> Открыть подготовку</button>}
        {phase === "lobby" && snapshot.participants.length < 2 && <p className="admin-note">Для начала нужны минимум два участника.</p>}
        {phase === "writing" && <>
          {snapshot.event.paused_ms === null ? <button disabled={busy} onClick={() => act("pause")}><Pause size={17} /> Пауза</button>
            : <button disabled={busy} onClick={() => act("resume")}><Play size={17} /> Продолжить</button>}
          <label className="conduct-add">Секунды <input aria-label="Добавить секунд" type="number" min={1} max={600} value={seconds}
            onChange={event => setSeconds(Number(event.target.value))} /></label>
          <button disabled={busy || seconds < 1 || seconds > 600} onClick={() => act("add", { seconds })}><TimerReset size={16} /> Добавить время</button>
          <button className="admin-primary" disabled={busy} onClick={() => {
            if (window.confirm("Завершить приём решений на текущий раунд? В матч попадут последние успешно сданные версии. Если предусмотрен следующий раунд, редактирование откроется снова перед ним.")) act("stop");
          }}><Square size={16} /> Завершить приём решений</button>
        </>}
        {phase === "results" && <button className="admin-primary" disabled={busy} onClick={() => {
          if (snapshot.event.ordinal + 1 < snapshot.event.round_count || window.confirm("Завершить соревнование и опубликовать итоговый зачёт?")) act("next");
        }}>
          {snapshot.event.ordinal + 1 < snapshot.event.round_count ? "Подготовка следующего раунда" : "Завершить соревнование"}</button>}
      </div>
      <section className="panel resource-list">
        <div className="panel-heading"><h2>Участники</h2>
          <select aria-label="Статус участника" value={filter} onChange={event => setFilter(event.target.value)}>
            <option value="all">Все</option><option value="writing">Пишут</option><option value="ready">Сдали</option>
            <option value="errors">С ошибками</option><option value="offline">Не в сети</option>
          </select></div>
        {visible.length === 0 && <p className="empty-text">{snapshot.participants.length ? "Нет участников с таким статусом." : "Участников пока нет."}</p>}
        {visible.map(person => <div key={person.id} className="resource-row">
          <div><strong>{person.name}</strong><small>{person.connected ? "В сети" : "Не в сети"} · {playerStatus[person.status] ?? person.status}
            </small></div>
          <div className="action-row">
            {snapshot.event.ordinal >= 0 && <button onClick={() => {
              const ordinal = snapshot.event.ordinal;
              setMessage("");
              void adminRequest<Draft>(`/live/${id}/source/${person.id}`).then(draft => {
                setView({ name: person.name, draft, ordinal });
              }).catch(error => setMessage(error.message));
            }}>Исходник</button>}
            {canExclude && <button disabled={busy} onClick={() => {
              if (window.confirm(`Исключить участника «${person.name}»?`)) act("exclude", { contestant_id: person.id });
            }}>Исключить</button>}
          </div></div>)}
      </section>
      {view && view.ordinal === snapshot.event.ordinal && <section className="panel live-card"><div className="action-row"><h2>{view.name}</h2><button onClick={() => setView(undefined)}>Закрыть исходник</button></div>
        <pre className="view-source">{view.draft.source ?? "Черновик отсутствует."}</pre>{view.draft.error && <p className="live-error">{view.draft.error}</p>}</section>}
      {(phase === "results" || phase === "finished") && <Results snapshot={snapshot} />}
    </>}
  </section>;
}
