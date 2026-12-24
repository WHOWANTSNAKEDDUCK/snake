"""Snake v2 acceptance: isolated loopback process, one survival rule set, 2 or 4 independent students.
Run after cargo build -p arena-server and npm run build --prefix web:
  python tools/qa_v2_e2e.py [--api-only] [--browser-exe PATH]
Full UI mode needs Python playwright and an installed Chromium/Edge browser.
No network service outside the new local process is used; nothing is deployed.
"""
import argparse
from contextlib import closing
import http.cookiejar
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time
from urllib import error, request

ROOT = Path(__file__).resolve().parents[1]
SIZES = (3,15)
NAMES = ("QA Север", "QA Запад", "QA Юг", "QA Восток")
SOURCES = ("видимых = количество(еда)\nвперед", "вперед", "вперёд", "метка = 1")
FLAGS = {"x-arena-admin": "1", "x-arena-participant": "1", "Content-Type": "application/json"}


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def wait(probe, description, timeout=35):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = probe()
        if value:
            return value
        time.sleep(0.1)
    raise AssertionError("Timeout: " + description)


class Session:
    def __init__(self, base):
        self.base = base
        self.cookies = http.cookiejar.CookieJar()
        self.http = request.build_opener(request.ProxyHandler({}), request.HTTPCookieProcessor(self.cookies))

    def call(self, method, path, body=None, expected=200):
        data = json.dumps(body, ensure_ascii=False).encode() if body is not None else None
        req = request.Request(self.base + path, data=data, method=method, headers=FLAGS)
        try:
            response = self.http.open(req, timeout=5)
        except error.HTTPError as exc:
            response = exc
        with response:
            payload = response.read().decode()
            check(response.status == expected, f"{method} {path}: {response.status}, {payload[:800]}")
            if not payload:
                return None
            return json.loads(payload) if "json" in response.headers.get("Content-Type", "") else payload


def legacy_fixture(path, version):
    # Recreate the genuine schema v6/v7 from checked-in migrations; seed only synthetic data.
    old_level = {"title":"QA v6","description":"","difficulty":"advanced","loops":True,"conditions":True,
                 "logic":True,"starter":"вправо","writing_seconds":60,"width":12,"height":12,"players":2,
                 "length":1,"max_steps":20,"ticks_per_second":3,"food_target":0,"refill_food":False,"competition":{"mode":"food_hunt","length_advantage":True,
                 "food_initial":0,"food_minimum":0,"food_maximum":0,"food_period":0,"energy":None,"respawn_delay":2,"food_goal":None},
                 "seed":1,"last_survivor":True,"objective":{"kind":"score"},"obstacles":[],"food":[],
                 "starts":[{"cell":{"x":2,"y":3},"direction":"right"},{"cell":{"x":9,"y":3},"direction":"left"}]}
    snapshot = json.dumps(old_level, ensure_ascii=False)
    with closing(sqlite3.connect(path)) as db, db:
        for i in range(1, 6):
            db.executescript((ROOT / "crates/arena-server/src/admin" / f"{i:03}.sql").read_text(encoding="utf-8-sig"))
        db.execute("INSERT INTO levels(id,definition) VALUES(10,?)",(snapshot,))
        db.execute("INSERT INTO levels(id,definition,template_key) VALUES(11,?,'contest-demo-food')",(snapshot,))
        db.execute("INSERT INTO competitions(id,code,title,description,players,status) VALUES(10,'AA00110022','QA v6','',2,'archived')")
        db.execute("INSERT INTO rounds VALUES(10,0,10,60,?)",(snapshot,))
        db.execute("INSERT INTO live_events(competition_id,phase,ordinal) VALUES(10,'finished',0)")
        db.execute("INSERT INTO contestants(id,competition_id,name,name_key,token) VALUES(10,10,'Legacy','legacy',?)",(secrets.token_hex(16),))
        db.execute("INSERT INTO drafts VALUES(10,0,10,1,'вправо',1,1,NULL)")
        db.execute("INSERT INTO frozen_programs VALUES(10,0,10,1,'вправо','accepted',NULL)")
        db.execute("INSERT INTO round_results VALUES(10,0,10,1,7,3,1,10,'legacy',0,1,4,NULL)")
        if version==7:
            db.executescript((ROOT / "crates/arena-server/src/admin/007.sql").read_text(encoding="utf-8-sig"))
        db.execute(f"PRAGMA user_version={version}")
    return snapshot


class Arena:
    def __init__(self, directory, binary):
        self.db = directory / "qa.sqlite3"
        self.secret = secrets.token_urlsafe(27)
        self.binary = Path(shutil.copy2(binary, directory / binary.name))
        self.log = (directory / "server.log").open("a+b")
        self.proc = None
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.port = sock.getsockname()[1]
        self.base = f"http://127.0.0.1:{self.port}"

    def start(self):
        env = dict(os.environ, ARENA_DB=str(self.db), ARENA_ADMIN_PASSWORD=self.secret, ARENA_ADMIN_SECURE_COOKIE="0")
        env.pop("ARENA_PUBLIC_URL", None)
        self.proc = subprocess.Popen([str(self.binary), "--bind", f"127.0.0.1:{self.port}"], cwd=ROOT, env=env,
                                     stdout=self.log, stderr=subprocess.STDOUT, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        def ready():
            if self.proc.poll() is not None:
                self.log.seek(0)
                raise RuntimeError(self.log.read().decode(errors="replace")[-2000:])
            try:
                return Session(self.base).call("GET","/health") == "ok"
            except (OSError, error.URLError):
                return False
        wait(ready,"isolated server startup")

    def stop(self):
        if self.proc is not None and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()


def setup(arena, players):
    admin = Session(arena.base)
    admin.call("POST", "/api/admin/login", {"password":arena.secret})
    legacy = admin.call("GET","/api/admin/history/10")
    check(legacy["rounds"][0]["results"][0]["score"] == 7,"migration lost legacy results")
    legacy_src = admin.call("GET","/api/admin/history/10/rounds/0/source/10")
    check(legacy_src["source"] == "вправо","migration rewrote archived source")
    check(legacy["rounds"][0]["results"][0]["tournament_points"]==2,"migration modified legacy scoring")
    templates = admin.call("GET","/api/admin/templates")
    rounds = []
    competitive = [l for l in templates if l.get("competition")]
    check(len(competitive) == 5 and all(l["competition"]["mode"] == "survival" for l in competitive),
          "old rules still exposed as selectable competition templates")
    check(all(l["competition"].get("energy") is None and l["competition"].get("respawn_delay") is None
              and not l["competition"].get("length_advantage")
              and l["competition"]["food_initial"]==l["competition"]["food_minimum"]==l["competition"]["food_maximum"]
              for l in competitive), "old elimination rules in new templates")
    for index, size in enumerate(SIZES):
        level = next(l for l in competitive if l["players"]==players)
        # 2 apples for A; 3 apples for B but hits a wall next. C survives with one apple;
        # D dies on the sixth tick. Every algorithm proceeds forward each tick regardless of vision.
        food = [(3,2),(4,2),(3,4),(4,4),(5,4)] + ([(3,6)] if players==4 else [])
        obstacles=[(6,4)] + ([(8,8)] if players==4 else [])
        point=lambda x,y:dict(x=x,y=y)
        level = dict(level, title=f"QA survival {index+1}", difficulty="advanced", loops=True, conditions=True, logic=True,
                     vision_size=size, starter="", ticks_per_second=2, max_steps=8,
                     width=14,height=12,length=2, last_survivor=True, players=players,
                     starts=[dict(cell=point(2,2+i*2),direction="right") for i in range(players)],
                     obstacles=[point(*p) for p in obstacles],food=[point(*p) for p in food],
                     competition=dict(mode="survival",length_advantage=False,food_initial=len(food),food_minimum=len(food),
                                      food_maximum=len(food),food_period=0,energy=None,respawn_delay=None,food_goal=None))
        bad = dict(level, vision_size=4)
        admin.call("POST","/api/admin/levels",bad,422)
        preview=admin.call("POST","/api/admin/preview",level)
        check(preview["vision_size"]==size,"preview size differs from map")
        trial=admin.call("POST","/api/admin/preview/sessions",{"level":level,"source":"вперед"},201)
        check(trial["observation"]["size"]==size,"preview engine used wrong size")
        assert_observation(trial["board"],trial["observation"])
        lv = admin.call("POST","/api/admin/levels",level,201)
        rounds.append({"level_id":lv["id"], "writing_seconds":180})
    contest = admin.call("POST","/api/admin/competitions",{"title":"QA v2 — единое выживание","description":"Локальный тест",
                       "ready":True,"players":players,"rounds":rounds},201)
    return admin,contest


def verify_results(snapshot, index, players):
    rows = snapshot["results"]
    check({r["name"] for r in rows} == set(NAMES[:players]),"omitted participant")
    # Replenishment can add a berry on a later cell in the path. Don't assume
    # exact per-lane lengths; independently rank the authoritative outcome.
    def key(r):
        if r["details"]["alive"]: return (1,r["length"],0)
        return (0,r["steps"],r["length"])
    alive=[r for r in rows if r["details"]["alive"]]
    dead=[r for r in rows if not r["details"]["alive"]]
    check(len(alive)==(1 if players==2 else 2) and len(dead)==(1 if players==2 else 2),"unexpected elimination")
    check(all(r["food"]>=2 for r in alive) if players==2 else sorted(r["food"] for r in alive)[-1]>=2,
          "fixed berries weren't eaten")
    check(any(r["food"]>=3 for r in dead),"the food-rich collision lane didn't eat its berries")
    actual_steps=sorted(r["steps"] for r in dead)
    check(actual_steps==([4] if players==2 else [4,6]),f"incorrect collision timing {rows}")
    for r in rows:
        expected_place=1+sum(key(t)>key(r) for t in rows)
        check(r["place"]==expected_place,f"incorrect survival ranking: {rows}")
        expected_winner=r in alive and expected_place==1 and sum(key(t)==key(r) for t in alive)==1
        check(r["winner"]==expected_winner,f"incorrect winner: {rows}")
        check(r["length"]==2+r["food"],"growth not exclusively from food")
    for row in rows:
        check(not row["algorithm_error"],f"invalid algorithm: {row}")
        check(row["details"]["mode"]=="survival","wrong mode")
        check(row["details"].get("respawns",0)==0,"unexpected respawn")


def assert_board_rules(board, dead, initial, target):
    check(len(board["food"])==target,f"apple count drifted after eating: {board['tick']}")
    for snake in board["snakes"]:
        ident=snake["id"]
        if ident in dead:
            check(not snake["alive"],"dead snake respawned")
        if not snake["alive"]:
            dead.add(ident)
            check(not snake.get("retained") and not snake.get("waiting_respawn"),"dead snake retained or respawn queued")
        else:
            check(len(snake["segments"]) == initial+snake["food_eaten"],"growth not exclusively from food")


def run_api(arena, admin, event):
    eid, code = event["id"],event["code"]
    players = event["players"]
    base, live = f"/api/contest/{eid}", f"/api/admin/live/{eid}"
    def action(name, **kwargs):
        return admin.call("POST",live,dict(action=name,**kwargs),204)
    action("open")
    people = [Session(arena.base) for _ in NAMES[:players]]
    for student, name in zip(people,NAMES):
        check(student.call("POST","/api/contest/join",{"name":name,"code":code})["id"]==eid,"join target")
    action("start")
    for student, source in zip(people,SOURCES):
        res = student.call("PUT",base+"/draft",{"ordinal":0,"revision":0,"source":source,"submit":True})
        check(res["ready"],"submission was not accepted")
    # An unsubmitted autosave must never replace a successfully submitted strategy.
    people[0].call("PUT",base+"/draft",{"ordinal":0,"revision":1,"source":"вперед","submit":False})
    action("stop",ordinal=0)
    for i in range(len(SIZES)):
        dead=set()
        def finished():
            view = admin.call("GET",base+"/display")
            if view.get("arena") and view["event"]["phase"]=="match": assert_board_rules(view["arena"],dead,2,5 if players==2 else 6)
            check(not (i and view["event"]["phase"]=="writing"),"reopened the editor after round one")
            return view if view["event"]["phase"] == "results" and view["event"]["ordinal"]==i else None
        verify_results(wait(finished,"survival results"),i,players)
        if i==1:
            people[0].call("PUT",base+"/draft",{"ordinal":1,"revision":1,"source":"вперед","submit":True},409)
        action("next",ordinal=i)
        print("PASS API survival round",i+1,players,"participants")
    return eid


# Record actual head-drawing calls from the local rendered game canvas. Coordinates are
# in logical cell units; the test does not infer smoothing from CSS or the server tick.
MOTION_TRACE = """
(() => {
  window.qaHeadTrace=[];
  const old=CanvasRenderingContext2D.prototype.arc;
  CanvasRenderingContext2D.prototype.arc=function(x,y,r,...other) {
    if (Math.abs(r-0.35)<0.00001 && Number.isFinite(x) && Number.isFinite(y)) {
      const row={x,y,t:performance.now()};
      if (window.qaHeadTrace.length<50000) window.qaHeadTrace.push(row);
    }
    return old.call(this,x,y,r,...other);
  };
})();
"""

def assert_motion(page, name, projector=False, players=2):
    coords=page.evaluate("window.qaHeadTrace")
    # At least 3 distinct sub-cell center coordinates in one animation.
    fractional={(round(r["x"],3),round(r["y"],3)) for r in coords
                if max(abs(r["x"]-.5-round(r["x"]-.5)),abs(r["y"]-.5-round(r["y"]-.5)))>.02}
    check(len(fractional)>=3,f"{name} jumps between cells instead of interpolating ({len(fractional)} intermediate positions)")
    if projector:
        # The straight y=2 lane is always alive; one logical step every 500ms.
        # Verify travel actually spans much of the tick, not a few milliseconds at the start.
        spans=[]
        for start in range(2,7):
            samples=[r for r in coords if abs(r["y"]-2.5)<.001 and start+.55<r["x"]<start+1.45]
            if samples:
                dx=max(r["x"] for r in samples)-min(r["x"] for r in samples)
                dt=max(r["t"] for r in samples)-min(r["t"] for r in samples)
                if dx>.45: spans.append(dt)
        check(spans and max(spans)>=200,f"{name} animation does not span the logical tick: {spans}")
        if players==4:
            cutoff=min((r["t"] for r in coords if abs(r["y"]-2.5)<.001 and r["x"]>8.7), default=None)
            check(cutoff is not None,"survivor did not travel past dead-lane obstacle")
            check(not any(r["t"]>=cutoff and (abs(r["y"]-4.5)<.001 or abs(r["y"]-8.5)<.001) for r in coords),
                  "projector still draws a dead snake after death")
    print("PASS canvas animation",name,len(fractional),"intermediate positions")


def assert_no_old_choices(page):
    texts=page.locator("select option").all_text_contents()
    match=[t for t in texts if any(key in t.lower() for key in ("охота за едой","захват пространства","захват территории"))]
    check(not match,f"legacy competition modes still selectable: {match}")


def run_browser(arena, admin, event, executable):
    from playwright.sync_api import sync_playwright
    eid, code = event["id"], event["code"]
    players=event["players"]
    pfx=f"/api/contest/{eid}"
    with sync_playwright() as pw:
        launch={"headless":True}
        if executable: launch["executable_path"]=str(executable)
        browser=pw.chromium.launch(**launch)
        try:
            lab=browser.new_context().new_page()
            lab.add_init_script(MOTION_TRACE)
            lab.goto(arena.base+"/training")
            lab.locator("select").filter(has=lab.locator('option[value="lab"]')).select_option("lab")
            lab.get_by_text("Что видит и решает алгоритм",exact=True).click()
            lab.get_by_text("Массив клеток 11×11",exact=True).click()
            matrix=lab.locator(".vision-matrix")
            matrix.wait_for()
            check(matrix.locator("tbody td").count()==121,"wrong rendered grid size")
            check(matrix.locator("tbody tr").nth(5).locator("td").nth(5).get_attribute("data-cell")=="своя_голова","rendered head not centered")
            lab.get_by_text("Соперники · 2",exact=True).wait_for()
            editor=lab.locator(".cm-content").first
            editor.click()
            editor.press("ControlOrMeta+a")
            lab.keyboard.insert_text("плоды = количество(еда)\nвперед")
            fog=lab.get_by_role("checkbox",name="Затемнить вне обзора")
            check(fog.is_checked(),"fog should default on")
            def labstep():
                with lab.expect_response(lambda r:r.url.endswith("/step") and r.request.method=="POST") as response:
                    lab.get_by_role("button",name="Шаг",exact=True).click()
                return response.value.json()
            first=labstep()
            lab.get_by_text("плоды = 3",exact=True).wait_for()
            lab.get_by_role("button",name="Текущее поле").click()
            lab.get_by_text("Поле после 1 ходов",exact=False).wait_for()
            with lab.expect_response(lambda r:r.url.endswith("/restart") and r.request.method=="POST"):
                lab.get_by_role("button",name="Перезапустить").click()
            fog.uncheck()
            second=labstep()
            check(first["board"]==second["board"] and first["decision"]==second["decision"],"fog setting changed simulation")
            lab.wait_for_timeout(220)
            labstep()
            lab.wait_for_timeout(240)
            assert_motion(lab,"training")
            print("PASS BROWSER training: fog, 121 cells, visible rivals, tick trace vs current, variables and step")
            teacher=browser.new_context()
            for c in admin.cookies:
                teacher.add_cookies([{"name":c.name,"value":c.value,"url":arena.base}])
            control=teacher.new_page()
            control.on("dialog",lambda dialog:dialog.accept())
            admin_ui=teacher.new_page()
            admin_ui.goto(arena.base+"/admin")
            admin_ui.get_by_role("button",name="Создать соревнование",exact=True).first.click()
            admin_ui.get_by_label("Уровень раунда 1").wait_for()
            assert_no_old_choices(admin_ui)
            check(admin_ui.get_by_label("Уровень раунда 2").count()==0,"new tournament should start with exactly one round")
            admin_ui.goto(arena.base+"/admin")
            admin_ui.get_by_role("button",name="Создать карту",exact=True).first.click()
            admin_ui.get_by_text("Выживание",exact=True).first.wait_for()
            assert_no_old_choices(admin_ui)
            for label,expected in {"Ширина":40,"Высота":40,"Длина змейки":3,"Количество яблок":10,"Лимит шагов":500,"Шагов в секунду":4,"Сторона квадрата обзора, клеток":11}.items():
                check(int(admin_ui.get_by_label(label).input_value())==expected,f"incorrect default: {label}")
            admin_ui.close()
            control.goto(f"{arena.base}/admin/live/{eid}")
            control.get_by_role("button",name="Открыть подключение").click()
            projector=browser.new_context().new_page()
            projector.add_init_script(MOTION_TRACE)
            projector.goto(f"{arena.base}/display/{eid}")
            students=[]
            for j,name in enumerate(NAMES[:players]):
                viewport={"width":390,"height":844} if j else {"width":1280,"height":800}
                page=browser.new_context(viewport=viewport).new_page()
                page.goto(arena.base+"/join")
                page.get_by_label("Код соревнования").fill(code)
                page.get_by_label("Имя или псевдоним").fill(name)
                page.get_by_role("button",name="Войти в соревнование").click()
                page.wait_for_url(f"**/join/{eid}")
                students.append(page)
            control.get_by_role("button",name="Открыть подготовку").click()
            for page, source in zip(students,SOURCES):
                editor=page.locator(".cm-content").first
                editor.click()
                editor.press("ControlOrMeta+a")
                page.keyboard.insert_text(source)
                page.get_by_role("button",name="Сдать решение").click()
                page.get_by_text("Решение сдано",exact=False).first.wait_for()
            students[0].reload()
            students[0].locator(".cm-content").first.wait_for()
            check(SOURCES[0].splitlines()[0] in students[0].locator(".cm-content").first.inner_text(),"draft not restored after browser reload")
            control.get_by_role("button",name="Завершить приём решений").click()
            for i in range(len(SIZES)):
                projector.locator("canvas").first.wait_for(state="visible",timeout=30000)
                projector.get_by_role("heading",name="Общий зачёт").wait_for(timeout=35000)
                assert_motion(projector,"projector round "+str(i+1),projector=True,players=players)
                projector.evaluate("window.qaHeadTrace=[]")
                verify_results(admin.call("GET",pfx+"/display"),i,players)
                for page in students:
                    page.get_by_role("heading",name="Общий зачёт").wait_for()
                    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"participant horizontal overflow")
                if i < len(SIZES)-1:
                    control.get_by_role("button",name="Запустить следующий раунд").click()
                else:
                    control.get_by_role("button",name="Завершить соревнование").click()
                print("PASS BROWSER survival round",i+1,players,"participants")
        finally:
            browser.close()
    return eid


def assert_observation(board, obs):
    # Independent reference, working board -> world -> unit vectors, not engine transform.
    head=board["snakes"][0]["segments"][0]
    facing=board["snakes"][0]["direction"]
    dx,dy={"up":(0,-1),"right":(1,0),"down":(0,1),"left":(-1,0)}[facing]
    radius=obs["size"]//2
    pts=lambda seq:{(p["x"],p["y"]) for p in seq}
    def local(p):
        wx,wy=p["x"]-head["x"],p["y"]-head["y"]
        return -dy*wx+dx*wy, dx*wx+dy*wy
    def clipped(seq):
        return {q for p in seq if max(map(abs,q:=local(p)))<=radius}
    check(obs["tick"]==board["tick"] and obs["direction"]==facing,"wrong tick or orientation")
    check(pts(obs["food"])==clipped(board["food"]),"hidden or missing food")
    check(pts(obs["own_body"])==clipped(board["snakes"][0]["segments"][1:]),"own body")
    objects={}
    for point in pts(board["food"]): objects[point]="яблоко"
    for point in pts(board["obstacles"]): objects[point]="стена"
    expected={}
    for i, snake in enumerate(board["snakes"]):
        if not (snake["alive"] or snake.get("retained")): continue
        for j,p in enumerate(snake["segments"]):
            objects[p["x"],p["y"]]=(("своя_голова","тело_свое"),("голова_соперника","тело_соперника"))[bool(i)][bool(j)]
        if i:
            visible_head=clipped(snake["segments"][:1])
            visible_body=clipped(snake["segments"][1:])
            if visible_head or visible_body: expected[snake["id"]]=(visible_head,visible_body)
    check(len(obs["opponents"])==len(expected),"wrong opponent count")
    for item in obs["opponents"]:
        check(set(item)=={"id","head","body"},"extra rival information exposed")
        check((pts([item["head"]] if item["head"] else []),pts(item["body"]))==expected[item["id"]],"wrong visible fragments")
    for row,y in zip(obs["cells"],range(-radius,radius+1),strict=True):
        for cell,x in zip(row,range(-radius,radius+1),strict=True):
            point=(head["x"]-dy*x+dx*y,head["y"]+dx*x+dy*y)
            onmap=0<=point[0]<board["width"] and 0<=point[1]<board["height"]
            check(cell==objects.get(point,"свободно" if onmap else "стена"),f"wrong cell {x},{y} facing {facing}")


def training(base):
    api=Session(base)
    url="/api/training/levels/lab/sessions"
    source="если клетка(0, 2) = яблоко\n    метка = 17\nконец"
    state=api.call("POST",url,{"source":source},201)
    path="/api/training/sessions/"+state["id"]
    for i in range(2):
        before=state
        state=api.call("POST",path+"/step")
        check(state["diagnostic"] is None,"unexpected interpreter error in training")
        assert_observation(before["board"],state["decision"]["observation"])
        assert_observation(state["board"],state["observation"])
        check(state["board"]["snakes"][0]["segments"][0]=={"x":i+2,"y":2},"no movement/default straight failure")
        check(("метка" in state["decision"]["variables"])==(i==0),"local variables carried over")
    state=api.call("POST",path+"/restart",{"source":"налево\nнаправо"})
    facings=set()
    for _ in range(4):
        before=state
        state=api.call("POST",path+"/step")
        trace=state["decision"]
        assert_observation(before["board"],trace["observation"])
        check(state["diagnostic"] is None and trace["movement"]=="налево","first direction didn't win")
        facings.add(trace["observation"]["direction"])
    check(facings=={"up","down","left","right"},"not all rotated snapshots verified")
    print("PASS training: fresh variables, automatic movement, first action wins, 4 rotated matrices, visible collections")


def collision_cases(arena, admin):
    template=next(l for l in admin.call("GET","/api/admin/templates")
                  if (l.get("competition") or {}).get("mode")=="survival" and l["players"]==2)
    point=lambda x,y:dict(x=x,y=y)
    for swap,count in ((False,0),(False,1),(True,0),(True,1)):
        level=dict(template,title="QA head collision",difficulty="advanced",loops=True,conditions=True,logic=True,
                   players=2, width=12,height=8,length=2,max_steps=8,ticks_per_second=10,
                   starter="", obstacles=[],food=[point(3,3)] if count else [],
                   starts=[dict(cell=point(2,3),direction="right"),dict(cell=point(5 if swap else 6,3),direction="left")],
                   competition=dict(mode="survival",length_advantage=False,food_initial=count,food_minimum=count,
                                    food_maximum=count,food_period=0,energy=None,respawn_delay=None,food_goal=None))
        saved=admin.call("POST","/api/admin/levels",level,201)
        contest=admin.call("POST","/api/admin/competitions",{"title":"QA head collision","description":"Два встречных участника",
                           "ready":True,"players":2,"rounds":[{"level_id":saved["id"],"writing_seconds":60}]},201)
        eid=contest["id"]; base=f"/api/contest/{eid}"; live=f"/api/admin/live/{eid}"
        admin.call("POST",live,{"action":"open"},204)
        students=[Session(arena.base), Session(arena.base)]
        for n,student in enumerate(students):
            student.call("POST","/api/contest/join",{"name":f"Collision {n}","code":contest["code"]})
        admin.call("POST",live,{"action":"start"},204)
        for student in students:
            check(student.call("PUT",base+"/draft",{"ordinal":0,"revision":0,"source":"вперед","submit":True})["ready"],"collision strategy invalid")
        admin.call("POST",live,{"action":"stop","ordinal":0},204)
        def done():
            view=admin.call("GET",base+"/display")
            return view if view["event"]["phase"]=="results" else None
        rows=wait(done,"head collision")["results"]
        expected=[(1,2,False),(1,2,False)] if count==0 else [(1,3,False),(2,2,False)]
        check(sorted((r["place"],r["length"],r["winner"]) for r in rows)==expected,f"incorrect head collision: {rows}")
        check(all(not r["algorithm_error"] for r in rows),"algorithm failure instead of head collision")
        admin.call("POST",live,{"action":"next","ordinal":0},204)
        print("PASS head swap" if swap else "PASS head collision", "unequal lengths: both dead, no winner" if count else "equal lengths: both dead, no winner")


def contested_apple_case(arena, admin):
    template=next(l for l in admin.call("GET","/api/admin/templates")
                  if (l.get("competition") or {}).get("mode")=="survival" and l["players"]==4)
    point=lambda x,y:dict(x=x,y=y)
    target=point(4,3)
    level=dict(template,title="QA contested apple",difficulty="advanced",loops=True,conditions=True,logic=True,
               players=4,width=14,height=12,length=2,max_steps=6,ticks_per_second=3,
               starter="",obstacles=[],food=[target],
               starts=[dict(cell=point(2,3),direction="right"),dict(cell=point(6,3),direction="left"),
                       dict(cell=point(2,7),direction="right"),dict(cell=point(2,9),direction="right")],
               competition=dict(mode="survival",length_advantage=False,food_initial=1,food_minimum=1,
                                food_maximum=1,food_period=0,energy=None,respawn_delay=None,food_goal=None))
    saved=admin.call("POST","/api/admin/levels",level,201)
    contest=admin.call("POST","/api/admin/competitions",{"title":"QA contested apple","description":"Две головы и яблоко",
                       "ready":True,"players":4,"rounds":[{"level_id":saved["id"],"writing_seconds":60}]},201)
    eid=contest["id"]; base=f"/api/contest/{eid}"; live=f"/api/admin/live/{eid}"
    admin.call("POST",live,{"action":"open"},204)
    students=[Session(arena.base) for _ in range(4)]
    for n,student in enumerate(students):
        student.call("POST","/api/contest/join",{"name":f"Apple {n}","code":contest["code"]})
    admin.call("POST",live,{"action":"start"},204)
    for student in students:
        check(student.call("PUT",base+"/draft",{"ordinal":0,"revision":0,"source":"вперед","submit":True})["ready"],"apple strategy invalid")
    admin.call("POST",live,{"action":"stop","ordinal":0},204)
    seen=False
    def done():
        nonlocal seen
        view=admin.call("GET",base+"/display")
        if view.get("arena") and view["event"]["phase"]=="match" and view["arena"]["tick"]>=2:
            board=view["arena"]
            check(board["food"]==[target],"contested apple was removed or shifted")
            check(sum(s["alive"] for s in board["snakes"])==2,"shared-cell heads not both dead")
            seen=True
        return view if view["event"]["phase"]=="results" else None
    rows=wait(done,"contested apple")["results"]
    check(seen,"never observed board after double death")
    check(all(r["food"]==0 and r["length"]==2 for r in rows),"contested apple credited to a snake")
    admin.call("POST",live,{"action":"next","ordinal":0},204)
    print("PASS contested apple remains in original cell after both heads collide")


def run(args):
    with tempfile.TemporaryDirectory(prefix="arena-qa-v2-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            version=6 if args.players==2 else 7
            snapshot=legacy_fixture(arena.db,version)
            arena.start()
            training(arena.base)
            admin,event=setup(arena,args.players)
            eid=run_api(arena,admin,event) if args.api_only else run_browser(arena,admin,event,args.browser_exe)
            if args.api_only and args.players==2:
                collision_cases(arena,admin)
            if args.api_only and args.players==4:
                contested_apple_case(arena,admin)
            history=f"/api/admin/history/{eid}"
            first=admin.call("GET",history)
            for i,r in enumerate(first["rounds"]):
                verify_results(r,i,args.players)
                for p in r["programs"]:
                    result=admin.call("GET",f"{history}/rounds/{i}/source/{p['id']}")
                    check(result["source"]==SOURCES[NAMES.index(p["name"])],"round did not use original source")
                check(len(r["programs"])==args.players,"missing frozen snapshot")
            check(len(first["rounds"])==len(SIZES),"missing rounds")
            for total in first["totals"]:
                points=sum(next(r["tournament_points"] for r in rnd["results"] if r["name"]==total["name"]) for rnd in first["rounds"])
                check(points==total["points"],"incorrect aggregate")
            arena.stop()
            arena.start()
            again=Session(arena.base)
            again.call("POST","/api/admin/login",{"password":arena.secret})
            check(first==again.call("GET",history),"history differs after restart")
            with closing(sqlite3.connect(arena.db)) as db:
                check(db.execute("PRAGMA user_version").fetchone()[0]>=8,"schema migration did not run")
                check(db.execute("PRAGMA foreign_key_check").fetchall()==[],"migration foreign key failure")
                check(db.execute("SELECT level_snapshot FROM rounds WHERE competition_id=10").fetchone()[0]==snapshot,
                      "migration changed archived level snapshot")
                q=db.execute("SELECT level_snapshot FROM rounds WHERE competition_id=? ORDER BY ordinal",(eid,))
                check([json.loads(r[0])["vision_size"] for r in q]==list(SIZES),"lost round visibility")
            print(f"PASS v{version} migration, preserved legacy rules, sources, board sizes, aggregate ranks and restart")
        finally:
            arena.stop()
            arena.log.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--players",type=int,choices=(2,4),default=4)
    parser.add_argument("--api-only",action="store_true",help="exercise HTTP only; never reported as a browser test")
    parser.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/("arena-server.exe" if os.name=="nt" else "arena-server"))
    parser.add_argument("--browser-exe",type=Path,default=None)
    run(parser.parse_args())
