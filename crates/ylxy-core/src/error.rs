use serde::Serialize;
use thiserror::Error;

/// Core domain error enum for `ylxy-core`.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("会话已过期，请重新登录")]
    AuthExpired,

    #[error("账号、密码或验证码不正确")]
    InvalidCredentials,

    #[error("请获取验证码后填写并登录")]
    CaptchaRequired { login_url: String },

    #[error("当前网络无法访问校内服务（{host}），请连接校园网或启用 WebVPN")]
    CampusNetworkRequired { host: String },

    #[error("请求超时 ({0})，请检查网络连接后重试")]
    Timeout(String),

    #[error("TLS 证书或加密连接校验失败: {0}")]
    Tls(String),

    #[error("页面或接口结构不匹配 ({module}): {detail}")]
    ParseChanged { module: String, detail: String },

    #[error("URL 不在允许的校园域白名单内: {0}")]
    DisallowedUrl(String),

    #[error("网络请求失败: {0}")]
    Network(String),

    #[error("本地数据库错误: {0}")]
    Storage(String),

    #[error("加解密错误: {0}")]
    Crypto(String),

    #[error("参数错误: {0}")]
    InvalidInput(String),

    #[error("窗口或原生桥操作失败: {0}")]
    Platform(String),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
}

pub(crate) fn is_intranet_host(host: &str) -> bool {
    host == "59.75.98.24"
        || host == "59.75.98.3"
        || host.starts_with("10.")
        || host.starts_with("172.")
        || host.starts_with("192.168.")
}

impl From<reqwest::Error> for CoreError {
    fn from(err: reqwest::Error) -> Self {
        use std::error::Error;
        let host = err
            .url()
            .and_then(|u| u.host_str())
            .unwrap_or("unknown")
            .to_string();
        let mut chain = vec![err.to_string()];
        let mut cur = err.source();
        while let Some(s) = cur {
            chain.push(s.to_string());
            cur = s.source();
        }
        let detail = chain.join(" -> ");
        let is_intranet = is_intranet_host(&host);
        if err.is_timeout() {
            if is_intranet {
                return CoreError::CampusNetworkRequired { host };
            }
            return CoreError::Timeout(host);
        }
        let lower = detail.to_lowercase();
        if lower.contains("certificate")
            || lower.contains("tls")
            || lower.contains("handshake")
            || lower.contains("alert")
        {
            return CoreError::Tls(format!(
                "{detail}（提示：若校内 CAS 仅支持旧版 TLS 1.2 CBC 套件，Android 端请使用「网页认证兜底」）"
            ));
        }
        if err.is_connect() {
            if is_intranet {
                return CoreError::CampusNetworkRequired { host };
            }
            return CoreError::Network(format!("无法连接到 {host}: {detail}"));
        }
        CoreError::Network(detail)
    }
}

impl From<rusqlite::Error> for CoreError {
    fn from(err: rusqlite::Error) -> Self {
        CoreError::Storage(err.to_string())
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(err: serde_json::Error) -> Self {
        CoreError::Storage(format!("JSON 解析/序列化失败: {err}"))
    }
}

/// Serializable error payload returned over Tauri IPC.
#[derive(Debug, Clone, Serialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_url: Option<String>,
}

impl From<CoreError> for ApiError {
    fn from(err: CoreError) -> Self {
        let (code, login_url) = match &err {
            CoreError::AuthExpired => ("AUTH_EXPIRED", None),
            CoreError::InvalidCredentials => ("INVALID_CREDENTIALS", None),
            CoreError::CaptchaRequired { login_url } => {
                ("CAPTCHA_REQUIRED", Some(login_url.clone()))
            }
            CoreError::CampusNetworkRequired { .. } => ("CAMPUS_NETWORK_REQUIRED", None),
            CoreError::Timeout(_) => ("TIMEOUT", None),
            CoreError::Tls(_) => ("TLS_ERROR", None),
            CoreError::ParseChanged { .. } => ("PARSE_CHANGED", None),
            CoreError::DisallowedUrl(_) => ("DISALLOWED_URL", None),
            CoreError::Network(_) => ("NETWORK_ERROR", None),
            CoreError::Storage(_) => ("STORAGE_ERROR", None),
            CoreError::Crypto(_) => ("CRYPTO_ERROR", None),
            CoreError::InvalidInput(_) => ("INVALID_INPUT", None),
            CoreError::Platform(_) => ("PLATFORM_ERROR", None),
            CoreError::Io(_) => ("IO_ERROR", None),
        };
        ApiError {
            code: code.to_string(),
            message: err.to_string(),
            login_url,
        }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
