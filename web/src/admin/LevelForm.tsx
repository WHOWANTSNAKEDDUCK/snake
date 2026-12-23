// Редактирование параметров уровня, сохранение и тренировочный предпросмотр.

import { useEffect, useState } from "react";
import { FlaskConical, Save } from "lucide-react";
import type { LevelDetail } from "../api";
import { Workspace } from "../Training";
import { MapEditor } from "./MapEditor";
import { adminRequest, difficulties, mapIssue, previewClient, previewDetail, MAX_PLAYERS, competitionModes, type CompetitionRules, type Mode, type Draft, type SavedLevel } from "./model";

type Numeric = "writing_seconds" | "players" | "length" | "max_steps" | "ticks_per_second" | "seed" | "food_target";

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

  const number = (name: string, field: Numeric, min: number, max: number) => (
    <label key={field}>{name}<input type="number" min={min} max={max} value={Number.isNaN(draft[field]) ? "" : draft[field]}
      onChange={event => change({ [field]: event.target.valueAsNumber })} /></label>
  );
  const flag = (name: string, field: "loops" | "conditions" | "logic" | "last_survivor", disabled = false) => (
    <label className="check-label"><input type="checkbox" checked={draft[field]} disabled={disabled}
      onChange={event => change(field === "conditions" && !event.target.checked ? { conditions: false, logic: false } : { [field]: event.target.checked })} />{name}</label>
  );

  const rules = draft.competition;
  function selectMode(mode: Mode | "") {
    if (!mode) { change({ competition: null, conditions: draft.difficulty === "advanced" && draft.conditions }); return; }
    const initial = mode === "food_hunt" ? 20 : mode === "survival" ? 15 : 0;
    change({ objective: { kind: "score" }, conditions: draft.difficulty !== "beginner", food: mode === "territory" ? [] : draft.food,
      competition: { mode, length_advantage: true, food_initial: initial, food_minimum: Math.floor(initial / 2),
        food_maximum: initial ? initial + 5 : 0, food_period: 8, energy: mode === "survival" ? 100 : null,
        respawn_delay: mode === "food_hunt" ? 5 : null, food_goal: null } });
  }
  function updateRules(data: Partial<CompetitionRules>) {
    if (rules) change({ competition: { ...rules, ...data } });
  }
  const ruleNumber = (label: string, field: Exclude<keyof CompetitionRules, "mode" | "length_advantage">, min = 0, max = 5000) => (
    <label key={field}>{label}<input type="number" min={min} max={max} value={rules?.[field] ?? ""}
      onChange={event => updateRules({ [field]: event.target.value === "" ? null : event.target.valueAsNumber })} /></label>
  );

  if (preview) return <div className="preview-page">
    <div className="section-lead"><div><h1>{preview.detail.title}</h1><p>{preview.detail.board.snakes.length > 1
      ? "В предпросмотре все змейки выполняют один алгоритм."
      : "Изменения в предпросмотре не сохраняются."}</p></div>
      <button onClick={() => setPreview(undefined)}>Вернуться к карте</button></div>
    <Workspace level={preview.detail} client={previewClient(preview.config)} localDraft={false} />
  </div>;

  return <div>
    <div className="section-lead"><div><h1>{savedId ? "Редактирование уровня" : template ? "Готовый уровень" : "Новый уровень"}</h1>
      {template && !savedId && <p>Изменения сохраняются в «Мои уровни» как отдельная карта.</p>}</div>
      <div className="action-row">
        <button type="button" disabled={busy} onClick={onClose}>К списку уровней</button>
        <button type="button" disabled={busy} onClick={onNew}>Создать новый</button>
        <button type="button" disabled={busy || !dirty} onClick={() => {
          if (window.confirm("Отменить несохранённые изменения?")) {
            setDraft(initial); setMapVersion(version => version + 1); setError(""); setSaved(false);
          }
        }}>Отменить изменения</button>
        <button type="button" disabled={busy} onClick={() => void submit("preview")}><FlaskConical size={17} /> Предпросмотр</button>
        <button type="button" className="admin-primary" disabled={busy} onClick={() => void submit("save")}><Save size={17} /> {template && !savedId ? "Сохранить копию" : "Сохранить уровень"}</button></div></div>
    {error && <p role="alert" className="admin-alert">{error}</p>}
    {saved && <p role="status" className="admin-success">Уровень сохранён.</p>}
    {issue && <p className="admin-note" role="status">{issue}</p>}
    <div className="constructor-grid" inert={busy}>
      <MapEditor key={mapVersion} draft={draft} change={change} />
      <div className="level-settings">
        <section className="panel"><div className="panel-heading"><h2>Задание</h2></div>
          <div className="admin-fields">
            <label>Название уровня<input value={draft.title} maxLength={80} onChange={event => change({ title: event.target.value })} /></label>
            <label>Описание задания<textarea rows={3} value={draft.description} maxLength={3000} onChange={event => change({ description: event.target.value })} /></label>
            <div className="form-grid">
              <label>Сложность<select value={draft.difficulty} onChange={event => {
                const difficulty = event.target.value as Draft["difficulty"];
                change({ difficulty, loops: difficulty !== "beginner", conditions: difficulty === "advanced" || (Boolean(rules) && difficulty === "intermediate"), logic: difficulty === "advanced" });
              }}>{Object.entries(difficulties).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
              {number("Время задания, с", "writing_seconds", 10, 7200)}
            </div>
            <div className="check-row">{flag("Циклы", "loops", draft.difficulty === "beginner")}
              {flag("Условия", "conditions", draft.difficulty !== "advanced" && !(rules && draft.difficulty === "intermediate"))}
              {flag("Логика", "logic", !draft.conditions || draft.difficulty !== "advanced")}</div>
            <label>Стартовый пример<textarea className="admin-code" rows={3} value={draft.starter} onChange={event => change({ starter: event.target.value })} /></label>
          </div>
        </section>
        <section className="panel"><div className="panel-heading"><h2>Правила арены</h2></div>
          <div className="admin-fields">
            <label>Режим<select value={rules?.mode ?? ""} onChange={event => selectMode(event.target.value as Mode | "")}>
              <option value="">Учебные правила</option>
              {Object.entries(competitionModes).map(([id,[label]]) => <option key={id} value={id}>{label}</option>)}
            </select></label>
            {rules && <small>{competitionModes[rules.mode][1]}</small>}
            <div className="form-grid">
              {number("Участники", "players", 1, MAX_PLAYERS)}{number("Длина змейки", "length", 1, 12)}
              {number("Лимит шагов", "max_steps", 1, 5000)}{number("Шагов в секунду", "ticks_per_second", 1, 20)}
              {number("Число для повторяемости матча", "seed", 0, 4294967295)}
              {!rules && <label>Завершение<select value={draft.objective.kind} onChange={event => {
                change({ objective: event.target.value === "reach" ? { kind: "reach", cell: null }
                  : event.target.value === "food" ? { kind: "food", count: 1 } : { kind: "score" } });
              }}><option value="score">Лимит шагов / очки</option><option value="reach">Достичь цели</option><option value="food">Собрать еду</option></select></label>}
              {draft.objective.kind === "food" && <label>Еды для цели<input type="number" min={1} max={100}
                value={Number.isNaN(draft.objective.count) ? "" : draft.objective.count} onChange={event => change({ objective: { kind: "food", count: event.target.valueAsNumber } })} /></label>}
            </div>
            {rules ? <>
              <label>Столкновение головами<select value={String(rules.length_advantage)} onChange={event => updateRules({ length_advantage: event.target.value === "true" })}>
                <option value="true">Преимущество длины</option><option value="false">Все головы выбывают</option>
              </select></label>
              {rules.mode !== "territory" && <div className="form-grid">
                {ruleNumber("Еда на старте", "food_initial", 0, 100)}
                {ruleNumber("Минимум еды", "food_minimum", 0, 100)}
                {ruleNumber("Максимум еды", "food_maximum", 0, 100)}
                {ruleNumber("Шагов между появлениями еды", "food_period")}
              </div>}
              {rules.mode === "survival" && <>
                <label className="check-label"><input type="checkbox" checked={rules.energy !== null}
                  onChange={event => updateRules({ energy: event.target.checked ? 100 : null })} />Энергия</label>
                {rules.energy !== null && ruleNumber("Максимальная энергия", "energy", 1)}
              </>}
              {rules.mode === "food_hunt" && <>
                <label className="check-label"><input type="checkbox" checked={rules.respawn_delay !== null}
                  onChange={event => updateRules({ respawn_delay: event.target.checked ? 5 : null })} />Возрождение</label>
                {rules.respawn_delay !== null && ruleNumber("Задержка возрождения, шаги", "respawn_delay", 1)}
                {ruleNumber("Цель по еде, необязательно", "food_goal", 1)}
              </>}
            </> : <>
            {flag("Завершить матч, когда останется одна змейка", "last_survivor")}
            <label className="check-label"><input type="checkbox" checked={draft.refill_food} onChange={event => change({ refill_food: event.target.checked, food_target: event.target.checked ? 1 : 0 })} />Пополнять еду</label>
            {draft.refill_food && number("Целевое количество еды", "food_target", 1, 100)}
            <small>При лимите шагов ядро сравнивает выживших по очкам, затем по длине. Равенство означает ничью.</small></>}
          </div>
        </section>
      </div>
    </div>
    {!issue && closeStarts && <p className="admin-note">Некоторые головы стартуют ближе четырёх клеток. Проверь ранние столкновения в тренировке.</p>}
  </div>;
}
