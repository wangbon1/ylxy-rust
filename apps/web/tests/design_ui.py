"""Design integration audit using isolated data; never connects campus services."""
import json, os
from pathlib import Path
from browser_ui import fixture
from playwright.sync_api import sync_playwright

OUT = Path(os.environ.get('YY_EVIDENCE', 'design-evidence'))
OUT.mkdir(parents=True, exist_ok=True)
LABELS = ['课表', '教务', '门户', '应用', '通讯录', '设置']

def run():
    results = []
    with sync_playwright() as p:
        browser = p.chromium.launch(channel='msedge', headless=True)
        for width in [320, 360, 412, 768, 1440]:
            for dark in [False, True]:
                for state in ['empty', 'long', 'degraded']:
                    page = browser.new_page(viewport={'width': width, 'height': 900}, color_scheme='dark' if dark else 'light', reduced_motion='reduce')
                    errors = []
                    page.on('pageerror', lambda e: errors.append(str(e)))
                    data = fixture(state == 'long')
                    responses = {'get_bootstrap_state': data,
                        'fetch_library_overview': dict(hotLoans=[],newBooks=[],hotKeywords=[],totalHotLoans=0,source='mock'),
                        'fetch_ywtb_catalog': dict(departmentsCount=0,services=[],hotServices=[],totalHandled=0,todayApply=0,source='mock'),
                        'fetch_school_intro': dict(bannerUrl=None,modules=[],source='mock'),
                        'fetch_campus_directory': dict(items=[],source='mock',sourceUrl='')}
                    page.add_init_script('window.__responses=' + json.dumps(responses,ensure_ascii=True) + ';window.__TAURI_INTERNALS__={invoke:async(cmd)=>{if(' + json.dumps(state) + '==="degraded"&&cmd!=="get_bootstrap_state")throw new Error("测试：服务暂不可用");return window.__responses[cmd]??null;}};')
                    page.goto('http://127.0.0.1:5173')
                    page.wait_for_selector('.ui-page')
                    assert page.evaluate("document.documentElement.classList.contains('dark')") == dark
                    for label in LABELS:
                        if width < 768:
                            page.get_by_role('button',name='更多',exact=True).click()
                            page.get_by_role('dialog',name='更多页面').get_by_role('button',name=label,exact=True).click()
                        else:
                            page.get_by_role('navigation',name='主导航').get_by_role('button',name=label,exact=True).click()
                        page.wait_for_timeout(60)
                        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'), (width,dark,state,label)
                        tiny = page.evaluate("""Array.from(document.querySelectorAll('.yy-app *')).filter(el=>el instanceof HTMLElement&&el.childElementCount===0&&el.innerText.trim()&&el.getClientRects().length&&parseFloat(getComputedStyle(el).fontSize)<12).map(el=>el.tagName+':'+el.className)""")
                        assert not tiny, (width,dark,state,label,tiny)
                        if state=='long':
                            page.screenshot(path=str(OUT/f'{width}-{dark}-{label}.png'),full_page=True)
                        if label == '应用':
                            for shortcut in ['今日日程','空闲教室','图书馆排行/检索','一网通办目录','学校简介']:
                                trigger=page.get_by_role('button',name=shortcut,exact=True)
                                trigger.click()
                                dialog=page.locator('[aria-modal="true"]')
                                dialog.wait_for(state='visible')
                                page.wait_for_timeout(80)
                                assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),(width,shortcut)
                                assert dialog.evaluate('(d)=>d.contains(document.activeElement)'),('focus',shortcut)
                                if width==360 and state in ['long','degraded']:
                                    page.screenshot(path=str(OUT/f'{width}-{dark}-{state}-{shortcut.replace("/","-")}.png'),full_page=True)
                                page.keyboard.press('Escape')
                                dialog.wait_for(state='detached')
                                assert trigger.evaluate('(el)=>document.activeElement===el'),('restore',shortcut)
                    assert not errors, errors
                    results.append(dict(width=width,dark=dark,state=state,pages=6,modals=5,status='PASS'))
                    page.close()
                    print('PASS',width,dark,state)
        browser.close()
    (OUT/'browser-results.json').write_text(json.dumps(results,ensure_ascii=False,indent=2),encoding='utf-8')

if __name__=='__main__': run()
