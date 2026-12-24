"""Independent adversarial editor smoke in headless Edge against a disposable localhost DB.
Never uses the user's browser profile or production.
"""
from pathlib import Path
import tempfile
import argparse
from qa_v2_e2e import ROOT,Arena,Session,check
from qa_completion import syntax,reset,shown,picked,run_editor

def wait_editor(page):
    ed=page.get_by_role("textbox",name="Код алгоритма",exact=True)
    ed.wait_for()
    return ed

def response(page,method,endpoint,click):
    with page.expect_response(lambda r:r.request.method==method and r.url.endswith(endpoint),timeout=12000) as info:
        click()
    return info.value

def verify_check(page,ed,source,expect=None):
    reset(page,ed,source)
    ed.press("Escape")
    req=response(page,"POST","/check",lambda:page.get_by_role("button",name="Проверить",exact=True).click())
    body=req.json()
    if expect is not None:
        check(req.ok==expect,f"Unexpected check status {req.status}, {body}")
    if not req.ok:
        dia=body.get("diagnostic")
        if dia:
            error=page.locator(".report .diagnostic")
            error.wait_for()
            check("Строка "+str(dia["line"])+", столбец "+str(dia["column"]) in error.inner_text(),"Diagnostic line/column differs from server")
            if 1<=dia["line"]<=ed.locator(".cm-line").count():
                check(ed.locator(".cm-line").nth(dia["line"]-1).evaluate("(e)=>e.classList.contains('error-line')"),"Wrong error line highlighted")
            error.click()
            page.locator(".cm-editor.cm-focused").wait_for(timeout=2000)
        else:
            page.locator(".report.error").wait_for()
    else:
        page.locator(".report.success").wait_for()
    return req,body

def training(page,ctx,base):
    page.goto(base+"/training")
    page.get_by_label("Уровень").select_option("lab")
    page.get_by_role("heading",name="Лаборатория · классическое выживание").wait_for()
    ed=wait_editor(page)
    commands=Session(base).call("GET","/api/training/levels/lab")["commands"]
    run_editor(page,commands)

    # Real clipboard paste normalizes CRLF consistently; Unicode comments and mixed case are valid.
    source="# emoji 😀 и ё\r\nметка = 1\r\nВПЕРЁД"
    ctx.grant_permissions(["clipboard-read","clipboard-write"],origin=base)
    reset(page,ed)
    page.evaluate("(source)=>navigator.clipboard.writeText(source)",source)
    ed.press("Control+v")
    check(syntax(ed)==source.replace("\r\n","\n"),f"Clipboard CRLF normalization changed source: {syntax(ed)!r}")
    req=response(page,"POST","/check",lambda:page.get_by_role("button",name="Проверить",exact=True).click())
    check(req.ok,"mixed case/Unicode/CRLF does not check")
    page.locator(".report.success").wait_for()
    ed.press("ControlOrMeta+a"); ed.press("Control+x")
    check(syntax(ed)=="","Cut did not empty draft")
    ed.press("Control+v")
    check(syntax(ed)==source.replace("\r\n","\n"),"Paste after cut changed code")
    ed.press("Control+z")
    check(syntax(ed)=="","Undo failed to revert paste")
    ed.press("Control+Shift+z")
    check(syntax(ed)==source.replace("\r\n","\n"),"Redo failed to restore paste")
    print("PASS clipboard CRLF, emoji comment, mixed case, cut, paste, undo/redo")

    # Browser preserves (or normalizes) BOM consistently with request sent to parser.
    req,body=verify_check(page,ed,"\ufeffвперед",True)
    sent=req.request.post_data_json["source"]
    check(sent in ("\ufeffвперед","вперед"),"BOM insertion corrupted source")
    print("BOM check:",req.status,body)
    _,bomError=verify_check(page,ed,"\ufeffнеизвестно",False)
    check(bomError["diagnostic"]["column"]==1,"BOM must not count as logical source character")
    check(ed.locator(".cm-line.error-line [style*=wavy]").first.text_content()=="н","BOM shifted the visible error highlight")
    _,body=verify_check(page,ed,"# 😀😀\nметка = 1\n    непонятная_команда",False)
    dia=body.get("diagnostic")
    check(dia and dia["line"]==3 and dia["column"]==5,f"Unexpected unknown command diagnostic: {body}")
    _,body=verify_check(page,ed,"метка = 1 + 😀",False)
    print("Unicode diagnostic:",body)
    check(ed.locator(".cm-line.error-line [style*=wavy]").first.text_content()=="😀","UTF-16 mark does not cover the whole astral character")
    # Large Unicode paste must receive a clean error without hanging the workspace.
    req,body=verify_check(page,ed,"# "+"я"*9000+"\nвперед",False)
    check(req.status in (400,413,422),f"Large Unicode code unexpected HTTP status {req.status}")
    check("вперед" in syntax(ed),"Large paste was truncated or editor lost data")
    verify_check(page,ed,"вперед",True)
    print("PASS large paste rejected and editor recovers")

    # Autocomplete doesn't activate in comments, and ordinary indentation remains available.
    reset(page,ed,"# нале")
    page.wait_for_timeout(150)
    check(not page.locator(".cm-tooltip-autocomplete").is_visible(),"Autocomplete activated inside comment")
    ed.press("Control+Space")
    page.wait_for_timeout(150)
    check(not page.locator(".cm-tooltip-autocomplete").is_visible(),"Explicit completion inside comment")
    ed.press("Tab")
    check(syntax(ed)=="    # нале","Tab indentation inside comment failed")
    ed.press("Shift+Tab")
    check(syntax(ed)=="# нале","Shift-Tab in comment failed")

    # Verify a multiline snippet inserted within an indented block stays aligned.
    reset(page,ed,"    Пример")
    popup=shown(page)
    expected=None
    for _ in range(25):
        label=picked(popup)
        snippet=next((c["example"] for c in commands if label=="Пример: "+c["name"] and "\n" in c["example"]),None)
        if snippet:
            expected="    "+snippet.replace("\n","\n    "); break
        ed.press("ArrowDown")
    check(expected,"No multiline example while inside indentation")
    ed.press("Tab")
    check(syntax(ed)==expected,"Indented multiline completion damaged indentation")
    ed.press("Escape")
    reset(page,ed,"если истина\n    вперед\n    конец")
    ed.press("Escape"); ed.press("Enter")
    check(syntax(ed)=="если истина\n    вперед\nконец\n","Enter block closing indentation wrong")
    print("PASS comments, explicit completion, indented fragments, Enter dedent")

    # Explicit completion in the middle of an existing word must replace the whole word.
    reset(page,ed,"налево")
    ed.press("Escape"); ed.press("Home"); ed.press("ArrowRight"); ed.press("ArrowRight")
    ed.press("Control+Space")
    popup=shown(page)
    for _ in range(25):
        if picked(popup)=="налево": break
        ed.press("ArrowDown")
    check(picked(popup)=="налево","Could not select middle-token completion")
    ed.press("Tab")
    check(syntax(ed)=="налево",f"Midword completion duplicated suffix: {syntax(ed)!r}")
    reset(page,ed,"налево")
    ed.press("Escape"); ed.press("Home"); ed.press("ArrowRight"); ed.press("ArrowRight"); ed.press("Shift+End")
    ed.press("Control+Space")
    popup=shown(page)
    for _ in range(25):
        if picked(popup)=="налево": break
        ed.press("ArrowDown")
    check(picked(popup)=="налево","Selection lost desired completion")
    ed.press("Tab")
    check(syntax(ed)=="налево","Completing selected Cyrillic suffix corrupted token")
    reset(page,ed,"враг.голова")
    ed.press("Escape"); ed.press("End"); ed.press("ArrowLeft"); ed.press("ArrowLeft"); ed.press("ArrowLeft"); ed.press("ArrowLeft")
    ed.press("Control+Space")
    popup=shown(page)
    check(picked(popup)=="голова","Middle-field completion did not select expected property")
    ed.press("Tab")
    check(syntax(ed)=="враг.голова","Completing a property duplicated suffix")
    reset(page,ed,"1.")
    page.wait_for_timeout(160)
    check(not page.locator(".cm-tooltip-autocomplete").is_visible(),"Completion offered object properties for number literal")
    print("PASS midword replacement and no property completion after a number")

    # Confirm the first direction terminates a tick rather than issuing two actions.
    verify_check(page,ed,"налево\nнаправо",True)
    with page.expect_response(lambda r:r.request.method=="POST" and r.url.endswith("/step")) as info:
        page.get_by_role("button",name="Шаг игры",exact=True).click()
    snap=info.value.json()
    check(snap["board"]["tick"]==1 and snap["decision"]["movement"]=="налево","Multiple directions not first-command semantics")
    print("PASS first direction only; syntax check no strategy advice")

    verify_check(page,ed,"неизвестно",False)
    page.get_by_label("Уровень").select_option("first")
    page.get_by_role("heading",name=Session(base).call("GET","/api/training/levels/first")["title"],exact=True).wait_for()
    ed=wait_editor(page)
    check(not page.locator(".report.error").inner_text() if page.locator(".report.error").count() else True,"Old diagnostic leaked to another lesson")
    check(syntax(ed)=="","Switching lessons populated empty editor")
    page.get_by_label("Уровень").select_option("lab")
    page.get_by_role("heading",name="Лаборатория · классическое выживание").wait_for()
    ed=wait_editor(page)
    check(syntax(ed)=="неизвестно","Switching levels lost local draft")
    check(not page.locator(".cm-line.error-line").count(),"Previous lesson error highlighting persisted after remount")
    # Delay a check response while switching lessons; old response must not mark new editor.
    held=[]
    def hold(route): held.append(route)
    page.route("**/check",hold)
    page.get_by_role("button",name="Проверить",exact=True).click()
    page.wait_for_timeout(100)
    check(len(held)==1,"Could not hold old check")
    page.get_by_label("Уровень").select_option("first")
    page.get_by_role("heading",name=Session(base).call("GET","/api/training/levels/first")["title"],exact=True).wait_for()
    ed=wait_editor(page)
    held[0].fulfill(status=422,json={"message":"Старая ошибка","diagnostic":{"line":1,"column":1,"kind":"syntax","message":"Старая ошибка"}})
    page.unroute("**/check")
    page.wait_for_timeout(150)
    check(not page.locator(".cm-line.error-line").count(),"Late old diagnostic marked the new editor")
    check(syntax(ed)=="","Late old diagnostic changed the next lesson")
    print("PASS switching levels retains draft but discards stale diagnostic")

def demo(page,base):
    page.goto(base+"/demo")
    page.locator("canvas").first.wait_for()
    ed=wait_editor(page)
    reset(page,ed,"непонятное_слово")
    req=response(page,"PUT","/programs/1",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
    check(not req.ok,"unknown demo algorithm accepted")
    page.locator(".report.error").wait_for()
    page.get_by_role("button",name="Змейка №2",exact=True).click()
    ed=wait_editor(page)
    check(not page.locator(".cm-line.error-line").count(),"Error moved to another snake")
    source2=syntax(ed)
    check(source2!="непонятное_слово","Actor switch leaked draft")
    page.get_by_role("button",name="Змейка №1",exact=True).click()
    ed=wait_editor(page)
    check(syntax(ed)=="непонятное_слово","Actor switch lost unaccepted code")
    reset(page,ed,"вперед")
    req=response(page,"PUT","/programs/1",lambda:page.get_by_role("button",name="Проверить и применить",exact=True).click())
    check(req.ok,"Actor cannot recover after correcting error")
    check(not page.locator(".cm-line.error-line").count(),"Stale diagnostic remained after corrected program")
    check(req.json()["board"]["tick"]==0,"Applying fixed source stepped arena")
    print("PASS demo actor switch and corrected diagnostic")

def main(args):
    from playwright.sync_api import sync_playwright
    with tempfile.TemporaryDirectory(prefix="qa-editor-edges-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            with sync_playwright() as pw:
                browser=pw.chromium.launch(headless=True,executable_path=args.browser_exe)
                try:
                    ctx=browser.new_context(viewport={"width":1366,"height":768})
                    page=ctx.new_page()
                    training(page,ctx,arena.base)
                    demo(browser.new_context(viewport={"width":1366,"height":768}).new_page(),arena.base)
                finally: browser.close()
        finally: arena.stop();arena.log.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",default=r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
    main(p.parse_args())
