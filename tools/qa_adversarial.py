"""Adversarial functional smoke for the user's own local Arena, not production.
Uses bounded deterministic cases, a temporary SQLite DB, and browser profiles without personal data.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import tempfile
import time
from urllib import request,error
from qa_v2_e2e import ROOT,Arena,Session,check,wait
from qa_round_edit import setup,controller,save
from qa_v3_ui import set_code,step

BASE="/api/training"
LAB=BASE+"/levels/lab"
METRICS={"requests":0,"max_ms":0,"errors":0}

def raw(session,method,path,body=None,content_type="application/json"):
    start=time.monotonic()
    if body is not None and not isinstance(body,bytes):
        body=json.dumps(body,ensure_ascii=False).encode("utf-8")
    headers={"Content-Type":content_type,"x-arena-admin":"1","x-arena-participant":"1"}
    req=request.Request(session.base+path,data=body,headers=headers,method=method)
    try: resp=session.http.open(req,timeout=8)
    except error.HTTPError as ex:resp=ex
    with resp:
        status=resp.status; payload=resp.read()
        result=None
        if payload:
            try:result=json.loads(payload)
            except Exception:result=payload.decode(errors="replace")
        elapsed=(time.monotonic()-start)*1000
        METRICS["requests"]+=1
        METRICS["max_ms"]=max(METRICS["max_ms"],round(elapsed,1))
        if status>=500:METRICS["errors"]+=1
        check(status<500,f"server {status}: {method} {path}, body={str(body)[:150]!r}, response={str(result)[:350]}")
        check(elapsed<5000,f"request over 5s: {method} {path} {elapsed:.1f}ms")
        return status,result

def rejected(session,method,path,body=None,statuses=None):
    status,res=raw(session,method,path,body)
    check(statuses is None and 400<=status<500 or statuses is not None and status in statuses,
          f"unexpected status {status} {method} {path} input={str(body)[:150]!r}: {res}")
    return res

def valid(session,method,path,body=None,statuses=(200,)):
    status,res=raw(session,method,path,body)
    check(status in statuses,f"unexpected {status}: {method} {path} {res}")
    return res

def diagnostic(result,line=None,column=None,contains=None):
    check(isinstance(result,dict) and isinstance(result.get("diagnostic"),dict),f"no structured diagnostic {result}")
    d=result["diagnostic"]
    check(isinstance(d.get("message"),str) and d["message"].strip(),"empty diagnostic")
    check(d.get("line",0)>=1 and d.get("column",0)>=1,"invalid diagnostic position")
    if line is not None:check(d["line"]==line,f"bad diagnostic line {d}")
    if column is not None:check(d["column"]==column,f"bad diagnostic column {d}")
    if contains:check(contains.lower() in d["message"].lower(),f"diagnostic not specific: {d}")
    return d

def runsource(api,source,expected_direction=None,expected_error=False):
    first=valid(api,"POST",LAB+"/sessions",{"source":source},(201,))
    path=BASE+"/sessions/"+first["id"]
    try:
        result=valid(api,"POST",path+"/step")
        check(result["board"]["tick"]==1,"valid program caused unexpected tick advancement")
        if expected_error:
            d=result.get("diagnostic")
            check(d and d.get("line",0)>=1 and d.get("column",0)>=1 and d.get("message"),f"runtime fault missing diagnostic: {source[:80]} {result}")
        else:
            check(result["diagnostic"] is None,f"valid DSL failed: {source} {result['diagnostic']}")
            if expected_direction:
                check(result["board"]["snakes"][0]["direction"]==expected_direction,
                    f"first relative motion wrong for {source}: {result['board']['snakes'][0]['direction']}")
        return result
    finally:
        valid(api,"DELETE",path,statuses=(204,))

def dsl(api):
    for source,heading in [
        ("", "right"),("# только комментарий\n","right"),
        ("НаЛеВо\nнаправо\nвперед","up"),
        ("НАПРАВО\r\nвперед\r\nналево","down"),
        ("  ВПЕРЁД\t # первая команда\r\nналево","right"),
        ("Если истина\r\n    налево\r\nиначе\r\n    направо\r\nконец","up"),
        ("тест = 3\nвперед\nнаправо","right"),
        ("для каждого плод из еда\n    x = плод.x\nконец\nнаправо","down"),
        ("если ложь и еда[999999].x = 0\n    налево\nконец\nвперед","right"),
        ("если клетка(9223372036854775807,0) = невидимо\n    направо\nконец","down"),
    ]:
        valid(api,"POST",LAB+"/check",{"source":source})
        view=runsource(api,source,heading)
        check(view["decision"]["complete"],"full step left unfinished debugger")
    combined="""сумма = 0
первый = еда[0]
для каждого плод из еда
    если модуль(плод.x) + модуль(плод.y) > 0 и не ложь
        сумма = сумма + модуль(плод.x) + модуль(плод.y)
    конец
конец
повторить 3 раз
    сумма = сумма + 1
конец
если количество(еда) > 0 и сумма >= 3 и первый.x = еда[0].x
    направо
иначе
    вперед
конец"""
    valid(api,"POST",LAB+"/check",{"source":combined})
    view=runsource(api,combined,"down")
    expected=sum(abs(p["x"])+abs(p["y"]) for p in view["decision"]["observation"]["food"])+3
    check(view["decision"]["variables"]["сумма"]==str(expected),"combined language arithmetic/array/loop/conditions gave wrong sum")
    rivals="""сегменты = 0
видны = 0
для каждого враг из соперники
    сегменты = сегменты + количество(враг.тело)
    если есть_голова(враг)
        видны = видны + 1
    конец
конец
если видны >= 0 и сегменты >= 0
    вперед
конец"""
    valid(api,"POST",LAB+"/check",{"source":rivals})
    view=runsource(api,rivals,"right")
    seen=view["decision"]["observation"]["opponents"]
    check(view["decision"]["variables"]["видны"]==str(sum(r["head"] is not None for r in seen)) and
          view["decision"]["variables"]["сегменты"]==str(sum(len(r["body"]) for r in seen)),
          "nested opponent fields/counts differ from real observation")
    print("PASS valid DSL: mixed case and CRLF, Unicode Cyrillic, first motion only, local coordinates/short circuit/default, nested arithmetic/arrays/loops/logic")
    for src in ("вверх","вниз","вправо","влево","назад","разворот","повторять всегда\nконец","пока истина\nвперед\nконец",
                "x = ближайшая_еда()","если истина\nвперед","иначе","конец","если 7\nвперед\nконец",
                "a = еда.z","a = количество(9)","a = еда[истина]","a = еда = еда","а = 1 +","а = @","вперeд"):
        res=rejected(api,"POST",LAB+"/check",{"source":src},(422,))
        diagnostic(res)
    d=diagnostic(rejected(api,"POST",LAB+"/check",{"source":"а = 1\r\n    тест = а @ 2"},(422,)),line=2,column=14)
    print("PASS static malformed/legacy/type diagnostics including Cyrillic character column 14")
    for src in ["а = 1 / 0","а = 1 % 0","а = 9223372036854775807 + 1","а = еда[-1]","а = еда[1000000]",
                "повторить 1000 раз\n    повторить 1000 раз\n        а = 1\n    конец\nконец"]:
        status,body=raw(api,"POST",LAB+"/check",{"source":src})
        if status==422:diagnostic(body)
        else:
            check(status==200,f"unexpected static type/limit response {status}")
            runsource(api,src,expected_error=True)
    for src in ["#"+("а"*9000),"вперед\n"*1025,"если истина\n"*34+"вперед\n"+"конец\n"*34,
                "а = "+("+".join(["1"]*170)),
                "повторить 1001 раз\n    вперед\nконец"]:
        status,body=raw(api,"POST",LAB+"/check",{"source":src})
        if status==200:
            # Repetition limit may be a runtime constraint; other limits are compile errors.
            check(src.startswith("повторить"),"static resource limit bypass")
            runsource(api,src,expected_error=True)
        else:check(status==422,f"invalid DSL limit status {status}")
    print("PASS checked runtime arithmetic/index/operation budget and resource bounds")
    # Bounded deterministic fuzz of legal-looking and malformed Unicode snippets.
    rng=random.Random(24122026)
    atoms=["если","иначе","конец","повторить","для каждого","вперед","налево","направо","еда","соперники","модуль",
           "x","а","ё","1","-1","9223372036854775808","истина","ложь","(",")","[","]","=",">","<","+","/","%","@",
           "\ufeff","\u200b","\u0308","🤖","\0","\t","\r\n","\n","#","."]
    counts={200:0,422:0}
    for _ in range(120):
        source="".join(rng.choice(atoms)+rng.choice([""," ","\n"]) for _ in range(rng.randrange(1,28)))
        status,result=raw(api,"POST",LAB+"/check",{"source":source})
        check(status in (200,422),f"fuzz unexpected API response {status}: {source!r}")
        counts[status]+=1
        if status==422:diagnostic(result)
    print("PASS deterministic 120-case DSL Unicode/malformed fuzz",counts)

def http_malformed(api):
    for raw_body in [b"",b"{",b"[]",b"null",b'{"source":3}',b'{"source":null}',b'{"source":[]}',b'{"source":"\xff"}',
                     b'{"source":"", "extra":true}',b'{"source":"", "source":"x"}',b'{"source":"", "opponents":-1}']:
        rejected(api,"POST",LAB+"/check",raw_body)
    status,_=raw(api,"POST",LAB+"/check",'{"source":"вперед"}'.encode("utf-16"))
    check(400<=status<500,"UTF16 request unexpectedly accepted as UTF8 JSON")
    status,_=raw(api,"POST",LAB+"/check",b'{"source":"x"}',content_type="text/plain")
    check(400<=status<500,"non-JSON content type unexpectedly accepted")
    valid(api,"POST",LAB+"/check",{"source":"","opponents":1000000000}) # syntax-only endpoint ignores irrelevant simulation count
    rejected(api,"POST",LAB+"/sessions",{"source":"","opponents":1000000000},(422,))
    rejected(api,"POST",LAB+"/check",{"source":"#"+("x"*120000)},(413,))
    rejected(api,"POST",LAB+"/check",{"source":"#"+("я"*9000)},(422,))
    for part in ["unknown-lesson-qa","","!INVALID!","00000000000000000000000000000000"]:
        path=BASE+"/levels/"+part if part else BASE+"/not-a-route"
        rejected(api,"GET",path)
    rejected(api,"GET",BASE+"/sessions/invalid-id")
    rejected(api,"POST",BASE+"/sessions/00000000-0000-0000-0000-000000000000/step")
    d=valid(api,"GET","/api/demo/defaults")
    config=d["config"]
    for payload in [b"",b"{",b'{"config":[],"sources":[]}',{"config":config,"sources":"вперед"},{"config":dict(config,width=-1),"sources":["вперед"]},
                    {"config":dict(config,vision_size=42),"sources":["вперед"]},{"config":dict(config,seed=10**30),"sources":["вперед"]},
                    {"config":config,"sources":[None]},{"config":config,"sources":[]},{"config":config,"sources":["#"+("x"*300000)]}]:
        rejected(api,"POST","/api/demo/sessions",payload)
    rejected(api,"GET","/api/demo/sessions/not-a-uuid")
    print("PASS malformed/empty JSON, wrong types, extra keys, invalid IDs, request/UTF-8 byte limits")

def concurrency(arena,api,final_fixes=False):
    config=dict(valid(api,"GET","/api/demo/defaults")["config"],width=20,height=20,food_count=0)
    d=valid(api,"POST","/api/demo/sessions",{"config":config,"sources":["а = 1\nвперед","б = 2\nвперед"]},(201,))
    p="/api/demo/sessions/"+d["id"]
    try:
        rejected(api,"GET",p+"?snake_id=99")
        rejected(api,"POST",p+"/step",{"snake_id":0})
        rejected(api,"POST",p+"/code-step",{"snake_id":99})
        rejected(api,"PUT",p+"/programs/99",{"source":"вперед"})
        bad=raw(api,"PUT",p+"/programs/1",{"source":"если"})
        check(bad[0]==422,"invalid edit accepted")
        state=valid(api,"GET",p+"?snake_id=1")
        check(state["sources"]==d["sources"] and state["board"]==d["board"],"invalid inputs corrupted demo")
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs=[pool.submit(valid,api,"POST",p+"/step",{"snake_id":i}) for i in (1,2)]
            views=[x.result() for x in jobs]
        check(sorted(s["board"]["tick"] for s in views)==[1,2],"parallel demo steps not serialized")
    finally:valid(api,"DELETE",p,statuses=(204,))
    admin,event=setup(arena)
    action=controller(admin,event)
    contest=f"/api/contest/{event['id']}"
    a,b=Session(arena.base),Session(arena.base)
    action("open")
    for student,name in ((a,"Robust A"),(b,"Robust B")):
        valid(student,"POST","/api/contest/join",{"name":name,"code":event["code"]})
    action("start")
    rejected(api,"GET",contest+"/work")
    rejected(api,"PUT",contest+"/draft",{"ordinal":0,"revision":0,"source":"вперед","submit":True})
    rejected(a,"PUT",contest+"/draft",b"")
    rejected(a,"PUT",contest+"/draft",{"ordinal":"0","revision":0,"source":"вперед","submit":True})
    rejected(a,"PUT",contest+"/draft",{"ordinal":0,"revision":0,"source":42,"submit":True})
    rejected(a,"POST",contest+"/practice/sessions",{"ordinal":"0","source":"вперед"})
    rejected(a,"POST",contest+"/practice/sessions",{"ordinal":0,"source":"если"})
    prac=valid(a,"POST",contest+"/practice/sessions",{"ordinal":0,"source":"вперед"},(201,))
    pp="/api/contest/practice/sessions/"+prac["id"]
    rejected(b,"GET",pp)
    if final_fixes:
        valid(b,"DELETE",pp,statuses=(204,))
        check(valid(a,"GET",pp)["id"]==prac["id"],"foreign no-op DELETE destroyed private session")
    else: rejected(b,"DELETE",pp)
    rejected(b,"POST",pp+"/code-step")
    rejected(api,"GET",pp)
    with ThreadPoolExecutor(max_workers=2) as pool:
        views=[f.result() for f in [pool.submit(valid,a,"POST",pp+"/step"),pool.submit(valid,a,"POST",pp+"/step")]]
    check(sorted(s["board"]["tick"] for s in views)==[1,2],"parallel private practice steps not serialized")
    def submit(source):return raw(a,"PUT",contest+"/draft",{"ordinal":0,"revision":0,"source":source,"submit":True})
    with ThreadPoolExecutor(max_workers=2) as pool:
        responses=[f.result() for f in (pool.submit(submit,"вперед"),pool.submit(submit,"налево"))]
    check(sorted(r[0] for r in responses)==[200,409],"optimistic revision race didn't accept exactly one")
    accepted=next(r[1] for r in responses if r[0]==200)
    rev=accepted["revision"]; source=accepted["source"]
    invalid=valid(a,"PUT",contest+"/draft",{"ordinal":0,"revision":rev,"source":"если","submit":True})
    check(invalid.get("error"),"invalid draft not diagnosed")
    valid(a,"PUT",contest+"/draft",{"ordinal":0,"revision":invalid["revision"],"source":"направо","submit":False})
    valid(b,"PUT",contest+"/draft",{"ordinal":0,"revision":0,"source":"вперед","submit":True})
    action("stop",ordinal=0)
    with ThreadPoolExecutor(max_workers=3) as pool:
        late=[f.result() for f in [pool.submit(raw,a,"PUT",contest+"/draft",
               {"ordinal":0,"revision":999,"source":"направо","submit":True}) for _ in range(3)]]
    check(all(r[0]==409 for r in late),"parallel late submissions accepted")
    rejected(a,"POST",pp+"/step",statuses=(409,))
    if final_fixes:
        valid(b,"DELETE",pp,statuses=(204,))
        rejected(a,"GET",pp,statuses=(409,)) # proves still present but closed
        valid(a,"DELETE",pp,statuses=(204,))
        valid(a,"DELETE",pp,statuses=(204,))
        rejected(a,"GET",pp,statuses=(404,))
    state=valid(a,"GET",contest+"/state")
    check(state["draft"]["source"]==source,"invalid/late/unsent replaced frozen accepted version")
    print("PASS parallel demo/private steps, own/foreign/guest isolation, same-revision race, late and accepted fallback"+(", owner cleanup after freeze" if final_fixes else ""))

def browser_smoke(arena,executable):
    from playwright.sync_api import sync_playwright
    with sync_playwright() as pw:
        launch={"headless":True}
        if executable:launch["executable_path"]=str(executable)
        browser=pw.chromium.launch(**launch)
        try:
            page=browser.new_context(viewport={"width":1366,"height":768}).new_page()
            page.goto(arena.base+"/training")
            page.get_by_label("Уровень").select_option("lab")
            page.get_by_role("heading",name="Лаборатория · классическое выживание").wait_for()
            src="Если истина\r\n    НАЛЕВО\r\n    направо\r\nконец"
            set_code(page,src)
            view=step(page,"game")
            check(view["board"]["snakes"][0]["direction"]=="up" and not view["diagnostic"],"browser CRLF/mixed-case failed")
            for src,msg in [("вправо","Неизвестная команда"),("а = еда = еда","Сравнение массивов"),("а = @","")]:
                set_code(page,src)
                with page.expect_response(lambda r:r.url.endswith("/check") and r.request.method=="POST") as response:
                    page.get_by_role("button",name="Проверить",exact=True).click()
                result=response.value
                check(result.status==422,"browser malformed source accepted")
                diagnostic(result.json(),contains=msg)
                check(page.locator(".cm-content").inner_text().strip()==src,"error modified editor content")
            set_code(page,"а = 1 / 0")
            state=step(page,"game")
            check(state["diagnostic"],"browser runtime fault hidden")
            check(page.get_by_text("Строка",exact=False).count()>0,"browser diagnostic position not rendered")
            print("PASS browser malformed syntax, type/runtime and mixed-case CRLF relative movement")
        finally:browser.close()

def fixed_edges(api,arena):
    view=runsource(api,"\ufeffВПЕРЁД","right")
    check(view["decision"]["movement"]=="вперед","BOM-bearing command not accepted")
    view=runsource(api,"x = -9223372036854775808")
    check(view["decision"]["variables"]["x"]=="-9223372036854775808","i64 minimum literal changed")
    check(view["decision"]["typed_variables"]["x"]["value"]=="-9223372036854775808","debug typed value rounded outside JS-safe integer")
    for code in ("x = модуль(-9223372036854775808)","x = -9223372036854775808 / -1","x = -(-9223372036854775808)"):
        status,body=raw(api,"POST",LAB+"/check",{"source":code})
        if status==422:diagnostic(body)
        else:
            check(status==200,"unexpected arithmetic validation response")
            runsource(api,code,expected_error=True)
    for code,line,column in [("если ложь\nиначе если",2,11),("повторить 1 + раз\nконец",1,15),("İ = 1\nx = модуль(İ",2,13)]:
        diagnostic(rejected(api,"POST",LAB+"/check",{"source":code},(422,)),line,column)
    for code in ("x = -9223372036854775809","вперед\nВправо","вперед\nВлево","вперед\ufeff"):
        diagnostic(rejected(api,"POST",LAB+"/check",{"source":code},(422,)))
    print("PASS fixed BOM/i64::MIN/Unicode codepoint diagnostic regressions")
    admin=Session(arena.base)
    valid(admin,"POST","/api/admin/login",{"password":arena.secret})
    template=next(l for l in valid(admin,"GET","/api/admin/templates")
                  if (l.get("competition") or {}).get("mode")=="survival" and l["players"]==2)
    point=lambda x,y:dict(x=x,y=y)
    level=dict(template,title="QA disqualified body",description="Runtime disqualification",
               players=2,width=10,height=8,length=2,vision_size=5,max_steps=8,ticks_per_second=4,
               starter="",difficulty="advanced",loops=True,conditions=True,logic=True,obstacles=[],food=[point(5,2)],
               starts=[dict(cell=point(3,2),direction="right"),dict(cell=point(3,4),direction="up")],
               competition=dict(mode="survival",length_advantage=False,food_initial=1,food_minimum=1,food_maximum=1,
                                food_period=0,energy=None,respawn_delay=None,food_goal=None))
    source="если клетка(0, 1) = яблоко\n    а = 1 / 0\nконец\nвперед"
    state=valid(admin,"POST","/api/admin/preview/sessions",{"level":level,"source":source},(201,))
    path="/api/admin/preview/sessions/"+state["id"]
    try:
        one=valid(admin,"POST",path+"/step")
        check(one["board"]["snakes"][0]["segments"][0]==point(4,2) and one["board"]["snakes"][1]["segments"][0]==point(3,3),"fixture first moves failed")
        two=valid(admin,"POST",path+"/step")
        check(two["diagnostic"] and not two["board"]["snakes"][0]["alive"],"expected runtime disqualification missing")
        other=two["board"]["snakes"][1]
        check(other["alive"] and other["segments"][0]==point(3,2),"runtime-disqualified body still blocked another actor")
        check(two["board"]["winner"]==other["id"],"surviving actor not winner")
        check(two["placements"]==[{"snake_id":other["id"],"place":1}],"disqualified actor incorrectly ranked")
    finally:valid(admin,"DELETE",path,statuses=(204,))
    print("PASS runtime-disqualified body removed before shared collision checks")
    # Dead selected training actor cannot execute code steps; a game step may
    # continue other live actors without altering the prior interpreter trace.
    state=valid(api,"POST",LAB+"/sessions",{"source":"вперед"},(201,))
    path=BASE+"/sessions/"+state["id"]
    try:
        for _ in range(6):
            if not state["board"]["snakes"][0]["alive"]:break
            state=valid(api,"POST",path+"/step")
        check(not state["board"]["snakes"][0]["alive"],"dead training fixture did not collide")
        rejected(api,"POST",path+"/code-step",statuses=(409,))
        unchanged=valid(api,"GET",path)
        check(unchanged["board"]==state["board"] and unchanged["decision"]==state["decision"],"dead code-step altered board or trace")
        if not state["finished"]:
            advanced=valid(api,"POST",path+"/step")
            check(advanced["board"]["tick"]==state["board"]["tick"]+1 and advanced["decision"]==state["decision"],"other snakes did not progress or dead trace changed")
    finally:valid(api,"DELETE",path,statuses=(204,))
    print("PASS dead actor code-step denied and last interpreter trace preserved")

def main(args):
    with tempfile.TemporaryDirectory(prefix="qa-adversarial-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start();api=Session(arena.base)
            dsl(api);http_malformed(api);concurrency(arena,api,args.final_fixes)
            if args.final_fixes: fixed_edges(api,arena)
            if not args.api_only:browser_smoke(arena,args.browser_exe)
            check(valid(api,"GET","/health")=="ok","server stopped responding after adversarial tests")
            arena.log.seek(0)
            output=arena.log.read().decode(errors="replace")
            check("panicked at" not in output.lower(),"server panic detected")
            print("PASS robustness totals",METRICS)
        finally:arena.stop();arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--api-only",action="store_true")
    p.add_argument("--final-fixes",action="store_true",help="assert newly fixed BOM/minimum integer/columns and runtime body behavior")
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    main(p.parse_args())
