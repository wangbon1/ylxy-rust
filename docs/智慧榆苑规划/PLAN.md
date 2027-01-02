# 智慧榆苑轻享 个人定制版协作交接单（PLAN.md）

- **源码仓库**：`C:\Users\USER\Documents\fanzhongli\ylxy-rust`
- **工作分支**：`personal/custom`（基线 `7e89f48`；`main` 保持 `d98ff9a` 不变）
- **协作约定**：Antigravity 仅更新本 `PLAN.md`（对源码只读）；Codex 为唯一代码写入者。

---

## 当前任务：T6-Step1 — 手机端内置只读脱敏教务选课/开课菜单探测（适配仅手机登录场景）

### 背景

用户仅在 Android 手机端登录过校园网正方教务，不导出 Cookie、不在 PC 重复登录；为避免凭空猜测选课/开课查询接口，先在应用内提供一次性的**纯只读、脱敏**教务菜单探测入口，核实榆林学院正方教务真实 `gnmkdm` 与相对路径，再进入 T6-Step2 正式查询列表。

### 允许修改的文件

- `crates/ylxy-core/src/models.rs`
- `crates/ylxy-core/src/auth.rs`
- `crates/ylxy-core/src/public_services.rs`
- `crates/ylxy-core/src/sync.rs`
- `crates/ylxy-core/src/lib.rs`
- `src-tauri/src/lib.rs`
- `apps/web/src/types.ts`
- `apps/web/src/api/client.ts`
- `apps/web/src/views/TimetableView.vue`

### 禁止修改的范围

- **严禁发起任何选课、退课、提交或轮询请求**（仅发起单次 `GET /jwglxt/xtgl/index_initMenu.html` 只读页面请求）
- **严禁返回或记录任何 Cookie、学号、姓名、隐藏表单令牌或 URL 查询参数值**
- 不修改 SQLite schema（保持 `SCHEMA_VERSION = 3`）
- 不修改或推送 `main` 分支（保持 `d98ff9a`）
- 不清除手机用户数据、不弹出桌面窗口抢 PC 前台焦点

### 关键实现约束

1. **安全只读 HTML GET（`crates/ylxy-core/src/auth.rs`）**：
   - 在 `CasClient` 新增 `pub async fn jwxt_get_html(&self, path_and_query: &str) -> CoreResult<String>`，完全复用 `jwxt_post_form_json` 的 `validate_campus_url` 校验、`jwxt_reauth_epoch` 单次自动 SSO 续期与 `is_auth_expired_response`（HTTP 401/901/902/CAS 跳转）判断；遇到非 2xx 或意外重定向直接报错返回，不静默跟随任意外域跳转。
2. **数据结构与脱敏菜单解析（`models.rs` + `public_services.rs`）**：
   - `models.rs` 新增 `JwxtMenuProbeItem { pub gnmkdm: String, pub title: String, pub path: String }`（`#[serde(rename_all = "camelCase")]`）。
   - `public_services.rs` 新增 `pub fn parse_jwxt_course_menus_html(html: &str) -> Vec<JwxtMenuProbeItem>`：
     - 解析正方 V9.0 菜单 HTML 中的 `clickMenu('gnmkdm','path','title',...)`（单引号或双引号）以及带 `gnmkdm=` 的 `<a href="...">title</a>`。
     - 仅筛选标题或路径与选课/开课/课表查询相关的菜单项（关键词：`选课`、`开课`、`全校`、`课表`、`培养方案`、`教学任务`、`xsxk`、`zzxk`、`kbcx`、`bjkb`、`jxrw`）。
     - **严格脱敏**：`gnmkdm` 仅保留 ASCII 字母数字（非法或为空丢弃）；`path` 只保留问号 `?` 之前的相对路径部分（去除 scheme/host 及所有 query 参数，防止泄露学号/令牌）；`title` 去除 HTML 标签与多余空白；按 `(gnmkdm, path)` 去重并按 `gnmkdm` 排序。
3. **服务与 Tauri 命令（`sync.rs` + `src-tauri/src/lib.rs`）**：
   - `AppService::probe_jwxt_course_menus(&self) -> CoreResult<Vec<JwxtMenuProbeItem>>`：`Mock` 模式返回 2 条脱敏示例项；`YluWeb` 模式调用 `jwxt_get_html("/jwglxt/xtgl/index_initMenu.html")` 并经 `parse_jwxt_course_menus_html` 解析返回。
   - 注册 Tauri 命令 `probe_jwxt_course_menus`。
4. **前端极简只读探测入口（`types.ts` + `client.ts` + `TimetableView.vue`）**：
   - 在选课辅助沙盒内增加轻量按钮 **「检测教务开课/选课入口」**（点击单次只读调用 `api.probeJwxtCourseMenus()`，展示脱敏结果列表 `title · gnmkdm · path`，并提供 **「复制脱敏结果」** 按钮复用剪贴板逻辑，360px 窄屏无横向溢出）。
5. **Rust 单测（`crates/ylxy-core/src/lib.rs`）**：
   - 覆盖 `parse_jwxt_course_menus_html` 解析 `clickMenu('N253512','/xsxk/zzxkyzb_cxZzxkYzbIndex.html?xh=123456','自主选课')` 与 `<a href>`，断言 `path` 已剥离 `?xh=123456`、无关菜单（如修改密码/成绩录入）被过滤、重复项去重。

### 验收、构建、装机与推送步骤

1. 跑齐验收命令：
   ```powershell
   git diff --check
   node --test apps/web/tests/coursePlannerStore.test.mjs apps/web/tests/gpaSimulator.test.mjs apps/web/tests/contactsStore.test.mjs
   pnpm --dir apps/web build
   cargo test -p ylxy-core
   cargo test -p ylxy-cli
   cargo clippy --workspace --all-targets -- -D warnings
   ```
2. 显式 `git add` 上述 9 个文件在 `personal/custom` 提交 T6-Step1。
3. 执行 `.\scripts\build-android.ps1 -SigningMode dev`，记录 APK SHA-256；若真机 `8577166a` 在线且签名一致，执行 `adb -s 8577166a install -r` 保留数据覆盖安装（不清除数据）。
4. 普通推送 `git push origin personal/custom`（顺带把 `3ca2708`、`7e89f48` 及本次提交一起推送，`main` 保持 `d98ff9a` 不变）。

- **状态**：待办
