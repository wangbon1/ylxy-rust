# 智慧榆苑轻享 (`ylxy-rust`)

基于 **Rust + Tauri 2.0 + Vue 3 / Tailwind CSS v4** 重构的榆林学院轻量跨端校园客户端（支持 **Windows 桌面端** 与 **Android `arm64-v8a`**）。

## 项目结构

```text
ylxy-rust/
├── crates/
│   ├── ylxy-core/       # 纯 Rust 核心：CAS/Shiro/正方教务协议、加密 SQLite、GPA、ICS、SWR 分模块容错同步
│   └── ylxy-cli/        # 命令行调试工具（支持离线演示与只读 CAS 检查）
├── apps/
│   └── web/             # Vue 3 + TypeScript + Tailwind v4（原创 Miku 晶透磨砂玻璃双主题 UI，零外部 CDN）
├── src-tauri/           # Tauri 2.0 宿主机、Windows DPAPI、Android JNI 安全桥与零引擎桌面小组件
└── scripts/
    ├── build-windows.ps1 # Windows 正式版一键构建与校验
    └── build-android.ps1 # Android arm64 构建与签名（支持 dev / release 分离）
```

## 主要特性

- **统一身份认证与校园数据接入**：
  - `cas.yulinu.edu.cn`（HTTPS，Dave Shapiro RSA + 图形验证码）
  - `newportal.yulinu.edu.cn:4106`（通知、待办、轻应用目录及课表兜底）
  - `jwxt.yulinu.edu.cn`（整学期课表与复合周次位图、作息时间、成绩、考试查询，自动识别正方 `HTTP 901/902` 续期重放）
  - 6 模块分模块容错同步，失败模块保留本地缓存并在界面明确提示
- **安全边界**：
  - Windows 使用 **DPAPI**，Android 使用 **AndroidKeyStore**（通过 `KeyInfo` 检测实际安全级别：StrongBox / TEE / Software）包裹 SQLite AES-256-GCM 主密钥，数据库内不存放任何密钥材料
  - 轻应用与 Android 网页认证兜底 Cookie 均通过一次性随机令牌走 JNI/原生内存传递，前端 JS 无法读取明文 Cookie
  - 内置不可扩大的认证与校园主机信任锚，严格校验每一跳重定向
  - 严格 CSP（`default-src 'self'`），零外部 CDN、零广告/遥测 SDK
- **轻量二次元 UI**：原创浅色「初音晴空」与深色「星夜舞台」双主题磨砂玻璃界面，本地 WebP 壁纸合计 ~40 KB，全项对比度达 WCAG AA ≥ 4.5:1。

## 跨设备开发环境准备

1. **基础工具**：
   - Rust（见 `rust-toolchain.toml`，含 `x86_64-pc-windows-gnu` 与 `aarch64-linux-android` target）
   - Node.js + `pnpm`
   - Windows 构建：MinGW-w64 (`gcc.exe` / `ar.exe`)，脚本默认探测 `$env:MINGW_BIN`、`$env:TOOLS_DIR\mingw64\bin` 或 `$env:USERPROFILE\tools\mingw64\bin`
   - Android 构建：OpenJDK 17、Android SDK (`platform-tools`, `platforms;android-36`, `build-tools`, `ndk`)，脚本默认探测 `JAVA_HOME`、`ANDROID_HOME`、`NDK_HOME` 与 `$env:LOCALAPPDATA\Android\Sdk`

2. **安装前端依赖**：
   ```powershell
   pnpm install
   ```

3. **运行核心单元测试**：
   ```powershell
   cargo test -p ylxy-core
   ```

4. **构建 Windows Release**：
   ```powershell
   pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1
   ```
   产物输出至 `target\release\ylxy-app.exe`。

5. **构建 Android arm64 APK**：
   - 开发测试签名（密钥自动生成在仓库外 `%LOCALAPPDATA%\ylxy-rust-dev\` 并由 DPAPI 保护随机口令）：
     ```powershell
     pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode dev
     ```
   - 发布签名（需通过环境变量提供 `YLXY_KEYSTORE_PATH`、`YLXY_KEYSTORE_PASS`、`YLXY_KEY_ALIAS`、`YLXY_KEY_PASS`）：
     ```powershell
     pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode release
     ```
   构建脚本会在调用 Gradle 前根据本机 `$CARGO_HOME` 与 `Cargo.lock` 自动生成 `src-tauri/gen/android/tauri.settings.gradle`，无需手工修改本机路径。

## 已知边界说明

- 学校侧 `newportal.yulinu.edu.cn:4106` 与 `jwxt.yulinu.edu.cn:80` 目前仅提供明文 HTTP；统一认证登录走 HTTPS，但门户/教务业务流量本身不具备 TLS 传输加密，请在可信校园网或 HTTPS WebVPN 下使用。
- Windows 桌面端打开独立轻应用窗口暂不自动共享会话 Cookie；Android 端通过原生 JNI 令牌向系统 WebView 注入会话。
- 本项目仅作个人学习与校园生活辅助用途，不包含任何抓包样本、个人数据、签名密钥或构建产物。
