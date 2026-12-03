import { useEffect, useRef, useState } from "react";
import { BookOpen, Flag, LayoutDashboard, LogOut, Map, Plus, Sprout } from "lucide-react";
import { RequestError } from "../api";
import { CompetitionForm } from "./CompetitionForm";
import { Conduct } from "../live/Conduct";
import { History } from "./History";
import { History as HistoryIcon } from "lucide-react";
import { LevelForm } from "./LevelForm";
import { adminRequest, blankLevel, difficulties, statusLabels, type Competition, type Draft, type SavedLevel } from "./model";
import "./admin.css";

type Page = "overview" | "competitions" | "constructor" | "library" | "history";
const navigation = [
  { page: "overview", label: "Обзор", Icon: LayoutDashboard },
  { page: "competitions", label: "Соревнования", Icon: Flag },
  { page: "constructor", label: "Конструктор уровней", Icon: Map },
  { page: "library", label: "Библиотека уровней", Icon: BookOpen },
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

  if (authorized) return <Dashboard onLogout={() => { setPassword(""); setAuthorized(false); }} />;
  return <main className="admin-login">
    <div className="panel login-panel">
      <div className="brand"><span className="brand-icon"><Sprout size={19} /></span>Алгоритм<span className="brand-accent">.Арена</span></div>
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
  const [templates, setTemplates] = useState<Draft[]>([]);
  const [competitions, setCompetitions] = useState<Competition[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  const [retry, setRetry] = useState(0);
  const [busy, setBusy] = useState(false);
  const [form, setForm] = useState<{ draft: Draft; id?: number; key: number }>(() => ({ draft: blankLevel(), key: 0 }));
  const sequence = useRef(0);
  const [competitionForm, setCompetitionForm] = useState<{ original?: Competition }>();

  useEffect(() => {
    let active = true;
    Promise.all([adminRequest<SavedLevel[]>("/levels"), adminRequest<Draft[]>("/templates"), adminRequest<Competition[]>("/competitions")])
      .then(([saved, examples, events]) => {
        if (!active) return;
        setLevels(saved); setTemplates(examples); setCompetitions(events); setError("");
      }).catch(failure => { if (active) setError(failure.message); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [retry]);

  function navigate(next: Page) {
    if (conduct !== null) { history.replaceState(null, "", "/admin"); setConduct(null); }
    setPage(next); setError(""); setNotice("");
    if (next === "competitions") setCompetitionForm(undefined);
  }
  function openLevel(draft = blankLevel(), id?: number) {
    setForm({ draft, id, key: ++sequence.current });
    navigate("constructor");
  }
  function upsert(level: SavedLevel) {
    setLevels(all => [level, ...all.filter(item => item.id !== level.id)].sort((a, b) => b.id - a.id));
    const { id, ...draft } = level;
    setForm(value => ({ ...value, id, draft }));
  }
  function saveCompetition(value: Competition) {
    setCompetitions(all => [value, ...all.filter(item => item.id !== value.id)].sort((a, b) => b.id - a.id));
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
      <a href="/admin" className="brand"><span className="brand-icon"><Sprout size={19} /></span>Алгоритм<span className="brand-accent">.Арена</span></a>
      <div className="sidebar-caption">Панель преподавателя</div>
      <nav aria-label="Административная панель">
        {navigation.map(({ page: target, label, Icon }) => <button key={target} className={page === target ? "is-current" : ""}
          aria-current={page === target ? "page" : undefined} onClick={() => navigate(target)}><Icon size={17} />{label}</button>)}
      </nav>
      <div className="sidebar-end"><a href="/training">Открыть тренировку</a>
        <button disabled={busy} onClick={() => void perform(async () => { await adminRequest("/session", "DELETE"); onLogout(); })}><LogOut size={16} /> Выход</button></div>
    </aside>
    <main className="admin-main">
      {error && <p className="admin-alert" role="alert">{error} <button type="button" onClick={() => { setLoading(true); setRetry(value => value + 1); }}>Обновить</button></p>}
      {notice && <p className="admin-success" role="status">{notice}</p>}
      {loading ? <p role="status">Загружаем данные…</p> : <>
        {page === "overview" && <>
          <div className="section-lead"><div><h1>Обзор</h1><p>Подготовь уровни и собери из них раунды соревнования.</p></div></div>
          <div className="overview-grid">
            <section className="panel overview-card"><Map size={22} /><h2>Уровни</h2><strong>{levels.length}</strong><button onClick={() => openLevel()}><Plus size={16} /> Создать уровень</button></section>
            <section className="panel overview-card"><Flag size={22} /><h2>Соревнования</h2><strong>{competitions.filter(item => item.status !== "archived").length}</strong>
              <button onClick={() => { navigate("competitions"); setCompetitionForm({}); }}><Plus size={16} /> Создать соревнование</button></section>
          </div>
        </>}
        {page === "constructor" && <LevelForm key={form.key} initial={form.draft} id={form.id} onSaved={upsert} />}
        {page === "history" && <History onChange={() => { void adminRequest<Competition[]>("/competitions").then(setCompetitions).catch(error=>setError(error.message)); }} />}
        {page === "library" && <>
          <div className="section-lead"><div><h1>Библиотека уровней</h1><p>Сохранённые карты и готовые шаблоны для копирования.</p></div>
            <button className="admin-primary" onClick={() => openLevel()}><Plus size={17} /> Создать уровень</button></div>
          <section className="panel resource-list"><div className="panel-heading"><h2>Мои уровни</h2></div>
            {!levels.length && <p className="empty-text">Сохранённых уровней пока нет.</p>}
            {levels.map(level => <div className="resource-row" key={level.id}><div>
              <strong>{level.title}</strong><small>{difficulties[level.difficulty]} · {level.width} × {level.height} · участников: {level.players}</small>
            </div><div className="action-row"><button disabled={busy} onClick={() => void perform(async () => {
              const { id, ...draft } = await adminRequest<SavedLevel>("/levels/" + level.id);
              openLevel(draft, id);
            })}>Открыть</button><button disabled={busy} onClick={() => {
              if (!window.confirm(`Удалить уровень «${level.title}»?`)) return;
              void perform(async () => { await adminRequest("/levels/" + level.id, "DELETE"); setLevels(all => all.filter(item => item.id !== level.id)); setNotice("Уровень удалён."); });
            }}>Удалить</button></div></div>)}
          </section>
          <section className="panel resource-list"><div className="panel-heading"><h2>Шаблоны</h2></div>
            {templates.map(template => <div className="resource-row" key={template.title}><div><strong>{template.title}</strong>
              <small>{difficulties[template.difficulty]} · {template.description}</small></div>
              <button onClick={() => openLevel({ ...template, title: template.title + " — копия" })}>Создать копию</button>
            </div>)}
          </section>
        </>}
        {page === "competitions" && (conduct !== null
          ? <Conduct id={conduct} close={() => navigate("competitions")} />
          : competitionForm
          ? <CompetitionForm levels={levels} original={competitionForm.original} saved={saveCompetition} cancel={() => setCompetitionForm(undefined)} />
          : <>
            <div className="section-lead"><div><h1>Соревнования</h1><p>Уровни, порядок раундов и время на решение.</p></div>
              <div className="action-row"><button disabled={busy} onClick={() => void perform(async () => {
                const demo=await adminRequest<Competition>("/competitions/demo","POST");
                saveCompetition(demo);setLevels(await adminRequest<SavedLevel[]>("/levels"));
                setNotice("Демонстрационное соревнование из трёх уровней готово.");
              })}>Создать демо из трёх раундов</button>
              <button className="admin-primary" onClick={() => { setNotice(""); setCompetitionForm({}); }}><Plus size={17} /> Создать соревнование</button></div></div>
            <section className="panel resource-list">
              <div className="panel-heading resource-head"><h2>Название</h2><span>Код и статус</span><span>Действия</span></div>
              {!competitions.length && <p className="empty-text">Соревнований пока нет. Создай первое и добавь уровень из библиотеки.</p>}
              {competitions.map(event => <div className="resource-row competition-row" key={event.id}>
                <div><strong>{event.title}</strong><small>Раундов: {event.rounds.length} · участников: {event.players}</small></div>
                <div className="event-status"><code>{event.code}</code><span className={"pill " + (event.status === "ready" ? "active" : "")}>{statusLabels[event.status]}</span></div>
                <div className="action-row">
                  <button onClick={() => { history.replaceState(null, "", "/admin/live/" + event.id); setConduct(event.id); }}>Проведение</button>
                  {event.status !== "archived" && <button onClick={() => setCompetitionForm({ original: event })}>Редактировать</button>}
                  <button disabled={busy} onClick={() => void perform(async () => saveCompetition(await adminRequest<Competition>(`/competitions/${event.id}/duplicate`, "POST")))}>Дублировать</button>
                  {event.status !== "archived" && <button disabled={busy} onClick={() => {
                    if (window.confirm(`Архивировать «${event.title}»?`)) void perform(async () => {
                      saveCompetition(await adminRequest<Competition>(`/competitions/${event.id}/archive`, "POST"));
                      setNotice("Соревнование в архиве.");
                    });
                  }}>Архивировать</button>}
                </div>
              </div>)}
            </section>
          </>)}
      </>}
    </main>
  </div>;
}
