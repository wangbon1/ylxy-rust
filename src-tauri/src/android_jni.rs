//! Android JNI bridge keeping master keys and light-app session cookies **strictly inside
//! native memory** (never exposed to WebView JavaScript).

use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jint, jstring};
use jni::JNIEnv;
use std::sync::OnceLock;

use crate::consume_pending_launch;

static ANDROID_MASTER_KEY: OnceLock<([u8; 32], bool, String)> = OnceLock::new();

pub fn get_android_master_key() -> Option<([u8; 32], bool, String)> {
    ANDROID_MASTER_KEY
        .get()
        .map(|(key, reset, backend)| (*key, *reset, backend.clone()))
}

/// Called by `MainActivity.onCreate` BEFORE Tauri initializes Rust state.
#[no_mangle]
pub extern "system" fn Java_com_ylxy_rust_MainActivity_nativeSetMasterKey(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key_bytes: JByteArray<'_>,
    key_reset: jboolean,
    key_backend: JString<'_>,
) {
    let backend: String = env
        .get_string(&key_backend)
        .map(|s| s.into())
        .unwrap_or_default();
    let backend = if backend.trim().is_empty() {
        "android_keystore_unknown".to_string()
    } else {
        backend
    };
    if let Ok(bytes) = env.convert_byte_array(key_bytes) {
        if bytes.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            let _ = ANDROID_MASTER_KEY.set((key, key_reset != 0, backend));
        }
    }
}

/// Called by `MainActivity` after `AuthWebViewActivity` returns.
/// Stages cookies strictly inside native memory and returns a single-use opaque auth token.
#[no_mangle]
pub extern "system" fn Java_com_ylxy_rust_MainActivity_nativeStageAuthCookies(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    page_url: JString<'_>,
    cookie_header: JString<'_>,
    jwxt_url: JString<'_>,
    jwxt_cookie_header: JString<'_>,
) -> jstring {
    let url_str: String = env.get_string(&page_url).map(|s| s.into()).unwrap_or_default();
    let cookie_str: String = env
        .get_string(&cookie_header)
        .map(|s| s.into())
        .unwrap_or_default();
    let jwxt_url_opt: Option<String> = env
        .get_string(&jwxt_url)
        .map(String::from)
        .ok()
        .filter(|s| !s.trim().is_empty());
    let jwxt_cookie_opt: Option<String> = env
        .get_string(&jwxt_cookie_header)
        .map(String::from)
        .ok()
        .filter(|s| !s.trim().is_empty());
    let token = if url_str.is_empty() || cookie_str.is_empty() {
        String::new()
    } else {
        crate::stage_pending_auth_import(url_str, cookie_str, jwxt_url_opt, jwxt_cookie_opt)
            .unwrap_or_default()
    };
    env.new_string(token)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Called by `LightAppActivity.onCreate` to atomically consume a single-use launch token.
/// Returns serialized JSON `{ url, title, cookies, allowedHosts }` or `""` if invalid/expired.
#[no_mangle]
pub extern "system" fn Java_com_ylxy_rust_LightAppActivity_nativeConsumeLightAppLaunch(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    token: JString<'_>,
) -> jstring {
    let token_str: String = match env.get_string(&token) {
        Ok(s) => s.into(),
        Err(_) => {
            return env
                .new_string("")
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut())
        }
    };
    let json = consume_pending_launch(&token_str).unwrap_or_default();
    env.new_string(json)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Called by `LightAppActivity` on pause/destroy to sync fresh `newportal`/`jwxt` host cookies
/// back into Rust strictly inside native memory (never exposed to JS).
#[no_mangle]
pub extern "system" fn Java_com_ylxy_rust_LightAppActivity_nativeRefreshHostCookies(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    page_url: JString<'_>,
    cookie_header: JString<'_>,
) -> jint {
    let url_str: String = env.get_string(&page_url).map(|s| s.into()).unwrap_or_default();
    let cookie_str: String = env
        .get_string(&cookie_header)
        .map(|s| s.into())
        .unwrap_or_default();
    if url_str.is_empty() || cookie_str.is_empty() {
        return 0;
    }
    let Some(service) = crate::get_app_service() else {
        return 0;
    };
    service
        .refresh_host_cookies(&url_str, &cookie_str)
        .unwrap_or(0) as jint
}
