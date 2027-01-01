use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use md5::{Digest, Md5};
use num_bigint::BigUint;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use reqwest::redirect::Policy;
use reqwest::Client;
use reqwest_cookie_store::{CookieStore, CookieStoreMutex};
use scraper::{Html, Selector};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use url::Url;

use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::models::{
    CasChallenge, EndpointConfig, PersistedCookie, PortalUserContext, WebCookieItem,
};

const PORTAL_GATEWAY_KEY: &str = "lianyi2019";
const JWXT_BASE_URL: &str = "http://jwxt.yulinu.edu.cn";
const JWXT_SSO_LOGIN_URL: &str = "http://jwxt.yulinu.edu.cn/sso/lyiotlogin";

/// Immutable built-in authentication trust anchors (cannot be expanded via DB/IPC config).
pub const BUILTIN_AUTH_HOSTS: &[&str] = &["cas.yulinu.edu.cn", "idp.yulinu.edu.cn"];

/// Immutable built-in campus host trust anchors (cannot be expanded via DB/IPC config).
pub const BUILTIN_CAMPUS_HOSTS: &[&str] = &[
    "cas.yulinu.edu.cn",
    "newportal.yulinu.edu.cn",
    "jwxt.yulinu.edu.cn",
    "ywtb.yulinu.edu.cn",
    "yjsgl.yulinu.edu.cn",
    "jwc.yulinu.edu.cn",
    "idp.yulinu.edu.cn",
    "yulinu.edu.cn",
    "ydxy.ly-sky.com",
    "ly-sky.com",
    "59.75.98.24",
    "59.75.98.3",
];

fn default_builtin_campus_hosts() -> Vec<String> {
    BUILTIN_CAMPUS_HOSTS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

/// Check whether `host` matches any entry in `allowed` (exact match, or subdomain for non-IP domains).
pub fn host_matches_any(host: &str, allowed: &[&str]) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    allowed.iter().any(|entry| {
        let a = entry.trim().to_ascii_lowercase();
        if a.is_empty() {
            return false;
        }
        if h == a {
            return true;
        }
        if a.parse::<std::net::IpAddr>().is_ok() {
            false
        } else {
            h.ends_with(&format!(".{a}"))
        }
    })
}

/// Validate and normalize a requested `allowed_hosts` list against `BUILTIN_CAMPUS_HOSTS`.
/// Rejects any non-campus host with `CoreError::DisallowedUrl`.
pub fn sanitize_allowed_hosts(requested: &[String]) -> CoreResult<Vec<String>> {
    if requested.is_empty() {
        return Ok(default_builtin_campus_hosts());
    }
    let mut out = Vec::with_capacity(requested.len());
    for entry in requested {
        let norm = entry.trim().to_ascii_lowercase();
        if norm.is_empty() {
            continue;
        }
        if !host_matches_any(&norm, BUILTIN_CAMPUS_HOSTS) {
            return Err(CoreError::DisallowedUrl(format!(
                "不允许加入非校园域白名单主机: {norm}"
            )));
        }
        if !out.contains(&norm) {
            out.push(norm);
        }
    }
    if out.is_empty() {
        Ok(default_builtin_campus_hosts())
    } else {
        Ok(out)
    }
}

/// Lossily filter a legacy DB `allowed_hosts` list down to entries matching `BUILTIN_CAMPUS_HOSTS`.
pub fn filter_allowed_hosts_lossy(requested: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in requested {
        let norm = entry.trim().to_ascii_lowercase();
        if norm.is_empty() {
            continue;
        }
        if host_matches_any(&norm, BUILTIN_CAMPUS_HOSTS) && !out.contains(&norm) {
            out.push(norm);
        }
    }
    if out.is_empty() {
        default_builtin_campus_hosts()
    } else {
        out
    }
}

#[cfg(test)]
fn is_test_loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost")
}

/// Strict validator for authentication endpoints (must be HTTPS on built-in auth hosts).
pub fn validate_auth_url(raw_url: &str) -> CoreResult<Url> {
    let url = Url::parse(raw_url.trim())
        .map_err(|e| CoreError::DisallowedUrl(format!("无效 URL ({e})")))?;

    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::DisallowedUrl("拒绝包含 userinfo 的 URL".into()));
    }

    let scheme = url.scheme().to_ascii_lowercase();
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::DisallowedUrl("URL 缺少主机名".into()))?
        .to_ascii_lowercase();

    #[cfg(test)]
    if is_test_loopback(&host) && (scheme == "http" || scheme == "https") {
        return Ok(url);
    }

    if scheme != "https" {
        return Err(CoreError::DisallowedUrl(format!(
            "认证地址 {host} 必须使用 HTTPS"
        )));
    }
    if !host_matches_any(&host, BUILTIN_AUTH_HOSTS) {
        return Err(CoreError::DisallowedUrl(host));
    }
    if !matches!(url.port(), None | Some(443)) {
        return Err(CoreError::DisallowedUrl(format!(
            "认证地址不允许的端口: {:?}",
            url.port()
        )));
    }

    Ok(url)
}

/// Exact RFC-3986 + JS `encodeURIComponent` unescaped character set (`- _ . ! ~ * ' ( )`).
const JS_URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// Compute `csrfToken` matching `newportal.yulinu.edu.cn:4106` public gateway interceptor.
/// Verified against HAR: `md5("timestamp=<ms>,key=lianyi2019")` (lowercase hex).
pub fn compute_portal_csrf(timestamp_ms: i64) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("timestamp={timestamp_ms},key={PORTAL_GATEWAY_KEY}").as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

/// Strict URL validator shared by Rust backend, Auth WebView verification, and Light-App launch.
/// Always intersects caller-supplied `allowed_hosts` with `BUILTIN_CAMPUS_HOSTS`.
pub fn validate_campus_url(raw_url: &str, allowed_hosts: &[String]) -> CoreResult<Url> {
    let url = Url::parse(raw_url.trim())
        .map_err(|e| CoreError::DisallowedUrl(format!("无效 URL ({e})")))?;

    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::DisallowedUrl("拒绝包含 userinfo 的 URL".into()));
    }

    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(CoreError::DisallowedUrl(format!("不允许的协议: {scheme}")));
    }

    let host = url
        .host_str()
        .ok_or_else(|| CoreError::DisallowedUrl("URL 缺少主机名".into()))?
        .to_ascii_lowercase();

    let effective_allowed: Vec<String> = allowed_hosts
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|a| {
            if a.is_empty() {
                return false;
            }
            if host_matches_any(a, BUILTIN_CAMPUS_HOSTS) {
                return true;
            }
            #[cfg(test)]
            if is_test_loopback(a) {
                return true;
            }
            false
        })
        .collect();
    let effective_refs: Vec<&str> = effective_allowed.iter().map(|s| s.as_str()).collect();

    if !host_matches_any(&host, &effective_refs) {
        return Err(CoreError::DisallowedUrl(host));
    }

    #[cfg(test)]
    if is_test_loopback(&host) {
        return Ok(url);
    }

    // Cleartext HTTP is strictly restricted to verified campus intranet/portal hosts.
    // Unverified `http://*.yulinu.edu.cn` links fall through to Lane B (external browser, zero cookies).
    // Authentication hosts (`cas.yulinu.edu.cn`, `idp.yulinu.edu.cn`) remain strictly HTTPS-only.
    if scheme == "http" {
        let cleartext_ok = matches!(
            host.as_str(),
            "newportal.yulinu.edu.cn"
                | "jwxt.yulinu.edu.cn"
                | "ywtb.yulinu.edu.cn"
                | "yjsgl.yulinu.edu.cn"
                | "59.75.98.24"
                | "59.75.98.3"
        );
        if !cleartext_ok {
            return Err(CoreError::DisallowedUrl(format!(
                "主机 {host} 必须使用 HTTPS"
            )));
        }
    }

    if let Some(port) = url.port() {
        if !matches!(port, 80 | 443 | 1024..=65535) {
            return Err(CoreError::DisallowedUrl(format!("不允许的端口: {port}")));
        }
    }

    Ok(url)
}

fn is_disallowed_external_ipv4(ip: std::net::Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
}

fn is_disallowed_external_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_external_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
    let is_link_local_unicast = (seg0 & 0xffc0) == 0xfe80;
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_link_local_unicast
}

/// Safe validator for Lane B (external browser launch with ZERO campus cookies).
/// Allows `http://` and `https://` public hosts without userinfo; rejects loopback, link-local,
/// and RFC1918 / ULA private addresses.
pub fn validate_external_http_url(raw_url: &str) -> CoreResult<Url> {
    let url = Url::parse(raw_url.trim())
        .map_err(|e| CoreError::DisallowedUrl(format!("无效 URL ({e})")))?;

    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::DisallowedUrl("拒绝包含 userinfo 的 URL".into()));
    }

    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(CoreError::DisallowedUrl(format!("不允许的协议: {scheme}")));
    }

    match url.host() {
        Some(url::Host::Domain(domain)) => {
            let d = domain.trim().trim_end_matches('.').to_ascii_lowercase();
            if d.is_empty()
                || d == "localhost"
                || d.ends_with(".localhost")
                || d.ends_with(".local")
            {
                return Err(CoreError::DisallowedUrl(format!(
                    "拒绝打开本地或内网地址: {d}"
                )));
            }
        }
        Some(url::Host::Ipv4(ip)) => {
            if is_disallowed_external_ipv4(ip) {
                return Err(CoreError::DisallowedUrl(format!(
                    "拒绝打开本地或私有 IP 地址: {ip}"
                )));
            }
        }
        Some(url::Host::Ipv6(ip)) => {
            if is_disallowed_external_ipv6(ip) {
                return Err(CoreError::DisallowedUrl(format!(
                    "拒绝打开本地或私有 IPv6 地址: {ip}"
                )));
            }
        }
        None => return Err(CoreError::DisallowedUrl("URL 缺少主机名".into())),
    }

    Ok(url)
}

/// Registered light apps may open an RFC1918 IPv4 literal in the system browser.
/// This never authorizes a WebView or cookie injection. Notices keep the stricter validator.
pub fn validate_registered_app_external_url(raw_url: &str) -> CoreResult<Url> {
    if let Ok(url) = validate_external_http_url(raw_url) {
        return Ok(url);
    }
    let url = Url::parse(raw_url.trim())
        .map_err(|e| CoreError::DisallowedUrl(format!("无效 URL ({e})")))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.host(), Some(url::Host::Ipv4(ip)) if ip.is_private())
        || !matches!(url.port(), None | Some(80 | 443 | 1024..=65535))
    {
        return Err(CoreError::DisallowedUrl("不允许的校园应用地址".into()));
    }
    Ok(url)
}
/// Resolve a relative or absolute redirect Location against `current` and validate against campus trust anchors.
pub fn validate_redirect_hop(
    current: &Url,
    location: &str,
    allowed_hosts: &[String],
) -> CoreResult<Url> {
    let next = current
        .join(location)
        .map_err(|e| CoreError::Network(format!("重定向 URL 无效: {e}")))?;
    validate_campus_url(next.as_str(), allowed_hosts)
}

/// Detect whether an HTTP response represents an expired portal/CAS/JWXT session.
pub fn is_auth_expired_response(
    status: reqwest::StatusCode,
    location: Option<&str>,
    content_type: Option<&str>,
    body_preview: &str,
) -> bool {
    if status == reqwest::StatusCode::UNAUTHORIZED
        || status.as_u16() == 901
        || status.as_u16() == 902
    {
        return true;
    }
    if status.is_redirection() {
        match location.map(str::trim) {
            // Yulin University gateway returns HTTP 302 without Location header when unauthenticated.
            None | Some("") => return true,
            Some(loc) => {
                let lower = loc.to_ascii_lowercase();
                if lower.contains("/lyuapserver/login")
                    || lower.contains("/cas/login")
                    || lower.contains("/login")
                    || lower.contains("/auth")
                    || lower.contains("/sso/lyiotlogin")
                    || lower.contains("login_slogin")
                    || lower.starts_with("https://newportal.yulinu.edu.cn/")
                {
                    return true;
                }
            }
        }
    }
    let ct_html = content_type
        .map(|c| c.to_ascii_lowercase().contains("html"))
        .unwrap_or(false);
    let trimmed = body_preview.trim_start();
    if ct_html || trimmed.starts_with('<') {
        let lower = body_preview.to_ascii_lowercase();
        if lower.contains("id=\"fm1\"")
            || lower.contains("name=\"fm1\"")
            || lower.contains("lyuapserver/login")
            || lower.contains("cas/login")
            || body_preview.contains("统一身份认证")
            || body_preview.contains("登录超时")
            || body_preview.contains("会话失效")
            || body_preview.contains("会话已失效")
            || body_preview.contains("会话已过期")
            || body_preview.contains("重新登录")
            || body_preview.contains("无权限访问")
        {
            return true;
        }
    }
    body_preview.contains("\"statusCode\":401") || body_preview.contains("\"statusCode\": 401")
}

/// Strictly check whether `page_url` is an authenticated post-login URL on an allowed campus host
/// (rejects query-string spoofing like `https://evil.com/?next=cas.yulinu.edu.cn` and login pages).
pub fn is_verified_post_login_url(page_url: &str, allowed_hosts: &[String]) -> bool {
    let Ok(url) = validate_campus_url(page_url, allowed_hosts) else {
        return false;
    };
    let path = url.path().to_ascii_lowercase();
    !(path.contains("/lyuapserver/login")
        || path.contains("/cas/login")
        || path.ends_with("/login")
        || path.contains("/sso/lyiotlogin")
        || path.contains("login_slogin"))
}

/// Extracted form fields from Yulin University's live `cas.yulinu.edu.cn/lyuapServer/login` page.
#[derive(Debug, Clone, Default)]
pub struct CasFormFields {
    pub execution: Option<String>,
    pub lt: Option<String>,
    pub action: Option<String>,
    pub rsa_exp_hex: Option<String>,
    pub rsa_mod_hex: Option<String>,
    pub has_captcha: bool,
    pub captcha_src: Option<String>,
}

/// Parse live CAS login HTML (supports real Dave Shapiro `RSAKeyPair` + `captcha.jsp`).
pub fn parse_cas_login_html(html: &str) -> CasFormFields {
    let doc = Html::parse_document(html);
    let mut fields = CasFormFields::default();

    if let Ok(sel) = Selector::parse("form#fm1, form[action*='login'], form") {
        if let Some(form) = doc.select(&sel).next() {
            fields.action = form.value().attr("action").map(|s| s.to_string());
        }
    }

    if let Ok(sel) = Selector::parse("input") {
        for el in doc.select(&sel) {
            let name = el.value().attr("name").unwrap_or_default();
            let val = el.value().attr("value").unwrap_or_default().to_string();
            match name {
                "execution" => fields.execution = Some(val),
                "lt" => fields.lt = Some(val),
                "captcha" => fields.has_captcha = true,
                _ => {}
            }
        }
    }

    if let Ok(sel) = Selector::parse("img[src*='captcha'], img#captchaImg, img#codeImg") {
        if let Some(img) = doc.select(&sel).next() {
            fields.has_captcha = true;
            fields.captcha_src = img.value().attr("src").map(|s| s.to_string());
        }
    }

    if let Some((exp, modulus)) = extract_rsa_key_pair(html) {
        fields.rsa_exp_hex = Some(exp);
        fields.rsa_mod_hex = Some(modulus);
    }

    let lower = html.to_ascii_lowercase();
    if lower.contains("滑块验证") || lower.contains("请完成安全验证") {
        fields.has_captcha = true;
    }

    fields
}

fn extract_rsa_key_pair(html: &str) -> Option<(String, String)> {
    let marker = "RSAKeyPair(";
    let idx = html.find(marker)?;
    let rest = &html[idx + marker.len()..];
    let end = rest.find(')')?;
    let args = &rest[..end];
    let parts: Vec<String> = args
        .split(',')
        .map(|p| p.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
        .collect();
    if parts.len() >= 3 && !parts[0].is_empty() && !parts[2].is_empty() {
        Some((parts[0].clone(), parts[2].clone()))
    } else {
        None
    }
}

/// Exact Rust port of Dave Shapiro's `RSA.js` `encryptedString(key, encodeURIComponent(password))`
/// used by `https://cas.yulinu.edu.cn/lyuapServer/login`.
pub fn rsa_encrypt_shapiro(password: &str, exp_hex: &str, mod_hex: &str) -> CoreResult<String> {
    let exp_clean = exp_hex.trim().trim_start_matches("0x");
    let mod_clean = mod_hex.trim().trim_start_matches("0x");
    let e = BigUint::parse_bytes(exp_clean.as_bytes(), 16)
        .ok_or_else(|| CoreError::Crypto("RSA 指数 hex 无效".into()))?;
    let m = BigUint::parse_bytes(mod_clean.as_bytes(), 16)
        .ok_or_else(|| CoreError::Crypto("RSA 模数 hex 无效".into()))?;

    let mod_bytes_be = m.to_bytes_be();
    let num_digits = mod_bytes_be.len().div_ceil(2);
    if num_digits < 2 {
        return Err(CoreError::Crypto("RSA 模数长度过短".into()));
    }
    let chunk_size = 2 * (num_digits - 1);

    let encoded = utf8_percent_encode(password, JS_URI_COMPONENT).to_string();
    let mut bytes = encoded.into_bytes();
    while !bytes.len().is_multiple_of(chunk_size) {
        bytes.push(0);
    }

    let mut out_blocks = Vec::new();
    for chunk in bytes.chunks(chunk_size) {
        let block = BigUint::from_bytes_le(chunk);
        let cipher = block.modpow(&e, &m);
        let mut hex = format!("{cipher:x}");
        if hex.len() % 4 != 0 {
            let pad = 4 - (hex.len() % 4);
            hex = format!("{}{hex}", "0".repeat(pad));
        }
        out_blocks.push(hex);
    }
    Ok(out_blocks.join(" "))
}

/// Persistent HTTP client owning the live connection pool & full-attribute encrypted `CookieStore`.
pub struct CasClient {
    http: Client,
    cookie_store: Arc<CookieStoreMutex>,
    db: Database,
    endpoints: EndpointConfig,
    reauth_lock: Arc<tokio::sync::Mutex<()>>,
    /// Synchronous mutex unifying sync (`persist_cookies`, `clear_cookies`, `import_cookie_header`)
    /// and async (`persist_cookies_async`) cookie DB writes. NEVER held across `.await`.
    persist_sync_lock: Arc<std::sync::Mutex<()>>,
    cookie_epoch: Arc<AtomicU64>,
    portal_reauth_epoch: Arc<AtomicU64>,
    jwxt_reauth_epoch: Arc<AtomicU64>,
}

fn normalize_cookie_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    let stripped = trimmed.trim_end_matches('/');
    if stripped.is_empty() {
        "/".to_string()
    } else {
        stripped.to_string()
    }
}

fn dedupe_persisted_cookies(iter: impl Iterator<Item = PersistedCookie>) -> Vec<PersistedCookie> {
    let mut out: Vec<PersistedCookie> = Vec::new();
    let mut index: HashMap<(String, String, String), usize> = HashMap::new();
    for mut cookie in iter {
        cookie.path = normalize_cookie_path(&cookie.path);
        let key = (
            cookie.domain.trim().to_ascii_lowercase(),
            cookie.path.clone(),
            cookie.name.clone(),
        );
        if let Some(&pos) = index.get(&key) {
            out[pos] = cookie;
        } else {
            index.insert(key, out.len());
            out.push(cookie);
        }
    }
    out
}

fn parse_cookie_header_pairs(cookie_header: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            let name = k.trim();
            let value = v.trim();
            if name.is_empty() {
                continue;
            }
            if let Some(&pos) = index.get(name) {
                out[pos].1 = value.to_string();
            } else {
                index.insert(name.to_string(), out.len());
                out.push((name.to_string(), value.to_string()));
            }
        }
    }
    out
}

fn insert_persisted_cookie(store: &mut CookieStore, c: &PersistedCookie, now: i64) {
    let clean_domain = c.domain.trim_start_matches('.');
    let scheme = if c.secure { "https" } else { "http" };
    let path = normalize_cookie_path(&c.path);
    if let Ok(url) = Url::parse(&format!("{scheme}://{clean_domain}{path}")) {
        let mut raw = format!("{}={}; Path={path}", c.name, c.value);
        if !c.host_only {
            raw.push_str(&format!("; Domain={}", c.domain));
        }
        if c.secure {
            raw.push_str("; Secure");
        }
        if c.http_only {
            raw.push_str("; HttpOnly");
        }
        if c.same_site != "unspecified" {
            raw.push_str(&format!("; SameSite={}", c.same_site));
        }
        if let Some(exp) = c.expires_at {
            if exp <= now {
                return;
            }
            raw.push_str(&format!("; Max-Age={}", exp - now));
        }
        let _ = store.parse(&raw, &url);
    }
}

fn snapshot_cookies_from_store(store: &CookieStore, now: i64) -> Vec<PersistedCookie> {
    dedupe_persisted_cookies(store.iter_any().filter_map(|c| {
        let domain = c.domain.as_cow()?.to_string();
        if domain.is_empty() {
            return None;
        }
        let path = normalize_cookie_path(c.path.as_ref());
        let expires_at = match c.expires {
            cookie_store::CookieExpiration::AtUtc(dt) => {
                let ts = dt.unix_timestamp();
                if c.is_expired() || ts <= now {
                    return None;
                }
                Some(ts)
            }
            cookie_store::CookieExpiration::SessionEnd => None,
        };
        let host_only = !matches!(c.domain, cookie_store::CookieDomain::Suffix(_));
        let same_site = match c.same_site() {
            Some(s) => format!("{s:?}"),
            None => "unspecified".to_string(),
        };
        Some(PersistedCookie {
            domain,
            path,
            name: c.name().to_string(),
            value: c.value().to_string(),
            secure: c.secure().unwrap_or(false),
            http_only: c.http_only().unwrap_or(false),
            host_only,
            same_site,
            expires_at,
        })
    }))
}

fn insert_header_pairs_for_url(
    store: &mut CookieStore,
    parsed_url: &Url,
    pairs: &[(String, String)],
    jwxt_jsessionid_subpath: bool,
) -> usize {
    let is_secure = parsed_url.scheme() == "https";
    let mut count = 0usize;
    for (k, v) in pairs {
        let cookie_path = if jwxt_jsessionid_subpath && k.eq_ignore_ascii_case("JSESSIONID") {
            "/jwglxt"
        } else {
            "/"
        };
        let raw = if is_secure {
            format!("{k}={v}; Path={cookie_path}; Secure")
        } else {
            format!("{k}={v}; Path={cookie_path}")
        };
        let _ = store.parse(&raw, parsed_url);
        count += 1;
    }
    count
}

impl CasClient {
    pub fn new(db: Database, endpoints: EndpointConfig) -> CoreResult<Self> {
        let mut store = CookieStore::default();
        let now = Utc::now().timestamp();
        for c in dedupe_persisted_cookies(db.list_cookies()?.into_iter()) {
            insert_persisted_cookie(&mut store, &c, now);
        }
        let cookie_store = Arc::new(CookieStoreMutex::new(store));
        let http = Client::builder()
            .cookie_provider(cookie_store.clone())
            .redirect(Policy::none())
            .timeout(std::time::Duration::from_secs(15))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
            .build()?;
        Ok(Self {
            http,
            cookie_store,
            db,
            endpoints,
            reauth_lock: Arc::new(tokio::sync::Mutex::new(())),
            persist_sync_lock: Arc::new(std::sync::Mutex::new(())),
            cookie_epoch: Arc::new(AtomicU64::new(0)),
            portal_reauth_epoch: Arc::new(AtomicU64::new(0)),
            jwxt_reauth_epoch: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    pub fn endpoints(&self) -> &EndpointConfig {
        &self.endpoints
    }

    fn snapshot_cookies(&self) -> CoreResult<Vec<PersistedCookie>> {
        let now = Utc::now().timestamp();
        let guard = self
            .cookie_store
            .lock()
            .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
        Ok(snapshot_cookies_from_store(&guard, now))
    }

    pub fn cookie_epoch(&self) -> u64 {
        self.cookie_epoch.load(Ordering::SeqCst)
    }

    /// Clear all in-memory and persisted cookies under `persist_sync_lock` and bump `cookie_epoch`
    /// so any stale in-flight `persist_cookies_async()` write is discarded instead of restoring old sessions.
    pub fn clear_cookies(&self) -> CoreResult<()> {
        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        self.cookie_epoch.fetch_add(1, Ordering::SeqCst);
        {
            let mut guard = self
                .cookie_store
                .lock()
                .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
            guard.clear();
        }
        self.db.clear_session()?;
        Ok(())
    }

    /// Snapshot all non-expired cookies (including path, host_only, secure, http_only, same_site) into encrypted SQLite.
    /// Synchronized under `persist_sync_lock` (never held across `.await`).
    pub fn persist_cookies(&self) -> CoreResult<usize> {
        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        let snapshot = self.snapshot_cookies()?;
        let count = snapshot.len();
        self.db.replace_cookies(&snapshot)?;
        Ok(count)
    }

    /// Async wrapper sharing `persist_sync_lock` with synchronous paths. Captures `expected_epoch`
    /// before spawning and drops stale snapshots if a newer login, import, or clear/logout bumped
    /// `cookie_epoch` in the meantime.
    pub async fn persist_cookies_async(&self) -> CoreResult<usize> {
        let expected_epoch = self.cookie_epoch.load(Ordering::SeqCst);
        let persist_lock = self.persist_sync_lock.clone();
        let epoch_ref = self.cookie_epoch.clone();
        let store_ref = self.cookie_store.clone();
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || -> CoreResult<usize> {
            let _persist_guard = persist_lock
                .lock()
                .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
            if epoch_ref.load(Ordering::SeqCst) != expected_epoch {
                return Ok(0);
            }
            let now = Utc::now().timestamp();
            let snapshot: Vec<PersistedCookie> = {
                let guard = store_ref
                    .lock()
                    .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
                snapshot_cookies_from_store(&guard, now)
            };
            let count = snapshot.len();
            db.replace_cookies(&snapshot)?;
            Ok(count)
        })
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?
    }

    #[cfg(test)]
    pub(crate) fn persist_snapshot_if_epoch(
        &self,
        expected_epoch: u64,
        snapshot: &[PersistedCookie],
    ) -> CoreResult<bool> {
        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        if self.cookie_epoch.load(Ordering::SeqCst) != expected_epoch {
            return Ok(false);
        }
        self.db.replace_cookies(snapshot)?;
        Ok(true)
    }

    /// Import cookies captured by the manual Auth WebView fallback (strictly validates URL first).
    pub fn import_cookie_header(&self, page_url: &str, cookie_header: &str) -> CoreResult<usize> {
        let parsed_url = validate_campus_url(page_url, &self.endpoints.allowed_hosts)?;
        if !is_verified_post_login_url(page_url, &self.endpoints.allowed_hosts) {
            return Err(CoreError::InvalidInput(
                "当前页面仍在登录域或非授权地址，请完成登录后再导入".into(),
            ));
        }
        let is_secure = parsed_url.scheme() == "https";
        let is_jwxt_subpath = parsed_url.host_str() == Some("jwxt.yulinu.edu.cn")
            && parsed_url.path().starts_with("/jwglxt");

        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        let mut imported = 0usize;
        {
            let mut guard = self
                .cookie_store
                .lock()
                .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
            for part in cookie_header.split(';') {
                let trimmed = part.trim();
                if let Some((k, v)) = trimmed.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if k.is_empty() {
                        continue;
                    }
                    let cookie_path = if is_jwxt_subpath && k.eq_ignore_ascii_case("JSESSIONID") {
                        "/jwglxt"
                    } else {
                        "/"
                    };
                    let raw = if is_secure {
                        format!("{k}={v}; Path={cookie_path}; Secure")
                    } else {
                        format!("{k}={v}; Path={cookie_path}")
                    };
                    let _ = guard.parse(&raw, &parsed_url);
                    imported += 1;
                }
            }
        }
        if imported > 0 {
            self.cookie_epoch.fetch_add(1, Ordering::SeqCst);
            let snapshot = self.snapshot_cookies()?;
            self.db.replace_cookies(&snapshot)?;
        }
        Ok(imported)
    }

    /// Atomically replace ALL stored cookies with a fresh Auth WebView bundle (`portal` + optional `jwxt`).
    /// Validates URLs and parses non-empty portal pairs BEFORE clearing any existing session.
    pub fn replace_webview_auth_cookies(
        &self,
        portal_url: &str,
        portal_cookies: &str,
        jwxt_url: Option<&str>,
        jwxt_cookies: Option<&str>,
    ) -> CoreResult<usize> {
        let parsed_portal = validate_campus_url(portal_url, &self.endpoints.allowed_hosts)?;
        if !is_verified_post_login_url(portal_url, &self.endpoints.allowed_hosts) {
            return Err(CoreError::InvalidInput(
                "当前页面仍在登录域或非授权地址，请完成登录后再导入".into(),
            ));
        }
        let parsed_jwxt = match (jwxt_url, jwxt_cookies) {
            (Some(ju), Some(jc)) if !ju.trim().is_empty() && !jc.trim().is_empty() => {
                let ju_trimmed = ju.trim();
                match validate_campus_url(ju_trimmed, &self.endpoints.allowed_hosts) {
                    Ok(u) if is_verified_post_login_url(ju_trimmed, &self.endpoints.allowed_hosts) => {
                        let pairs = parse_cookie_header_pairs(jc);
                        if pairs.is_empty() {
                            None
                        } else {
                            Some((u, pairs))
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let portal_pairs = parse_cookie_header_pairs(portal_cookies);
        if portal_pairs.is_empty() {
            return Ok(0);
        }

        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        let now = Utc::now().timestamp();
        let snapshot = {
            let mut guard = self
                .cookie_store
                .lock()
                .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
            guard.clear();
            insert_header_pairs_for_url(&mut guard, &parsed_portal, &portal_pairs, false);
            if let Some((jwxt_u, jwxt_pairs)) = &parsed_jwxt {
                if !jwxt_pairs.is_empty() {
                    let is_jwxt_host = jwxt_u.host_str() == Some("jwxt.yulinu.edu.cn");
                    insert_header_pairs_for_url(&mut guard, jwxt_u, jwxt_pairs, is_jwxt_host);
                }
            }
            snapshot_cookies_from_store(&guard, now)
        };
        self.cookie_epoch.fetch_add(1, Ordering::SeqCst);
        let count = snapshot.len();
        self.db.replace_cookies(&snapshot)?;
        Ok(count)
    }

    /// Replace cookies ONLY for `"newportal.yulinu.edu.cn"` or `"jwxt.yulinu.edu.cn"`, preserving
    /// cookies belonging to all other hosts. Rejects login URLs and all other hosts.
    pub fn refresh_host_cookies(&self, page_url: &str, cookie_header: &str) -> CoreResult<usize> {
        let parsed = validate_campus_url(page_url, &self.endpoints.allowed_hosts)?;
        if !is_verified_post_login_url(page_url, &self.endpoints.allowed_hosts) {
            return Err(CoreError::InvalidInput(
                "仅允许从已完成登录的校园页面回传会话 Cookie".into(),
            ));
        }
        let target_host = parsed
            .host_str()
            .map(|h| h.trim_start_matches('.').to_ascii_lowercase())
            .unwrap_or_default();
        if target_host != "newportal.yulinu.edu.cn" && target_host != "jwxt.yulinu.edu.cn" {
            return Err(CoreError::DisallowedUrl(format!(
                "不允许回传主机 {target_host} 的 Cookie"
            )));
        }
        let pairs = parse_cookie_header_pairs(cookie_header);
        if pairs.is_empty() {
            return Ok(0);
        }

        let _persist_guard = self
            .persist_sync_lock
            .lock()
            .map_err(|_| CoreError::Storage("Cookie 持久化锁已损坏".to_string()))?;
        let now = Utc::now().timestamp();
        let snapshot = {
            let mut guard = self
                .cookie_store
                .lock()
                .map_err(|_| CoreError::Storage("CookieStore 锁已损坏".to_string()))?;
            let retained: Vec<PersistedCookie> = snapshot_cookies_from_store(&guard, now)
                .into_iter()
                .filter(|c| c.domain.trim_start_matches('.').to_ascii_lowercase() != target_host)
                .collect();
            guard.clear();
            for c in &retained {
                insert_persisted_cookie(&mut guard, c, now);
            }
            let is_jwxt_host = target_host == "jwxt.yulinu.edu.cn";
            insert_header_pairs_for_url(&mut guard, &parsed, &pairs, is_jwxt_host);
            snapshot_cookies_from_store(&guard, now)
        };
        self.cookie_epoch.fetch_add(1, Ordering::SeqCst);
        let count = snapshot.len();
        self.db.replace_cookies(&snapshot)?;
        Ok(count)
    }

    /// Export cookies matching `target_url` strictly for Rust -> JNI native memory injection.
    pub fn cookies_for_url(&self, target_url: &str) -> CoreResult<Vec<WebCookieItem>> {
        let parsed = validate_campus_url(target_url, &self.endpoints.allowed_hosts)?;
        let host = parsed.host_str().unwrap_or_default();
        let req_path = parsed.path();
        let is_https = parsed.scheme() == "https";
        let items = self
            .db
            .cookies_for_host(host)?
            .into_iter()
            .filter(|c| (!c.secure || is_https) && req_path.starts_with(&c.path))
            .map(|c| WebCookieItem {
                domain: c.domain,
                path: c.path,
                name: c.name,
                value: c.value,
                secure: c.secure,
                http_only: c.http_only,
            })
            .collect();
        Ok(items)
    }

    /// Perform a GET request following up to 10 redirects while validating every hop and persisting cookies.
    pub async fn get_following_redirects(
        &self,
        initial_url: &str,
    ) -> CoreResult<(Url, reqwest::Response)> {
        let mut current = validate_campus_url(initial_url, &self.endpoints.allowed_hosts)?;
        for _ in 0..10 {
            let resp = self.http.get(current.clone()).send().await?;
            self.persist_cookies_async().await?;
            if resp.status().is_redirection() {
                let loc = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| CoreError::Network("重定向响应缺少 Location".into()))?;
                current = validate_redirect_hop(&current, loc, &self.endpoints.allowed_hosts)?;
                continue;
            }
            return Ok((current, resp));
        }
        Err(CoreError::Network("重定向次数过多".into()))
    }

    /// Step 1 of live Yulin University CAS login: fetch hidden form tokens + `captcha.jsp` image.
    pub async fn fetch_cas_challenge(&self) -> CoreResult<CasChallenge> {
        let base_login = self.endpoints.resolve_url(&self.endpoints.cas_login_url);
        let _ = validate_auth_url(&base_login)?;
        let (final_url, resp) = self.get_following_redirects(&base_login).await?;
        let html = resp.text().await?;
        let fields = parse_cas_login_html(&html);

        let action_url = match fields.action.as_deref() {
            Some(a) => validate_redirect_hop(&final_url, a, &self.endpoints.allowed_hosts)?
                .to_string(),
            None => final_url.to_string(),
        };
        let _ = validate_auth_url(&action_url)?;

        let captcha_data_url = if let Some(src) = fields.captcha_src {
            let cap_url = validate_redirect_hop(&final_url, &src, &self.endpoints.allowed_hosts)?;
            let cap_resp = self.http.get(cap_url).send().await?;
            self.persist_cookies_async().await?;
            let mime = cap_resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("image/jpeg")
                .split(';')
                .next()
                .unwrap_or("image/jpeg")
                .to_string();
            let bytes = cap_resp.bytes().await?;
            if !bytes.is_empty() {
                Some(format!("data:{mime};base64,{}", B64.encode(&bytes)))
            } else {
                None
            }
        } else {
            None
        };

        Ok(CasChallenge {
            login_url: final_url.to_string(),
            action_url,
            lt: fields.lt,
            execution: fields.execution,
            rsa_exp_hex: fields.rsa_exp_hex,
            rsa_mod_hex: fields.rsa_mod_hex,
            has_captcha: fields.has_captcha,
            captcha_data_url,
        })
    }

    /// Execute Shiro-CAS handshake (`GET /auth?service=...` -> `cas.yulinu.edu.cn` -> `/shiro-cas?ticket=...` -> `/`).
    pub async fn establish_portal_session(&self) -> CoreResult<()> {
        let portal = self
            .endpoints
            .resolve_url(self.endpoints.portal_base.trim_end_matches('/'));
        let auth_url = format!("{portal}/auth?service={portal}/");
        let _ = self.get_following_redirects(&auth_url).await?;
        self.persist_cookies_async().await?;
        Ok(())
    }

    /// Establish a ZFSoft JWXT session via CAS SSO (`http://jwxt.yulinu.edu.cn/sso/lyiotlogin`).
    pub async fn establish_jwxt_session(&self) -> CoreResult<()> {
        let sso_url = self.endpoints.resolve_url(JWXT_SSO_LOGIN_URL);
        let _ = self.get_following_redirects(&sso_url).await?;
        self.persist_cookies_async().await?;
        Ok(())
    }

    fn build_jwxt_referer(validated_url: &Url, jwxt_base: &str) -> String {
        let mut has_gnmkdm = false;
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (k, v) in validated_url.query_pairs() {
            if k == "doType" {
                continue;
            }
            if k == "gnmkdm" {
                has_gnmkdm = true;
            }
            pairs.push((k.into_owned(), v.into_owned()));
        }
        if has_gnmkdm {
            let mut referer = validated_url.clone();
            referer.set_query(None);
            {
                let mut q = referer.query_pairs_mut();
                for (k, v) in pairs {
                    q.append_pair(&k, &v);
                }
                q.append_pair("layout", "default");
            }
            referer.to_string()
        } else {
            format!("{jwxt_base}/jwglxt/")
        }
    }

    fn summarize_non_json_body(
        status: reqwest::StatusCode,
        content_type: Option<&str>,
        body: &str,
    ) -> String {
        let ct = content_type.unwrap_or("unknown");
        let lower = body.to_ascii_lowercase();
        let title = if let Some(start) = lower.find("<title") {
            lower[start..].find('>').and_then(|gt| {
                let content_start = start + gt + 1;
                let end_rel = lower[content_start..].find("</title>")?;
                let raw = body.get(content_start..content_start + end_rel)?;
                let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                let truncated: String = cleaned.chars().take(80).collect();
                (!truncated.is_empty()).then_some(truncated)
            })
        } else {
            None
        };
        match title {
            Some(t) => format!("HTTP {status}, {ct}, title=\"{t}\""),
            None => format!("HTTP {status}, {ct}"),
        }
    }

    /// Perform an authenticated `application/x-www-form-urlencoded` POST against `jwxt.yulinu.edu.cn`
    /// and parse the JSON response. Automatically re-establishes the JWXT SSO session once on expiry.
    pub async fn jwxt_post_form_json(
        &self,
        path_and_query: &str,
        form: &[(&str, String)],
    ) -> CoreResult<serde_json::Value> {
        let jwxt_base = self
            .endpoints
            .resolve_url(JWXT_BASE_URL)
            .trim_end_matches('/')
            .to_string();
        let full_url =
            if path_and_query.starts_with("http://") || path_and_query.starts_with("https://") {
                path_and_query.to_string()
            } else {
                format!("{jwxt_base}/{}", path_and_query.trim_start_matches('/'))
            };
        let validated_url = validate_campus_url(&full_url, &self.endpoints.allowed_hosts)?;
        let origin = validated_url.origin().ascii_serialization();
        let referer = Self::build_jwxt_referer(&validated_url, &jwxt_base);

        for attempt in 0..=1 {
            let epoch_before = self.jwxt_reauth_epoch.load(Ordering::Acquire);
            let resp = self
                .http
                .post(validated_url.clone())
                .header(
                    reqwest::header::ACCEPT,
                    "application/json, text/javascript, */*; q=0.01",
                )
                .header(reqwest::header::ORIGIN, &origin)
                .header(reqwest::header::REFERER, &referer)
                .header("X-Requested-With", "XMLHttpRequest")
                .form(form)
                .send()
                .await?;
            self.persist_cookies_async().await?;

            let status = resp.status();
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            let is_expired_status = status == reqwest::StatusCode::UNAUTHORIZED
                || status.as_u16() == 901
                || status.as_u16() == 902;
            let expired_header = (is_expired_status || status.is_redirection())
                && is_auth_expired_response(
                    status,
                    location.as_deref(),
                    content_type.as_deref(),
                    "",
                );

            let mut needs_reauth = expired_header;
            let body_text = if !expired_header {
                if status.is_redirection() {
                    return Err(CoreError::ParseChanged {
                        module: "jwxt_api".into(),
                        detail: format!("请求 {path_and_query} 返回意外重定向 HTTP {status}"),
                    });
                }
                let text = resp.text().await?;
                let preview: String = text.chars().take(2048).collect();
                if is_auth_expired_response(
                    status,
                    location.as_deref(),
                    content_type.as_deref(),
                    &preview,
                ) {
                    needs_reauth = true;
                }
                text
            } else {
                String::new()
            };

            if !needs_reauth && !status.is_success() {
                return Err(CoreError::ParseChanged {
                    module: "jwxt_api".into(),
                    detail: format!("请求 {path_and_query} 返回 HTTP {status}"),
                });
            }

            let parsed = if !needs_reauth {
                let val: serde_json::Value =
                    serde_json::from_str(&body_text).map_err(|e| CoreError::ParseChanged {
                        module: "jwxt_api".into(),
                        detail: format!(
                            "响应不是有效 JSON ({}): {e}",
                            Self::summarize_non_json_body(status, content_type.as_deref(), &body_text)
                        ),
                    })?;
                if val.pointer("/meta/statusCode").and_then(|v| v.as_u64()) == Some(401)
                    || val.get("statusCode").and_then(|v| v.as_u64()) == Some(401)
                {
                    needs_reauth = true;
                    None
                } else {
                    Some(val)
                }
            } else {
                None
            };

            if needs_reauth {
                if attempt == 0 {
                    let _guard = self.reauth_lock.lock().await;
                    if self.jwxt_reauth_epoch.load(Ordering::Acquire) != epoch_before {
                        continue;
                    }
                    match self.establish_jwxt_session().await {
                        Ok(()) => {
                            self.jwxt_reauth_epoch.fetch_add(1, Ordering::Release);
                            continue;
                        }
                        Err(CoreError::Tls(_)) => return Err(CoreError::AuthExpired),
                        Err(e) => return Err(e),
                    }
                }
                return Err(CoreError::AuthExpired);
            }

            if let Some(val) = parsed {
                return Ok(val);
            }
        }
        Err(CoreError::AuthExpired)
    }

    /// Verify authenticated portal session via `POST /tryLoginUserInfo` and return user context.
    pub async fn verify_portal_session(&self) -> CoreResult<Option<PortalUserContext>> {
        let portal = self
            .endpoints
            .resolve_url(self.endpoints.portal_base.trim_end_matches('/'));
        let url = format!("{portal}/tryLoginUserInfo");
        let validated_url = validate_campus_url(&url, &self.endpoints.allowed_hosts)?;
        let resp = self
            .http
            .post(validated_url)
            .header(reqwest::header::REFERER, format!("{portal}/"))
            .header("X-Requested-With", "XMLHttpRequest")
            .body("")
            .send()
            .await?;
        self.persist_cookies_async().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        let val: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let success = val
            .pointer("/meta/success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !success {
            return Ok(None);
        }
        let user_id = val
            .pointer("/data/userId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if user_id.is_empty() {
            return Ok(None);
        }
        let user_name = val
            .pointer("/data/userName")
            .and_then(|v| v.as_str())
            .unwrap_or(&user_id);
        let nick = val
            .pointer("/data/userNickname")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(user_name)
            .to_string();
        let org_id = val
            .pointer("/data/orgId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let department_name = val
            .pointer("/data/departmentName")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        Ok(Some(PortalUserContext {
            user_id,
            display_name: nick,
            org_id,
            department_name,
        }))
    }

    /// Perform authenticated GET request against `newportal.yulinu.edu.cn:4106/api/*` with MD5 gateway headers.
    /// Automatically re-establishes the portal session and replays at most once if auth expired.
    pub async fn portal_get_json(&self, path_and_query: &str) -> CoreResult<serde_json::Value> {
        let portal = self
            .endpoints
            .resolve_url(self.endpoints.portal_base.trim_end_matches('/'));
        let full_url =
            if path_and_query.starts_with("http://") || path_and_query.starts_with("https://") {
                path_and_query.to_string()
            } else {
                format!("{portal}/{}", path_and_query.trim_start_matches('/'))
            };
        let validated_url = validate_campus_url(&full_url, &self.endpoints.allowed_hosts)?;

        let db = self.db.clone();
        let (mut user_id, mut org_id) = tokio::task::spawn_blocking(move || -> CoreResult<_> {
            let uid = db.get_meta("portal_user_id")?.unwrap_or_default();
            let oid = db.get_meta("portal_org_id")?.unwrap_or_default();
            Ok((uid, oid))
        })
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))??;

        for attempt in 0..=1 {
            let epoch_before = self.portal_reauth_epoch.load(Ordering::Acquire);
            let ts_ms = Utc::now().timestamp_millis();
            let csrf = compute_portal_csrf(ts_ms);

            let resp = self
                .http
                .get(validated_url.clone())
                .header(reqwest::header::REFERER, format!("{portal}/"))
                .header("X-Requested-With", "XMLHttpRequest")
                .header("csrfTimestamp", ts_ms.to_string())
                .header("csrfToken", csrf)
                .header("loginUserId", &user_id)
                .header("loginUserName", &user_id)
                .header("loginUserOrgId", &org_id)
                .send()
                .await?;
            self.persist_cookies_async().await?;

            let status = resp.status();
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            let is_expired_status = status == reqwest::StatusCode::UNAUTHORIZED
                || status.as_u16() == 901
                || status.as_u16() == 902;
            let expired_header = (is_expired_status || status.is_redirection())
                && is_auth_expired_response(
                    status,
                    location.as_deref(),
                    content_type.as_deref(),
                    "",
                );

            let mut needs_reauth = expired_header;
            let body_text = if !expired_header {
                if status.is_redirection() {
                    return Err(CoreError::ParseChanged {
                        module: "portal_api".into(),
                        detail: format!("请求 {path_and_query} 返回意外重定向 HTTP {status}"),
                    });
                }
                let text = resp.text().await?;
                let preview: String = text.chars().take(2048).collect();
                if is_auth_expired_response(
                    status,
                    location.as_deref(),
                    content_type.as_deref(),
                    &preview,
                ) {
                    needs_reauth = true;
                }
                text
            } else {
                String::new()
            };

            if !needs_reauth && !status.is_success() {
                return Err(CoreError::ParseChanged {
                    module: "portal_api".into(),
                    detail: format!("请求 {path_and_query} 返回 HTTP {status}"),
                });
            }

            let parsed = if !needs_reauth {
                let val: serde_json::Value =
                    serde_json::from_str(&body_text).map_err(|e| CoreError::ParseChanged {
                        module: "portal_api".into(),
                        detail: format!(
                            "响应不是有效 JSON ({}): {e}",
                            Self::summarize_non_json_body(status, content_type.as_deref(), &body_text)
                        ),
                    })?;
                if val.pointer("/meta/statusCode").and_then(|v| v.as_u64()) == Some(401) {
                    needs_reauth = true;
                    None
                } else {
                    Some(val)
                }
            } else {
                None
            };

            if needs_reauth {
                if attempt == 0 {
                    let _guard = self.reauth_lock.lock().await;
                    if self.portal_reauth_epoch.load(Ordering::Acquire) != epoch_before {
                        let db_refresh = self.db.clone();
                        if let Ok(Ok((uid, oid))) = tokio::task::spawn_blocking(move || -> CoreResult<_> {
                            Ok((
                                db_refresh.get_meta("portal_user_id")?.unwrap_or_default(),
                                db_refresh.get_meta("portal_org_id")?.unwrap_or_default(),
                            ))
                        })
                        .await
                        {
                            if !uid.is_empty() {
                                user_id = uid;
                                org_id = oid;
                            }
                        }
                        continue;
                    }
                    match self.establish_portal_session().await {
                        Ok(()) => {}
                        Err(CoreError::Tls(_)) => return Err(CoreError::AuthExpired),
                        Err(e) => return Err(e),
                    }
                    match self.verify_portal_session().await {
                        Ok(Some(ctx)) => {
                            user_id = ctx.user_id;
                            org_id = ctx.org_id;
                            let db_save = self.db.clone();
                            let uid_s = user_id.clone();
                            let oid_s = org_id.clone();
                            let _ = tokio::task::spawn_blocking(move || -> CoreResult<()> {
                                db_save.set_meta("portal_user_id", &uid_s)?;
                                db_save.set_meta("portal_org_id", &oid_s)?;
                                Ok(())
                            })
                            .await;
                            self.portal_reauth_epoch.fetch_add(1, Ordering::Release);
                            continue;
                        }
                        Ok(None) | Err(CoreError::Tls(_)) => return Err(CoreError::AuthExpired),
                        Err(e) => return Err(e),
                    }
                }
                return Err(CoreError::AuthExpired);
            }

            if let Some(val) = parsed {
                return Ok(val);
            }
        }
        Err(CoreError::AuthExpired)
    }

    /// Step 2 of live Yulin University CAS login:
    /// 1) RSA-encrypt password & POST form + captcha + `warn=true` + `lt` + `execution`.
    /// 2) Follow redirects & run Shiro-CAS `/auth` handshake on `newportal.yulinu.edu.cn:4106`.
    /// 3) Verify session via `POST /tryLoginUserInfo` and return real `PortalUserContext`.
    pub async fn login_cas(
        &self,
        student_id: &str,
        password: &str,
        captcha: Option<&str>,
        challenge: &CasChallenge,
    ) -> CoreResult<PortalUserContext> {
        if student_id.trim().is_empty() || password.is_empty() {
            return Err(CoreError::InvalidInput("学号和密码不能为空".to_string()));
        }
        if challenge.has_captcha && captcha.map(|c| c.trim().is_empty()).unwrap_or(true) {
            return Err(CoreError::CaptchaRequired {
                login_url: challenge.login_url.clone(),
            });
        }

        let pwd_payload = match (&challenge.rsa_exp_hex, &challenge.rsa_mod_hex) {
            (Some(exp), Some(modulus)) => rsa_encrypt_shapiro(password, exp, modulus)?,
            _ => password.to_string(),
        };

        let mut form = vec![
            ("username", student_id.trim().to_string()),
            ("password", pwd_payload),
            ("warn", "true".to_string()),
            ("_eventId", "submit".to_string()),
        ];
        if let Some(cap) = captcha {
            form.push(("captcha", cap.trim().to_string()));
        }
        if let Some(lt) = &challenge.lt {
            form.push(("lt", lt.clone()));
        }
        if let Some(ex) = &challenge.execution {
            form.push(("execution", ex.clone()));
        }

        let post_url = validate_auth_url(&challenge.action_url)?;
        let mut resp = self.http.post(post_url.clone()).form(&form).send().await?;
        self.persist_cookies_async().await?;

        let mut current = post_url;
        let mut hops = 0u8;
        while resp.status().is_redirection() {
            if hops >= 8 {
                return Err(CoreError::Network("登录重定向次数过多".into()));
            }
            hops += 1;
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| CoreError::Network("登录跳转缺少 Location".into()))?;
            current = validate_redirect_hop(&current, loc, &self.endpoints.allowed_hosts)?;
            resp = self.http.get(current.clone()).send().await?;
            self.persist_cookies_async().await?;
        }

        let final_str = current.to_string();
        let body = resp.text().await?;
        let still_on_login = !is_verified_post_login_url(&final_str, &self.endpoints.allowed_hosts)
            || body.contains("id=\"fm1\"")
            || body.contains("name=\"fm1\"");

        if still_on_login {
            if body.contains("验证码") && (body.contains("错误") || body.contains("不正确")) {
                return Err(CoreError::InvalidInput("验证码错误，请刷新后重试".into()));
            }
            if body.contains("密码") || body.contains("用户名") || body.contains("错误") {
                return Err(CoreError::InvalidCredentials);
            }
            return Err(CoreError::CaptchaRequired {
                login_url: challenge.login_url.clone(),
            });
        }

        // Complete Shiro-CAS ticket exchange against `newportal.yulinu.edu.cn:4106`
        self.establish_portal_session().await?;

        // Confirm authenticated session via `/tryLoginUserInfo`
        match self.verify_portal_session().await? {
            Some(ctx) => Ok(ctx),
            None => Err(CoreError::AuthExpired),
        }
    }
}

impl CasClient {
    pub async fn jwxt_get_html(&self, path_and_query: &str) -> CoreResult<String> {
        if path_and_query != "/jwglxt/xtgl/index_initMenu.html" {
            return Err(CoreError::InvalidInput("不允许的教务页面".into()));
        }
        let base = self.endpoints.resolve_url(JWXT_BASE_URL);
        let url = validate_campus_url(&format!("{}{path_and_query}", base.trim_end_matches('/')), &self.endpoints.allowed_hosts)?;
        for attempt in 0..=1 {
            let epoch = self.jwxt_reauth_epoch.load(Ordering::Acquire);
            let resp = self.http.get(url.clone()).header(reqwest::header::ACCEPT, "text/html").send().await?;
            self.persist_cookies_async().await?;
            let status = resp.status();
            let location = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_owned);
            let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_owned);
            let header_expired = is_auth_expired_response(status, location.as_deref(), content_type.as_deref(), "");
            if status.is_redirection() && !header_expired {
                return Err(CoreError::ParseChanged { module: "jwxt_menu".into(), detail: "意外重定向".into() });
            }
            let body = if header_expired { String::new() } else { resp.text().await? };
            let preview: String = body.chars().take(2048).collect();
            if header_expired || is_auth_expired_response(status, location.as_deref(), content_type.as_deref(), &preview) {
                if attempt == 1 { return Err(CoreError::AuthExpired); }
                let _guard = self.reauth_lock.lock().await;
                if self.jwxt_reauth_epoch.load(Ordering::Acquire) == epoch {
                    match self.establish_jwxt_session().await {
                        Ok(()) => { self.jwxt_reauth_epoch.fetch_add(1, Ordering::Release); }
                        Err(CoreError::Tls(_)) => return Err(CoreError::AuthExpired),
                        Err(e) => return Err(e),
                    }
                }
                continue;
            }
            if !status.is_success() {
                return Err(CoreError::ParseChanged { module: "jwxt_menu".into(), detail: format!("HTTP {status}") });
            }
            return Ok(body);
        }
        Err(CoreError::AuthExpired)
    }
}

#[cfg(test)]
mod ui_session_tests {
    use super::is_auth_expired_response;
    use reqwest::StatusCode;

    #[test]
    fn detects_expired_sessions_without_treating_normal_pages_as_login() {
        assert!(is_auth_expired_response(StatusCode::UNAUTHORIZED, None, None, ""));
        assert!(is_auth_expired_response(StatusCode::FOUND, Some("/cas/login"), None, ""));
        assert!(is_auth_expired_response(StatusCode::OK, None, Some("text/html"), "<form id=\"fm1\">"));
        assert!(is_auth_expired_response(StatusCode::OK, None, Some("application/json"), "{\"statusCode\":401}"));
        assert!(!is_auth_expired_response(StatusCode::OK, None, Some("text/html"), "<p>schedule</p>"));
    }
}
