"""Local acceptance for refreshed individual lessons, syntax-only checking and textbook.
Requires newly built arena-server and production UI plus optional Python Playwright.
Uses a disposable DB, no production requests.
"""
import argparse
from pathlib import Path
import re
import tempfile
import time
from qa_v2_e2e import ROOT,Arena,Session,check
from qa_v3_ui import set_code,step

BASE="/api/training"

def source_for(api,level):
    detail=api.call("GET",BASE+"/levels/"+level["id"])
    solution=detail.get("solution")
    check(isinstance(solution,str) and solution.strip(),f"missing hidden working solution: {level['id']}")
    return detail,solution

def run_lesson(api,level,source,expect_success=True):
    path=BASE+"/levels/"+level["id"]
    answer=api.call("POST",path+"/check",{"source":source})
    check(answer.get("valid") is True,f"valid DSL rejected: {level['id']} {answer}")
    state=api.call("POST",path+"/sessions",{"source":source},201)
    check(state["board"]["tick"]==0 and state["decision"] is None,"check/create started execution")
    session=BASE+"/sessions/"+state["id"]
    try:
        for tick in range(1,level["max_steps"]+1):
            state=api.call("POST",session+"/step")
            check(state["diagnostic"] is None,f"runtime error on {level['id']}: {state['diagnostic']}")
            check(state["board"]["tick"]==tick,"unexpected tick progression")
            if state["finished"]: break
            time.sleep(.025)
        check(state["finished"],f"lesson {level['id']} never finishes")
        check(state["success"]==expect_success,f"incorrect outcome for {level['id']}: {state['success']} collision={state['collision']}")
        if expect_success: check(state["collision"] is None,"advertised solution collides")
        print("PASS real lesson",level["id"],state["board"]["tick"],"ticks", "success" if expect_success else "intentional failure")
        return state
    finally:
        api.call("DELETE",session,expected=204)

def assert_error(api,level,code,expect):
    body=api.call("POST",BASE+"/levels/"+level+"/check",{"source":code},422)
    d=body["diagnostic"]
    check(d["line"]>=1 and d["column"]>=1,"missing line and column")
    check(d["message"]==expect,f"unexpected diagnostic: {d['message']}")
    return d

def run_api(arena):
    api=Session(arena.base)
    levels=api.call("GET",BASE+"/levels")
    check([l["id"] for l in levels]==["first","road-to-goal","lower-detour","route","repeat-route","two-turns","food","maze","food-hunt","three-berries"],"missing/reordered training levels")
    check("lab" not in {l["id"] for l in levels},"competitive laboratory in solo catalog")
    details=[]
    fingerprints=set()
    for level in levels:
        check(level.get("starter","")=="","catalog exposes ready code")
        check("solution" not in level,"answers exposed in level list")
        detail,solution=source_for(api,level)
        check(detail.get("starter","")=="","detail seeds editor with solution")
        check(len(detail["board"]["snakes"])==1,"individual level has multiple snakes")
        board=detail["board"]
        fingerprint=str((board["width"],board["height"],board["snakes"][0]["segments"],board["snakes"][0]["direction"],board["obstacles"],board["food"],detail["goal"],detail["max_steps"],detail["criterion"]))
        check(fingerprint not in fingerprints,"duplicate training map")
        fingerprints.add(fingerprint)
        run_lesson(api,detail,solution)
        details.append((detail,solution))
    lab=api.call("GET",BASE+"/levels/lab")
    check(len(lab["board"]["snakes"])>=3,"laboratory lost practice opponents")
    check(lab.get("solution"),"laboratory example missing")
    run_lesson(api,lab,lab["solution"])
    # Syntax check must never give a strategy, say that a valid source will
    # solve the exercise, or run the algorithm before the actual game.
    assert_error(api,levels[-1]["id"],"вправо","Неизвестная команда «вправо».")
    assert_error(api,levels[-1]["id"],"а = еда = еда","Сравнение массивов целиком не поддерживается.")
    valid=api.call("POST",BASE+"/levels/"+levels[0]["id"]+"/check",{"source":"налево"})
    check(valid.get("valid") is True and "solution" not in valid and "hint" not in valid,"valid check leaks strategy/outcome")
    run_lesson(api,details[0][0],"налево",expect_success=False)
    print("PASS syntax-only diagnostic messages; valid syntax intentionally fails the first objective")
    return details

def editor_value(page):
    return page.locator(".cm-content").first.inner_text().strip()

def open_link(page,locator):
    if locator.get_attribute("target")=="_blank":
        with page.expect_popup() as popup: locator.click()
        return popup.value
    locator.click()
    return page

def view_width(page):
    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"horizontal overflow")

def browser_training(arena,page,details):
    page.goto(arena.base+"/")
    page=open_link(page,page.locator('a[href="/training"]').first)
    chooser=page.get_by_label("Уровень")
    for detail,solution in details:
        chooser.select_option(detail["id"])
        page.get_by_role("heading",name=detail["title"],exact=True).wait_for()
        check(editor_value(page)=="",f"{detail['id']} starts with ready source")
        peek=page.locator("details.training-solution")
        peek.locator("summary").click()
        shown=peek.locator("pre code").inner_text().strip()
        check(shown==solution.strip(),f"peek differs from actual solution: {detail['id']}")
        check(editor_value(page)=="","peek inserted solution into editor")
        peek.locator("summary").click()
    chooser.select_option(details[-1][0]["id"])
    page.get_by_role("heading",name=details[-1][0]["title"],exact=True).wait_for()
    set_code(page,"вправо")
    with page.expect_response(lambda r:r.url.endswith("/check") and r.request.method=="POST") as result:
        page.get_by_role("button",name="Проверить",exact=True).click()
    check(result.value.status==422,"browser syntax check did not flag unknown command")
    page.get_by_text("Неизвестная команда «вправо».",exact=False).first.wait_for()
    set_code(page,"а = еда = еда")
    with page.expect_response(lambda r:r.url.endswith("/check") and r.request.method=="POST") as result:
        page.get_by_role("button",name="Проверить",exact=True).click()
    check(result.value.status==422,"array equality not rejected")
    page.get_by_text("Сравнение массивов целиком не поддерживается.",exact=False).first.wait_for()
    chooser.select_option(details[0][0]["id"])
    detail,solution=details[0]
    page.get_by_role("heading",name=detail["title"],exact=True).wait_for()
    set_code(page,"налево")
    with page.expect_response(lambda r:r.url.endswith("/check") and r.request.method=="POST") as result:
        page.get_by_role("button",name="Проверить",exact=True).click()
    check(result.value.status==200,"valid but non-solving source rejected by browser")
    page.get_by_text("Синтаксических ошибок не найдено.",exact=True).wait_for()
    check(page.get_by_text("Задание выполнено!",exact=True).count()==0,"syntax check falsely completed lesson")
    set_code(page,solution)
    for _ in range(detail["max_steps"]):
        view=step(page,"game")
        if view["finished"]: break
    check(view["success"],"browser demonstration solution failed")
    page.get_by_text("Задание выполнено!",exact=True).first.wait_for()
    view_width(page)
    print("PASS browser all lessons blank/peek separate, syntax check exact errors, one genuine solved lesson")

def browser_book(arena,context,phone=False):
    page=context.new_page()
    page.goto(arena.base+"/")
    # Follow the public entry link: do not infer direct route support from a component.
    page=open_link(page,page.get_by_role("link",name=re.compile("учебник",re.I)).first)
    check("/" != page.url.removeprefix(arena.base),"textbook link didn't leave homepage")
    page.get_by_role("heading",name=re.compile("Научи змейку",re.I)).first.wait_for()
    view_width(page)
    chapters=("start","coordinates","conditions","variables","arrays","loops","strategy","debug","reference")
    check(page.locator("section.book-chapter").count()==len(chapters),"tutorial must contain all nine chapters")
    for chapter in chapters:
        target=page.locator("#"+chapter)
        check(target.count()==1 and target.locator("h2").count()==1,f"missing chapter {chapter}")
        link=page.locator(f'a[href="#{chapter}"]').first
        link.click()
        check(page.url.endswith("#"+chapter),f"broken anchor navigation: {chapter}")
        view_width(page)
    figures=page.locator("figure.book-code[data-source]")
    check(figures.count()==8,"expected all eight runnable examples")
    if not phone:
        api=Session(arena.base)
        for figure in figures.all():
            source=figure.get_attribute("data-source")
            answer=api.call("POST",BASE+"/levels/lab/check",{"source":source})
            check(answer.get("valid") is True,"textbook snippet does not compile")
            state=api.call("POST",BASE+"/levels/lab/sessions",{"source":source},201)
            path=BASE+"/sessions/"+state["id"]
            try:
                view=api.call("POST",path+"/step")
                check(view["diagnostic"] is None,"textbook example failed at runtime")
            finally: api.call("DELETE",path,expected=204)
        source=figures.first.get_attribute("data-source")
        context.grant_permissions(["clipboard-read","clipboard-write"],origin=arena.base)
        figures.first.get_by_role("button",name=re.compile("Копировать:")).click()
        check(page.evaluate("navigator.clipboard.readText()")==source,"copied snippet lost characters")
        print("PASS eight textbook examples compile and execute a real tick; clipboard exact")
    page.locator('a[href="#strategy"]').first.click()
    print("PASS textbook", "mobile" if phone else "desktop", "nine chapters / all anchors")
    return page

def browser(arena,details,args):
    from playwright.sync_api import sync_playwright
    args.screenshots.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        launch={"headless":True}
        if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
        browser=pw.chromium.launch(**launch)
        try:
            ctx=browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1)
            page=ctx.new_page()
            browser_training(arena,page,details)
            page.screenshot(path=str(args.screenshots/"training-result.png"),animations="disabled")
            tutorial=open_link(page,page.get_by_role("link",name="Учебник",exact=True).first)
            tutorial.get_by_role("heading",name=re.compile("Научи змейку",re.I)).first.wait_for()
            check("/textbook" in tutorial.url,"training textbook link not working")
            book=browser_book(arena,ctx)
            book.screenshot(path=str(args.screenshots/"textbook-desktop.png"),animations="disabled")
            book.evaluate("window.scrollTo(0,0)")
            book.wait_for_timeout(200)
            book.screenshot(path=str(args.screenshots/"textbook-overview.png"),animations="disabled")
            demo=ctx.new_page()
            demo.goto(arena.base+"/demo")
            listed=open_link(demo,demo.get_by_role("link",name="Учебник",exact=True).first)
            listed.get_by_role("heading",name=re.compile("Научи змейку",re.I)).first.wait_for()
            check("/textbook" in listed.url,"demo textbook navigation failed")
            phone=browser.new_context(viewport={"width":390,"height":844},device_scale_factor=1,is_mobile=True,has_touch=True)
            small=browser_book(arena,phone,True)
            small.screenshot(path=str(args.screenshots/"textbook-mobile.png"),animations="disabled")
            print("PASS browser textbook and training screens",args.screenshots)
        finally: browser.close()

def main(args):
    with tempfile.TemporaryDirectory(prefix="qa-lessons-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            details=run_api(arena)
            if not args.api_only: browser(arena,details,args)
        finally: arena.stop(); arena.log.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--api-only",action="store_true")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    p.add_argument("--screenshots",type=Path,default=Path(tempfile.gettempdir())/f"arena-lessons-{time.strftime('%Y%m%d-%H%M%S')}")
    main(p.parse_args())
