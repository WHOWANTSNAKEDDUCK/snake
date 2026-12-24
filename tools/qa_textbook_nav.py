"""Local browser smoke for textbook active chapter, anchors and sticky mobile selector."""
import argparse
from pathlib import Path
import tempfile
from qa_v2_e2e import ROOT,Arena,check

def active(page,chapter):
    page.wait_for_function("(id)=>{const a=[...document.querySelectorAll('.book-sidebar a[aria-current=location]')];return a.length===1 && a[0].getAttribute('href')==='#'+id}",arg=chapter)
    check(page.locator(".book-sidebar a[aria-current=location]").count()==1,"multiple active chapter links")
def go_scroll(page,id,offset=100):
    page.evaluate("({id,offset})=>{const el=document.getElementById(id);window.scrollTo(0,el.getBoundingClientRect().top+window.scrollY-offset);}",{"id":id,"offset":offset})
def width(page):
    check(page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"),"horizontal overflow")
def desktop(page,base):
    page.goto(base+"/textbook")
    active(page,"start")
    width(page)
    go_scroll(page,"loops")
    active(page,"loops")
    page.locator('.book-sidebar a[href="#arrays"]').click()
    active(page,"arrays")
    check(page.url.endswith("#arrays"),"click did not update hash")
    page.goto(base+"/textbook#variables")
    active(page,"variables")
    check(page.locator("#variables h2").bounding_box()["y"]<220,"direct anchor not scrolled into view")
    page.evaluate("window.scrollTo(0,document.documentElement.scrollHeight)")
    active(page,"reference")
    width(page)
    print("PASS desktop: initial chapter, manual scroll, clicked chapter, direct hash, last chapter")
def mobile(page,base):
    page.goto(base+"/textbook")
    active(page,"start")
    selector=page.get_by_label("Текущая глава",exact=True)
    selector.wait_for()
    check(selector.input_value()=="start","wrong mobile initial chapter")
    go_scroll(page,"loops",100)
    active(page,"loops")
    check(selector.input_value()=="loops","manual mobile scroll did not update selector")
    bar=page.locator(".book-mobile-chapter").bounding_box()
    check(bar and 0<=bar["y"]<=2,"mobile chapter bar not sticky")
    selector.select_option("arrays")
    active(page,"arrays")
    page.wait_for_function("location.hash==='#arrays'")
    heading=page.locator("#arrays h2").bounding_box()
    bar=page.locator(".book-mobile-chapter").bounding_box()
    check(heading["y"]>=bar["y"]+bar["height"]-2 and heading["y"]<220,f"chapter title obscured by sticky selector {heading} {bar}")
    width(page)
    page.goto(base+"/textbook#variables")
    active(page,"variables")
    check(selector.input_value()=="variables","direct mobile hash wrong")
    page.evaluate("window.scrollTo(0,document.documentElement.scrollHeight)")
    active(page,"reference")
    check(selector.input_value()=="reference","last mobile chapter wrong")
    width(page)
    print("PASS mobile: sticky selector, manual scroll, selector jump/no overlap, direct hash and last chapter")
def main(args):
    from playwright.sync_api import sync_playwright
    with tempfile.TemporaryDirectory(prefix="qa-book-nav-") as directory:
        arena=Arena(Path(directory),args.binary)
        try:
            arena.start()
            with sync_playwright() as pw:
                launch={"headless":True}
                if args.browser_exe: launch["executable_path"]=str(args.browser_exe)
                browser=pw.chromium.launch(**launch)
                try:
                    desktop(browser.new_context(viewport={"width":1366,"height":768}).new_page(),arena.base)
                    mobile(browser.new_context(viewport={"width":390,"height":844},is_mobile=True,has_touch=True).new_page(),arena.base)
                finally: browser.close()
        finally: arena.stop();arena.log.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",type=Path,default=ROOT/"target"/"debug"/"arena-server.exe")
    p.add_argument("--browser-exe",type=Path)
    main(p.parse_args())
