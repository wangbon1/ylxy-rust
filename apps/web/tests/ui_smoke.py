"""Local UI smoke test with synthetic data and mocked Tauri + Android widget bridges."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright

FIXTURE = """
window.__widgetPrefsCalls = [];
window.__permSettingsCalls = 0;
window.__appThemeCalls = [];
window.__refreshCalls = 0;
window.__pinResult = 'permission:小米/澎湃OS 未开启「桌面快捷方式」权限，系统拦截了添加弹窗。请点击下方「去开启权限」允许后再试';
window.__widgetPrefsState = { theme: 'follow_app', opacity: 90 };

window.__TAURI_INTERNALS__ = {
  invoke: async (command) => {
    if (command === 'get_bootstrap_state') return {
      auth: { loggedIn: true, mode: 'ylu_web', lastSyncAt: null },
      endpoints: { allowedHosts: [] },
      timetable: { term: null, terms: [], currentWeek: 1, courses: [], sectionTimes: [] },
      scores: [], exams: [], notifications: [], todos: [], lightApps: [],
      gpa: { scale: 'standard4', gpa: 0, weightedAvgScore: 0, totalCredits: 0,
        passedCredits: 0, courseCount: 0, excludedCount: 0 },
      moduleStatuses: [], dbPath: 'test', widgetUpdatedAt: null
    };
    return null;
  }
};

window.YlxyAndroid = {
  openLightAppByToken: () => 'ok',
  openAuthWebView: () => {},
  refreshWidget: () => { window.__refreshCalls += 1; },
  setAppTheme: (themeId) => { window.__appThemeCalls.push(themeId); },
  getWidgetPrefsJson: () => JSON.stringify(window.__widgetPrefsState),
  setWidgetPrefs: (themeId, opacity) => {
    window.__widgetPrefsState = { theme: themeId, opacity };
    window.__widgetPrefsCalls.push({ themeId, opacity });
    return 'ok';
  },
  requestPinWidget: () => window.__pinResult,
  openAppPermissionSettings: () => { window.__permSettingsCalls += 1; return 'ok'; },
  consumePendingTab: () => '',
};
"""

def main():
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            headless=True,
        )
        try:
            page = browser.new_page(viewport={"width": 360, "height": 800})
            page.add_init_script(FIXTURE)
            page.goto("http://127.0.0.1:5179")
            page.wait_for_load_state("networkidle")
            page.get_by_role("button", name="设置", exact=True).last.click()
            for name, theme in [
                ("初音晴空", "mint"), ("樱雾晨光", "sakura"),
                ("薰衣星河", "lavender"), ("星夜舞台", "night"),
            ]:
                page.get_by_role("region", name="外观主题").get_by_role("button", name=name, exact=True).click()
                assert page.locator("html").get_attribute("data-theme") == theme
                assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
                if os.environ.get("YLXY_SCREENSHOT_DIR"):
                    directory = Path(os.environ["YLXY_SCREENSHOT_DIR"])
                    directory.mkdir(parents=True, exist_ok=True)
                    page.screenshot(path=str(directory / (theme + ".png")), full_page=True)
                page.reload()
                page.wait_for_load_state("networkidle")
                assert page.locator("html").get_attribute("data-theme") == theme
                page.get_by_role("button", name="设置", exact=True).last.click()

            # Widget appearance & pinning checks
            widget_section = page.get_by_role("region", name="桌面小组件外观")
            for label in ["樱雾晨光", "星夜舞台", "跟随应用"]:
                widget_section.get_by_role("button", name=label).click()
                assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            widget_section.get_by_role("button", name="轻透 55%").click()
            widget_section.get_by_role("button", name="清晰 95%").click()
            calls = page.evaluate("window.__widgetPrefsCalls")
            assert {"themeId": "sakura", "opacity": 90} in calls
            assert {"themeId": "night", "opacity": 90} in calls
            assert {"themeId": "follow_app", "opacity": 55} in calls
            assert {"themeId": "follow_app", "opacity": 95} in calls

            # Pin blocked by MIUI permission -> warning banner + permission button
            widget_section.get_by_role("button", name="一键添加到桌面").click()
            assert widget_section.get_by_text("桌面快捷方式").first.is_visible()
            perm_btn = widget_section.get_by_role("button", name="去开启「桌面快捷方式」权限")
            assert perm_btn.is_visible()
            perm_btn.click()
            assert page.evaluate("window.__permSettingsCalls") == 1

            # Pin allowed -> info banner
            page.evaluate("window.__pinResult = 'ok'")
            widget_section.get_by_role("button", name="一键添加到桌面").click()
            assert widget_section.get_by_text("已请求添加到桌面").is_visible()

            # Deep-link callback switching tabs
            page.evaluate("window.__onYlxyOpenTab('todos')")
            assert page.get_by_text("待办聚合", exact=True).is_visible()
            page.evaluate("window.__onYlxyOpenTab('academic')")
            assert page.get_by_text("成绩与考试", exact=True).first.is_visible()

            page.get_by_role("button", name="应用", exact=True).last.click()
            page.get_by_role("button", name="待办事项").click()
            assert page.get_by_text("待办聚合", exact=True).is_visible()
            page.get_by_role("button", name="通讯录", exact=True).last.click()
            page.get_by_role("tab", name="我的本地联系人").click()
            page.get_by_role("button", name="添加联系人").click()
            page.get_by_label("姓名", exact=True).fill("测试联系人")
            page.get_by_role("button", name="保存", exact=True).click()
            assert page.get_by_text("测试联系人", exact=True).is_visible()
            page.reload()
            page.wait_for_load_state("networkidle")
            page.get_by_role("button", name="通讯录", exact=True).last.click()
            page.get_by_role("tab", name="我的本地联系人").click()
            assert page.get_by_text("测试联系人", exact=True).is_visible()
            assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            print("四主题、小组件外观/透明度/权限引导/深链跳转、待办入口、通讯录及窄屏检查全部通过")
        finally:
            browser.close()

if __name__ == "__main__":
    main()
