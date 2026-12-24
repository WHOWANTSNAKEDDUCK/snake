"""Independent stress screenshots and geometry for standalone training."""
import argparse, tempfile, json
from pathlib import Path
from qa_v2_e2e import ROOT,Arena,Session
from qa_training_layout import select, snap, TASKS
from qa_v3_ui import set_code, switch
from playwright.sync_api import sync_playwright
VIEWS=[(1920,1080),(1750,800),(1366,768),(1280,720),(1024,600),(800,600),(844,390),(390,844)]
ISSUES=[]
SELECTORS=[".editor-panel",".editor-surface",".cm-editor",".arena-panel",".controls",".workspace-view-body",".board-frame","canvas",".training-editor-extras",".training-rule",".training-goal",".training-arena-settings",".training-progress-menu",".training-solution",".training-inline-reference",".workspace-view-tabs",".editor-toolbar"]
def metrics(page):
 return page.evaluate("""sel=>{
 const out={vh:innerHeight,vw:innerWidth,sh:document.documentElement.scrollHeight,sw:document.documentElement.scrollWidth,scrollY};
 for(const s of sel){const e=document.querySelector(s);if(!e)continue;const r=e.getBoundingClientRect();const c=getComputedStyle(e);out[s]={x:Math.round(r.x),y:Math.round(r.y),w:Math.round(r.width),h:Math.round(r.height),ch:e.clientHeight,sh:e.scrollHeight,cw:e.clientWidth,sw:e.scrollWidth,overflow:c.overflow,display:c.display};}
 return out
 }""",SELECTORS)
def capture(page,folder,name):
 page.wait_for_timeout(120)
 m=metrics(page);(folder/(name+".json")).write_text(json.dumps(m,ensure_ascii=False),encoding="utf-8")
 page.screenshot(path=str(folder/(name+".png")),animations="disabled")
 ed=m.get(".editor-surface",{}); board=m.get("canvas",{}); body=m.get(".workspace-view-body",{})
 issue=[]
 if m["sw"]>m["vw"]+1:issue.append("PAGE HORIZONTAL OVERFLOW")
 if ed.get("h",999)<180:issue.append("EDITOR COLLAPSED")
 if board.get("h",0) and board.get("y",0)+board.get("h",0)>body.get("y",0)+body.get("h",0)+1 and body.get("overflow")!="visible":issue.append("BOARD CLIPPED")
 if body.get("sw",0)>body.get("cw",0)+1:issue.append("VIEW BODY HORIZONTAL SCROLL")
 if issue:ISSUES.append((name,issue))
 print(name,"page",m["vw"],m["vh"],m["sw"],m["sh"],"editor",ed.get("h"),"board",board.get("h"),"view",body.get("h"),issue,flush=True)
def visit_dialog(page,folder,name,css):
 e=page.locator(css)
 baseline=metrics(page)[".editor-surface"]["h"]
 e.click()
 dlg=page.locator("dialog.training-accessory-dialog")
 dlg.wait_for(state="visible")
 m=metrics(page)
 if abs(m[".editor-surface"]["h"]-baseline)>2:raise AssertionError(f"dialog {css} reflows underlying editor")
 r=dlg.bounding_box();v=page.viewport_size
 if not r or r["x"] < -1 or r["y"] < -1 or r["x"]+r["width"]>v["width"]+1 or r["y"]+r["height"]>v["height"]+1:
  raise AssertionError(f"dialog overflow {css}: {r} viewport {v}")
 if css==".training-arena-settings":
  c=dlg.get_by_role("checkbox",name="Координаты",exact=True);before=c.is_checked();c.set_checked(not before);assert c.is_checked()!=before
 if css==".training-solution": assert dlg.locator("pre code").inner_text().strip()
 if css==".training-progress-menu": assert dlg.locator(".training-progress").is_visible()
 capture(page,folder,name)
 # Accessory dialogs close from both Escape and their explicit close button.
 if css in (".training-inline-reference",".training-progress-menu"):page.keyboard.press("Escape")
 else:dlg.get_by_role("button",name="Закрыть",exact=True).click()
 dlg.wait_for(state="hidden")
 assert abs(metrics(page)[".editor-surface"]["h"]-baseline)<=2
def toggle(page,css):
 e=page.locator(css)
 e.locator("summary").click()
def drag(page,where):
 h=page.locator(".workspace-divider")
 if not h.is_visible():return
 r=h.bounding_box(); w=page.locator(".workspace").bounding_box()
 x=r["x"]+r["width"]/2;y=r["y"]+min(160,r["height"]/2)
 page.mouse.move(x,y);page.mouse.down();page.mouse.move(w["x"]+w["width"]*where,y,steps=6);page.mouse.up()

def edgecases(page,folder,lab,first,fixed=False):
 # Browser zoom-equivalent layout viewports at nominal 1366x768 physical screen.
 for zoom in (.8,1,1.25,1.5):
  page.set_viewport_size({"width":round(1366/zoom),"height":round(768/zoom)})
  page.reload();select(page,lab)
  capture(page,folder,f"zoom-equivalent-{int(zoom*100)}-default")
  # Valid oversized code increases editor scroller only, not page dimensions.
  set_code(page, ("сумма = количество(еда)\n"*100)+"вперед")
  capture(page,folder,f"zoom-equivalent-{int(zoom*100)}-long-code")
  set_code(page,"неизвестная"+"а"*100)
  with page.expect_response(lambda r:r.url.endswith("/check")):
   page.get_by_role("button",name="Проверить",exact=True).click()
  capture(page,folder,f"zoom-equivalent-{int(zoom*100)}-diagnostic")
  if fixed:
   visit_dialog(page,folder,f"zoom-equivalent-{int(zoom*100)}-diagnostic-reference",".training-inline-reference")
   visit_dialog(page,folder,f"zoom-equivalent-{int(zoom*100)}-diagnostic-solution",".training-solution")
  else:
   toggle(page,".training-inline-reference");toggle(page,".training-solution")
   capture(page,folder,f"zoom-equivalent-{int(zoom*100)}-diagnostic-open")
 # Resize in-flight play at 1x, with valid lab strategy.
 page.set_viewport_size({"width":1366,"height":768})
 page.reload();select(page,lab);set_code(page,lab["solution"])
 page.get_by_role("button",name="Запустить",exact=True).click()
 page.wait_for_timeout(600);page.set_viewport_size({"width":1024,"height":600})
 page.wait_for_timeout(600);capture(page,folder,"resize-live-1024")
 page.set_viewport_size({"width":390,"height":844});page.wait_for_timeout(600);capture(page,folder,"resize-live-mobile")
 if page.get_by_role("button",name="Пауза",exact=True).count():page.get_by_role("button",name="Пауза",exact=True).click()
 page.set_viewport_size({"width":1366,"height":768});select(page,first)
 set_code(page,first["solution"])
 page.get_by_role("button",name="Запустить",exact=True).click()
 page.get_by_text("Задание выполнено!",exact=True).first.wait_for(timeout=15000)
 capture(page,folder,"success-default")
 if fixed:
  visit_dialog(page,folder,"success-reference",".training-inline-reference")
  visit_dialog(page,folder,"success-solution",".training-solution")
 else:
  toggle(page,".training-inline-reference");toggle(page,".training-solution")
  capture(page,folder,"success-open")

def main(args):
 args.screens.mkdir(parents=True,exist_ok=True)
 with tempfile.TemporaryDirectory(prefix="qa-layout-stress") as d:
  arena=Arena(Path(d),args.binary)
  try:
   arena.start();api=Session(arena.base);lab=api.call("GET","/api/training/levels/lab");lab["display_title"]="Практикум · "+TASKS["lab"]["title"]
   with sync_playwright() as pw:
    browser=pw.chromium.launch(headless=True,executable_path=args.browser)
    for w,h in ([] if args.extended else VIEWS):
     ctx=browser.new_context(viewport={"width":w,"height":h},device_scale_factor=1,has_touch=w<700,is_mobile=w<700)
     page=ctx.new_page();page.goto(arena.base+"/training");select(page,lab)
     tag=f"{w}x{h}"
     capture(page,args.screens,tag+"-default")
     if args.fixed:
      for css in (".training-inline-reference",".training-solution",".training-arena-settings",".training-progress-menu"):
       visit_dialog(page,args.screens,tag+"-"+css[1:],css)
      if page.locator(".workspace-divider").is_visible():
       for ratio, label in ((.3,"min-editor"),(.65,"max-editor")):
        drag(page,ratio);capture(page,args.screens,tag+"-"+label)
        visit_dialog(page,args.screens,tag+"-"+label+"-reference",".training-inline-reference")
     else:
      for css in (".training-inline-reference",".training-solution",".training-arena-settings",".training-progress-menu"):
       toggle(page,css)
      page.evaluate("window.scrollTo(0,0)")
      capture(page,args.screens,tag+"-all-open")
      if w>690:
       drag(page,.3);capture(page,args.screens,tag+"-min-editor-all-open")
       drag(page,.65);capture(page,args.screens,tag+"-max-editor-all-open")
      for css in (".training-inline-reference",".training-solution",".training-arena-settings",".training-progress-menu"):toggle(page,css)
     page.evaluate("window.scrollTo(0,0)")
     if w>690:drag(page,.52)
     switch(page,"Глазами змейки");capture(page,args.screens,tag+"-vision")
     switch(page,"Переменные");capture(page,args.screens,tag+"-vars")
     ctx.close()
    if args.extended:
     page=browser.new_context(viewport={"width":1366,"height":768}).new_page()
     page.goto(arena.base+"/training")
     first=api.call("GET","/api/training/levels/first");first["display_title"]="01 · "+TASKS["first"]["title"]
     edgecases(page,args.screens,lab,first,args.fixed)
    browser.close()
  finally:arena.stop();arena.log.close()
 if args.fixed and ISSUES:raise AssertionError(f'geometry defects: {ISSUES}')
if __name__=="__main__":
 p=argparse.ArgumentParser()
 p.add_argument("--extended",action="store_true")
 p.add_argument("--fixed",action="store_true")
 p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
 p.add_argument("--browser",default=r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
 p.add_argument("--screens",type=Path,default=Path(tempfile.gettempdir())/"arena-layout-stress")
 main(p.parse_args())
