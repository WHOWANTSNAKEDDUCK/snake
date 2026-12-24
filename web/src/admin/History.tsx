// Просмотр истории соревнований, результатов, исходников и выгрузка таблиц.

import { useEffect, useState } from "react";
import { Archive, Copy, Download, Search, Trash2 } from "lucide-react";
import { adminRequest, type Competition } from "./model";
import { playerStatus, canonicalResult, resultStatus, type ResultRow, type Snapshot } from "../live/model";

type Summary = { id: number; title: string; status: "finished" | "archived"; created_ms: number | null; finished_ms: number | null; round_count: number };
type Program = { id: number; name: string; status: string; has_error: boolean; has_source: boolean };
type Round = { ordinal: number; title: string; attempted: boolean; results: ResultRow[]; programs: Program[] };
type Detail = { title: string; description: string; rounds: Round[]; totals: Snapshot["totals"]; participants: { name: string; excluded: boolean }[] };
type Source = { name: string; source: string | null; revision: number | null; error: string | null; status: string };
const localDate = (time: number) => {
  const date = new Date(time);
  return [date.getFullYear(), String(date.getMonth() + 1).padStart(2, "0"), String(date.getDate()).padStart(2, "0")].join("-");
};

export function History({ onChange }: { onChange: () => void }) {
  const [list, setList] = useState<Summary[]>([]);
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("");
  const [date, setDate] = useState("");
  const [active, setActive] = useState<Summary>();
  const [detail, setDetail] = useState<Detail>();
  const [round, setRound] = useState(0);
  const [source, setSource] = useState<Source>();
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(true);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    let active = true;
    adminRequest<Summary[]>("/history").then(value => { if (active) setList(value); })
      .catch(error => { if (active) setError(error.message); }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [refresh]);

  useEffect(() => {
    if (busy || active) return;
    let current = true;
    const timer = window.setInterval(() => {
      void adminRequest<Summary[]>("/history").then(value => {
        if (current) setList(value);
      }).catch(() => undefined);
    }, 5000);
    return () => { current = false; window.clearInterval(timer); };
  }, [busy, active]);

  async function act(action: () => Promise<void>) {
    if(busy) return;
    setBusy(true);setError("");setMessage("");
    try { await action(); } catch(failure) { setError((failure as Error).message); } finally { setBusy(false); }
  }
  function remove(entry: Summary) {
    if (!window.confirm(`Удалить соревнование «${entry.title}» и его результаты?`)) return;
    void act(async () => {
      await adminRequest(`/competitions/${entry.id}`, "DELETE");
      setList(all => all.filter(item => item.id !== entry.id));
      setActive(undefined); setDetail(undefined); setSource(undefined);
      onChange(); setMessage("Соревнование удалено.");
    });
  }
  const filtered = list.filter(entry => {
    const time = entry.finished_ms ?? entry.created_ms;
    return entry.title.toLocaleLowerCase("ru").includes(search.trim().toLocaleLowerCase("ru")) &&
      (!status || entry.status === status) && (!date || (time !== null && localDate(time) === date));
  });
  const current = detail?.rounds[round];
  const canonical = current?.results.some(canonicalResult) ?? false;
  return <section>
    <div className="section-lead"><div><h1>{detail?.title ?? "История соревнований"}</h1>
      <p>{detail?.description ?? "Итоги, раунды и зафиксированные решения."}</p></div>
      {active && <div className="action-row">
        <button onClick={() => { setActive(undefined); setDetail(undefined); setSource(undefined); setError(""); setMessage(""); }}>К истории</button>
        <a className="link-button" href={`/api/admin/history/${active.id}/csv`}><Download size={16}/> Скачать CSV</a>
        <button disabled={busy} onClick={() => void act(async () => {
          await adminRequest<Competition>(`/competitions/${active.id}/duplicate`, "POST");
          onChange();setMessage("Копия создана в разделе «Соревнования».");
        })}><Copy size={16}/> Дублировать</button>
        <button disabled={busy} onClick={() => remove(active)}><Trash2 size={16}/> Удалить</button>
        {active.status !== "archived" && <button disabled={busy} onClick={() => {
          if (window.confirm("Архивировать соревнование? Результаты останутся доступны.")) void act(async () => {
            await adminRequest(`/competitions/${active.id}/archive`, "POST");
            setActive({ ...active,status:"archived" });setRefresh(value => value + 1);onChange();setMessage("Соревнование архивировано.");
          });
        }}><Archive size={16}/> Архивировать</button>}
      </div>}
    </div>
    {error && <p className="admin-alert" role="alert">{error}</p>}
    {message && <p className="admin-success" role="status">{message}</p>}
    {!detail ? <div className="panel resource-list">
      <div className="history-filters">
        <label><Search size={16}/> Название<input value={search} onChange={event => setSearch(event.target.value)} placeholder="Найти соревнование" /></label>
        <label>Статус<select value={status} onChange={event => setStatus(event.target.value)}><option value="">Все</option><option value="finished">Завершено</option><option value="archived">Архив</option></select></label>
        <label>Дата<input type="date" value={date} onChange={event => setDate(event.target.value)} /></label>
      </div>
      {!filtered.length && <p className="empty-text">{busy ? "Загружаем историю…" : "Нет соревнований по этим условиям."}</p>}
      {filtered.map(entry => <div className="resource-row" key={entry.id}><div>
        <strong>{entry.title}</strong><small>{entry.status==="archived"?"Архив":"Завершено"} · раундов: {entry.round_count} · {entry.finished_ms
          ? new Date(entry.finished_ms).toLocaleDateString("ru") : entry.created_ms ? "создано " + new Date(entry.created_ms).toLocaleDateString("ru") : "дата не сохранена"}</small></div>
        <div className="action-row"><button disabled={busy} onClick={() => void act(async () => {
          setDetail(await adminRequest<Detail>(`/history/${entry.id}`));
          setActive(entry);setRound(0);setSource(undefined);
        })}>Открыть результаты</button><button disabled={busy} onClick={() => remove(entry)}><Trash2 size={15}/> Удалить</button></div></div>)}
    </div> : <>
      <div className="panel live-results"><h2>Общий зачёт</h2>
        <p>В зачёте указаны баллы, начисленные по правилам каждого проведённого раунда.</p>
        {detail.totals.length ? <ol className="overall">{detail.totals.map((person,index) =>
          <li key={index}><strong>{person.place}. {person.name}</strong><span>{person.points} б.</span></li>)}</ol> : <p>Результатов пока нет.</p>}
      </div>
      <details className="panel live-results"><summary>Участники · {detail.participants.length}</summary>
        <ul>{detail.participants.map((person,index) => <li key={index}>{person.name}{person.excluded ? " · исключён" : ""}</li>)}</ul>
      </details>
      {current && <section className="panel live-results">
        <label className="round-picker">Раунд<select value={round} onChange={event => { setRound(Number(event.target.value));setSource(undefined); }}>
          {detail.rounds.map((item,index) => <option key={item.ordinal} value={index}>{item.ordinal + 1}. {item.title}</option>)}
        </select></label>
        {!current.results.length && <p>{current.attempted ? "Раунд без начисленных результатов." : "Раунд не проводился."}</p>}
        {current.results.length > 0 && <div className="results-table"><table><thead><tr><th>Место</th><th>Участник</th>{!canonical && <th>Очки</th>}{canonical && <th>Турнирные баллы</th>}{canonical && <th>Статус</th>}<th>Еда</th><th>Длина</th><th>{canonical ? "Прожитые тики" : "Шаги"}</th><th>Причина завершения</th><th>Алгоритм</th></tr></thead>
          <tbody>{current.results.map(row => <tr key={row.contestant_id}><td>{row.place ?? "—"}</td><td>{row.name}</td>{!canonical && <td>{row.score}</td>}{canonical && <td>{row.tournament_points ?? 0}</td>}{canonical && <td>{resultStatus(row)}</td>}<td>{row.food}</td><td>{row.length}</td><td>{row.steps}</td><td>{row.reason}</td><td>{row.algorithm_error ? "Ошибка или отсутствует" : "Исполнен"}</td></tr>)}</tbody></table></div>}
        {current.programs.map(person => <div className="resource-row" key={person.id}><div><strong>{person.name}</strong>
          <small>{person.has_error ? "Ошибка алгоритма" : playerStatus[person.status] ?? person.status}</small></div>
          {person.has_source && <button disabled={busy} onClick={() => void act(async () => {
            setSource(await adminRequest<Source>(`/history/${active!.id}/rounds/${current.ordinal}/source/${person.id}`));
          })}>Зафиксированный исходник</button>}</div>)}
        {source && <div className="frozen-source"><div className="action-row"><h2>Алгоритм участника · {source.name}</h2><button onClick={() => setSource(undefined)}>Закрыть</button></div>
          {source.error && <p className="live-error">{source.error}</p>}<pre className="view-source">{source.source ?? "Решение отсутствует."}</pre></div>}
      </section>}
    </>}
  </section>;
}
