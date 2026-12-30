# 智慧榆苑轻享 (`ylxy-rust`)

> [!IMPORTANT]
> 非官方开源个人项目，与榆林学院（Yulin University）及任何校园软件厂商无关联、无授权。仅在用户本人认证后以低频只读方式访问本人 Web 页面数据，详见 [DISCLAIMER.md](./DISCLAIMER.md) 与 [SECURITY.md](./SECURITY.md)。

基于 **Rust + Tauri 2.0 + Vue 3 / Tailwind CSS v4** 构建的轻量跨端校园辅助客户端，支持 **Windows 桌面端**（约 5.34 MiB）与 **Android `arm64-v8a`**（约 9.81 MiB）。默认内置**离线演示（Mock）**数据，开箱即可预览界面。

## 核心特性

- **轻量离线优先**：纯 Rust 核心 + 本地 SQLite 缓存，支持 Android 零引擎原生桌面课程表小组件。
- **标准 Web 会话与容错**：覆盖统一身份认证（`cas.yulinu.edu.cn`）、融合门户（`newportal.yulinu.edu.cn:4106`）与正方教务（`jwxt.yulinu.edu.cn`）；6 模块独立容错同步，单模块超时不拖垮全局。
- **双主题磨砂玻璃 UI**：内置浅色「初音晴空」与深色「星夜舞台」，全本地轻量资产，零外部 CDN，支持离线渲染。

## 安全与隐私

- **纯本地直连**：无作者后端、无中转服务器、无广告与统计 SDK。
- **系统级加密隔离**：Windows DPAPI / Android Keystore 保护本地数据库密钥；Cookie 隔离在原生层，前端 JS 无法读取明文。
- **边界承诺**：仅主动触发的低频只读查询，零逆向官方客户端、零绕过验证码。传输加密边界与漏洞披露见 [SECURITY.md](./SECURITY.md)。

## 快速开始

### 环境要求

- Rust（按 `rust-toolchain.toml` 安装 `stable` 及对应平台 target）与 Node.js / `pnpm`
- Windows 构建：MinGW-w64
- Android 构建：OpenJDK 17、Android SDK（含 `platform-tools`、`platforms;android-36`、`build-tools`、`ndk`）

### 预览界面（离线演示模式）

```powershell
git clone [https://github.com/wangbon1/ylxy-rust.git](https://github.com/wangbon1/ylxy-rust.git)
cd ylxy-rust
pnpm install
pnpm dev:web
