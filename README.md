# 智慧榆苑轻享 (`ylxy-rust`)

> [!IMPORTANT]
> 非官方开源个人项目，与榆林学院（Yulin University）及任何校园软件厂商无关联、无授权。仅在用户本人认证后以低频只读方式访问本人 Web 页面数据，详见 [DISCLAIMER.md](./DISCLAIMER.md) 与 [SECURITY.md](./SECURITY.md)。

基于 **Rust + Tauri 2.0 + Vue 3 / Tailwind CSS v4** 构建的轻量跨端校园辅助客户端，支持 **Windows 桌面端**与 **Android `arm64-v8a`**。默认内置**离线演示（Mock）**数据，开箱即可预览界面。

## 核心特性

- **轻量离线优先**：纯 Rust 核心 + 本地 SQLite 缓存，支持 Android 零引擎原生桌面课程表小组件。
- **标准 Web 会话与容错**：覆盖统一身份认证（`cas.yulinu.edu.cn`）、融合门户（`newportal.yulinu.edu.cn:4106`）与正方教务（`jwxt.yulinu.edu.cn`）；6 模块独立容错同步，单模块超时不拖垮全局。
- **校园浅深色 UI**：统一书页品牌、语义配色、响应式导航和键盘焦点；内容采用实体底板，导航保留轻量磨砂层，支持跟随系统及减弱动态。全部资产本地保存，无外部 CDN。

## 安全与隐私

- **纯本地直连**：无作者后端、无中转服务器、无广告与统计 SDK。
- **系统级加密隔离**：Windows DPAPI / Android Keystore 保护本地数据库密钥；Cookie 隔离在原生层，前端 JS 无法读取明文。
- **边界承诺**：仅主动触发的低频只读查询，零逆向官方客户端、零绕过验证码。传输加密边界与漏洞披露见 [SECURITY.md](./SECURITY.md)。

## 快速开始

### 环境要求

- Rust（按 `rust-toolchain.toml` 安装 `stable` 及对应平台 target）与 Node.js / `pnpm`
- Windows 构建：MinGW-w64
- Android 构建：OpenJDK 17、Android SDK（含 `platform-tools`、`platforms;android-36`、`build-tools`、`ndk`）

### 本地前端开发

```powershell
git clone [https://github.com/wangbon1/ylxy-rust.git](https://github.com/wangbon1/ylxy-rust.git)
cd ylxy-rust
pnpm install
pnpm dev:web
```

浏览器可检查前端壳层；SQLite 离线核心通过 Tauri 提供。完整离线演示请运行 Windows 或 Android 客户端，无需真实校园账号。

### 测试与构建

```powershell
# 运行核心单元测试
cargo test -p ylxy-core

# 构建 Windows Release（产物输出至 target\release\ylxy-app.exe）
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1

# 构建 Android arm64-v8a APK（开发测试签名）
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode dev
```

正式发布签名推荐在本机终端使用交互式脚本（全程隐藏输入口令、不落盘明文、拒绝在仓库内创建或读取密钥库）：

```powershell
# 1. 首次生成 PKCS12 (RSA 4096) 正式密钥库（默认保存于 %LOCALAPPDATA%\ylxy-rust-release\ylxy-release.jks）
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\init-release-keystore.ps1

# 2. 交互式输入口令并签出 ylxy-rust-arm64-release-signed.apk（退出时自动清理环境变量）
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\release-android.ps1
```

> 首次从 `dev-signed` 切换为正式签名包时，由于签名指纹变化，需先卸载旧 `dev` 版再安装正式版；此后所有正式版均可直接覆盖升级。请务必将 `.jks` 文件与口令备份至密码管理器或离线介质。

CI 或自动化环境也可直接通过环境变量调用（切勿提交密钥库）：

```powershell
$env:YLXY_KEYSTORE_PATH = "C:\path\to\release.keystore"
$env:YLXY_KEYSTORE_PASS = "<your-store-password>"
$env:YLXY_KEY_ALIAS     = "<your-alias>"
$env:YLXY_KEY_PASS      = "<your-key-password>"
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-android.ps1 -SigningMode release
```

## 仓库结构

```text
ylxy-rust/
├── crates/
│   ├── ylxy-core/   # 纯 Rust 核心：认证/解析、加密 SQLite、GPA、ICS、容错同步与单测
│   └── ylxy-cli/    # 命令行调试工具
├── apps/web/        # Vue 3 + TypeScript + Tailwind v4 前端与本地美术资产
├── src-tauri/       # Tauri 2.0 宿主机、DPAPI / Android JNI 安全桥与桌面小组件
└── scripts/         # Windows / Android 构建脚本
```

## 常见问题

**Q：Android 端登录时为什么建议用「网页认证兜底」？**  
学校 CAS 服务端仅协商旧版 TLS 1.2 CBC 套件，Android 端 `rustls` 会握手失败；内置 System WebView 完成登录后会通过单次随机 JNI 令牌把会话交给 Rust，全程不向 JS 暴露明文 Cookie。

**Q：Windows 桌面端打开轻应用为什么提示需重新登录？**  
当前桌面端独立外部窗口暂未与 Rust 共享会话 Cookie（Android 端已通过原生令牌免登注入）。

## 相关文档与联系

- [DISCLAIMER.md](./DISCLAIMER.md) · [SECURITY.md](./SECURITY.md) · [CHANGELOG.md](./CHANGELOG.md) · [LICENSE](./LICENSE)（MIT）
- 如校方或相关权利人认为内容不妥，请联系 `wangbon3@outlook.com`，24 小时内响应修改或移除。
