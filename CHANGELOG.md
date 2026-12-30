# Changelog

本项目版本变更记录遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 规范。

## [Unreleased]

### Added
- 补充开源公开仓库全套文档：`README.md`、`DISCLAIMER.md`（非官方与高校合规免责声明）、`SECURITY.md`（安全声明与漏洞披露政策）、`LICENSE`（MIT）与 `CHANGELOG.md`。
- `scripts/build-android.ps1` 支持按本机 `$CARGO_HOME` 与 `Cargo.lock` 自动生成 `tauri.settings.gradle`，消除跨设备路径依赖。

## [0.1.0] - 2026-12-29

### Added
- **核心引擎（`ylxy-core` / `ylxy-cli`）**：离线优先 SQLite（`PRAGMA user_version` 事务化迁移）、GPA 多制式估算、考试 `.ics` 日历导出、原子快照导出及 24 项单元测试。
- **真实校园协议适配**：
  - `cas.yulinu.edu.cn` Dave Shapiro RSA + 图形验证码登录流程。
  - `newportal.yulinu.edu.cn:4106` 通知、待办、轻应用目录及单周课表兜底。
  - `jwxt.yulinu.edu.cn` 整学期课表（支持单双周/跳跃周次串）、作息时间（`xskbcx_cxRjc.html`）、成绩与考试查询，并支持 6 模块分模块容错同步。
- **跨端应用（Windows & Android）**：
  - Tauri 2.0 + Vue 3 / Tailwind v4 原创 Miku 晶透磨砂玻璃双主题 UI（「初音晴空」/「星夜舞台」）、原创纯本地 SVG 饰件（`MikuDecor.vue` / `MikuIcons.vue`）及轻量本地 WebP 壁纸（约 40 KB）。
  - Android 零引擎原生桌面课程表小组件与干净系统 WebView 轻应用容器。
- **工程可复现性**：添加 `rust-toolchain.toml`，重写 `scripts/build-windows.ps1` 与 `scripts/build-android.ps1`（严格退出码校验、构建前清理旧产物、输出 `SHA-256`、开发/发布签名分离）。

### Fixed
- 修复 LightningCSS 裁剪标准 `backdrop-filter` 以及 unlayered CSS 覆盖 Tailwind v4 `border-l-*` 的视觉缺陷。
- 修复 `snapshot_cookies()` 中 `host-only` Cookie（如 `JSESSIONID`）漏存的问题。
- 修复 Android Edge-to-Edge 下 `pt-2` 覆盖 `.safe-top` 及挖孔/状态栏重叠顶栏问题，改为原生 `WindowInsetsCompat` 动态注入安全区并同步适配原生登录/轻应用顶栏。
- 修复正方教务 AJAX 会话过期返回自定义 `HTTP 901/902` 未识别的问题，以及 Android 网页认证兜底未同步正方教务会话的缺陷。
- 修复三段式 `term_id`（如 `2026-2027-1`）解析错误与周课表误标整学期位图的问题。
- 提升前端全站对比度至 WCAG AA ≥ 4.5:1，移除高频滚动列表项重复 `backdrop-filter`，补齐 `<button>` / `<label>` / `role="dialog"` / `Escape` 焦点恢复与动态节次。

### Security
- 接入 Windows DPAPI 与 AndroidKeyStore（同步 `.commit()` + `KeyInfo` 安全级别检测）包裹 AES-256-GCM 密钥，数据库内不存放任何密钥材料。
- 移除前端明文 Cookie 导出与导入接口，Android 轻应用与网页认证均改用 128 位单次随机 JNI 令牌隔离。
- 固化内置主机信任锚并实施全跳重定向校验，杜绝配置循环信任。
- 启用严格 CSP，全站零外部 CDN 资源。
- 仓库公开前完成全量敏感信息与大文件审计，排除 `.har`、`.db`、`.keystore`、`.dpapi`、`.apk`、`.exe` 及本机绝对路径。
