// Форма соревнования: выбор уровней, вместимости и времени каждого раунда.

import { useState } from "react";
import { ArrowDown, ArrowUp, Plus, Save, Trash2 } from "lucide-react";
import { adminRequest, difficulties, MAX_PLAYERS, isCompetitionMap, type Competition, type CompetitionDraft, type Round, type SavedLevel } from "./model";

export function CompetitionForm({ levels: allLevels, original, levelId, saved, cancel }: {
  levels: SavedLevel[]; original?: Competition; levelId?: number; saved: (value: Competition) => void; cancel: () => void;
}) {
  const levels = allLevels.filter(isCompetitionMap);
  const firstLevel = levels.find(level => level.id === levelId)
    ?? levels.find(level => level.template_key?.startsWith("contest-survival")) ?? levels[0];
  const roundFor = (level: SavedLevel): Round => ({ level_id: level.id, writing_seconds: level.writing_seconds });
  const [draft, setDraft] = useState<CompetitionDraft>(() => original
    ? { title: original.title, description: original.description, players: original.players, ready: original.status === "ready", rounds: original.rounds }
    : { title: "", description: "", players: Math.min(4, firstLevel?.players ?? 2), ready: true, rounds: firstLevel ? [roundFor(firstLevel)] : [] });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const capacity = (rounds: Round[]) => Math.min(MAX_PLAYERS, ...rounds.map(round =>
    levels.find(level => level.id === round.level_id)?.players ?? 0));
  const maximum = capacity(draft.rounds);
  const selectedLevels = draft.rounds.map(round => levels.find(level => level.id === round.level_id));
  const commonBlocks = ([["conditions", "условия"], ["loops", "циклы"], ["logic", "логика"]] as const)
    .filter(([feature]) => selectedLevels.length > 0 && selectedLevels.every(level => level?.[feature]))
    .map(([, label]) => label);
  const templates = levels.filter(level => level.template_key);
  const customLevels = levels.filter(level => !level.template_key);
  const fits = Number.isInteger(draft.players) && draft.players >= 2 && draft.players <= maximum;
  const change = (data: Partial<CompetitionDraft>) => { setDraft(value => ({ ...value, ...data })); setError(""); };
  const changeRound = (index: number, value: Partial<Round>) =>
    change({ rounds: draft.rounds.map((round, i) => i === index ? { ...round, ...value } : round) });
  const selectLevel = (index: number, id: number) => {
    const level = levels.find(item => item.id === id);
    if (!level) return;
    // Смена карты не должна сбрасывать уже выставленное преподавателем время.
    const rounds = draft.rounds.map((round, i) => i === index
      ? { level_id: level.id, writing_seconds: round.writing_seconds } : round);
    change({ rounds });
  };
  const move = (index: number, offset: number) => {
    const rounds = [...draft.rounds];
    [rounds[index], rounds[index + offset]] = [rounds[index + offset], rounds[index]];
    change({ rounds });
  };
  const save = async () => {
    if (busy) return;
    if (!fits || (draft.ready && !draft.rounds.length)) {
      setError("Укажи от 2 до 30 участников и выбери для каждого раунда карту достаточной вместимости.");
      return;
    }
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
        <button className="admin-primary" disabled={busy}><Save size={17} /> {original ? "Сохранить изменения" : draft.ready ? "Создать соревнование" : "Сохранить черновик"}</button></div></div>
    {error && <p role="alert" className="admin-alert">{error}</p>}
    <div className="competition-grid">
      <section className="panel">
        <div className="panel-heading"><h2>Настройки соревнования</h2></div>
        <div className="admin-fields">
          <p>Выживание: живые всегда выше погибших. Среди живых решает длина, среди погибших — прожитые тики, затем длина.</p>
          <label>Название соревнования<input required maxLength={80} placeholder="Например, Кубок 7-го класса" value={draft.title} onChange={event => change({ title: event.target.value })} /></label>
          <label>Лимит участников<input type="number" required min={2} max={MAX_PLAYERS} value={Number.isNaN(draft.players) ? "" : draft.players}
            onChange={event => change({ players: event.target.valueAsNumber })} /><small>Вместимость выбранных карт: до {maximum} участников. {draft.players > maximum && "Уменьши число участников или замени карту."}</small></label>
          <details className="competition-options">
            <summary>Дополнительные настройки</summary>
            <label>Описание<textarea rows={3} maxLength={3000} value={draft.description} onChange={event => change({ description: event.target.value })} /></label>
            <label className="check-label"><input type="checkbox" checked={!draft.ready} onChange={event => change({ ready: !event.target.checked })} />Сохранить как черновик</label>
          </details>
        </div>
      </section>
      <section className="panel">
        <div className="panel-heading"><h2>Раунды</h2><span className="file-name">{draft.rounds.length} / 20</span></div>
        <div className="admin-fields">
          <p className="admin-note">Перед каждым раундом даётся время на подготовку. Участники могут изменить и пересдать алгоритм или оставить последнюю принятую версию. Для всех карт доступны только общие конструкции языка{selectedLevels.length ? ": " + (commonBlocks.join(", ") || "без условий, циклов и логических связок") : ""}.</p>
          {draft.rounds.length === 0 && <p className="empty-text">Добавь раунд и выбери для него уровень.</p>}
          {draft.rounds.map((round, index) => <div className="round-row" key={index}>
            <label>Уровень раунда {index + 1}<select value={round.level_id} onChange={event => selectLevel(index, Number(event.target.value))}>
              {!levels.some(level => level.id === round.level_id) && <option value={round.level_id} disabled>Карта с архивными правилами — замени её</option>}
              {templates.length > 0 && <optgroup label="Готовые соревновательные карты">
                {templates.map(level => <option key={level.id} value={level.id}>{level.title} · {difficulties[level.difficulty]}</option>)}
              </optgroup>}
              {customLevels.length > 0 && <optgroup label="Мои соревновательные карты">
                {customLevels.map(level => <option key={level.id} value={level.id}>{level.title} · до {level.players} чел.</option>)}
              </optgroup>}
            </select></label>
            <label>На подготовку, с<input type="number" required min={10} max={7200} value={Number.isNaN(round.writing_seconds) ? "" : round.writing_seconds}
              onChange={event => changeRound(index, { writing_seconds: event.target.valueAsNumber })} /></label>
            <div className="action-row">
              <button type="button" aria-label="Поднять раунд" disabled={index === 0} onClick={() => move(index, -1)}><ArrowUp size={15} /></button>
              <button type="button" aria-label="Опустить раунд" disabled={index === draft.rounds.length - 1} onClick={() => move(index, 1)}><ArrowDown size={15} /></button>
              <button type="button" aria-label="Удалить раунд" onClick={() => change({ rounds: draft.rounds.filter((_, i) => i !== index) })}><Trash2 size={15} /></button>
            </div>
          </div>)}
          <button type="button" className="add-round" disabled={!firstLevel || draft.rounds.length >= 20} onClick={() => {
            const level = levels.find(item => item.template_key?.startsWith("contest-survival") && item.players >= draft.players)
              ?? levels.find(item => item.players >= draft.players) ?? firstLevel;
            if (level) change({ rounds: [...draft.rounds, roundFor(level)] });
          }}><Plus size={16} /> Добавить раунд</button>
        </div>
      </section>
    </div>
  </form>;
}
