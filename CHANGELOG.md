# Changelog

本项目版本变更记录遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 规范。

## [Unreleased]

## [0.2.6] - 2027-01-02

### Changed
- 居中课表刷新图标，避免窄屏按钮内图标偏左。

### Tests
- 增加会话过期后的离线缓存与退出重开回归测试。

## [0.2.5] - 2027-01-01

### Changed
- 普通版采用已验收的校园浅深色设计令牌、书页品牌图标、统一组件与实体内容底板。
- 移动导航调整为三项与“更多”，平板及桌面采用侧栏；统一键盘焦点、遮罩、加载与错误提示和减弱动态。
- Android 原生工具栏、启动器多密度/单色图标及桌面小组件同步升级；小组件按尺寸和字体大小调整内容预算。
- 更新 Windows 多尺寸应用图标。保留普通版现有业务功能和认证、数据库、同步协议。

## [0.2.4] - 2026-12-31

### Added
- 接入已核验「校园地图」公开免登入口（高德地图 `https://m.amap.com/detail/index/poiid=B03900000C`，零 Cookie 系统浏览器打开），并将 `校园地图` 移出待接入清单（`PENDING_CAMPUS_SERVICES` 精简至 4 项）。
- 接入移动校园公开免 Cookie「学校简介」接口（`http://m.yulinu.edu.cn:8080/mobileapi_ydxy/open/schoolIntro/index` 及 4 个白名单子模块：校旗、学校精神、校训、学校简介），服务端使用 `scraper` 提取纯文本段落，前端零 `v-html` 安全展示。
- 空闲教室弹窗新增实测校区下拉选择（校本部 `1`、科创校区 `10`、榆林师范 `4` 等 10 项）与常用楼号代码提示。

### Changed
- 依据统一门户（`newportal.yulinu.edu.cn:4106`）实测结果，将「研究生系统」内置入口切换至正式 CAS SSO 入口 `http://yjsgl.yulinu.edu.cn/api/casLogin/yulin`（实测 302 跳转 `cas.yulinu.edu.cn`）。
- 依据图书馆个人中心（`mfindyulinu.libsp.cn` / `findyulinu.libsp.cn`）实测结果，补充说明「无独立借阅报告页，个人中心含当前借阅、借阅历史与借阅统计图表」。

### Fixed
- 修复正方教务 V9.0 空闲教室实网查询协议：`parse_jwxt_free_classrooms_json` 优先读取实网键名 `totalResult`（兼容回退 `totalCount`），查询表单补全 `xqh_id`、`gnmkdm=N2155`、`queryModel.sortName=cdbh`、`queryModel.sortOrder=asc` 及空过滤字段，并放宽中文楼号代码校验（如 `逸`、`联`、`操场`）。

## [0.2.3] - 2026-12-30

### Fixed
- 修复 5G/代理出口访问党政办公开黄页（`dzbgs.yulinu.edu.cn`）被校内 IP 限制重定向 `HTTP 302 -> auth.htm` 导致公开黄页加载失败的问题：新增实时抓取成功自动缓存至 SQLite（`dzbgs_cached`）及 26 项实测公开机构座机/官方信箱内置离线快照（`dzbgs_builtin_snapshot`，零手机号/零个人隐私）三级回退，并在通讯录页明确标注当前数据来源。

## [0.2.2] - 2026-12-30

### Fixed
- 修正「研究生系统」内置入口指向 HTTP 200 落地门户（`http://yjsgl.yulinu.edu.cn/`），解决直连 `/api/casLogin/yulin` 返回 404/500 的问题。
- 修复网页认证重登录后 Cookie 持续累加与 `/jwglxt` / `/jwglxt/` 路径重复导致旧 `JSESSIONID` 污染会话的问题（改为先校验后原子清空替换，并统一规范化路径与去重）。
- 修复 Android 端重登过频与会话易掉：保留 `cas.yulinu.edu.cn` 长效 `TGC` 以实现 1–2 秒免密续期（顶栏新增「切换账号」与错误横幅「一键续期」按钮，登出与切模式仍彻底清空 Cookie）；轻应用访问门户/教务后经严格限域的原生 JNI 后台同步刷新 Cookie（JS 零接触）。
- 修复门户新公告导致数组下标顺延、已读通知重新变回红点的问题（通知与待办改为内容稳定哈希 ID，并在 `ylu_web` 同步时按 `id → url → (title, published_at/due_at)` 安全保留已读/完成状态）。

## [0.2.1] - 2026-12-30

### Added
- 升级 `scripts/version.ps1` 支持 `-Sync`、`-Check`、`-RequireAndroidGenerated`、`-CheckChangelog` 与 `-Set`，新增 `Cargo.lock`（`ylxy-core` / `ylxy-cli` / `ylxy-app`）及 Android `assets/tauri.conf.json` 版本一致性校验；根 `package.json` 新增 `version:check` 与 `version:sync` 脚本。
- `ylxy-cli` 接入 `--version` 参数并在 `check-config` 中输出版本号；前端通过 `vite.config.ts` 从 `package.json` 动态注入 `__APP_VERSION__` 并在设置页与侧栏底部展示。
- `scripts/build-android.ps1` 新增签后 `aapt2 dump badging` 清单校验，确保签出 APK 的 `versionName` 与 `versionCode` 严格匹配 `Cargo.toml`；`scripts/build-windows.ps1` 构建后输出 EXE 的 `ProductVersion` 与 `FileVersion`。

### Changed
- 将 `Cargo.toml` `[workspace.package] version` 确立为全仓唯一版本权威源，构建前自动同步并校验所有受管与 Android 生成文件。

### Fixed
- 修复 `src-tauri/gen/android/app/src/main/assets/tauri.conf.json` 仍残留旧版本号 `0.1.0` 的问题。
- 移除 `src-tauri/gen/android/app/build.gradle.kts` 中缺失 `tauri.properties` 时的静默兜底值（`"1"` / `"0.1.0"`），改为快速失败并提示执行 `scripts/version.ps1 -Sync`。

## [0.2.0] - 2026-12-30

### Added
- **已核验校园服务注册表**：统一维护 Builtin 服务元数据与双通道启动策略——教务系统、研究生系统、一网通办走 `InApp` 校内免登通道；后勤报修、我的借阅、图书馆统一检索、学习通、学院邮箱、网上办事大厅介绍走零 Cookie 系统浏览器通道（保留 `public-guide:network-repair` 别名）。
- **图书馆公开服务**：接入 `findyulinu.libsp.cn` 借阅排行（Top 30/145）、新书通报、馆藏统一检索与热搜 Top 10 关键词。
- **一网通办公开办事目录**：接入 `ywtb.yulinu.edu.cn:5206` 29 个部门、66 项公开服务、热门办事与累计/今日办理统计。
- **空闲教室查询**：按标准正方教务 V9.0 协议接入 `cdjy_cxKxcdlb.html` 周次/节次位图查询与前端筛选弹窗。
- **「今日日程」本地聚合弹窗**：基于本地已同步课表、未来 7 天考试与待办自动聚合展示。
- **校方公开办公电话黄页**：同步 `dzbgs.yulinu.edu.cn` 机构座机与书记/校长信箱，并与「我的本地联系人」分区共存、互不影响。
- **工程与 CLI**：新增统一版本管理脚本 `scripts/version.ps1`（构建前自动校验 5 处版本号与 `versionCode` 一致）；新增 `ylxy-cli` 只读探测/冒烟子命令（`light-apps`、`probe-jwxt-classrooms`、`library-hot`、`campus-directory`、`ywtb-catalog`）；补充 `README.md` 章节导航、离线演示步骤与全套开源文档（`DISCLAIMER.md`、`SECURITY.md`、`LICENSE`、`CHANGELOG.md`）。
- **Android 自动化**：`scripts/build-android.ps1` 支持按本机 `$CARGO_HOME` 与 `Cargo.lock` 自动生成 `tauri.settings.gradle`，消除跨设备路径依赖。

### Changed
- 收敛轻应用内置入口至 `ylxy-core` 单一真源（`open_light_app` 移除硬编码路由），优化校园服务分组并将待接入清单从 16 项精简至 5 项（借阅报告、校园接诉即办、问卷调查、同学寄语、校园地图）。
- 支持 `sync_all` 并发同步与会话过期单飞续期，Android 端 `ylu_web` 默认优先引导网页认证兜底。

### Fixed
- 修复演示/实网模式双向隔离与旧版 mock 残留数据自愈清理问题。
- 修复正方成绩/考试请求头与 `sortName` 空格编码对齐问题。
- 修复门户单周课表覆盖整学期缓存的问题（改为 `ModuleFetch::Degraded`）及 `sanitize_term_start_date` 开学日期自愈。
- 修复 Android 状态栏/底部安全区滚动穿帮、课表冲突列展示及模态弹窗焦点陷阱与关闭恢复。
- 修正过时的成绩/考试未适配提示文案，并补齐 `59.75.98.3` 与 `192.168.*` 内网错误识别。

### Security
- SQLite 升级至 `PRAGMA user_version = 3`，Cookie 采用 AES-256-GCM 全属性行级 AAD (`v2`) 绑定并对旧版 `v0`/`v1` 数据透明升级。
- 强化双通道轻应用隔离，并在 `LightAppActivity` 中对齐 Rust 端口范围与 RFC 4291 私网校验。
- 公开服务使用独立零 Cookie HTTP/1.1 客户端（禁止重定向），绝不共享 `CasClient` 会话；校方黄页解析强制拦截 11 位手机号防止 PII 落库或展示；`network_security_config.xml` 保持仅 debug 允许 `localhost`。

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
