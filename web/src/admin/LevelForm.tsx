// Редактирование параметров уровня, сохранение и тренировочный предпросмотр.

import { useEffect, useState } from "react";
import { FlaskConical, Save } from "lucide-react";
import type { LevelDetail } from "../api";
import { Workspace } from "../Training";
import { MapEditor } from "./MapEditor";
import { adminRequest, difficulties, mapIssue, previewClient, previewDetail, MAX_PLAYERS, type Draft, type SavedLevel } from "./model";

type Numeric = "writing_seconds" | "vision_size" | "players" | "length" | "max_steps" | "ticks_per_second";

export function LevelForm({ initial, id, template, onSaved, onDirty, onBusy, onClose, onNew }: {
  initial: Draft; id?: number; template?: boolean; onSaved: (level: SavedLevel) => void;
  onDirty: (dirty: boolean) => void; onBusy: (busy: boolean) => void; onClose: () => void; onNew: () => void;
}) {
  const [draft, setDraft] = useState(initial);
  const [savedId, setSavedId] = useState(id);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [preview, setPreview] = useState<{ detail: LevelDetail; config: Draft }>();
  const [mapVersion, setMapVersion] = useState(0);
  const dirty = JSON.stringify(draft) !== JSON.stringify(initial);
  useEffect(() => { onDirty(dirty); }, [dirty, onDirty]);
  useEffect(() => { onBusy(busy); }, [busy, onBusy]);
  const issue = mapIssue(draft);
  const closeStarts = draft.competition && draft.starts.some(({ cell }, index) =>
    draft.starts.slice(index + 1).some(({ cell: other }) => Math.abs(cell.x - other.x) + Math.abs(cell.y - other.y) < 4));

  function change(data: Partial<Draft>) {
    if (busy) return;
    setDraft(old => ({ ...old, ...data }));
    setError("");
    setSaved(false);
  }

  async function submit(action: "save" | "preview") {
    if (busy) return;
    if (!draft.competition) { setError("Не заданы правила выживания."); return; }
    if (!draft.title.trim() || !draft.description.trim() || issue) {
      setError(issue || "Укажи название и описание задания.");
      return;
    }
    setBusy(true); setError("");
    try {
      if (action === "preview") setPreview({ detail: await previewDetail(draft), config: draft });
      else {
        const level = await adminRequest<SavedLevel>(savedId ? "/levels/" + savedId : "/levels", savedId ? "PUT" : "POST", draft);
        const { id: _id, template_key: _templateKey, ...definition } = level;
        setDraft(definition);
        setSavedId(level.id); setSaved(true); onSaved(level);
      }
    } catch (failure) { setError((failure as Error).message); }
    finally { setBusy(false); }
  }

  const number = (name: string, field: Numeric, min: number, max: number, step = 1) => (
    <label key={field}>{name}<input type="number" min={min} max={max} step={step} value={Number.isNaN(draft[field]) ? "" : draft[field]}
      onChange={event => {
        const value = event.target.valueAsNumber;
        change(field === "players" && Number.isInteger(value) && value >= 2 && value < draft.starts.length
          ? { players: value, starts: draft.starts.slice(0, value) } : { [field]: value });
      }} /></label>
  );
  const flag = (name: string, field: "loops" | "conditions" | "logic" | "last_survivor", disabled = false) => (
    <label className="check-label"><input type="checkbox" checked={draft[field]} disabled={disabled}
      onChange={event => change(field === "conditions" && !event.target.checked ? { conditions: false, logic: false } : { [field]: event.target.checked })} />{name}</label>
  );

  const rules = draft.competition;
  if (preview) return <div className="preview-page">
    <div className="section-lead"><div><h1>{preview.detail.title}</h1><p>{preview.detail.board.snakes.length > 1
      ? "В предпросмотре все змейки выполняют один алгоритм."
      : "Изменения в предпросмотре не сохраняются."}</p></div>
      <button onClick={() => setPreview(undefined)}>Вернуться к карте</button></div>
    <Workspace level={preview.detail} client={previewClient(preview.config)} localDraft={false} />
  </div>;

  return <div>
    <div className="section-lead"><div><h1>{savedId ? "Редактирование карты" : template ? "Готовая карта" : "Новая карта"}</h1>
      {template && !savedId && <p>Изменения сохраняются в «Мои карты» как отдельная карта.</p>}</div>
      <div className="action-row">
        <button type="button" disabled={busy} onClick={onClose}>К списку карт</button>
        <button type="button" disabled={busy} onClick={onNew}>Создать новый</button>
        <button type="button" disabled={busy || !dirty} onClick={() => {
          if (window.confirm("Отменить несохранённые изменения?")) {
            setDraft(initial); setMapVersion(version => version + 1); setError(""); setSaved(false);
          }
        }}>Отменить изменения</button>
        <button type="button" disabled={busy} onClick={() => void submit("preview")}><FlaskConical size={17} /> Предпросмотр</button>
        <button type="button" className="admin-primary" disabled={busy} onClick={() => void submit("save")}><Save size={17} /> {template && !savedId ? "Сохранить копию" : "Сохранить карту"}</button></div></div>
    {error && <p role="alert" className="admin-alert">{error}</p>}
    {saved && <p role="status" className="admin-success">Карта сохранена.</p>}
    {issue && <p className="admin-note" role="status">{issue}</p>}
    <div className="constructor-grid" inert={busy}>
      <MapEditor key={mapVersion} draft={draft} change={change} />
      <div className="level-settings">
        <section className="panel"><div className="panel-heading"><h2>Задание</h2></div>
          <div className="admin-fields">
            <label>Название карты<input value={draft.title} maxLength={80} onChange={event => change({ title: event.target.value })} /></label>
            <label>Описание задания<textarea rows={3} value={draft.description} maxLength={3000} onChange={event => change({ description: event.target.value })} /></label>
            <div className="form-grid">
              <label>Сложность языка<select value={draft.difficulty} onChange={event => {
                const difficulty = event.target.value as Draft["difficulty"];
                change({ difficulty, loops: difficulty !== "beginner", conditions: difficulty === "advanced" || (Boolean(rules) && difficulty === "intermediate"), logic: difficulty === "advanced" });
              }}>{Object.entries(difficulties).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
              {number("Время подготовки, с", "writing_seconds", 10, 7200)}
            </div>
            <div className="check-row">{flag("Циклы", "loops", draft.difficulty === "beginner")}
              {flag("Условия", "conditions", draft.difficulty !== "advanced" && !(rules && draft.difficulty === "intermediate"))}
              {flag("Логика", "logic", !draft.conditions || draft.difficulty !== "advanced")}</div>
            <label>Стартовый пример<textarea className="admin-code" rows={3} value={draft.starter} onChange={event => change({ starter: event.target.value })} /></label>
          </div>
        </section>
        <section className="panel"><div className="panel-heading"><h2>Правила арены</h2></div>
          <div className="admin-fields">
            <div><strong>Выживание</strong><small>Собирай ягоды, увеличивай длину и избегай столкновений. При попадании голов в одну клетку или обмене клетками обе змейки погибают, яблоко остаётся на поле. Выбывшие исчезают без возрождения. Среди выживших побеждает самая длинная змейка.</small></div>
            <div className="form-grid">
              {number("Вместимость карты", "players", 2, MAX_PLAYERS)}{number("Длина змейки", "length", 1, 12)}
              {number("Лимит шагов", "max_steps", 1, 5000)}{number("Шагов в секунду", "ticks_per_second", 1, 20)}
              {number("Сторона квадрата обзора, клеток", "vision_size", 3, 41, 2)}
              <small>Обзор центрирован на голове и поворачивается вместе со змейкой. Нечётное число от 3 до 41, по умолчанию 11.</small>
              <small>Стартов на карте: {draft.starts.length} / {draft.players}.</small>
            </div>
            {rules && <label>Количество яблок<input type="number" min={0} max={100}
              value={Number.isNaN(rules.food_initial) ? "" : rules.food_initial} onChange={event => {
                const apples = event.target.valueAsNumber;
                change({ competition: { ...rules, food_initial: apples, food_minimum: apples, food_maximum: apples,
                  length_advantage: false, food_period: 0 } });
              }} /><small>Общее число яблок включает размещённые вручную. Остальные распределяются псевдослучайно по свободным клеткам; каждое съеденное яблоко сразу восполняется.</small></label>}
          </div>
        </section>
      </div>
    </div>
    {!issue && closeStarts && <p className="admin-note">Некоторые головы стартуют ближе четырёх клеток. Проверь ранние столкновения в тренировке.</p>}
  </div>;
}
