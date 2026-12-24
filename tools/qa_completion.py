"""Actual Edge smoke for CodeMirror completion keys in training and demo."""
import argparse
from pathlib import Path
import tempfile
from qa_v2_e2e import ROOT,Arena,Session,check

def syntax(editor):
    return "\n".join(editor.locator(".cm-line").all_text_contents())

def reset(page,editor,source=""):
    editor.click()
    editor.press("Escape")
    editor.press("ControlOrMeta+a")
    editor.press("Backspace")
    if source: page.keyboard.insert_text(source)

def shown(page):
    popup=page.locator(".cm-tooltip-autocomplete")
    popup.wait_for(state="visible")
    return popup

def picked(popup):
    li=popup.locator("li[aria-selected=true]")
    li.wait_for()
    return li.locator(".cm-completionLabel").inner_text()

def prefix(page,editor,value):
    reset(page,editor)
    page.keyboard.insert_text(value)
    return shown(page)

def run_editor(page,commands):
    editor=page.get_by_role("textbox",name="Код алгоритма",exact=True)
    editor.wait_for()
    popup=prefix(page,editor,"нале")
    check(picked(popup)=="налево","unexpected Cyrillic prefix completion")
    editor.press("Tab")
    check(syntax(editor)=="налево","Tab did not accept selected word exactly")
    popup.wait_for(state="hidden")
    popup=prefix(page,editor,"на")
    first=picked(popup); editor.press("ArrowDown"); second=picked(popup)
    check(second!=first,"ArrowDown did not select another option")
    expected=next((c["example"] for c in commands if second=="Пример: "+c["name"]),second)
    editor.press("Tab")
    check(syntax(editor)==expected,f"Tab did not accept highlighted option {second}: {syntax(editor)!r}")
    popup.wait_for(state="hidden")
    popup=prefix(page,editor,"Пример")
    expected=None
    for _ in range(25):
        label=picked(popup)
        source=next((c["example"] for c in commands if label=="Пример: "+c["name"]),None)
        if source and "\n" in source:
            expected=source; break
        editor.press("ArrowDown")
    check(expected,"no multiline completion example offered")
    editor.press("Tab")
    check(syntax(editor)==expected,"Tab added indentation / omitted multiline example")
    popup.wait_for(state="hidden")
    popup=prefix(page,editor,"еда[0].")
    labels=popup.locator(".cm-completionLabel").all_text_contents()
    check("x" in labels and "y" in labels,"property completions missing x/y")
    for _ in range(len(labels)+2):
        label=picked(popup)
        if label=="y": break
        editor.press("ArrowDown")
    check(picked(popup)=="y","could not choose property y")
    editor.press("Tab")
    check(syntax(editor)=="еда[0].y","Tab property replacement failed")
    popup=prefix(page,editor,"вп")
    expected=picked(popup)
    editor.press("Enter")
    check(syntax(editor)==expected,"Enter not accepting visible completion")
    popup.wait_for(state="hidden")
    popup=prefix(page,editor,"нале")
    editor.press("Escape")
    popup.wait_for(state="hidden")
    check(syntax(editor)=="нале","Escape altered source")
    editor.press("Tab")
    check(syntax(editor)=="    нале","Tab without popup did not indent")
    editor.press("Shift+Tab")
    check(syntax(editor)=="нале","Shift-Tab didn't remove indentation")
    print("PASS Cyrillic completion: instant Tab, selected option, multiline, properties, Enter, Escape, Tab/Shift-Tab indentation")

def main(args):
    from playwright.sync_api import sync_playwright
    with tempfile.TemporaryDirectory(prefix="qa-completion-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            api=Session(arena.base)
            with sync_playwright() as pw:
                launch={"headless":True}
                if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
                browser=pw.chromium.launch(**launch)
                try:
                    page=browser.new_context(viewport={"width":1366,"height":768}).new_page()
                    page.goto(arena.base+"/training")
                    page.get_by_label("Уровень").select_option("lab")
                    page.get_by_role("heading",name="Лаборатория · классическое выживание").wait_for()
                    commands=api.call("GET","/api/training/levels/lab")["commands"]
                    run_editor(page,commands)
                    print("PASS /training editor")
                    demo=browser.new_context(viewport={"width":1366,"height":768}).new_page()
                    demo.goto(arena.base+"/demo")
                    demo.locator("canvas").first.wait_for()
                    commands=api.call("GET","/api/demo/defaults")["commands"]
                    run_editor(demo,commands)
                    print("PASS /demo editor")
                finally: browser.close()
        finally: arena.stop(); arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    main(p.parse_args())
