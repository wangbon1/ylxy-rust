# 安全声明与漏洞披露政策（Security Policy）

**最后更新：2026-12-29**

## 1. 数据流与隐私原则

- **纯本地直连**：应用仅在用户设备本地运行，直接与用户本人配置的校园站点通信；作者不设任何后端 API、中转服务器或数据收集节点。
- **零遥测、零广告、零第三方推送 SDK**：不包含任何统计埋点、设备指纹采集、剪切板监听或广告组件。
- **密码不落盘**：用户输入密码后，仅在内存中使用服务端 RSA 公钥加密并提交至 `https://cas.yulinu.edu.cn`，绝不写入 SQLite、日志或前端 `localStorage`。
- **仓库零敏感信息**：公开仓库已通过 `.gitignore` 与提交前扫描排除所有 `.har`、`.db`、`.keystore`、`.dpapi`、`.apk`、`.exe`、Cookie 及个人标识信息。

## 2. 已落实的安全防线

1. **系统级密钥包裹加密存储**
   - SQLite 中所有持久化会话 Cookie 均使用 **AES-256-GCM** 加密存储（含完整 `domain`、`path`、`host_only`、`secure`、`http_only`、`same_site`、`expires_at` 属性）。
   - **Windows**：通过系统 **DPAPI**（`CryptProtectData` / `CryptUnprotectData`）保护 32 字节主密钥。
   - **Android**：通过 **AndroidKeyStore** 包裹主密钥（同步 `.commit()` 落盘消除崩溃窗口），并通过 `KeyInfo` 检测实际安全级别（`StrongBox` / `TEE` / `Software`）诚实展示，解封失败时自动轮换并清除旧会话。
   - 数据库内绝不存储任何主密钥或种子材料。
2. **前端 JS 与敏感 Cookie 完全隔离**
   - 删除了任何向前端返回原始 Cookie 的 IPC 命令。
   - Android 轻应用启动使用 **128 位单次随机 `launchToken`（15 秒 TTL，领取即删）** 经 JNI 在原生内存中直接注入系统 WebView。
   - Android 网页认证兜底使用 **128 位单次随机 `authToken`（30 秒 TTL，消费即删）** 在原生层打包传递门户与正方双域 Cookie，前端 JS 全程不接触明文 Cookie。
3. **内置主机信任锚与全跳重定向校验**
   - `BUILTIN_AUTH_HOSTS` 与 `BUILTIN_CAMPUS_HOSTS` 固化在 Rust 源码中，普通配置无法扩大认证或白名单范围，杜绝循环信任与凭据外发。
   - 所有 HTTP 请求跳转（含 CAS 挑战、表单提交、SSO 握手）及 Android 轻应用首次加载、导航与下载均逐跳校验 `scheme`、`host`、`port`、禁止 `userinfo`。
4. **严格 CSP 与最小权限**
   - Tauri 启用严格 CSP：`default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost https://ipc.localhost`。
   - Android 端仅申请最小必要权限，无定位、通讯录、相册、后台定位或自启动权限。
5. **构建与签名分离**
   - `scripts/build-windows.ps1` 与 `scripts/build-android.ps1` 对每一步外部命令严格校验 `$LASTEXITCODE`、构建前清理旧产物并输出 `SHA-256`。
   - Android 开发签名与发布签名彻底分离：开发签名库置于仓库外且口令由 DPAPI 保护；发布签名仅从环境变量读取，源码零硬编码密码。

## 3. 已知安全边界与风险提示（诚实披露）

请使用者充分知悉以下客观边界：

1. **学校侧业务系统明文 HTTP 风险**  
   经实测，截至 2026-12-29，榆林学院统一认证（`cas.yulinu.edu.cn`）支持 HTTPS，但融合门户（`newportal.yulinu.edu.cn:4106`）与正方教务（`jwxt.yulinu.edu.cn:80`）服务端均**仅提供明文 HTTP**。因此：
   - 账号密码提交阶段受 HTTPS 保护；
   - 门户与教务的业务会话 Cookie 及查询数据在网络链路上**不具备 TLS 传输加密**，在不可信公共 Wi-Fi 上存在被窃听或劫持风险。  
   - **建议**：仅在可信校园网或通过学校提供的 HTTPS WebVPN 使用。
2. **Android `rustls` 与旧版 TLS 套件**  
   学校 CAS 服务端仅协商旧版 TLS 1.2 CBC 套件，Android 端 `rustls` 无法直连握手；因此 Android 端建议使用「网页认证兜底」（系统 WebView / BoringSSL）。
3. **桌面端轻应用窗口会话隔离**  
   Windows 桌面端打开独立外部轻应用窗口暂不与 Rust `CookieStore` 共享会话，需在窗口内单独登录。
4. **开发测试签名**  
   使用 `-SigningMode dev` 构建的 APK 仅限个人设备本地自测，**严禁用于公开分发**。

## 4. 漏洞与安全问题上报

如你发现本项目存在安全隐患或隐私泄漏风险，请**不要**在公开 Issue 中粘贴学号、密码、Cookie、Token、`.har` 抓包文件或可利用的真实账号信息。请通过以下私密渠道联系：

- **邮箱**：`wangbon3@outlook.com`（标题请注明 `[Security] ylxy-rust`）
- 或使用 GitHub 仓库 **Security → Report a vulnerability**（Private Vulnerability Reporting）

收到报告后将尽快确认、修复并同步更新安全说明。
