# 智慧榆苑轻享 (`ylxy-rust`)

> [!IMPORTANT]
> **非官方与合规声明（Unofficial Project）**
> 本项目为个人开源学习与跨端工程实践项目，**与榆林学院（Yulin University）及任何校园软件厂商（如联奕科技、正方软件等）无任何官方关联、授权、背书或隶属关系**。
> 项目仅在用户本人完成官方统一身份认证后，以低频只读方式访问本人名下标准 Web 页面数据，**不脱壳、不逆向官方商业客户端、不绕过验证码、不干扰学校系统正常运行、不侵犯任何机构或个人权益**。使用前请阅读 [DISCLAIMER.md](./DISCLAIMER.md) 与 [SECURITY.md](./SECURITY.md)。

基于 **Rust + Tauri 2.0 + Vue 3 / Tailwind CSS v4** 构建的轻量跨端个人校园辅助客户端（支持 **Windows 桌面端** 与 **Android `arm64-v8a`**）。默认以 **离线演示（Mock）** 模式开箱即用，也可由用户自行切换至本人授权的实网 Web 会话。

[核心特性](#核心特性) · [安全与合规边界一览](#安全与合规边界一览) · [仓库结构](#仓库结构) · [跨设备构建与运行](#跨设备构建与运行) · [常见问题](#常见问题) · [文档导航](#文档导航)

---

## 核心特性

- **轻量离线优先架构**
  - 纯 Rust 核心（`ylxy-core`）+ SQLite（`PRAGMA user_version` 事务化版本迁移）
  - Windows `x86_64` Release 体积约 **5.34 MiB**，Android `arm64-v8a` APK 约 **9.81 MiB**
  - 支持 Android 零引擎原生桌面课程表小组件（读取原子写入的本地快照，无常驻后台进程）
- **标准 Web 会话与分模块容错**
  - 统一身份认证：`cas.yulinu.edu.cn`（HTTPS，本地 RSA 加密提交 + 用户本人输入图形验证码）
  - 融合门户：`newportal.yulinu.edu.cn:4106`（通知、待办、轻应用目录及单周课表兜底）
  - 正方教务：`jwxt.yulinu.edu.cn`（整学期课表与复合周次位图、作息时间、成绩与考试查询，自动识别 `HTTP 901/902` 会话失效并单次续期重放）
  - 6 模块独立容错同步：单个系统超时或维护时保留本地旧缓存并清晰提示，不拖垮其他模块
- **二次元晶透磨砂玻璃 UI（100% 本地资产）**
  - 原创浅色「初音晴空」与深色「星夜舞台」双主题，原创 SVG 饰件与本地轻量 WebP 壁纸（合计约 40 KB）
  - 零外部 CDN 字体/图片，满足严格 CSP 与完全离线渲染
  - 全项配色达 **WCAG AA ≥ 4.5:1**，列表项与课表小格子禁用重复 `backdrop-filter` 以保障移动端滚动流畅
  - 支持原生键盘/读屏无障碍（`<button>` / `<label>` / `role="dialog"` / `Escape` 焦点恢复）及 Android Edge-to-Edge 挖孔与导航栏安全区动态适配

---

## 安全与合规边界一览

| 维度 | 承诺与实现 |
| :--- | :--- |
| 官方关系 | **非官方个人项目**，不使用官方校徽、受版权保护插画或冒充官方名称 |
| 客户端与反制 | **零脱壳、零逆向官方 APK**，零破解/识别/绕过验证码，零反爬对抗 |
| 数据操作 | 仅支持用户主动触发的**低频只读查询**（无自动抢课、无后台高频轮询、无压测） |
| 隐私与遥测 | **100% 本地直连**，无作者后端、无中转服务器、无广告/推送/统计 SDK |
| 密钥与 Cookie | Windows **DPAPI** / Android **Keystore**（按 `KeyInfo` 真实检测安全级别）包裹 AES-256-GCM 密钥；Cookie 通过一次性随机 JNI 令牌隔离，**前端 JS 无法读取明文 Cookie** |
| 域名与重定向 | 内置不可扩大的主机信任锚 + 全跳重定向校验 + 严格 CSP（`default-src 'self'`） |
| 传输加密边界 | 统一认证严格走 HTTPS；学校侧门户与教务目前仅开明文 HTTP，详见 [SECURITY.md](./SECURITY.md) |
| 权利人响应 | 若校方或相关权利人认为任何内容不妥，请联系 `wangbon3@outlook.com`，**24 小时内**响应修改或移除 |

---

## 仓库结构

```text
ylxy-rust/
├── crates/
│   ├── ylxy-core/       # 纯 Rust 核心：认证/协议解析、加密 SQLite、GPA、ICS、SWR 分模块容错同步、24 项单测
│   └── ylxy-cli/        # 命令行调试工具（离线演示与只读 CAS 检查）
├── apps/
│   └── web/             # Vue 3 + TypeScript + Tailwind v4 前端与原创本地美术资产
├── src-tauri/           # Tauri 2.0 宿主机、Windows DPAPI、Android JNI 安全桥与桌面小组件
├── scripts/
│   ├── build-windows.ps1 # Windows 正式版构建与 SHA-256 校验（严格检查退出码）
│   └── build-android.ps1 # Android arm64 构建、自动生成 tauri.settings.gradle 与签名分离
├── DISCLAIMER.md        # 非官方声明、合规使用约定与权利人联系机制
├── SECURITY.md          # 安全架构、隐私声明、已知风险与漏洞上报政策
├── CHANGELOG.md         # 版本演进记录
└── LICENSE              # MIT License
```

---

## 跨设备构建与运行

### 1. 环境要求

- **Rust**：按 `rust-toolchain.toml` 安装 `stable` 及 `x86_64-pc-windows-gnu`、`aarch64-linux-android` targets
- **Node.js + `pnpm`**
- **Windows 桌面构建**：MinGW-w64（含 `gcc.exe` 与 `ar.exe`），脚本会自动按 `$env:MINGW_BIN` → `$env:TOOLS_DIR\mingw64\bin` → `$env:USERPROFILE\tools\mingw64\bin` 查找
- **Android 构建**：OpenJDK 17、Android SDK（`platform-tools`、`platforms;android-36`、`build-tools`、`ndk`），脚本会自动按 `JAVA_HOME`、`ANDROID_HOME`、`NDK_HOME` 及 `$env:LOCALAPPDATA\Android\Sdk` 查找

### 2. 克隆与安装依赖

```powershell
git clone https://github.com/wangbon1/ylxy-rust.git
cd ylxy-rust
pnpm install
```

### 3. 运行核心测试

```powershell
cargo test -p ylxy-core
```

### 4. 构建 Windows Release

```powershell
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1
```

产物输出至 `target\release\ylxy-app.exe`，脚本会打印字节数、更新时间和 `SHA-256`。

### 5. 构建 Android `arm64-v8a` APK

- **开发测试签名**（密钥生成于仓库外 `%LOCALAPPDATA%\ylxy-rust-dev\`，随机口令由 Windows DPAPI 保护，仓库零硬编码口令）：

  ```powershell
  pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode dev
  ```

- **发布签名**（通过环境变量注入凭据，切勿提交密钥库）：

  ```powershell
  $env:YLXY_KEYSTORE_PATH = "C:\path\to\release.keystore"
  $env:YLXY_KEYSTORE_PASS = "<your-store-password>"
  $env:YLXY_KEY_ALIAS     = "<your-alias>"
  $env:YLXY_KEY_PASS      = "<your-key-password>"
  pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode release
  ```

> [!NOTE]
> `build-android.ps1` 会在调用 Gradle 前根据本机 `$CARGO_HOME` 与 `Cargo.lock` 自动生成 `src-tauri/gen/android/tauri.settings.gradle`，换设备克隆后无需手工修改本机路径。

---

## 常见问题

**Q：克隆后可以直接运行看界面吗？**  
完成上面的 `pnpm install` 后，在仓库根目录运行 `pnpm dev:web`，用浏览器打开终端显示的本地地址即可预览界面。按 `Ctrl+C` 停止开发服务器。测试原生功能时，请按上面的步骤构建对应平台的客户端。

项目默认使用内置 **离线演示（Mock）** 数据，无需任何真实账号即可完整体验课表、成绩/GPA、考试、通知、待办与轻应用界面。

**Q：Android 端登录时为什么建议用「网页认证兜底」？**  
因为学校 CAS 服务端目前仅协商旧版 TLS 1.2 CBC 套件，Android 端 `rustls` 会握手失败；内置的干净 System WebView（BoringSSL）可由用户本人完成登录与验证码后，自动在同会话中同步门户与教务 Cookie，并通过单次随机 JNI 令牌交给 Rust，全程不向 JS 暴露明文 Cookie。

**Q：Windows 桌面端打开轻应用为什么提示需重新登录？**  
当前版本桌面端独立外部窗口暂未实现与 Rust `CookieStore` 自动共享会话（Android 端已通过原生 JNI 令牌免登注入）。

---

## 文档导航

- [DISCLAIMER.md](./DISCLAIMER.md) — 非官方与合规免责声明
- [SECURITY.md](./SECURITY.md) — 安全架构、隐私政策与漏洞披露
- [CHANGELOG.md](./CHANGELOG.md) — 版本更新日志
- [LICENSE](./LICENSE) — MIT 开源协议
