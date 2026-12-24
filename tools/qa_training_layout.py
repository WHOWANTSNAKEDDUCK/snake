"""Before/after UI screenshots and acceptance for simplified standalone training.
Uses isolated loopback backend and Edge profiles. Never modifies production.
"""
import argparse
from pathlib import Path
import tempfile
import re
import json
from qa_v2_e2e import ROOT,Arena,Session,check
from qa_v3_ui import set_code,step,switch,assert_matrix
from qa_round_edit import setup as setup_contest,controller
from qa_completion import run_editor
from qa_training_tutorial import open_lesson,close_lesson,study,IDS
TASKS=json.loads(re.search(r"export const trainingTaskText:[^=]+=\s*(\{.*\})\s*;\s*$",(ROOT/"web/src/trainingTaskText.ts").read_text(encoding="utf-8-sig"),re.S).group(1))

def select(page,detail):
    page.get_by_label("Уровень").select_option(detail["id"])
    page.get_by_role("heading",name=detail.get("display_title",detail["title"]),exact=True).wait_for()
    page.locator(".cm-content").first.wait_for()

def visible_metrics(page):
    return page.evaluate("""() => ({
      width:innerWidth,height:innerHeight,scrollWidth:document.documentElement.scrollWidth,
      scrollHeight:document.documentElement.scrollHeight,
      controls:[...document.querySelectorAll('button,select,input')].filter(e=>{let b=e.getBoundingClientRect();return b.width&&b.height&&b.top>=0&&b.bottom<=innerHeight}).length
    })""")

def snap(page,folder,name):
    page.wait_for_timeout(180)
    page.screenshot(path=str(folder/name),animations="disabled")
    print(name,visible_metrics(page))

def baseline(arena,browser,folder,details):
    desktop=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1).new_page()
    desktop.goto(arena.base+"/training")
    select(desktop,details["first"])
    snap(desktop,folder,"before-desktop-first.png")
    select(desktop,details["lab"])
    snap(desktop,folder,"before-desktop-lab.png")
    mobile=browser.new_context(viewport={"width":390,"height":844},device_scale_factor=1,is_mobile=True,has_touch=True).new_page()
    mobile.goto(arena.base+"/training")
    select(mobile,details["first"])
    snap(mobile,folder,"before-mobile-code.png")
    mobile.locator("#workspace-arena").evaluate("(e)=>e.scrollIntoView({block:'start'})")
    snap(mobile,folder,"before-mobile-arena.png")

def in_view(page,loc,label):
    box=loc.bounding_box()
    v=page.viewport_size
    check(box and box["y"]>=-1 and box["y"]+box["height"]<=v["height"]+1,f"{label} not visible in viewport: {box}")
    return box

def settings_open(page):
    # The simplified standalone training keeps the four visual options in a disclosure.
    control=page.get_by_role("button",name=re.compile("Настройки.*(арены|отображения)|Настройки вида",re.I))
    if control.count()==0: control=page.locator("summary").filter(has_text=re.compile("Настройки|Отображение",re.I))
    if control.count()==0: control=page.get_by_role("button",name=re.compile("Настройки",re.I))
    check(control.count()>0,"no discoverable visual settings control")
    control.first.click()
    page.get_by_role("checkbox",name="Сетка",exact=True).wait_for(state="visible")
    return control.first

def editor_value(page):return page.locator(".cm-content").first.inner_text().strip()

def assert_no_overflow(page):
    metrics=visible_metrics(page)
    check(metrics["scrollWidth"]<=metrics["width"]+1,"horizontal overflow")

def main_controls(page,detail):
    assert_no_overflow(page)
    in_view(page,page.get_by_role("button",name="Запустить",exact=True),"Run")
    in_view(page,page.get_by_role("button",name="Шаг игры",exact=True),"Game step")
    objective=page.locator(".training-rule")
    if objective.count()==0: objective=page.locator(".training-goal")
    if objective.count()==0: objective=page.get_by_text(detail["criterion"],exact=True).first
    expected=TASKS[detail["id"]]
    check(expected["rules"] in objective.inner_text() if page.locator(".training-rule").count() else expected["goal"] in objective.inner_text(),"lesson rule missing")
    in_view(page,objective,"rule")
    goal=page.locator(".training-goal")
    check(expected["goal"] in goal.inner_text(),"lesson goal not discoverable")
    in_view(page,goal,"goal")
    in_view(page,page.get_by_role("button",name="Проверить",exact=True),"check source")

def after(arena,browser,folder,details,api):
    context=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1)
    page=context.new_page()
    page.goto(arena.base+"/training")
    select(page,details["first"])
    check(editor_value(page)=="","new lesson has prefilled answer")
    main_controls(page,details["first"])
    check(not page.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"advanced settings still expanded by default")
    p=page.locator("details.training-progress-menu")
    if p.count():
        check(not p.locator(".training-progress").is_visible(),"expanded progress still visible by default")
        p.locator("summary").click()
        p.locator(".training-progress").wait_for(state="visible")
        p.locator("summary").click()
    initial_canvas=page.locator("#workspace-arena canvas").bounding_box()
    check(initial_canvas and initial_canvas["y"]+initial_canvas["height"]<=769,"initial board still clipped by laptop viewport")
    snap(page,folder,"after-desktop-first.png")
    ref=page.locator("details.training-inline-reference")
    if ref.count()==0: ref=page.locator("details").filter(has_text="Справочник команд").first
    check(ref.count()>0,"command reference no longer discoverable")
    ref.locator("summary").click()
    check(ref.get_attribute("open") is not None,"command reference did not open")
    ref.locator("summary").click()
    # Keep a pending draft in the next exercise. Lesson UX and reveal do not modify it.
    select(page,details["road-to-goal"])
    set_code(page,"налево")
    page.wait_for_function("localStorage.getItem('arena-draft:v2:road-to-goal')==='налево'")
    dlg=open_lesson(page)
    close_lesson(page,dlg)
    check(editor_value(page)=="налево","opening/closing lesson erased draft")
    peek=page.locator("details.training-solution")
    if peek.count():
        peek.locator("summary").click()
        check(peek.locator("pre code").inner_text().strip()==details["road-to-goal"]["solution"].strip(),"wrong peek content")
        peek.locator("summary").click()
    else:
        peek=page.get_by_role("button",name=re.compile("Подглядеть решение"))
        peek.click()
        page.get_by_text(details["road-to-goal"]["solution"],exact=False).first.wait_for()
        peek.click()
    check(editor_value(page)=="налево","peek overwrote draft")
    # Validate error and successful task from new simpler visible controls.
    select(page,details["first"])
    set_code(page,"вправо")
    with page.expect_response(lambda r:r.url.endswith("/check") and r.request.method=="POST") as response:
        page.get_by_role("button",name="Проверить",exact=True).click()
    check(response.value.status==422,"invalid DSL accepted")
    page.get_by_text("Неизвестная команда «вправо».",exact=False).wait_for()
    check(editor_value(page)=="вправо","diagnostic modified user's source")
    set_code(page,details["first"]["solution"])
    for _ in range(details["first"]["max_steps"]):
        state=step(page,"game")
        if state["finished"]:break
    check(state["success"],"actual first lesson no longer passes")
    page.get_by_text("Задание выполнено!",exact=True).first.wait_for()
    if p.count(): check("Практика 1/10" in p.locator("summary").inner_text(),"compact progress did not update")
    page.wait_for_timeout(220)
    snap(page,folder,"after-success.png")
    page.get_by_role("button",name="Следующее задание",exact=True).click()
    select(page,details["road-to-goal"])
    check(editor_value(page)=="налево","next-task navigation lost second draft")
    page.reload()
    check("first" in page.evaluate("JSON.parse(localStorage.getItem('arena-training-progress:v1')||'{}').practices||[]"),"practice progress lost after reload")
    select(page,details["road-to-goal"])
    check(editor_value(page)=="налево","draft lost after reload")
    # Advanced lesson keeps settings, relative observation and instruction stepping accessible.
    select(page,details["lab"])
    main_controls(page,details["lab"])
    check(not page.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"settings expand on lesson switch")
    snap(page,folder,"after-desktop-lab.png")
    toggle=settings_open(page)
    for name in ("Сетка","Координаты","Оси X и Y","Граница обзора"):
        c=page.get_by_role("checkbox",name=name,exact=True)
        old=c.is_checked();c.set_checked(not old)
        check(c.is_checked()!=old,"visual setting did not toggle "+name)
    page.get_by_label("Вид арены").select_option(label="Скрыть вне обзора")
    page.get_by_label("Вид арены").select_option(label="Вся арена")
    snap(page,folder,"after-settings-open.png")
    toggle.click()
    check(not page.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"advanced settings don't close")
    set_code(page,"сумма = количество(еда)\nвперед")
    # Test debugger button may now appear under the advanced observation tabs.
    switch(page,"Глазами змейки")
    partial=step(page,"code")
    check(partial["board"]["tick"]==0 and not partial["decision"]["complete"],"code-step advanced game")
    assert_matrix(page,partial["observation"])
    switch(page,"Переменные")
    page.get_by_text("сумма",exact=True).last.wait_for()
    snap(page,folder,"after-variables.png")
    full=step(page,"game")
    check(full["board"]["tick"]==1,"full step wasn't exactly one")
    switch(page,"Глазами змейки")
    assert_matrix(page,full["observation"])
    snap(page,folder,"after-eyes.png")
    switch(page,"Арена")
    # Keyboard behavior in the same standalone editor remains intact.
    run_editor(page,details["lab"]["commands"])
    assert_no_overflow(page)
    print("PASS simplified standalone desktop: visible objectives/controls, lesson/peek/progress/diagnostics/next, advanced settings, eyes/vars/debug and shortcuts")
    phone=browser.new_context(viewport={"width":390,"height":844},device_scale_factor=1,is_mobile=True,has_touch=True).new_page()
    phone.goto(arena.base+"/training")
    select(phone,details["first"])
    snap(phone,folder,"after-mobile-code.png")
    dlg=open_lesson(phone)
    close_lesson(phone,dlg)
    phone.get_by_role("navigation",name="Навигация по рабочему месту").get_by_role("button",name="Арена",exact=True).click()
    assert_no_overflow(phone)
    snap(phone,folder,"after-mobile-arena.png")
    check(not phone.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"mobile settings expanded automatically")
    t=settings_open(phone)
    phone.get_by_role("checkbox",name="Координаты",exact=True).check()
    t.click()
    switch(phone,"Глазами змейки")
    assert_no_overflow(phone)
    snap(phone,folder,"after-mobile-eyes.png")
    print("PASS mobile: code/arena navigation, modal, settings and vision")
    # Shared component still exposes ordinary competition/demo controls; no standalone progress.
    demo=browser.new_context(viewport={"width":1366,"height":768}).new_page()
    demo.goto(arena.base+"/demo")
    demo.locator("canvas").first.wait_for()
    assert_no_overflow(demo)
    check(demo.locator(".training-progress").count()==0,"standalone progress leaked into demo")
    check(demo.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"existing demo settings unexpectedly hidden")
    admin,event=setup_contest(arena); eid=event["id"]; action=controller(admin,event)
    participant=browser.new_context(viewport={"width":1366,"height":768}).new_page()
    action("open")
    participant.goto(arena.base+"/join")
    participant.get_by_label("Код соревнования").fill(event["code"])
    participant.get_by_label("Имя или псевдоним").fill("QA layout")
    participant.get_by_role("button",name="Войти в соревнование").click()
    peer=Session(arena.base)
    peer.call("POST","/api/contest/join",{"name":"QA второй","code":event["code"]})
    action("start")
    participant.locator(".cm-content").first.wait_for()
    assert_no_overflow(participant)
    check(participant.get_by_role("button",name="Сдать решение").is_visible(),"competition submit control lost")
    check(participant.locator(".training-progress").count()==0,"standalone progress leaked into competition")
    check(participant.get_by_role("checkbox",name="Сетка",exact=True).is_visible(),"competition settings unexpectedly hidden")
    set_code(participant,"вперед")
    check(step(participant,"game")["board"]["tick"]==1,"participant private practice broken")
    print("PASS demo/participant UI regressions")

def all_content(arena,browser,folder,details,api):
    page=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1).new_page()
    page.goto(arena.base+"/training")
    for id in IDS:
        detail=details[id]
        select(page,detail)
        task=TASKS[id]
        check(detail["max_steps"]==task["maxSteps"],f"task maxSteps differs from actual level {id}")
        main_controls(page,detail)
        check(" ".join(page.locator(".training-goal").inner_text().split())=="Задача: "+task["goal"],"goal label/text not authored or readable")
        check(" ".join(page.locator(".training-rule").inner_text().split())=="Условие: "+task["rules"],"rule label/text not authored or readable")
        if "7×7" in task["rules"]: check(detail["vision_size"]==7,"incorrect vision described")
        study(page,api,detail,"")
        from qa_lessons import run_lesson
        state=run_lesson(api,detail,detail["solution"])
        if task["objective"]=="reach":
            check(state["board"]["snakes"][0]["segments"][0]==detail["goal"],"reach target description inconsistent")
        elif task["objective"]=="food":
            check(state["board"]["snakes"][0]["food_eaten"]>=task["target"],"food target description inconsistent")
        elif task["objective"]=="steps":
            check(state["board"]["tick"]==task["maxSteps"] and state["board"]["snakes"][0]["alive"],"survival target description inconsistent")
        elif task["objective"]=="win":
            check(state["board"]["winner"]==state["board"]["snakes"][0]["id"],"lab win criterion inconsistent")
        print("PASS complete task text/criterion and mini-lesson",id)
    print("PASS all 11 updated descriptions, examples and 22 questions on simplified UI")

def main(args):
    from playwright.sync_api import sync_playwright
    args.screenshots.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="qa-training-layout-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start();api=Session(arena.base)
            details={id:api.call("GET",f"/api/training/levels/{id}") for id in IDS}
            if not args.before:
                for index,id in enumerate(details): details[id]["display_title"]=("Практикум" if id=="lab" else f"{index+1:02d}")+" · "+TASKS[id]["title"]
            with sync_playwright() as pw:
                launch={"headless":True}
                if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
                browser=pw.chromium.launch(**launch)
                try:
                    if args.before:baseline(arena,browser,args.screenshots,details)
                    else:
                        after(arena,browser,args.screenshots,details,api)
                        all_content(arena,browser,args.screenshots,details,api)
                finally:browser.close()
        finally:arena.stop();arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before",action="store_true")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    p.add_argument("--screenshots",type=Path,default=Path(tempfile.gettempdir())/"arena-training-layout")
    main(p.parse_args())
