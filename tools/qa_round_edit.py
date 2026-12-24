"""Independent local acceptance: re-edit algorithms before every competition round.
Uses the actual HTTP service and isolated Edge profiles, fresh temporary SQLite only.
"""
import argparse
from pathlib import Path
import tempfile
import time
from qa_v2_e2e import ROOT,Arena,Session,check,wait,legacy_fixture
from qa_v3_ui import set_code,step

NAMES=("QA Alice","QA Bob")
ORIG=("а = 1\nвперед","б = 2\nвперед")
NEW="а = 9\nнаправо"
DURATIONS=(180,120,90)
VISIONS=(3,5,11)
EXPECTED=((ORIG[0],ORIG[1]),(NEW,ORIG[1]),(NEW,ORIG[1]))

def setup(arena):
    admin=Session(arena.base)
    admin.call("POST","/api/admin/login",{"password":arena.secret})
    template=next(l for l in admin.call("GET","/api/admin/templates")
                  if (l.get("competition") or {}).get("mode")=="survival" and l["players"]==2)
    point=lambda x,y:dict(x=x,y=y)
    rounds=[]
    for i,(seconds,vision) in enumerate(zip(DURATIONS,VISIONS)):
        level=dict(template,title=f"QA round {i+1}",description=f"Подготовка {i+1}",
                   players=2,width=20,height=12,length=3,vision_size=vision,max_steps=6,ticks_per_second=2,
                   starter="",difficulty="advanced",loops=True,conditions=True,logic=True,
                   starts=[dict(cell=point(2,2),direction="right"),dict(cell=point(2,8),direction="right")],
                   food=[],obstacles=[],objective={"kind":"score"},
                   competition=dict(mode="survival",length_advantage=False,food_initial=0,food_minimum=0,food_maximum=0,
                                    food_period=0,energy=None,respawn_delay=None,food_goal=None))
        saved=admin.call("POST","/api/admin/levels",level,201)
        rounds.append({"level_id":saved["id"],"writing_seconds":seconds})
    event=admin.call("POST","/api/admin/competitions",{"title":"QA round-specific strategies","description":"Три независимых подготовки",
                    "ready":True,"players":2,"rounds":rounds},201)
    return admin,event

def controller(admin,event):
    path=f"/api/admin/live/{event['id']}"
    return lambda action,**data:admin.call("POST",path,dict(action=action,**data),204)

def assert_writing(view,i):
    e=view["event"]
    check(e["ordinal"]==i and e["phase"]=="writing",f"round {i+1} skipped preparation: {e}")
    remaining=e["deadline_ms"]-view["server_ms"]
    check(abs(remaining-DURATIONS[i]*1000)<8000,f"round {i+1} timer reused or wrong: {remaining}")
    check(e["round_count"]==3,"round count changed")

def save(student,path,ordinal,revision,source,submit=True,expected=200):
    return student.call("PUT",path+"/draft",{"ordinal":ordinal,"revision":revision,"source":source,"submit":submit},expected)

def practice(student,path,ordinal,old=None):
    if old:
        # The previous sandbox belongs to a frozen round and must be unusable now.
        student.call("POST",old+"/step",expected=409)
    work=student.call("GET",path+"/work")
    check(work["vision_size"]==VISIONS[ordinal],"wrong level in preparation")
    state=student.call("POST",path+"/practice/sessions",{"ordinal":ordinal,"source":"вперед"},201)
    check(state["board"]["tick"]==0 and state["observation"]["size"]==VISIONS[ordinal],"private practice didn't reset to new map")
    private="/api/contest/practice/sessions/"+state["id"]
    after=student.call("POST",private+"/step")
    check(after["board"]["tick"]==1,"private practice not working")
    return private

def run_api(arena,admin,event):
    eid=event["id"]; path=f"/api/contest/{eid}"
    action=controller(admin,event)
    students=[Session(arena.base),Session(arena.base)]
    action("open")
    for session,name in zip(students,NAMES):
        check(session.call("POST","/api/contest/join",{"name":name,"code":event["code"]})["id"]==eid,"join failed")
    action("start")
    previous_practice=None
    captured=[]
    for i in range(3):
        work=[student.call("GET",path+"/state") for student in students]
        for j,s in enumerate(work):
            assert_writing(s,i)
            if i:
                check(s["draft"]["source"]==EXPECTED[i-1][j] and s["draft"]["ready"],"previous accepted not prefilled")
        if i==1:
            action("pause",ordinal=i)
            paused=students[0].call("GET",path+"/state")
            check(paused["event"]["paused_ms"]>100000 and paused["event"]["deadline_ms"] is None,"new round pause invalid")
            action("resume",ordinal=i)
            assert_writing(students[0].call("GET",path+"/state"),i)
        previous_practice=practice(students[0],path,i,previous_practice)
        if i==0:
            for j,student in enumerate(students):
                result=save(student,path,i,work[j]["draft"]["revision"],ORIG[j])
                check(result["ready"],"first submission not ready")
        elif i==1:
            # One student resubmits; one sends an invalid trial and then only an autosave.
            save(students[0],path,0,work[0]["draft"]["revision"],"вперед",expected=409)
            accepted=save(students[0],path,i,work[0]["draft"]["revision"],NEW)
            check(accepted["ready"],"round-specific new code not accepted")
            bad=save(students[1],path,i,work[1]["draft"]["revision"],"если")
            check(bad.get("error"),"invalid submission returned no diagnostic")
            save(students[1],path,i,bad["revision"],"налево",submit=False)
            check(students[0].call("GET",path+"/state")["draft"]["source"]==NEW,"reconnect lost accepted code")
        else:
            # Again modify draft but never submit valid replacement; old accepted is fallback.
            bad=save(students[0],path,i,work[0]["draft"]["revision"],"если")
            check(bad.get("error"),"invalid round3 submission not flagged")
        action("stop",ordinal=i)
        save(students[0],path,i,0,"налево",expected=409)
        students[0].call("POST",previous_practice+"/code-step",expected=409)
        observed=set()
        def finished():
            view=admin.call("GET",path+"/display")
            board=view.get("arena")
            if board and view["event"]["phase"]=="match" and board["tick"]==1:
                for snake in board["snakes"]:
                    expected="down" if snake["name"]==NAMES[0] and i else "right"
                    check(snake["direction"]==expected,f"round {i+1} used wrong code {snake}")
                    observed.add(snake["name"])
            return view if view["event"]["phase"]=="results" and view["event"]["ordinal"]==i else None
        result=wait(finished,"round results")
        check(observed==set(NAMES),"failed to observe actual relative movement after freeze")
        check(len(result["results"])==2 and all(not row["algorithm_error"] for row in result["results"]),
              "fallback failed and disqualified participant")
        captured.append(result["results"])
        action("next",ordinal=i)
        print(f"PASS API round {i+1}: writing timer, actual move, immutable results, practice")
    return eid,captured

def verify_history(admin,eid,captured=None):
    history=f"/api/admin/history/{eid}"
    data=admin.call("GET",history)
    check(len(data["rounds"])==3,"missing results")
    for i,r in enumerate(data["rounds"]):
        check(len(r["results"])==2 and len(r["programs"])==2,"history missing participant")
        if captured is not None: check(r["results"]==captured[i],"historical results altered by later source changes")
        for p in r["programs"]:
            saved=admin.call("GET",f"{history}/rounds/{i}/source/{p['id']}")
            check(saved["source"]==EXPECTED[i][NAMES.index(p["name"])],f"frozen round {i+1} source replaced or incorrect fallback")
    for total in data["totals"]:
        expected=sum(next(r["tournament_points"] for r in rnd["results"] if r["name"]==total["name"]) for rnd in data["rounds"])
        check(total["points"]==expected,"incorrect multi-round aggregate")
    return data

def editor(page):
    return page.locator(".cm-content").first.inner_text().strip()

def submit(page,ordinal,expect_ready=True):
    with page.expect_response(lambda r:r.request.method=="PUT" and r.url.endswith("/draft") and r.request.post_data_json.get("submit") is True) as r:
        page.get_by_role("button",name="Сдать решение").click()
    response=r.value
    check(response.ok,f"submit HTTP {response.status}")
    check(response.request.post_data_json["ordinal"]==ordinal,"client sent stale round ordinal")
    answer=response.json()
    if expect_ready: check(answer["ready"],"UI submission not accepted")
    else: check(answer.get("error"),"UI invalid source missing diagnostic")
    return answer

def browser_run(arena,admin,event,executable):
    from playwright.sync_api import sync_playwright
    eid=event["id"]; path=f"/api/contest/{eid}"
    captured=[]
    with sync_playwright() as pw:
        launch={"headless":True}
        if executable: launch["executable_path"]=str(executable)
        browser=pw.chromium.launch(**launch)
        try:
            teacher=browser.new_context(viewport={"width":1366,"height":768})
            for c in admin.cookies: teacher.add_cookies([{"name":c.name,"value":c.value,"url":arena.base}])
            control=teacher.new_page()
            control.on("dialog",lambda dialog:dialog.accept())
            control.goto(f"{arena.base}/admin/live/{eid}")
            control.get_by_role("button",name="Открыть подключение").click()
            projector=browser.new_context().new_page()
            projector.goto(f"{arena.base}/display/{eid}")
            students=[]
            for j,name in enumerate(NAMES):
                page=browser.new_context(viewport={"width":390,"height":844} if j else {"width":1366,"height":768}).new_page()
                page.goto(arena.base+"/join")
                page.get_by_label("Код соревнования").fill(event["code"])
                page.get_by_label("Имя или псевдоним").fill(name)
                page.get_by_role("button",name="Войти в соревнование").click()
                page.wait_for_url(f"**/join/{eid}")
                students.append(page)
            control.get_by_role("button",name="Открыть подготовку").click()
            for i in range(3):
                if i==1:
                    control.set_viewport_size({"width":390,"height":844})
                    check(control.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"teacher mobile horizontal overflow")
                # If preparation reopens, both clients have an editable workspace.
                for j,page in enumerate(students):
                    page.get_by_role("heading",name=f"QA round {i+1}",exact=True).wait_for()
                    page.locator(".cm-content").first.wait_for()
                    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"mobile/desktop horizontal overflow")
                    if i:
                        check(editor(page)==EXPECTED[i-1][j],f"editor not prefilled with previous accepted source (round {i+1})")
                projector.get_by_role("heading",name=f"Подготовка к раунду {i+1}",exact=True).wait_for()
                projector.get_by_text("Принято решений:",exact=False).wait_for()
                # Server state assertion independent of rendering and local cache.
                for page in students:
                    view=page.request.get(arena.base+path+"/state").json()
                    assert_writing(view,i)
                if i==0:
                    for j,page in enumerate(students):
                        set_code(page,ORIG[j]); submit(page,i)
                    students[0].reload()
                    students[0].locator(".cm-content").first.wait_for()
                    check(editor(students[0])==ORIG[0],"reload lost round1 draft")
                elif i==1:
                    set_code(students[0],NEW); submit(students[0],i)
                    students[0].reload()
                    students[0].locator(".cm-content").first.wait_for()
                    check(editor(students[0])==NEW,"reload lost new round's code")
                    set_code(students[1],"если"); submit(students[1],i,False)
                    with students[1].expect_response(lambda r:r.request.method=="PUT" and r.url.endswith("/draft") and r.request.post_data_json.get("submit") is False) as auto:
                        set_code(students[1],"налево")
                    check(auto.value.ok and auto.value.json()["source"]=="налево","round2 unsubmitted autosave not persisted")
                else:
                    set_code(students[0],"если")
                    submit(students[0],i,False)
                control.get_by_role("button",name="Завершить приём решений").click()
                projector.locator("canvas").first.wait_for(state="visible",timeout=30000)
                for page in students:
                    page.get_by_role("button",name="Сдать решение").wait_for(state="hidden")
                projector.get_by_role("heading",name="Общий зачёт").wait_for(timeout=35000)
                result=admin.call("GET",path+"/display")
                check(len(result["results"])==2 and all(not r["algorithm_error"] for r in result["results"]),"browser invalid/unsent code displaced accepted strategy")
                captured.append(result["results"])
                for page in students:
                    page.get_by_role("heading",name="Общий зачёт").wait_for()
                if i<2:
                    control.get_by_role("button",name="Подготовка следующего раунда").click()
                else:
                    control.get_by_role("button",name="Завершить соревнование").click()
                print(f"PASS browser round {i+1}: re-opened writing, desktop/mobile editor, projector and results")
        finally: browser.close()
    return eid,captured

def main(args):
    with tempfile.TemporaryDirectory(prefix="qa-round-edit-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            if args.api_only: legacy_fixture(arena.db,7)
            arena.start()
            admin,event=setup(arena)
            if args.api_only:
                archived=admin.call("GET","/api/admin/history/10")
                archived_source=admin.call("GET","/api/admin/history/10/rounds/0/source/10")
            eid,rows=run_api(arena,admin,event) if args.api_only else browser_run(arena,admin,event,args.browser_exe)
            history=verify_history(admin,eid,rows)
            arena.stop(); arena.start()
            after=Session(arena.base)
            after.call("POST","/api/admin/login",{"password":arena.secret})
            check(after.call("GET",f"/api/admin/history/{eid}")==history,"historical results/strategies changed at restart")
            if args.api_only:
                check(after.call("GET","/api/admin/history/10")==archived,"archived legacy result changed")
                check(after.call("GET","/api/admin/history/10/rounds/0/source/10")==archived_source,"archived legacy source changed")
                print("PASS legacy archived results/sources preserved after new multi-round competition")
            print("PASS per-round frozen accepted sources and aggregate history, after restart")
        finally: arena.stop();arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--api-only",action="store_true")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    main(p.parse_args())
