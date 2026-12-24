"""Independent local acceptance for /demo shared-snake sandbox.
Run after cargo build and production UI build:
  python tools/qa_demo.py --browser-exe "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"
Never uses production, existing project DB or personal browser profile.
"""
import argparse
from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import time
from qa_v2_e2e import ROOT,Arena,Session,check,wait,assert_observation
from qa_v3_ui import assert_matrix,set_code,switch

BASE="/api/demo"
SOURCES=["счетчик = 1\nвперед","метка = 2\nвперед"]


class Demo:
    def __init__(self, base):
        self.http=Session(base)
        self.defaults=self.http.call("GET",BASE+"/defaults")
    def create(self,config,sources):
        return self.http.call("POST",BASE+"/sessions",{"config":config,"sources":sources},201)
    @staticmethod
    def path(state):
        return BASE+"/sessions/"+state["id"]
    def read(self,state,actor=1):
        return self.http.call("GET",self.path(state)+f"?snake_id={actor}")
    def step(self,state,actor=1,instruction=False):
        return self.http.call("POST",self.path(state)+("/code-step" if instruction else "/step"),{"snake_id":actor})
    def apply(self,state,actor,source,expected=200):
        return self.http.call("PUT",self.path(state)+f"/programs/{actor}",{"source":source},expected)
    def finish(self,state):
        self.http.call("DELETE",self.path(state),expected=204)


def board_snake(board,actor):
    return next(s for s in board["snakes"] if s["id"]==actor)


def actor_observation(state,actor):
    check(state["selected_id"]==actor,f"wrong selected actor {state['selected_id']}")
    board=state["board"]
    own=board_snake(board,actor)
    reordered=dict(board,snakes=[own]+[s for s in board["snakes"] if s["id"]!=actor])
    assert_observation(reordered,state["observation"])
    return state["observation"]


def safe_turn(obs):
    r=obs["size"]//2
    for name,x in ("налево",-1),("направо",1):
        if obs["cells"][r][r+x]=="свободно":
            return name
    raise AssertionError("test fixture has no free turn")


def expect_changed_heading(old,direction,turned):
    headings=["up","right","down","left"]
    expected=headings[(headings.index(old)+(-1 if turned=="налево" else 1))%4]
    check(direction==expected,f"expected actual relative turn {turned} from {old}, got {direction}")


def db_counts(path):
    with closing(sqlite3.connect(path)) as db:
        return {name:db.execute(f'SELECT COUNT(*) FROM "{name}"').fetchone()[0]
                for name in ("competitions","rounds","contestants","drafts","frozen_programs","round_results","levels")}


def api_demo(arena):
    api=Demo(arena.base)
    other=Demo(arena.base)
    defaults=api.defaults
    check(len(defaults["sources"])==8 and defaults["commands"],"missing default programs/manual")
    check({k:defaults["config"][k] for k in ("width","height","food_count","vision_size","max_steps")}=={"width":40,"height":40,"food_count":10,"vision_size":11,"max_steps":500},"wrong demo defaults")
    demo=api.create(defaults["config"],defaults["sources"][:4])
    check(len(demo["board"]["snakes"])==4 and all(s["length"]==3 for s in demo["board"]["snakes"]),"default snake count/length invalid")
    for _ in range(3):
        demo=api.step(demo,1)
        check(len(demo["board"]["food"])==10,"default target food count drift")
    api.http.call("GET","/api/training/sessions/"+demo["id"],expected=404)
    api.http.call("GET","/api/contest/practice/sessions/"+demo["id"],expected=401)
    api.finish(demo)
    config=dict(defaults["config"],width=20,height=20,food_count=0,vision_size=11,max_steps=12,seed=42)
    state=api.create(config,SOURCES)
    twin=other.create(config,SOURCES)
    check(state["id"]!=twin["id"] and state["board"]==twin["board"],"sessions not independent/deterministic")
    check(len(state["board"]["snakes"])==2 and state["sources"]==SOURCES,"sources per actor not stored")
    # GET a different snake and compare every relative cell against the actual board.
    a=api.read(state,2)
    actor_observation(a,2)
    check(a["board"]==state["board"],"selecting an actor reset game")
    a=api.read(state,1)
    actor_observation(a,1)
    draft=api.step(a,1,instruction=True)
    check(draft["board"]==a["board"] and not draft["decision"]["complete"],"one code instruction moved the field")
    check(draft["decision"]["typed_variables"]["счетчик"]["value"]==1,"wrong per-actor variable")
    focused=api.read(draft,2)
    check(focused["board"]==draft["board"],"focus lost shared board")
    second=api.step(focused,2,instruction=True)
    check(second["decision"]["instruction"]==1 and second["decision"]["typed_variables"]["метка"]["value"]==2,"switched actor reused previous cursor/variables")
    check(second["board"]==draft["board"],"selected code step moved shared field")
    draft=api.step(api.read(second,1),1,instruction=True)
    check(draft["decision"]["instruction"]==1,"returning to actor retained discarded cursor")
    # Changing selected source must replace a pending cursor before the next game tick.
    turned=safe_turn(a["observation"])
    updated=api.apply(draft,1,"счетчик = 9\n"+turned)
    check(updated["board"]==a["board"] and updated["sources"]==["счетчик = 9\n"+turned,SOURCES[1]],"live source apply reset board/other program")
    api.apply(updated,1,"если",422)
    unchanged=api.read(updated,1)
    check(unchanged["board"]==updated["board"] and unchanged["sources"]==updated["sources"],"invalid program overwrote accepted one")
    actor_observation(unchanged,1)
    changed=api.step(unchanged,1)
    control=other.step(twin,1)
    check(changed["board"]["tick"]==control["board"]["tick"]==1,"live apply did not advance exactly one next tick")
    old=board_snake(a["board"],1)
    moved=board_snake(changed["board"],1)
    expect_changed_heading(old["direction"],moved["direction"],turned)
    check(moved["segments"]!=board_snake(control["board"],1)["segments"],"selected code change did not change move")
    check(board_snake(changed["board"],2)==board_snake(control["board"],2),"moving another snake was affected by source apply")
    check(other.read(twin,1)["sources"]==SOURCES,"program change leaked across independent sessions")
    d=api.read(changed,2)
    actor_observation(d,2)
    if d.get("decision"):
        check(d["decision"]["typed_variables"]["метка"]["value"]==2,"actor trace belongs to another code")
    api.finish(changed)
    check(other.read(twin,2)["board"]==control["board"],"ending one session ended another")
    other.finish(twin)
    # Repeat source replacement after the match has actually progressed.
    progressed=api.create(config,SOURCES)
    progressed_twin=other.create(config,SOURCES)
    progressed=api.step(progressed,1)
    progressed_twin=other.step(progressed_twin,1)
    check(progressed["board"]==progressed_twin["board"] and progressed["board"]["tick"]==1,"progressed fixture inconsistent")
    p=api.read(progressed,2)
    turn2=safe_turn(p["observation"])
    edit=api.apply(p,2,"метка = 22\n"+turn2)
    check(edit["board"]==p["board"] and edit["board"]["tick"]==1,"paused edit reset nonzero tick")
    edit=api.step(edit,2)
    reference2=other.step(progressed_twin,2)
    check(edit["board"]["tick"]==reference2["board"]["tick"]==2,"edit at nonzero tick changed progression")
    expect_changed_heading(board_snake(p["board"],2)["direction"],board_snake(edit["board"],2)["direction"],turn2)
    check(board_snake(edit["board"],1)==board_snake(reference2["board"],1),"nonzero source change affected other straight actor")
    api.finish(edit); other.finish(reference2)
    # Capacity checks and all supported actor counts.
    full=api.create(dict(config,width=40,height=40,food_count=10,vision_size=11),["вперед"]*8)
    check(len(full["board"]["snakes"])==8 and len(full["board"]["food"])==10,"8-actor capacity wrong")
    for actor in range(1,9):
        selected=api.read(full,actor)
        actor_observation(selected,actor)
        check(selected["board"]==full["board"],"actor selection altered shared board")
    api.finish(full)
    api.http.call("POST",BASE+"/sessions",{"config":dict(config,width=4,height=4),"sources":["вперед"]*8},422)
    api.http.call("POST",BASE+"/sessions",{"config":dict(config,width=5,height=5),"sources":["вперед"]*8},422)
    api.http.call("POST",BASE+"/sessions",{"config":dict(config,vision_size=4),"sources":["вперед"]},422)
    api.http.call("POST",BASE+"/sessions",{"config":config,"sources":["если"]},422)
    api.http.call("POST",BASE+"/sessions",{"config":config,"sources":["вперед"]*9},422)
    # Single snake obeys explicit max-step limit rather than auto-winning at start.
    solo=api.create(dict(config,max_steps=2),["метка = 1\nвперед"])
    check(not solo["finished"] and len(solo["board"]["snakes"])==1,"single demo prematurely finished")
    solo=api.step(solo,1)
    check(solo["board"]["tick"]==1 and not solo["finished"],"single snake premature stop")
    solo=api.step(solo,1)
    check(solo["finished"] and solo["board"]["tick"]==2,"solo step-limit did not finish")
    check(solo["placements"]==[{"snake_id":1,"place":1}],"single placement invalid")
    api.finish(solo)
    # Official survival ranking on completed multi-snake demo: each actor ranked,
    # alive over dead; alive by length; dead by survived ticks then length.
    multi=api.create(dict(config,width=20,height=20,max_steps=40),["вперед"]*4)
    for _ in range(40):
        if multi["finished"]: break
        multi=api.step(multi,1)
        time.sleep(.06)
    check(multi["finished"],"demo never terminates")
    snakes=multi["board"]["snakes"]
    ranks={p["snake_id"]:p["place"] for p in multi["placements"]}
    check(set(ranks)=={s["id"] for s in snakes},"ranked results missing snakes")
    def key(s): return (1,s["length"],0) if s["alive"] else (0,s["steps_alive"],s["length"])
    for snake in snakes:
        check(ranks[snake["id"]]==1+sum(key(t)>key(snake) for t in snakes),f"incorrect demo rank {ranks}")
    alive=[s for s in snakes if s["alive"]]
    if not alive: check(multi["board"]["winner"] is None,"winner despite all snakes dead")
    elif len(alive)==1: check(multi["board"]["winner"]==alive[0]["id"],"sole survivor not winner")
    api.finish(multi)
    print("PASS demo API: independent sessions, separate programs, paused edit/invalid DSL, per-actor observations, selected code step, capacity 1–8, terminal ranks")


def resp(page,method,suffix,click):
    with page.expect_response(lambda r:r.request.method==method and r.url.split("?")[0].endswith(suffix)) as response:
        click()
    res=response.value
    check(res.ok,f"{method} {suffix}: {res.status} {res.text()[:300]}")
    return res.json()


def choose(page,actor):
    page.get_by_role("button",name=f"Змейка №{actor}",exact=True).click()


def view_width(page):
    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"demo horizontal overflow")


def browser_demo(arena,dir_,executable):
    from playwright.sync_api import sync_playwright
    api=Demo(arena.base)
    dir_.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        launch={"headless":True}
        if executable: launch["executable_path"]=str(executable)
        browser=pw.chromium.launch(**launch)
        try:
            context=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1)
            page=context.new_page()
            states=[]
            def collect(response):
                if response.ok and response.request.method in ("GET","POST","PUT") and "/api/demo/sessions" in response.url:
                    try:
                        data=response.json()
                        if data.get("board"): states.append(data)
                    except Exception: pass
            context.on("response",collect)
            page.goto(arena.base+"/")
            with page.expect_popup() as popup:
                page.locator('a[href="/demo"]').first.click()
            page=popup.value
            page.get_by_role("heading",name="Демо-арена",exact=True).wait_for()
            page.locator("canvas").first.wait_for()
            view_width(page)
            initial=states[-1]
            check(initial["board"]["tick"]==0 and len(initial["board"]["snakes"])==4 and initial["board"]["width"]==40 and initial["board"]["height"]==40 and len(initial["board"]["food"])==10,"incorrect default arena")
            for label in ("Шаг игры","Шаг кода","Запустить"):
                box=page.get_by_role("button",name=label,exact=True).bounding_box()
                check(box and box["y"]+box["height"]<=769,"main demo controls outside laptop viewport")
            page.screenshot(path=str(dir_/"demo-default.png"),animations="disabled")
            # User must be able to correct impossible capacities without losing working board.
            for label,value in {"Ширина":5,"Высота":5,"Змейки":8,"Яблоки":0}.items(): page.get_by_label(label,exact=True).fill(str(value))
            page.get_by_role("button",name="Создать / обновить арену",exact=True).click()
            page.get_by_role("alert").wait_for()
            check(api.read(initial,1)["board"]==initial["board"],"invalid dimensions destroyed active demo")
            # Configure 8, inspect last actor, reduce to one and then choose 2.
            for count in (8,1,2):
                for label,value in {"Ширина":40 if count==8 else 20,"Высота":40 if count==8 else 20,"Змейки":count,"Яблоки":0,"Обзор":11}.items():
                    page.get_by_label(label,exact=True).fill(str(value))
                state=resp(page,"POST",BASE+"/sessions",lambda:page.get_by_role("button",name="Создать / обновить арену",exact=True).click())
                check(len(state["board"]["snakes"])==count and state["board"]["tick"]==0,f"UI count {count} not applied")
                choose(page,count)
                page.wait_for_timeout(120)
                switch(page,"Глазами змейки")
                shown=api.read(state,count)
                assert_matrix(page,shown["observation"])
                if count==8:
                    page.screenshot(path=str(dir_/"demo-eight-eyes.png"),animations="disabled")
                switch(page,"Арена")
                view_width(page)
            choose(page,1)
            set_code(page,"счетчик = 1\nвперед")
            state=resp(page,"PUT","/programs/1",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
            choose(page,2)
            set_code(page,"метка = 2\nвперед")
            state=resp(page,"PUT","/programs/2",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
            choose(page,1)
            set_code(page,"если")
            with page.expect_response(lambda r:r.request.method=="PUT" and r.url.endswith("/programs/1")) as invalid:
                page.get_by_role("button",name="Проверить и применить",exact=True).click()
            check(invalid.value.status==422,"invalid DSL accepted in UI")
            check(api.read(state,1)["sources"][0]=="счетчик = 1\nвперед","UI invalid source discarded old accepted")
            selected=api.read(state,1)
            turn=safe_turn(selected["observation"])
            set_code(page,"счетчик = 9\n"+turn)
            update=resp(page,"PUT","/programs/1",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
            check(update["board"]==state["board"],"UI edit reset board")
            partial=resp(page,"POST","/code-step",lambda:page.get_by_role("button",name="Шаг кода",exact=True).click())
            check(partial["board"]==update["board"],"UI instruction advanced arena")
            switch(page,"Переменные")
            page.get_by_text("счетчик",exact=True).last.wait_for()
            page.screenshot(path=str(dir_/"demo-vars.png"),animations="disabled")
            after=resp(page,"POST","/step",lambda:page.get_by_role("button",name="Шаг игры",exact=True).click())
            check(after["board"]["tick"]==1,"UI full step wrong")
            expect_changed_heading(board_snake(update["board"],1)["direction"],board_snake(after["board"],1)["direction"],turn)
            # Autoplay switch actors without changing session/board or reverting ticks.
            page.get_by_label("Скорость").select_option("0.5")
            page.get_by_role("button",name="Продолжить",exact=True).click()
            page.wait_for_timeout(600)
            choose(page,2)
            switch(page,"Глазами змейки")
            page.wait_for_timeout(700)
            choose(page,1)
            switch(page,"Арена")
            page.get_by_role("button",name="Пауза",exact=True).click()
            page.wait_for_timeout(200)
            active=api.read(after,1)
            check(active["board"]["tick"]>1 and active["id"]==state["id"],"switch reset/paused shared run")
            page.screenshot(path=str(dir_/"demo-running-result.png"),animations="disabled")
            reset=resp(page,"POST",BASE+"/sessions",lambda:page.get_by_role("button",name="Перезапустить все",exact=True).click())
            check(reset["board"]["tick"]==0 and reset["sources"]==active["sources"],"restart failed to preserve programs")
            phone=browser.new_context(viewport={"width":390,"height":844},device_scale_factor=1,is_mobile=True,has_touch=True).new_page()
            phone.goto(arena.base+"/demo")
            phone.locator("canvas").first.wait_for()
            view_width(phone)
            switch(phone,"Глазами змейки")
            phone.locator(".arena-panel").evaluate("(e)=>e.scrollIntoView({block:'start'})")
            phone.wait_for_timeout(150)
            phone.screenshot(path=str(dir_/"demo-mobile.png"),animations="disabled")
            print("PASS browser demo: configure eight/one/two, live edits/selected code and vars, switch/restart, mobile",dir_)
        finally: browser.close()


def main(args):
    with tempfile.TemporaryDirectory(prefix="qa-demo-") as dir_:
        arena=Arena(Path(dir_),args.binary)
        try:
            arena.start()
            before=db_counts(arena.db)
            api_demo(arena)
            if not args.api_only: browser_demo(arena,args.screenshots,args.browser_exe)
            check(before==db_counts(arena.db),"demo wrote to official competition database")
            print("PASS demo leaves SQLite competition/history untouched")
        finally: arena.stop(); arena.log.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--api-only",action="store_true")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    p.add_argument("--screenshots",type=Path,default=Path(tempfile.gettempdir())/f"arena-demo-{time.strftime('%Y%m%d-%H%M%S')}")
    main(p.parse_args())
