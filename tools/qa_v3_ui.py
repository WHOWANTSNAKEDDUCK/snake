"""Independent acceptance of the v3 teaching debugger; local server only.
python tools/qa_v3_ui.py --browser-exe "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe" --screenshots PATH
Run after cargo build and production UI build. Python Playwright required for UI.
"""
import argparse
from pathlib import Path
import tempfile
import time
from qa_v2_e2e import ROOT,Arena,Session,check,wait,assert_observation

LAB_SOURCE="""массив = еда
сумма = 0
для каждого плод из массив
    сумма = сумма + модуль(плод.x) + модуль(плод.y)
конец
число = количество(массив)
если клетка(0, 1) = стена
    налево
конец
вперед"""
TRACE_SOURCE="""массив = еда
сумма = 0
для каждого плод из массив
    сумма = сумма + модуль(плод.x) + модуль(плод.y)
конец
вне = клетка(3, 0)
если количество(соперники) > 0
    соперник = соперники[0]
    видна = есть_голова(соперник)
конец
налево"""

def typed(decision,name,kind=None):
    value=decision["typed_variables"][name]
    if kind:
        check(value["kind"]==kind,f"{name} type: {value}")
    return value["value"]

def admin_map(admin):
    template=next(l for l in admin.call("GET","/api/admin/templates")
                  if (l.get("competition") or {}).get("mode")=="survival" and l["players"]==2)
    point=lambda x,y:dict(x=x,y=y)
    food=[point(5,4),point(7,5),point(15,15)]
    return dict(template,title="QA debugger",description="Наблюдаем видимую часть тела",difficulty="advanced",
                loops=True,conditions=True,logic=True,starter="",players=2,width=20,height=20,length=3,
                max_steps=20,ticks_per_second=4,vision_size=5,food=food,obstacles=[],
                objective={"kind":"score"},
                starts=[dict(cell=point(5,5),direction="right"),dict(cell=point(8,6),direction="right")],
                competition=dict(mode="survival",length_advantage=False,food_initial=len(food),food_minimum=len(food),
                                 food_maximum=len(food),food_period=0,energy=None,respawn_delay=None,food_goal=None))

def assert_partial(state):
    obs=state["observation"]
    assert_observation(state["board"],obs)
    check(obs["size"]==5 and len(obs["food"])==2,"wrong visible fruit")
    check(len(obs["opponents"])==1,"partially visible snake is missing")
    rival=obs["opponents"][0]
    check(rival["head"] is None and len(rival["body"])==2,"hidden head leaked, visible fragments missing")
    check(set(rival)=={"id","body","head"},"extra fields exposed")
    return obs

def preview(admin,level,source):
    return admin.call("POST","/api/admin/preview/sessions",{"level":level,"source":source},201)

def code_run(api,path,initial):
    state=initial
    anchor=initial["board"]
    obs=initial["observation"]
    traces=[]
    for i in range(1,151):
        state=api.call("POST",path+"/code-step")
        check(state["diagnostic"] is None,f"debug error: {state}")
        d=state["decision"]
        check(d["instruction"]==i,f"instruction cursor skipped: {d['instruction']} != {i}")
        check(d["observation"]==obs,"interpreter input snapshot changed during code step")
        traces.append(d)
        if d["complete"]:
            check(state["board"]["tick"]==anchor["tick"]+1,"terminal must move exactly one tick")
            return state,traces
        check(state["board"]==anchor,"arena moved before terminal instruction")
    raise AssertionError("instruction execution never finished")

def api_debug(arena,admin,level):
    state=preview(admin,level,TRACE_SOURCE)
    obs=assert_partial(state)
    path="/api/admin/preview/sessions/"+state["id"]
    outcome,traces=code_run(admin,path,state)
    check(outcome["board"]["snakes"][0]["direction"]=="up","left turn failed")
    check(outcome["board"]["snakes"][0]["segments"][0]=={"x":5,"y":4},"left turn world position wrong")
    d=traces[-1]
    expected=sum(abs(p["x"])+abs(p["y"]) for p in obs["food"])
    check(typed(d,"сумма","number")==expected,"foreach sum differs from visible coordinates")
    check(len(typed(d,"массив","array"))==len(obs["food"]),"typed array differs from visible food")
    check(typed(d,"видна","boolean") is False,"hidden head flag leaked")
    check(typed(d,"вне","cell")=="невидимо","outside vision cell returned information")
    totals=[typed(t,"сумма","number") for t in traces if "сумма" in t["typed_variables"]]
    check(len(set(totals))>=3,"loop did not expose per-instruction values")
    rival=typed(d,"соперник","opponent")
    check(rival["head"] is None and len(rival["body"])==2,"typed opponent leaked hidden head or body")
    check(d["movement"]=="налево" and not d["default_forward"],"terminal decision mismatch")
    check(any(t["condition"] is True for t in traces),"condition result absent")
    full=admin.call("POST",path+"/restart",{"source":TRACE_SOURCE})
    first=admin.call("POST",path+"/code-step")
    check(first["board"]==full["board"],"restart failed to clear pending debugger")
    finished=admin.call("POST",path+"/step")
    check(finished["board"]==outcome["board"],"full game step from pending cursor differs from code stepping")
    # Explicit opposite turn uses the same local input; no hidden information revealed.
    right=admin.call("POST",path+"/restart",{"source":"направо"})
    right,tr=code_run(admin,path,right)
    check(right["board"]["snakes"][0]["direction"]=="down","right turn failed")
    check(right["board"]["snakes"][0]["segments"][0]=={"x":5,"y":6},"right turn world position wrong")
    # Entire set of apples outside visible square, at map boundary.
    empty=dict(level,food=[{"x":15,"y":15}],competition=dict(level["competition"],food_initial=1,food_minimum=1,food_maximum=1),
               starts=[dict(cell={"x":2,"y":2},direction="right"),dict(cell={"x":12,"y":10},direction="right")])
    no=preview(admin,empty,"число = количество(еда)\nклетка_границы = клетка(-3, 0)")
    check(no["observation"]["food"]==[],"hidden berries exposed")
    assert_observation(no["board"],no["observation"])
    np="/api/admin/preview/sessions/"+no["id"]
    no,tr=code_run(admin,np,no)
    check(typed(tr[-1],"число","number")==0 and tr[-1]["default_forward"],"missing default forward")
    check(no["board"]["snakes"][0]["segments"][0]=={"x":3,"y":2},"default motion not applied once")
    # A true map border is visible on the rotated view at the next suitable start.
    boundary=dict(empty,starts=[dict(cell={"x":2,"y":1},direction="right"),empty["starts"][1]])
    edge=preview(admin,boundary,"проверка = клетка(-2, 0)\nвперед")
    assert_observation(edge["board"],edge["observation"])
    check(edge["observation"]["cells"][2][0]=="стена","visible map border absent")
    print("PASS API instruction debug: partial body without head, no apples, visible border, loops/typed arrays, both turns/default, one tick")

def set_code(page,code):
    editor=page.locator(".cm-content").first
    editor.click()
    editor.press("ControlOrMeta+a")
    page.keyboard.insert_text(code)
    editor.press("Escape")

def switch(page,name):
    tab=page.get_by_role("tab",name=name,exact=True)
    if tab.count()==0: tab=page.get_by_role("button",name=name,exact=True).last
    tab.click()

def step(page,kind):
    suffix="/code-step" if kind=="code" else "/step"
    label="Шаг кода" if kind=="code" else "Шаг игры"
    with page.expect_response(lambda r:r.url.endswith(suffix) and r.request.method=="POST") as response:
        page.get_by_role("button",name=label,exact=True).click()
    ans=response.value
    check(ans.ok,f"{label}: {ans.status} {ans.text()}")
    return ans.json()

def assert_matrix(page,obs):
    grid=page.get_by_role("table",name="Клетки в относительных координатах")
    grid.wait_for()
    r=obs["size"]//2
    checks=grid.locator("[data-x][data-y][data-cell]").evaluate_all("(els)=>els.map(e=>({x:Number(e.dataset.x),y:Number(e.dataset.y),cell:e.dataset.cell}))")
    check(len(checks)==obs["size"]**2,"wrong cell count in visual matrix")
    for item in checks:
        check(item["cell"]==obs["cells"][item["y"]+r][item["x"]+r],"matrix differs from interpreter input")
    check(grid.locator('[data-x="0"][data-y="0"]').get_attribute("data-cell")=="своя_голова","head off center")
    check([c["x"] for c in checks[:obs["size"]]]==list(range(-r,r+1)) and checks[0]["y"]==r,
          "matrix coordinate axes are reversed")
    return grid

def visual_toggles(page):
    mode=page.get_by_label("Вид арены")
    mode.select_option(label="Скрыть вне обзора")
    for name in ("Сетка","Координаты","Оси X и Y","Граница обзора"):
        control=page.get_by_role("checkbox",name=name)
        control.set_checked(not control.is_checked())
    mode.select_option(label="Вся арена")
    mode.select_option(label="Затемнить вне обзора")

def visible_controls(page):
    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"horizontal overflow")
    for label in ("Шаг игры","Шаг кода"):
        rect=page.get_by_role("button",name=label,exact=True).bounding_box()
        check(rect and rect["y"]>=-1 and rect["y"]+rect["height"]<=768+1,"main controls outside laptop viewport: "+label)

def participant_setup(admin,level):
    level=admin.call("POST","/api/admin/levels",level,201)
    return admin.call("POST","/api/admin/competitions",{"title":"QA debugger tournament","description":"Два локальных участника",
                      "ready":True,"players":2,"rounds":[{"level_id":level["id"],"writing_seconds":180}]},201)

def browser(arena,admin,level,screens,executable):
    from playwright.sync_api import sync_playwright
    api=Session(arena.base)
    screens.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        launch={"headless":True}
        if executable: launch["executable_path"]=str(executable)
        browser=pw.chromium.launch(**launch)
        try:
            page=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1).new_page()
            page.goto(arena.base+"/training")
            page.get_by_label("Уровень").select_option("lab")
            set_code(page,LAB_SOURCE)
            visible_controls(page)
            divider=page.get_by_role("separator",name="Ширина редактора и арены")
            prior=int(divider.get_attribute("aria-valuenow"))
            drag=divider.bounding_box()
            page.mouse.move(drag["x"]+drag["width"]/2,drag["y"]+drag["height"]/2)
            page.mouse.down()
            page.mouse.move(drag["x"]+drag["width"]/2+80,drag["y"]+drag["height"]/2,steps=6)
            page.mouse.up()
            check(int(divider.get_attribute("aria-valuenow"))>prior,"split divider did not resize panels")
            divider.focus()
            for _ in range(2): divider.press("ArrowLeft")
            visible_controls(page)
            live=step(page,"code")
            anchor=live["board"]
            check(anchor["tick"]==0 and not live["decision"]["complete"],"browser code-step advanced the arena")
            for _ in range(40):
                if live["decision"]["condition"] is not None: break
                live=step(page,"code")
                check(live["board"]==anchor,"browser partial code step mutated arena")
            check(live["decision"]["condition"] is False and not live["decision"]["complete"],"browser condition/trace absent or terminal too early")
            trace=live["decision"]
            check("сумма" in trace["typed_variables"],"browser typed vars empty")
            visible_controls(page)
            page.set_viewport_size({"width":1440,"height":900})
            switch(page,"Арена")
            page.get_by_role("checkbox",name="Координаты").check()
            page.get_by_role("checkbox",name="Оси X и Y").check()
            canvas=page.locator("canvas").first
            rect=canvas.bounding_box()
            head=trace["observation"]["origin"]
            w,h=anchor["width"],anchor["height"]
            hover=lambda x,y:canvas.hover(position={"x":rect["width"]*(x+.5)/w,"y":rect["height"]*(y+.5)/h})
            hover(head["x"],head["y"])
            tooltip=page.locator(".arena-cell-tooltip")
            tooltip.get_by_text("клетка(0, 0) = своя_голова",exact=True).wait_for()
            hover(w-1,h-1)
            tooltip.get_by_text("Клетка недоступна алгоритму",exact=True).wait_for()
            hover(head["x"],head["y"])
            page.screenshot(path=str(screens/"01-arena.png"),animations="disabled")
            switch(page,"Глазами змейки")
            grid=assert_matrix(page,trace["observation"])
            page.set_viewport_size({"width":1366,"height":768})
            page.wait_for_timeout(300)
            grid=assert_matrix(page,trace["observation"])
            bounds=grid.bounding_box(); panel=page.locator(".workspace-view-body").bounding_box()
            check(bounds["y"]>=panel["y"]-1 and bounds["y"]+bounds["height"]<=min(panel["y"]+panel["height"]+1,769),f"11x11 matrix not fully visible at 1366x768: {bounds}, {panel}")
            toggle=page.get_by_role("button",name="Графическое",exact=True)
            colors=toggle.evaluate("(e)=>({fg:getComputedStyle(e).color,bg:getComputedStyle(e).backgroundColor})")
            check(colors["bg"]=="rgb(25, 98, 70)" and colors["fg"]=="rgb(255, 255, 255)",f"unreadable selected toggle: {colors}")
            page.screenshot(path=str(screens/"09-eyes-1366x768.png"),animations="disabled")
            page.set_viewport_size({"width":1440,"height":900})
            page.wait_for_timeout(250)
            page.get_by_text("Графическое",exact=True).first.click()
            assert_matrix(page,trace["observation"])
            page.screenshot(path=str(screens/"02-eyes-graphic.png"),animations="disabled")
            page.get_by_text("Символьное",exact=True).first.click()
            assert_matrix(page,trace["observation"])
            page.screenshot(path=str(screens/"03-eyes-symbolic.png"),animations="disabled")
            page.locator("summary").filter(has_text="Еда").first.click()
            apple=trace["observation"]["food"][0]
            button=page.get_by_role("button",name=f"[0] x = {apple['x']}, y = {apple['y']}",exact=True)
            button.hover()
            check(grid.locator(f'[data-x="{apple["x"]}"][data-y="{apple["y"]}"]').evaluate("(e)=>e.classList.contains('vision-highlight')"),"hover did not highlight corresponding visible apple")
            page.mouse.move(0,0)
            switch(page,"Переменные")
            varrow=page.locator(".variable-table tr").filter(has_text="сумма")
            varrow.wait_for()
            check("Число" in varrow.inner_text() and str(typed(trace,"сумма","number")) in varrow.inner_text(),"variables UI differs from typed trace")
            page.screenshot(path=str(screens/"04-variables.png"),animations="disabled")
            switch(page,"Арена")
            visible_controls(page)
            # Finish the same tick from the current instruction cursor.
            out=step(page,"game")
            check(out["board"]["tick"]==1 and out["decision"]["complete"],"game step didn't complete the pending tick")
            # Exercise autoplay and all tabs; compare actual board/trace to server-only clean replay.
            seen=[]
            def collect(response):
                if response.url.endswith("/step") and response.request.method=="POST" and response.ok:
                    seen.append(response.json())
            page.on("response",collect)
            speed=page.get_by_label("Скорость")
            check(set(speed.locator("option").evaluate_all("(e)=>e.map(x=>Number(x.value))"))=={.25,.5,1,2,4},"incorrect speed settings")
            speed.select_option("0.5")
            page.get_by_role("button",name="Продолжить",exact=True).click()
            for tab in ("Глазами змейки","Переменные","Арена"):
                switch(page,tab)
                if tab=="Арена": visual_toggles(page)
                page.wait_for_timeout(550)
            page.get_by_role("button",name="Пауза",exact=True).click()
            page.wait_for_timeout(200)
            check(seen,"autoplay stopped while switching tabs")
            reference=api.call("POST","/api/training/levels/lab/sessions",{"source":LAB_SOURCE},201)
            path="/api/training/sessions/"+reference["id"]
            for _ in range(max(s["board"]["tick"] for s in seen)):
                reference=api.call("POST",path+"/step")
            last=seen[-1]
            check(last["board"]==reference["board"] and last["decision"]==reference["decision"],"visual switching changed execution")
            print("PASS browser autoplay across tabs, matching clean replay")
            phone=browser.new_context(viewport={"width":390,"height":844},device_scale_factor=1,is_mobile=True,has_touch=True).new_page()
            phone.goto(arena.base+"/training")
            phone.get_by_label("Уровень").select_option("lab")
            set_code(phone,LAB_SOURCE)
            phone.get_by_role("navigation",name="Навигация по рабочему месту").get_by_role("button",name="Арена").click()
            pstate=step(phone,"code")
            switch(phone,"Глазами змейки")
            check(phone.evaluate("document.documentElement.scrollWidth<=innerWidth+1"),"mobile horizontal overflow")
            phone.locator("#workspace-arena").evaluate("(e)=>e.scrollIntoView({block:'start'})")
            phone.wait_for_timeout(250)
            phone.screenshot(path=str(screens/"05-mobile-eyes.png"),animations="disabled")
            # Participant private practice uses identical workspace.
            # Admin preview contains the entire test field, unlike private participant practice.
            admin.call("POST","/api/admin/levels",level,201)
            instructor=browser.new_context(viewport={"width":1440,"height":900})
            for cookie in admin.cookies:
                instructor.add_cookies([{"name":cookie.name,"value":cookie.value,"url":arena.base}])
            preview_page=instructor.new_page()
            preview_page.goto(arena.base+"/admin")
            preview_page.get_by_role("button",name="Библиотека карт",exact=True).click()
            preview_page.locator(".resource-row").filter(has_text=level["title"]).get_by_role("button",name="Открыть",exact=True).click()
            preview_page.get_by_role("button",name="Предпросмотр",exact=True).click()
            set_code(preview_page,TRACE_SOURCE)
            before=step(preview_page,"code")
            assert_partial(before)
            switch(preview_page,"Глазами змейки")
            assert_matrix(preview_page,before["decision"]["observation"])
            preview_page.locator("summary").filter(has_text="Соперники").first.click()
            preview_page.get_by_text("Голова вне обзора",exact=True).wait_for()
            preview_page.screenshot(path=str(screens/"08-partially-visible-rival.png"),animations="disabled")
            instructor.close()
            event=participant_setup(admin,dict(level,title="QA debugger private",width=40,height=40,vision_size=11))
            eid=event["id"]; url=f"/api/contest/{eid}"; liveapi=f"/api/admin/live/{eid}"
            admin.call("POST",liveapi,{"action":"open"},204)
            students=[]
            for j in range(2):
                context=browser.new_context(viewport={"width":1366,"height":768} if j==0 else {"width":390,"height":844})
                student=context.new_page()
                student.add_init_script("""(() => {window.qaText=[];const method=CanvasRenderingContext2D.prototype.fillText;CanvasRenderingContext2D.prototype.fillText=function(text,...args){if(window.qaText.length<50000)window.qaText.push(String(text));return method.call(this,text,...args);};})();""")
                student.goto(arena.base+"/join")
                student.get_by_label("Код соревнования").fill(event["code"])
                student.get_by_label("Имя или псевдоним").fill(f"QA debugger {j+1}")
                student.get_by_role("button",name="Войти в соревнование").click()
                student.wait_for_url(f"**/join/{eid}")
                students.append((student,context))
            admin.call("POST",liveapi,{"action":"start"},204)
            p,ctx=students[0]
            set_code(p,TRACE_SOURCE)
            partial=step(p,"code")
            check(partial["board"]["tick"]==0,"participant private debug tick advanced prematurely")
            switch(p,"Глазами змейки")
            assert_matrix(p,partial["decision"]["observation"])
            p.locator("summary").filter(has_text="Соперники").first.click()
            check(partial["decision"]["observation"]["opponents"]==[],"private participant probe unexpectedly includes opponents")
            p.get_by_text("Нет видимых соперников",exact=True).wait_for()
            p.screenshot(path=str(screens/"06-participant-eyes.png"),animations="disabled")
            switch(p,"Арена")
            p.get_by_role("checkbox",name="Координаты").check()
            p.wait_for_timeout(250)
            drawn=p.evaluate("window.qaText")
            check(any("0,0" in text.replace(" ","") for text in drawn) and any("-" in text or "+" in text for text in drawn),f"no coordinate labels on 40×40 canvas: {drawn[:12]}")
            p.screenshot(path=str(screens/"07-participant-40x40.png"),animations="disabled")
            session=partial["id"]
            foreign=students[1][1].request.post(arena.base+f"/api/contest/practice/sessions/{session}/code-step",headers={"x-arena-participant":"1"})
            check(foreign.status==404,f"foreign student could access private debug: {foreign.status}")
            p.get_by_role("button",name="Сдать решение").click()
            p.get_by_text("Решение сдано",exact=False).first.wait_for()
            p2,ctx2=students[1]; set_code(p2,"вперед"); p2.get_by_role("button",name="Сдать решение").click()
            p2.get_by_text("Решение сдано",exact=False).first.wait_for()
            admin.call("POST",liveapi,{"action":"stop","ordinal":0},204)
            p.get_by_role("button",name="Шаг кода",exact=True).wait_for(state="hidden")
            check(p.get_by_role("button",name="Шаг кода").count()==0,"official match exposes debugger controls")
            own=ctx.request.post(arena.base+f"/api/contest/practice/sessions/{session}/code-step",headers={"x-arena-participant":"1"})
            check(own.status in (409,404),f"private debug survived official start {own.status}")
            print("PASS participant private debugger, foreign/official access denied; screenshots",screens)
        finally:
            browser.close()

def main(args):
    with tempfile.TemporaryDirectory(prefix="arena-qa-v3-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            admin=Session(arena.base)
            admin.call("POST","/api/admin/login",{"password":arena.secret})
            level=admin_map(admin)
            api_debug(arena,admin,level)
            if not args.api_only: browser(arena,admin,level,args.screenshots,args.browser_exe)
        finally:
            arena.stop(); arena.log.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--api-only",action="store_true")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    p.add_argument("--screenshots",type=Path,default=Path(tempfile.gettempdir())/f"arena-qa-v3-{time.strftime('%Y%m%d-%H%M%S')}")
    main(p.parse_args())
