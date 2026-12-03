import { useState } from "react";
import { ArrowDown, ArrowUp, Plus, Save, Trash2 } from "lucide-react";
import { adminRequest, MAX_PLAYERS, type Competition, type CompetitionDraft, type Round, type SavedLevel } from "./model";

export function CompetitionForm({ levels, original, saved, cancel }: {
  levels: SavedLevel[]; original?: Competition; saved: (value: Competition) => void; cancel: () => void;
}) {
  const [draft, setDraft] = useState<CompetitionDraft>(() => original
    ? { title: original.title, description: original.description, players: original.players, ready: original.status === "ready", rounds: original.rounds }
    : { title: "", description: "", players: 1, ready: false, rounds: [] });
  const [choice, setChoice] = useState(levels[0]?.id ?? 0);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const change = (data: Partial<CompetitionDraft>) => { setDraft(value => ({ ...value, ...data })); setError(""); };
  const changeRound = (index: number, value: Partial<Round>) =>
    change({ rounds: draft.rounds.map((round, i) => i === index ? { ...round, ...value } : round) });
  const move = (index: number, offset: number) => {
    const rounds = [...draft.rounds];
    [rounds[index], rounds[index + offset]] = [rounds[index + offset], rounds[index]];
    change({ rounds });
  };
  const save = async () => {
    setBusy(true); setError("");
    try {
      const { rounds, ...data } = draft;
      const input = { ...data, rounds: rounds.map(({ level_id, writing_seconds }) => ({ level_id, writing_seconds })) };
      saved(await adminRequest<Competition>(original ? "/competitions/" + original.id : "/competitions", original ? "PUT" : "POST", input));
    } catch (failure) { setError((failure as Error).message); }
    finally { setBusy(false); }
  };
  return <form onSubmit={event => { event.preventDefault(); void save(); }}>
    <div className="section-lead"><div><h1>{original ? "Редактирование соревнования" : "Новое соревнование"}</h1>
      {original && <p>Код подключения <code>{original.code}</code></p>}</div>
      <div className="action-row"><button type="button" onClick={cancel}>К списку</button>
        <button className="admin-primary" disabled={busy}><Save size={17} /> Сохранить соревнование</button></div></div>
    {error && <p role="alert" className="admin-alert">{error}</p>}
    <div className="competition-grid">
      <section className="panel">
        <div className="panel-heading"><h2>Настройки соревнования</h2></div>
        <div className="admin-fields">
          <label>Название соревнования<input required maxLength={80} value={draft.title} onChange={event => change({ title: event.target.value })} /></label>
          <label>Описание<textarea rows={4} maxLength={3000} value={draft.description} onChange={event => change({ description: event.target.value })} /></label>
          <label>Лимит участников<input type="number" required min={1} max={MAX_PLAYERS} value={Number.isNaN(draft.players) ? "" : draft.players}
            onChange={event => change({ players: event.target.valueAsNumber })} /></label>
          <label className="check-label"><input type="checkbox" checked={draft.ready} onChange={event => change({ ready: event.target.checked })} />Отметить как готовое</label>
        </div>
      </section>
      <section className="panel">
        <div className="panel-heading"><h2>Раунды</h2><span className="file-name">{draft.rounds.length} / 20</span></div>
        <div className="admin-fields">
          {draft.rounds.length === 0 && <p className="empty-text">Добавь сохранённый уровень, чтобы составить первый раунд.</p>}
          {draft.rounds.map((round, index) => <div className="round-row" key={index}>
            <div><small>Раунд {index + 1}</small><strong>{levels.find(level => level.id === round.level_id)?.title ?? round.title}</strong></div>
            <label>Время, с<input type="number" required min={10} max={7200} value={Number.isNaN(round.writing_seconds) ? "" : round.writing_seconds}
              onChange={event => changeRound(index, { writing_seconds: event.target.valueAsNumber })} /></label>
            <div className="action-row">
              <button type="button" aria-label="Поднять раунд" disabled={index === 0} onClick={() => move(index, -1)}><ArrowUp size={15} /></button>
              <button type="button" aria-label="Опустить раунд" disabled={index === draft.rounds.length - 1} onClick={() => move(index, 1)}><ArrowDown size={15} /></button>
              <button type="button" aria-label="Удалить раунд" onClick={() => change({ rounds: draft.rounds.filter((_, i) => i !== index) })}><Trash2 size={15} /></button>
            </div>
          </div>)}
          <div className="round-add"><label>Уровень для раунда<select value={choice} disabled={!levels.length} onChange={event => setChoice(Number(event.target.value))}>
            {!levels.length && <option value={0}>Сначала создай уровень</option>}
            {levels.map(level => <option key={level.id} value={level.id}>{level.title}</option>)}
          </select></label><button type="button" disabled={!choice || draft.rounds.length >= 20} onClick={() => {
            const level = levels.find(item => item.id === choice);
            if (level) change({ rounds: [...draft.rounds, { level_id: level.id, writing_seconds: level.writing_seconds }] });
          }}><Plus size={16} /> Добавить раунд</button></div>
        </div>
      </section>
    </div>
  </form>;
}
