"""Verify the current/previous view selector against actual interpreter and board states."""
import argparse
from pathlib import Path
import tempfile
from qa_v2_e2e import ROOT,Arena,check
from qa_v3_ui import assert_matrix,set_code,switch,step
from qa_demo import resp

def selected(page,title):
    return page.get_by_role("button",name=title,exact=True)
def snapshots(page,state,dead=False):
    live=selected(page,"Текущий снимок")
    past=selected(page,"Снимок перед ходом")
    live.click()
    check(live.get_attribute("aria-pressed")=="true","current selector not active")
    if dead:
        page.get_by_text("Змейка погибла. Текущего обзора нет.",exact=False).wait_for()
        check(page.get_by_role("table",name="Клетки в относительных координатах").count()==0,"dead snake still shows current matrix")
    else:
        page.get_by_text("Текущий снимок после "+str(state["board"]["tick"])+" ходов",exact=False).wait_for()
        assert_matrix(page,state["observation"])
    if state.get("decision"):
        past.click()
        check(past.get_attribute("aria-pressed")=="true","past selector not active")
        page.get_by_text("Снимок перед игровым ходом "+str(state["decision"]["observation"]["tick"]+1),exact=False).wait_for()
        assert_matrix(page,state["decision"]["observation"])
        live.click()
        if not dead: assert_matrix(page,state["observation"])

def user_training(page,base):
    page.goto(base+"/training")
    page.get_by_label("Уровень").select_option("lab")
    set_code(page,"метка = 1\nвперед")
    switch(page,"Глазами змейки")
    page.get_by_text("Текущий снимок после 0 ходов",exact=False).wait_for()
    check(selected(page,"Снимок перед ходом").is_disabled(),"past enabled before any instruction")
    partial=step(page,"code")
    check(partial["board"]["tick"]==0 and not partial["decision"]["complete"],"partial code-step advanced")
    snapshots(page,partial)
    result=step(page,"game")
    check(result["board"]["tick"]==1,"full step should be one tick")
    snapshots(page,result)
    for _ in range(5):
        if result["finished"]: break
        result=step(page,"game")
    check(not result["board"]["snakes"][0]["alive"],"test snake must collide with obstacle")
    snapshots(page,result,dead=True)
    print("PASS training current/past/partial/dead views")

def user_demo(page,base):
    page.goto(base+"/demo")
    page.locator("canvas").first.wait_for()
    for label,value in {"Ширина":8,"Высота":8,"Яблоки":0,"Змейки":1,"Обзор":5}.items():
        page.get_by_label(label,exact=True).fill(str(value))
    resp(page,"POST","/api/demo/sessions",lambda:page.get_by_role("button",name="Создать / обновить арену",exact=True).click())
    set_code(page,"метка = 1\nвперед")
    state=resp(page,"PUT","/programs/1",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
    switch(page,"Глазами змейки")
    snapshots(page,state)
    check(selected(page,"Снимок перед ходом").is_disabled(),"past enabled on new demo")
    code=lambda:resp(page,"POST","/code-step",lambda:page.get_by_role("button",name="Шаг кода",exact=True).click())
    full=lambda:resp(page,"POST","/step",lambda:page.get_by_role("button",name="Шаг игры",exact=True).click())
    partial=code()
    check(partial["board"]==state["board"],"demo partial advanced board")
    snapshots(page,partial)
    result=full()
    check(result["board"]["tick"]==1,"demo full step not one tick")
    snapshots(page,result)
    for _ in range(9):
        if result["finished"]: break
        result=full()
    check(not result["board"]["snakes"][0]["alive"],"demo snake not dead")
    snapshots(page,result,dead=True)
    print("PASS demo current/past/partial/dead views")

def main(args):
    from playwright.sync_api import sync_playwright
    with tempfile.TemporaryDirectory(prefix="qa-vision-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            with sync_playwright() as pw:
                launch={"headless":True}
                if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
                browser=pw.chromium.launch(**launch)
                try:
                    for case in (user_training,user_demo):
                        page=browser.new_context(viewport={"width":1366,"height":768}).new_page()
                        case(page,arena.base)
                finally: browser.close()
        finally: arena.stop(); arena.log.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    main(p.parse_args())
