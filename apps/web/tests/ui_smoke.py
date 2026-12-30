"""Local UI smoke test with synthetic data and a mocked Tauri bridge."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright

FIXTURE = """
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
            page.get_by_role("button", name="应用", exact=True).last.click()
            page.get_by_role("button", name="待办事项").click()
            assert page.get_by_text("待办聚合", exact=True).is_visible()
            page.get_by_role("button", name="通讯录", exact=True).last.click()
            page.get_by_role("button", name="添加联系人").click()
            page.get_by_label("姓名", exact=True).fill("测试联系人")
            page.get_by_role("button", name="保存", exact=True).click()
            assert page.get_by_text("测试联系人", exact=True).is_visible()
            page.reload()
            page.wait_for_load_state("networkidle")
            page.get_by_role("button", name="通讯录", exact=True).last.click()
            assert page.get_by_text("测试联系人", exact=True).is_visible()
            assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            print("四主题、重载持久化、待办入口、通讯录及窄屏检查通过")
        finally:
            browser.close()

if __name__ == "__main__":
    main()
