"""Local UI smoke test. Requires Python Playwright and Microsoft Edge."""
import json
from playwright.sync_api import sync_playwright

def fixture(long_course=False):
    courses = []
    if long_course:
        from datetime import date
        today = date.today()
        start = today.toordinal() - today.weekday()
        courses = [dict(id="long", termId="test", name="超长课程名称与跨学科软件工程设计实践课程" * 3,
                        teacher="教师姓名", location="教学楼一号楼第四百零一教室",
                        dayOfWeek=today.isoweekday(), startSection=1, sectionSpan=2,
                        weeksBitmap=1, colorIndex=0, note="")]
        term = dict(termId="test", label="测试学期", startDate=date.fromordinal(start).isoformat(), totalWeeks=18, isCurrent=True)
    else:
        term = None
    return dict(auth=dict(loggedIn=False, studentId=None, displayName=None, mode="ylu_web",
                          cookieCount=0, lastSyncAt=None, keyBackend="test"),
                endpoints=dict(portalBase="", campusBase="", casLoginUrl="", webvpnPrefix=None, allowedHosts=[]),
                timetable=dict(term=term, terms=[term] if term else [], currentWeek=1, courses=courses,
                               sectionTimes=[dict(section=1, start="08:00", end="08:45")]),
                scores=[], gpa=dict(scale="standard4", gpa=0, weightedAvgScore=0, totalCredits=0,
                                    passedCredits=0, courseCount=0, excludedCount=0),
                exams=[], notifications=[], todos=[], lightApps=[], widgetSnapshotPath=None,
                widgetUpdatedAt=None, dbPath="test", moduleStatuses=[])

def run():
    with sync_playwright() as p:
        browser = p.chromium.launch(channel="msedge", headless=True)
        try:
            for width, dark, long_course in [(320, False, False), (360, True, True), (768, False, True)]:
                page = browser.new_page(viewport={"width": width, "height": 800},
                                        color_scheme="dark" if dark else "light")
                errors = []
                page.on("pageerror", lambda err: errors.append(str(err)))
                state = json.dumps(fixture(long_course), ensure_ascii=True)
                page.add_init_script("window.__TAURI_INTERNALS__ = { invoke: async (cmd) => cmd === 'get_bootstrap_state' ? " + state + " : null };")
                page.goto("http://127.0.0.1:5173")
                page.wait_for_load_state("networkidle")
                page.wait_for_selector(".ui-page")
                assert page.evaluate("document.documentElement.classList.contains('dark')") == dark
                assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth"), f"overflow at {width}"
                if width < 768:
                    page.get_by_role("button", name="更多", exact=True).click()
                    page.get_by_role("dialog", name="更多页面").get_by_role("button", name="设置", exact=True).click()
                    page.get_by_label("底栏设置").locator("select").first.select_option("apps")
                    page.reload()
                    page.wait_for_load_state("networkidle")
                    assert page.locator("nav[aria-label='底部导航']").get_by_role("button", name="应用", exact=True).count() == 1
                    page.locator("nav[aria-label='底部导航']").get_by_role("button", name="更多", exact=True).click()
                    page.get_by_role("dialog", name="更多页面").get_by_role("button", name="通讯录", exact=True).click()
                    assert page.get_by_text("校园通讯录", exact=True).count() >= 1
                    for label in ["教务", "门户", "应用", "设置", "课表"]:
                        page.get_by_role("button", name="更多", exact=True).click()
                        page.get_by_role("dialog", name="更多页面").get_by_role("button", name=label, exact=True).click()
                        assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth"), f"overflow: {label}"
                assert not errors, errors
                page.close()
                print(f"PASS width={width} dark={dark} long_course={long_course}")
        finally:
            browser.close()

if __name__ == "__main__":
    run()
