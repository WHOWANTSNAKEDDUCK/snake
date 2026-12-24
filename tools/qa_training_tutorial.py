"""Local end-to-end mini-lessons: real browser, real DSL, no production or old checkout."""
import argparse
import json
import re
from pathlib import Path
import tempfile
from qa_v2_e2e import ROOT,Arena,Session,check
from qa_v3_ui import set_code,step
from qa_round_edit import setup as setup_contest,controller

BASE="/api/training"
KEY="arena-training-progress:v1"
IDS=["first","road-to-goal","lower-detour","route","repeat-route","two-turns","food","maze","food-hunt","three-berries","lab"]
TUTORIALS=json.loads(re.search(r"export const trainingLessons:[^=]+=\s*(\{.*\})\s*;\s*$",(ROOT/"web/src/trainingLessons.ts").read_text(encoding="utf-8-sig"),re.S).group(1))

def get_levels(base):
    api=Session(base)
    summaries=api.call("GET",BASE+"/levels")
    check([l["id"] for l in summaries]==IDS[:-1],"public lesson order changed")
    details={k:api.call("GET",BASE+"/levels/"+k) for k in IDS}
    check(all(d.get("solution") and not d.get("starter") for d in details.values()),"lesson missing hidden answer/blank editor")
    return api,details

def code(page):
    return "\n".join(page.locator(".cm-content .cm-line").all_text_contents()).strip()

def progress(page):
    return page.evaluate("(key)=>JSON.parse(localStorage.getItem(key)||'{}')",KEY)

def check_width(page):
    check(page.evaluate("document.documentElement.scrollWidth<=innerWidth+1"),"training/tutorial horizontal overflow")

def choose(page,detail):
    page.get_by_label("Уровень").select_option(detail["id"])
    page.get_by_role("heading",name=detail["title"],exact=True).wait_for()
    page.locator(".cm-content").first.wait_for()

def open_lesson(page):
    page.get_by_role("button",name="Открыть мини-урок",exact=True).click()
    dialog=page.get_by_role("dialog")
    dialog.wait_for(state="visible")
    check(dialog.locator(".lesson-theory li").count()>=2,"mini-lesson missing lesson steps")
    check(dialog.locator("pre.lesson-example-code[data-source]").count()==1,"missing labelled theory example")
    return dialog

def close_lesson(page,dialog,by_footer=True):
    if by_footer:
        dialog.get_by_role("button",name="К практике",exact=True).click()
    else:
        dialog.get_by_role("button",name="Закрыть урок",exact=True).click()
    dialog.wait_for(state="hidden")

def quiz(page,dialog,lesson):
    questions=dialog.locator("[data-question]")
    content=TUTORIALS[lesson]["checks"]
    check(questions.count()==len(content)==2,f"quiz count wrong: {lesson}")
    n=questions.count()
    corrects=[]
    # Enumerate every offered answer to prove each question gives feedback and
    # only one answer is marked correct. Re-select the correct one to finish.
    for j in range(n):
        q=questions.nth(j)
        buttons=q.get_by_role("button")
        spec=content[j]
        check(buttons.all_text_contents()==spec["options"],"rendered choices differ from authored lesson")
        check(spec["question"] in q.inner_text(),"question copy changed")
        correct=[]
        wrong=[]
        correct_index=spec["correct"]
        for i in [*range(correct_index),*range(correct_index+1,buttons.count()),correct_index]:
            buttons.nth(i).click()
            feedback=q.locator(".lesson-feedback")
            feedback.wait_for()
            actual=feedback.inner_text()
            if "Верно!" in actual: correct.append(i)
            elif "Не совсем." in actual: wrong.append(i)
            else: raise AssertionError(f"unrecognizable feedback {actual}")
            check(spec["explanations"][i] in actual,"wrong or missing answer explanation")
            if i!=correct_index:
                check(lesson not in progress(page).get("quizzes",[]),"incorrect option unlocked quiz progress")
        check(correct==[correct_index] and len(wrong)==buttons.count()-1,f"not exactly one correct answer {lesson} question {j+1}")
        corrects.append(correct[0])
        buttons.nth(correct[0]).click()
    dialog.get_by_text("Квиз пройден.",exact=False).wait_for()
    check(lesson in progress(page).get("quizzes",[]),"quiz completion not persisted")
    print("PASS mini-quiz",lesson,n,"questions, correct indices",corrects)

def study(page,api,detail,expected_code,screens=None):
    before=code(page)
    check(before==expected_code,f"unexpected starting draft {detail['id']}: {before!r}")
    # Closing before any answer is always allowed.
    dialog=open_lesson(page)
    check(dialog.get_by_role("button",name="К практике",exact=True).is_enabled(),"quiz gates practice")
    close_lesson(page,dialog,False)
    check(code(page)==before,"opening/closing changed draft")
    if detail["id"]=="road-to-goal":
        dialog=open_lesson(page)
        page.keyboard.press("Escape")
        dialog.wait_for(state="hidden")
        check(code(page)==before,"Escape from tutorial altered draft")
    dialog=open_lesson(page)
    example=dialog.locator("pre.lesson-example-code").get_attribute("data-source")
    check(example and example==TUTORIALS[detail["id"]]["example"]["source"],"displayed example differs from authored source")
    check(api.call("POST",BASE+"/levels/"+detail["id"]+"/check",{"source":example})["valid"],"lesson example not valid for this level")
    # Compiles and actually executes one tick on the lesson's own engine.
    trial=api.call("POST",BASE+"/levels/"+detail["id"]+"/sessions",{"source":example},201)
    path=BASE+"/sessions/"+trial["id"]
    try:
        view=api.call("POST",path+"/step")
        check(view["diagnostic"] is None,"example triggers runtime error")
    finally:api.call("DELETE",path,expected=204)
    quiz(page,dialog,detail["id"])
    if screens and detail["id"] in ("first","maze","lab"):
        dialog.locator(".lesson-tutorial-content").evaluate("(e)=>e.scrollTop=0")
        page.screenshot(path=str(screens/f"mini-{detail['id']}.png"),animations="disabled")
    close_lesson(page,dialog)
    check(code(page)==before,"theory/example/quiz modified editor")
    check_width(page)
    bounds=page.get_by_role("button",name="Шаг игры",exact=True).bounding_box()
    check(bounds and bounds["y"]+bounds["height"]<=769,"main desktop controls pushed off-screen")
    print("PASS theory/real example/exit",detail["id"])

def solve(page,detail):
    set_code(page,detail["solution"])
    for _ in range(detail["max_steps"]):
        view=step(page,"game")
        check(view["diagnostic"] is None,"reference solution runtime diagnostic")
        if view["finished"]:break
    check(view["finished"] and view["success"],f"real lesson not solved: {detail['id']}")
    page.wait_for_function("([key,id])=>JSON.parse(localStorage.getItem(key)||'{}').practices?.includes(id)",arg=[KEY,detail["id"]])
    print("PASS practice progress",detail["id"],view["board"]["tick"],"ticks")

def desktop(arena,page,api,details,screens):
    page.goto(arena.base+"/")
    page.locator('a[href="/training"]').first.click()
    choose(page,details["road-to-goal"])
    set_code(page,"налево")
    # Preserve a draft in the next exercise, independent from training walkthrough.
    page.wait_for_function("localStorage.getItem('arena-draft:v2:road-to-goal')==='налево'")
    choose(page,details["first"])
    check(code(page)=="","new lesson loads ready answer instead of blank editor")
    # Successful practice does not require opening theory or passing quiz.
    solve(page,details["first"])
    check("first" not in progress(page).get("quizzes",[]),"practice incorrectly marks quiz complete")
    page.get_by_role("button",name="Следующее задание",exact=True).click()
    choose(page,details["road-to-goal"])
    check(code(page)=="налево","next-task navigation erased existing draft")
    # First quiz with a draft generated by successful practice; subsequent ones blank unless saved.
    for id in IDS:
        choose(page,details[id])
        draft=details["first"]["solution"].strip() if id=="first" else "налево" if id=="road-to-goal" else ""
        study(page,api,details[id],draft,screens)
        if id!="first": solve(page,details[id])
    state=progress(page)
    check(set(state.get("quizzes",[]))==set(IDS),"not all theory quizzes persisted")
    check(set(state.get("practices",[]))==set(IDS),"not all practices persisted")
    panel=page.locator(".training-progress")
    check("Практика 10 / 10" in panel.inner_text() and "Квизы 10 / 10" in panel.inner_text() and "Лаборатория: пройдена" in panel.inner_text(),"progress counter incorrect")
    page.reload()
    panel.wait_for()
    check(progress(page)==state,"reload lost progress")
    choose(page,details["road-to-goal"])
    check(code(page)==details["road-to-goal"]["solution"].strip(),"reload lost draft")
    dialog=open_lesson(page)
    dialog.get_by_text("Квиз уже пройден",exact=True).wait_for()
    close_lesson(page,dialog)
    check(progress(page)==state,"reopening a passed quiz reset progress")
    page.screenshot(path=str(screens/"training-complete.png"),animations="disabled")
    print("PASS desktop all 10+lab practical completions and quizzes, no gate, next draft retained and persistent reload")

def mobile(arena,page,api,details,screens):
    page.goto(arena.base+"/training")
    choose(page,details["first"])
    dialog=open_lesson(page)
    rect=dialog.bounding_box()
    check(rect and rect["x"]>=0 and rect["y"]>=0 and rect["x"]+rect["width"]<=391 and rect["y"]+rect["height"]<=845,"mobile lesson modal escapes viewport")
    check_width(page)
    quiz(page,dialog,"first")
    dialog.locator(".lesson-tutorial-content").evaluate("(e)=>e.scrollTop=0")
    page.screenshot(path=str(screens/"mini-mobile.png"),animations="disabled")
    close_lesson(page,dialog)
    check(code(page)=="","mobile lesson inserted answer")
    page.reload()
    check("first" in progress(page).get("quizzes",[]),"mobile progress lost on reload")
    print("PASS mobile modal and quiz")

def isolation(arena,browser):
    demo=browser.new_context().new_page()
    demo.goto(arena.base+"/demo")
    demo.locator("canvas").first.wait_for()
    check(demo.get_by_role("button",name="Открыть мини-урок").count()==0 and demo.locator(".training-progress").count()==0,"training tutorial leaked into demo")
    admin,event=setup_contest(arena); eid=event["id"]; action=controller(admin,event)
    api=Session(arena.base); action("open")
    # A real participant joins through the UI; another joins over HTTP to make lobby valid.
    player=browser.new_context().new_page()
    player.goto(arena.base+"/join")
    player.get_by_label("Код соревнования").fill(event["code"])
    player.get_by_label("Имя или псевдоним").fill("QA учебник, участник")
    player.get_by_role("button",name="Войти в соревнование").click()
    player.wait_for_url(f"**/join/{eid}")
    api.call("POST","/api/contest/join",{"name":"QA второй","code":event["code"]})
    action("start")
    player.locator(".cm-content").first.wait_for()
    check(player.get_by_role("button",name="Открыть мини-урок").count()==0 and player.locator(".training-progress").count()==0,"tutorial leaked into official participant")
    check("practices" not in progress(player) and "quizzes" not in progress(player),"participant mutated training progress")
    print("PASS isolation: demo and official participant have no tutorial/progress")

def main(args):
    from playwright.sync_api import sync_playwright
    args.screenshots.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="qa-mini-lessons-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            api,details=get_levels(arena.base)
            with sync_playwright() as pw:
                launch={"headless":True}
                if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
                browser=pw.chromium.launch(**launch)
                try:
                    desktop(arena,browser.new_context(viewport={"width":1366,"height":768},device_scale_factor=1).new_page(),api,details,args.screenshots)
                    mobile(arena,browser.new_context(viewport={"width":390,"height":844},is_mobile=True,has_touch=True).new_page(),api,details,args.screenshots)
                    isolation(arena,browser)
                finally:browser.close()
        finally:arena.stop();arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    p.add_argument("--screenshots",type=Path,default=Path(tempfile.gettempdir())/"arena-mini-lessons-qa")
    main(p.parse_args())
