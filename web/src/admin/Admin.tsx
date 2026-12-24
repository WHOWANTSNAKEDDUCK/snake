// Вход преподавателя и навигация между соревнованиями, уровнями и историей.

import { Brand } from "../Brand";
import { useEffect, useRef, useState } from "react";
import { BookOpen, Flag, LayoutDashboard, LogOut, Map, Plus } from "lucide-react";
import { RequestError } from "../api";
import { CompetitionForm } from "./CompetitionForm";
import { Conduct } from "../live/Conduct";
import { History } from "./History";
import { History as HistoryIcon } from "lucide-react";
import { LevelForm } from "./LevelForm";
import { adminRequest, blankLevel, modeLabel, legacyRules, toSurvival, difficulties, isCompetitionMap, statusLabels, type Competition, type Draft, type SavedLevel } from "./model";
import "./admin.css";

type Page = "overview" | "competitions" | "constructor" | "library" | "history";
const navigation = [
  { page: "overview", label: "Обзор", Icon: LayoutDashboard },
  { page: "competitions", label: "Соревнования", Icon: Flag },
  { page: "constructor", label: "Конструктор карт", Icon: Map },
  { page: "library", label: "Библиотека карт", Icon: BookOpen },
  { page: "history", label: "История", Icon: HistoryIcon },
] as const;

export default function Admin() {
  const [authorized, setAuthorized] = useState<boolean>();
  const [error, setError] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    adminRequest("/session").then(() => { if (active) setAuthorized(true); })
      .catch(failure => {
        if (!active) return;
        if (!(failure instanceof RequestError) || failure.status !== 401) setError(failure.message);
        setAuthorized(false);
      });
    document.title = "Панель преподавателя · Алгоритм.Арена";
    return () => { active = false; };
  }, []);

  if (authorized) return <Dashboard onLogout={() => { setPassword(""); setAuthorized(false); location.replace("/"); }} />;
  return <main className="admin-login">
    <div className="panel login-panel">
      <Brand />
      <h1>Панель преподавателя</h1>
      <form className="admin-fields" onSubmit={event => {
        event.preventDefault(); setBusy(true); setError("");
        adminRequest("/login", "POST", { password }).then(() => { setPassword(""); setAuthorized(true); })
          .catch(failure => setError(failure.message)).finally(() => setBusy(false));
      }}>
        <label>Пароль администратора<input type="password" autoComplete="current-password" required value={password}
          onChange={event => setPassword(event.target.value)} /></label>
        {error && <p role="alert" className="admin-alert">{error}</p>}
        <button className="admin-primary" disabled={busy || authorized === undefined}>Войти</button>
      </form>
      <a href="/training">Открыть тренировку</a>
    </div>
  </main>;
}

function Dashboard({ onLogout }: { onLogout: () => void }) {
  const [conduct, setConduct] = useState<number | null>(() => {
    const match = location.pathname.match(/^\/admin\/live\/(\d+)$/);
    return match ? Number(match[1]) : null;
  });
  const [page, setPage] = useState<Page>(conduct ? "competitions" : "overview");
  const [levels, setLevels] = useState<SavedLevel[]>([]);
  const [competitions, setCompetitions] = useState<Competition[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  const [retry, setRetry] = useState(0);
  const [busy, setBusy] = useState(false);
  const [form, setForm] = useState<{ draft: Draft; id?: number; template?: boolean; key: number }>(() => ({ draft: blankLevel(), key: 0 }));
  const [formDirty, setFormDirty] = useState(false);
  const [formBusy, setFormBusy] = useState(false);
  const leaving = useRef(false);
  const sequence = useRef(0);
  const [competitionForm, setCompetitionForm] = useState<{ original?: Competition; levelId?: number }>();
  const templates = levels.filter(level => level.template_key && isCompetitionMap(level));
  const customLevels = levels.filter(level => !level.template_key && level.competition);

  useEffect(() => {
    let active = true;
    Promise.all([adminRequest<SavedLevel[]>("/levels"), adminRequest<Competition[]>("/competitions")])
      .then(([saved, events]) => {
        if (!active) return;
        setLevels(saved); setCompetitions(events); setError("");
      }).catch(failure => { if (active) setError(failure.message); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [retry]);

  useEffect(() => {
    if (!formDirty && !formBusy) return;
    const warn = (event: BeforeUnloadEvent) => { if (!leaving.current) { event.preventDefault(); event.returnValue = ""; } };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [formDirty, formBusy]);

  useEffect(() => {
    if (busy || conduct !== null || (page !== "overview" && page !== "competitions")) return;
    let active = true;
    const refresh = () => adminRequest<Competition[]>("/competitions").then(value => {
      if (active) setCompetitions(value);
    }).catch(() => undefined);
    void refresh();
    const timer = window.setInterval(refresh, 5000);
    return () => { active = false; window.clearInterval(timer); };
  }, [page, conduct, busy]);

  useEffect(() => {
    if (busy || page !== "library") return;
    let active = true;
    const refresh = () => adminRequest<SavedLevel[]>("/levels").then(value => {
      if (active) setLevels(value);
    }).catch(() => undefined);
    const timer = window.setInterval(refresh, 5000);
    return () => { active = false; window.clearInterval(timer); };
  }, [page, busy]);

  function allowLeave() {
    return !formBusy && (!formDirty || window.confirm("На карте есть несохранённые изменения. Выйти без сохранения?"));
  }
  function navigate(next: Page) {
    if (!allowLeave()) return false;
    if (conduct !== null) { history.replaceState(null, "", "/admin"); setConduct(null); }
    if (next === "constructor") setForm({ draft: blankLevel(), key: ++sequence.current });
    setFormDirty(false);
    setPage(next); setError(""); setNotice("");
    if (next === "competitions") setCompetitionForm(undefined);
    return true;
  }
  function openLevel(draft = blankLevel(), id?: number, template = false) {
    if (!navigate("constructor")) return;
    setForm({ draft: { ...draft, vision_size: draft.vision_size ?? 11 }, id, template, key: ++sequence.current });
  }
  function upsert(level: SavedLevel) {
    setLevels(all => [level, ...all.filter(item => item.id !== level.id)]);
    const { id, template_key: _templateKey, ...draft } = level;
    setForm(value => ({ ...value, id, draft, template: false }));
  }
  function showConduct(id: number) {
    history.replaceState(null, "", "/admin/live/" + id);
    setPage("competitions");
    setConduct(id);
  }
  function newCompetition(levelId?: number) {
    if (!navigate("competitions")) return;
    setCompetitionForm({ levelId });
  }
  function saveCompetition(value: Competition) {
    setCompetitions(all => [...(value.status === "archived" ? [] : [value]), ...all.filter(item => item.id !== value.id)].sort((a, b) => b.id - a.id));
    setCompetitionForm(undefined); setNotice("Соревнование сохранено.");
  }
  async function perform(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true); setError(""); setNotice("");
    try { await action(); }
    catch (failure) { setError((failure as Error).message); }
    finally { setBusy(false); }
  }

  return <div className="admin-app">
    <aside className="admin-sidebar">
      <Brand href="/admin" />
      <div className="sidebar-caption">Панель преподавателя</div>
      <nav aria-label="Административная панель">
        {navigation.map(({ page: target, label, Icon }) => <button key={target} className={page === target ? "is-current" : ""}
          aria-current={page === target ? "page" : undefined} onClick={() => navigate(target)}><Icon size={17} />{label}</button>)}
      </nav>
      <div className="sidebar-end"><a href="/training">Открыть тренировку</a>
        <button disabled={busy || formBusy} onClick={() => {
          if (!allowLeave()) return;
          void perform(async () => { await adminRequest("/session", "DELETE"); leaving.current = true; onLogout(); });
        }}><LogOut size={16} /> Выход</button></div>
    </aside>
    <main className="admin-main">
      {error && <p className="admin-alert" role="alert">{error} <button type="button" onClick={() => { setLoading(true); setRetry(value => value + 1); }}>Обновить</button></p>}
      {notice && <p className="admin-success" role="status">{notice}</p>}
      {loading ? <p role="status">Загружаем данные…</p> : <>
        {page === "overview" && <>
          <div className="section-lead"><div><h1>Обзор</h1></div></div>
          <div className="overview-grid">
            <section className="panel overview-card">
              <h2><Flag size={19} /> Соревнования</h2>
              <strong>{competitions.filter(item => item.status !== "archived").length}</strong>
              <div className="action-row">
                <button className="admin-primary" onClick={() => newCompetition()}><Plus size={16} /> Создать соревнование</button>
              </div>
            </section>
            <section className="panel overview-card">
              <h2><Map size={19} /> Соревновательные карты</h2>
              <strong>{templates.length} готовых</strong>
              <div className="action-row">
                <button onClick={() => navigate("library")}>Открыть библиотеку</button>
                <button onClick={() => openLevel()}><Plus size={16} /> Создать карту</button>
              </div>
            </section>
          </div>
        </>}
        {page === "constructor" && <LevelForm key={form.key} initial={form.draft} id={form.id} template={form.template}
          onSaved={upsert} onDirty={setFormDirty} onBusy={setFormBusy} onClose={() => navigate("library")} onNew={() => openLevel()} />}
        {page === "history" && <History onChange={() => { void adminRequest<Competition[]>("/competitions").then(setCompetitions).catch(error=>setError(error.message)); }} />}
        {page === "library" && <>
          <div className="section-lead"><div><h1>Соревновательные карты</h1><p>Выбери общую карту для раунда или создай свою. Учебные задания доступны в <a href="/training">тренировке</a>.</p></div>
            <button className="admin-primary" onClick={() => openLevel()}><Plus size={17} /> Создать карту</button></div>
          <section className="panel resource-list"><div className="panel-heading"><h2>Мои карты</h2></div>
            {!customLevels.length && <p className="empty-text">Сохранённых карт пока нет.</p>}
            {customLevels.map(level => <div className="resource-row" key={level.id}><div>
              <strong>{level.title}</strong><small>{modeLabel(level.competition)} · {difficulties[level.difficulty]} · {level.width} × {level.height} · обзор {level.vision_size ?? 11} × {level.vision_size ?? 11} · до {level.players} чел.</small>
            </div><div className="action-row"><button disabled={busy || !isCompetitionMap(level)} onClick={() => newCompetition(level.id)}>Использовать</button><button disabled={busy} onClick={() => void perform(async () => {
              const { id, template_key: _templateKey, ...draft } = await adminRequest<SavedLevel>("/levels/" + level.id);
              if (legacyRules(draft.competition)) openLevel(toSurvival(draft), undefined, true);
              else openLevel(draft, id);
            })}>{legacyRules(level.competition) ? "Создать копию для выживания" : "Открыть"}</button><button disabled={busy} onClick={() => {
              if (!window.confirm(`Удалить уровень «${level.title}»?`)) return;
              void perform(async () => { await adminRequest("/levels/" + level.id, "DELETE"); setLevels(all => all.filter(item => item.id !== level.id)); setNotice("Уровень удалён."); });
            }}>Удалить</button></div></div>)}
          </section>
          <section className="panel resource-list"><div className="panel-heading"><h2>Готовые карты</h2><span>{templates.length}</span></div>
            {templates.map(({ id, template_key: _templateKey, ...template }) => <div className="resource-row" key={id}><div><strong>{template.title}</strong>
              <small>{modeLabel(template.competition)} · {difficulties[template.difficulty]} · {template.width} × {template.height} · обзор {template.vision_size ?? 11} × {template.vision_size ?? 11} · до {template.players} чел.</small><small>{template.description}</small></div>
              <div className="action-row"><button onClick={() => newCompetition(id)}>Использовать</button>
                <button onClick={() => openLevel(template, undefined, true)}>Посмотреть / редактировать</button></div>
            </div>)}
          </section>
        </>}
        {page === "competitions" && (conduct !== null
          ? <Conduct id={conduct} close={() => navigate("competitions")} />
          : competitionForm
          ? <CompetitionForm levels={levels} original={competitionForm.original} levelId={competitionForm.levelId} saved={value => {
            saveCompetition(value);
            if (!competitionForm.original && value.status === "ready") showConduct(value.id);
          }} cancel={() => setCompetitionForm(undefined)} />
          : <>
            <div className="section-lead"><div><h1>Соревнования</h1></div>
              <button className="admin-primary" onClick={() => newCompetition()}><Plus size={17} /> Создать соревнование</button></div>
            <section className="panel resource-list">
              <div className="panel-heading resource-head"><h2>Название</h2><span>Код и статус</span><span>Действия</span></div>
              {!competitions.length && <p className="empty-text">Соревнований пока нет. Создай первое и добавь карту из библиотеки.</p>}
              {competitions.map(event => <div className="resource-row competition-row" key={event.id}>
                <div><strong>{event.title}</strong><small>Раундов: {event.rounds.length} · участников: {event.players}</small></div>
                <div className="event-status"><code>{event.code}</code><span className={"pill " + (event.status === "ready" ? "active" : "")}>{statusLabels[event.status]}</span></div>
                <div className="action-row">
                  <button onClick={() => showConduct(event.id)}>Проведение</button>
                  {event.status !== "archived" && <button onClick={() => setCompetitionForm({ original: event })}>Редактировать</button>}
                  <button disabled={busy} onClick={() => void perform(async () => saveCompetition(await adminRequest<Competition>(`/competitions/${event.id}/duplicate`, "POST")))}>Дублировать</button>
                  {event.status !== "archived" && <button disabled={busy} onClick={() => {
                    if (window.confirm(`Архивировать «${event.title}»?`)) void perform(async () => {
                      saveCompetition(await adminRequest<Competition>(`/competitions/${event.id}/archive`, "POST"));
                      setNotice("Соревнование в архиве.");
                    });
                  }}>Архивировать</button>}
                  <button disabled={busy} onClick={() => {
                    if (window.confirm(`Удалить соревнование «${event.title}» и его данные? Если оно запущено, проведение будет остановлено.`)) {
                      void perform(async () => {
                        await adminRequest(`/competitions/${event.id}`, "DELETE");
                        setCompetitions(all => all.filter(item => item.id !== event.id));
                        setNotice("Соревнование удалено.");
                      });
                    }
                  }}>Удалить</button>
                </div>
              </div>)}
            </section>
          </>)}
      </>}
    </main>
  </div>;
}
