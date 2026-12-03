import { useState } from "react";
import { FlaskConical, Save } from "lucide-react";
import type { LevelDetail } from "../api";
import { Workspace } from "../Training";
import { MapEditor } from "./MapEditor";
import { adminRequest, difficulties, mapIssue, previewClient, previewDetail, MAX_PLAYERS, type Draft, type SavedLevel } from "./model";

type Numeric = "writing_seconds" | "players" | "length" | "max_steps" | "ticks_per_second" | "seed" | "food_target";

export function LevelForm({ initial, id, onSaved }: { initial: Draft; id?: number; onSaved: (level: SavedLevel) => void }) {
  const [draft, setDraft] = useState(initial);
  const [savedId, setSavedId] = useState(id);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [preview, setPreview] = useState<{ detail: LevelDetail; config: Draft }>();
  const issue = mapIssue(draft);

  function change(data: Partial<Draft>) {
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

  if (preview) return <div className="preview-page">
    <div className="section-lead"><div><h1>{preview.detail.title}</h1><p>{preview.detail.board.snakes.length > 1
      ? "Все змейки выполняют один тестовый код. Стартовые места распределены по seed."
      : "Изменения тестового кода не записываются в уровень."}</p></div>
      <button onClick={() => setPreview(undefined)}>Вернуться к карте</button></div>
    <Workspace level={preview.detail} client={previewClient(preview.config)} localDraft={false} />
  </div>;

  return <div>
    <div className="section-lead"><div><h1>Конструктор уровней</h1><p>{savedId ? "Редактирование уровня" : "Новый уровень"}</p></div>
      <div className="action-row"><button type="button" disabled={busy} onClick={() => void submit("preview")}><FlaskConical size={17} /> Тренировочная проверка</button>
        <button type="button" className="admin-primary" disabled={busy} onClick={() => void submit("save")}><Save size={17} /> Сохранить уровень</button></div></div>
    {error && <p role="alert" className="admin-alert">{error}</p>}
    {saved && <p role="status" className="admin-success">Уровень сохранён.</p>}
    <div className="constructor-grid">
      <MapEditor draft={draft} change={change} />
      <div className="level-settings">
        <section className="panel"><div className="panel-heading"><h2>Задание</h2></div>
          <div className="admin-fields">
            <label>Название уровня<input value={draft.title} maxLength={80} onChange={event => change({ title: event.target.value })} /></label>
            <label>Описание задания<textarea rows={3} value={draft.description} maxLength={3000} onChange={event => change({ description: event.target.value })} /></label>
            <div className="form-grid">
              <label>Сложность<select value={draft.difficulty} onChange={event => {
                const difficulty = event.target.value as Draft["difficulty"];
                change({ difficulty, loops: difficulty !== "beginner", conditions: difficulty === "advanced", logic: difficulty === "advanced" });
              }}>{Object.entries(difficulties).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
              {number("Время задания, с", "writing_seconds", 10, 7200)}
            </div>
            <div className="check-row">{flag("Циклы", "loops", draft.difficulty === "beginner")}
              {flag("Условия", "conditions", draft.difficulty !== "advanced")}
              {flag("Логика", "logic", !draft.conditions)}</div>
            <label>Стартовый пример<textarea className="admin-code" rows={3} value={draft.starter} onChange={event => change({ starter: event.target.value })} /></label>
          </div>
        </section>
        <section className="panel"><div className="panel-heading"><h2>Правила арены</h2></div>
          <div className="admin-fields">
            <div className="form-grid">
              {number("Участники", "players", 1, MAX_PLAYERS)}{number("Длина змейки", "length", 1, 12)}
              {number("Лимит шагов", "max_steps", 1, 5000)}{number("Шагов в секунду", "ticks_per_second", 1, 20)}
              {number("Зерно карты (seed)", "seed", 0, 4294967295)}
              <label>Завершение<select value={draft.objective.kind} onChange={event => {
                change({ objective: event.target.value === "reach" ? { kind: "reach", cell: null }
                  : event.target.value === "food" ? { kind: "food", count: 1 } : { kind: "score" } });
              }}><option value="score">Лимит шагов / очки</option><option value="reach">Достичь цели</option><option value="food">Собрать еду</option></select></label>
              {draft.objective.kind === "food" && <label>Еды для цели<input type="number" min={1} max={100}
                value={Number.isNaN(draft.objective.count) ? "" : draft.objective.count} onChange={event => change({ objective: { kind: "food", count: event.target.valueAsNumber } })} /></label>}
            </div>
            {flag("Завершить матч, когда останется одна змейка", "last_survivor")}
            <label className="check-label"><input type="checkbox" checked={draft.refill_food} onChange={event => change({ refill_food: event.target.checked, food_target: event.target.checked ? 1 : 0 })} />Пополнять еду</label>
            {draft.refill_food && number("Целевое количество еды", "food_target", 1, 100)}
            <small>При лимите шагов ядро сравнивает выживших по очкам, затем по длине. Равенство означает ничью.</small>
          </div>
        </section>
      </div>
    </div>
    {issue && <p className="admin-note" role="status">{issue}</p>}
  </div>;
}
