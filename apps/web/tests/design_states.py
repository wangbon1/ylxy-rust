"""Loading, missing core, boot error, keyboard and real motion duration checks."""
import json,os
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
from design_fixture import fixture
out=Path(os.environ.get('YY_EVIDENCE','design-evidence'));out.mkdir(parents=True,exist_ok=True)
with sync_playwright() as p:
    browser=p.chromium.launch(channel='msedge',headless=True)
    for dark in [False,True]:
        for mode in ['loading','boot-error','no-core']:
            page=browser.new_page(viewport={'width':360,'height':800},color_scheme='dark' if dark else 'light')
            if mode=='loading':page.add_init_script('window.__TAURI_INTERNALS__={invoke:()=>new Promise(()=>{})};')
            if mode=='boot-error':page.add_init_script('window.__TAURI_INTERNALS__={invoke:async()=>{throw new Error("本地核心测试故障")}};')
            page.goto(os.environ.get('YY_BASE_URL','http://127.0.0.1:5185'))
            viewport=page.locator('meta[name=viewport]').get_attribute('content') or ''
            assert 'user-scalable=no' not in viewport and 'maximum-scale=1' not in viewport
            icon=page.locator('link[rel=icon]').get_attribute('href')
            assert icon and page.request.get(os.environ.get('YY_BASE_URL','http://127.0.0.1:5185')+icon).status==200
            page.locator('.yy-loading' if mode=='loading' else '.yy-empty').wait_for()
            if mode!='loading':
                expect(page.get_by_role('button',name='重新读取',exact=True)).to_be_visible()
                expect(page.get_by_role('alert')).to_be_visible()
            page.screenshot(path=str(out/f'360-{dark}-{mode}.png'),full_page=True)
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
            page.close();print('PASS',dark,mode)
    page=browser.new_page(viewport={'width':360,'height':800},reduced_motion='no-preference')
    page.add_init_script('window.__TAURI_INTERNALS__={invoke:async(cmd)=>cmd==="get_bootstrap_state"?'+json.dumps(fixture())+':null};')
    page.goto(os.environ.get('YY_BASE_URL','http://127.0.0.1:5185'));page.wait_for_selector('.ui-page')
    assert 'v'+json.loads((Path(__file__).resolve().parents[1]/'package.json').read_text(encoding='utf-8'))['version'] in (page.locator('.yy-sidebar-foot').text_content() or '')
    page.get_by_role('button',name='更多',exact=True).click()
    page.get_by_role('dialog',name='更多页面').get_by_role('button',name='应用',exact=True).click()
    trigger=page.get_by_role('button',name='今日日程',exact=True);trigger.click()
    dialog=page.locator('[aria-modal=true]');dialog.wait_for()
    assert page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--yy-motion-dialog-enter').trim()")=='220ms'
    page.keyboard.press('Tab');assert dialog.evaluate('(d)=>d.contains(document.activeElement)')
    page.keyboard.press('Escape');dialog.wait_for(state='detached')
    assert trigger.evaluate('(el)=>document.activeElement===el')
    page.emulate_media(reduced_motion='reduce')
    assert page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--yy-motion-dialog-enter').trim()")=='0ms'
    page.close();print('PASS modal keyboard and reduced motion')
    for legacy,dark in [('mint',False),('sakura',False),('lavender',False),('night',True)]:
        page=browser.new_page(viewport={'width':360,'height':800},color_scheme='light')
        page.add_init_script('localStorage.setItem("ylxy-theme",'+json.dumps(legacy)+');window.__TAURI_INTERNALS__={invoke:async(cmd)=>cmd==="get_bootstrap_state"?'+json.dumps(fixture())+':null};')
        page.goto(os.environ.get('YY_BASE_URL','http://127.0.0.1:5185'));page.wait_for_selector('.ui-page')
        assert 'v'+json.loads((Path(__file__).resolve().parents[1]/'package.json').read_text(encoding='utf-8'))['version'] in (page.locator('.yy-sidebar-foot').text_content() or '')
        assert page.evaluate("document.documentElement.classList.contains('dark')")==dark
        page.reload();page.wait_for_selector('.ui-page')
        assert page.evaluate("document.documentElement.classList.contains('dark')")==dark
        page.get_by_role('button',name='更多',exact=True).click()
        assert page.evaluate('window.__ylxyHandleBack()') is True
        page.get_by_role('dialog',name='更多页面').wait_for(state='hidden')
        page.get_by_role('button',name='更多',exact=True).click()
        page.get_by_role('dialog',name='更多页面').get_by_role('button',name='设置',exact=True).click()
        page.emulate_media(color_scheme='dark')
        page.get_by_role('button',name='跟随系统',exact=True).click()
        assert page.evaluate("document.documentElement.classList.contains('dark')") is True
        page.emulate_media(color_scheme='light');page.wait_for_timeout(100)
        assert page.evaluate("document.documentElement.classList.contains('dark')") is False
        page.close();print('PASS legacy theme and native-back bridge',legacy)
    browser.close()
