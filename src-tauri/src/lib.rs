use rand::RngCore;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{Manager, State};
use ylxy_core::JwxtMenuProbeItem;
use ylxy_core::{
    ApiError, AppService, AuthStatus, BootstrapState, CampusDirectoryResult, CasChallenge,
    Database, EndpointConfig, Exam, FreeClassroomQuery, FreeClassroomResult, GpaScale, GpaSummary,
    LaunchTarget, LibraryOverview, LibrarySearchResult, LightApp, NotificationItem, ProviderMode,
    SchoolIntroDetail, SchoolIntroOverview, Score, SyncReport, TimetableData, TodoItem,
    WebCookieItem, YwtbOverview,
};

#[cfg(target_os = "android")]
mod android_jni;

const LAUNCH_TOKEN_TTL: Duration = Duration::from_secs(15);
const AUTH_TOKEN_TTL: Duration = Duration::from_secs(30);

struct PendingAuthImport {
    page_url: String,
    cookie_header: String,
    jwxt_url: Option<String>,
    jwxt_cookie_header: Option<String>,
    created_at: Instant,
}

static PENDING_AUTH_IMPORTS: OnceLock<Mutex<HashMap<String, PendingAuthImport>>> = OnceLock::new();

fn pending_auth_store() -> &'static Mutex<HashMap<String, PendingAuthImport>> {
    PENDING_AUTH_IMPORTS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[allow(dead_code)]
pub(crate) fn stage_pending_auth_import(
    page_url: String,
    cookie_header: String,
    jwxt_url: Option<String>,
    jwxt_cookie_header: Option<String>,
) -> Option<String> {
    let mut raw = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut raw);
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();

    let mut map = pending_auth_store().lock().ok()?;
    map.retain(|_, v| v.created_at.elapsed() < AUTH_TOKEN_TTL);
    map.insert(
        token.clone(),
        PendingAuthImport {
            page_url,
            cookie_header,
            jwxt_url,
            jwxt_cookie_header,
            created_at: Instant::now(),
        },
    );
    Some(token)
}

#[allow(dead_code)]
fn consume_pending_auth_import(
    token: &str,
) -> Option<(String, String, Option<String>, Option<String>)> {
    let mut map = pending_auth_store().lock().ok()?;
    map.retain(|_, v| v.created_at.elapsed() < AUTH_TOKEN_TTL);
    let entry = map.remove(token)?;
    Some((
        entry.page_url,
        entry.cookie_header,
        entry.jwxt_url,
        entry.jwxt_cookie_header,
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingLaunchEntry {
    launch_mode: String,
    url: String,
    title: String,
    cookies: Vec<WebCookieItem>,
    allowed_hosts: Vec<String>,
    #[serde(skip)]
    created_at: Instant,
}

static PENDING_LAUNCHES: OnceLock<Mutex<HashMap<String, PendingLaunchEntry>>> = OnceLock::new();

fn pending_store() -> &'static Mutex<HashMap<String, PendingLaunchEntry>> {
    PENDING_LAUNCHES.get_or_init(|| Mutex::new(HashMap::new()))
}

#[allow(dead_code)]
fn issue_pending_launch(entry: PendingLaunchEntry) -> Result<String, ApiError> {
    let mut raw = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut raw);
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();

    let mut map = pending_store()
        .lock()
        .map_err(|_| ApiError::from(ylxy_core::CoreError::Platform("启动令牌锁损坏".into())))?;
    // Purge expired tokens eagerly
    map.retain(|_, v| v.created_at.elapsed() < LAUNCH_TOKEN_TTL);
    map.insert(token.clone(), entry);
    Ok(token)
}

#[allow(dead_code)]
pub(crate) fn consume_pending_launch(token: &str) -> Option<String> {
    let mut map = pending_store().lock().ok()?;
    map.retain(|_, v| v.created_at.elapsed() < LAUNCH_TOKEN_TTL);
    let entry = map.remove(token)?;
    serde_json::to_string(&entry).ok()
}

struct AppState {
    service: Arc<AppService>,
}

/// Safe payload returned to JS — NEVER contains cookies or arbitrary unvalidated URLs!
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenLightAppResult {
    launch_mode: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_token: Option<String>,
    opened_by_desktop: bool,
    desktop_session_shared: bool,
}

#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapState, ApiError> {
    state.service.bootstrap_state().map_err(ApiError::from)
}

#[tauri::command]
async fn sync_all(state: State<'_, AppState>) -> Result<SyncReport, ApiError> {
    state.service.sync_all().await.map_err(ApiError::from)
}

#[tauri::command]
fn get_timetable(
    state: State<'_, AppState>,
    term_id: Option<String>,
) -> Result<TimetableData, ApiError> {
    state
        .service
        .get_timetable(term_id.as_deref())
        .map_err(ApiError::from)
}

#[tauri::command]
fn get_scores(state: State<'_, AppState>, term_id: Option<String>) -> Result<Vec<Score>, ApiError> {
    state
        .service
        .get_scores(term_id.as_deref())
        .map_err(ApiError::from)
}

#[tauri::command]
fn mark_scores_seen(state: State<'_, AppState>) -> Result<(), ApiError> {
    state.service.mark_scores_seen().map_err(ApiError::from)
}

#[tauri::command]
fn calculate_gpa(
    state: State<'_, AppState>,
    scale: GpaScale,
    excluded_ids: Vec<String>,
    term_id: Option<String>,
) -> Result<GpaSummary, ApiError> {
    state
        .service
        .calculate_gpa(term_id.as_deref(), scale, &excluded_ids)
        .map_err(ApiError::from)
}

#[tauri::command]
fn get_exams(state: State<'_, AppState>) -> Result<Vec<Exam>, ApiError> {
    state.service.get_exams().map_err(ApiError::from)
}

#[tauri::command]
fn save_local_exam(state: State<'_, AppState>, exam: Exam) -> Result<Vec<Exam>, ApiError> {
    state.service.save_local_exam(&exam).map_err(ApiError::from)
}

#[tauri::command]
fn delete_local_exam(state: State<'_, AppState>, id: String) -> Result<Vec<Exam>, ApiError> {
    state.service.delete_local_exam(&id).map_err(ApiError::from)
}

#[tauri::command]
fn save_local_todo(state: State<'_, AppState>, todo: TodoItem) -> Result<Vec<TodoItem>, ApiError> {
    state.service.save_local_todo(&todo).map_err(ApiError::from)
}

#[tauri::command]
fn delete_local_todo(state: State<'_, AppState>, id: String) -> Result<Vec<TodoItem>, ApiError> {
    state.service.delete_local_todo(&id).map_err(ApiError::from)
}

#[tauri::command]
fn export_exams_ics(state: State<'_, AppState>) -> Result<String, ApiError> {
    state.service.export_exams_ics().map_err(ApiError::from)
}

#[tauri::command]
fn export_timetable_ics(
    state: State<'_, AppState>,
    term_id: Option<String>,
    remind_minutes: Option<u16>,
) -> Result<String, ApiError> {
    state.service.export_timetable_ics(term_id.as_deref(), remind_minutes).map_err(ApiError::from)
}

#[tauri::command]
fn get_notifications(state: State<'_, AppState>) -> Result<Vec<NotificationItem>, ApiError> {
    state.service.get_notifications().map_err(ApiError::from)
}

#[tauri::command]
fn mark_notification_read(
    state: State<'_, AppState>,
    id: String,
    is_read: bool,
) -> Result<(), ApiError> {
    state
        .service
        .mark_notification_read(&id, is_read)
        .map_err(ApiError::from)
}

#[tauri::command]
fn get_todos(state: State<'_, AppState>) -> Result<Vec<TodoItem>, ApiError> {
    state.service.get_todos().map_err(ApiError::from)
}

#[tauri::command]
fn toggle_todo(
    state: State<'_, AppState>,
    id: String,
    completed: bool,
) -> Result<(), ApiError> {
    state
        .service
        .toggle_todo(&id, completed)
        .map_err(ApiError::from)
}

#[tauri::command]
fn get_light_apps(state: State<'_, AppState>) -> Result<Vec<LightApp>, ApiError> {
    state.service.get_light_apps().map_err(ApiError::from)
}

#[tauri::command]
fn toggle_light_app_pin(
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<(), ApiError> {
    state
        .service
        .toggle_light_app_pin(&id, pinned)
        .map_err(ApiError::from)
}

#[cfg(not(target_os = "android"))]
fn open_external_url_on_desktop(url: &str) -> Result<(), ApiError> {
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("rundll32")
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .spawn()
        .map_err(|e| ApiError::from(ylxy_core::CoreError::Platform(format!("无法启动系统浏览器: {e}"))))?;
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map_err(|e| ApiError::from(ylxy_core::CoreError::Platform(format!("无法启动系统浏览器: {e}"))))?;
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map_err(|e| ApiError::from(ylxy_core::CoreError::Platform(format!("无法启动系统浏览器: {e}"))))?;
    let _ = status;
    Ok(())
}

/// Opens ONLY a registered campus light-app or notification by DB ID (dual-lane policy):
/// - `in_app`: trusted campus allowlist; Android injects scoped cookies via single-use JNI token.
/// - `external`: public HTTP(S) outside allowlist; ZERO cookies, opened in system browser.
#[tauri::command]
async fn open_light_app(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    app_id: Option<String>,
    notification_id: Option<String>,
) -> Result<OpenLightAppResult, ApiError> {
    let target = state
        .service
        .resolve_launch_target(app_id.as_deref(), notification_id.as_deref())
        .map_err(ApiError::from)?;

    match target {
        LaunchTarget::InApp {
            url,
            title,
            cookies,
            allowed_hosts,
        } => {
            #[cfg(not(target_os = "android"))]
            {
                let _ = cookies;
                let _ = allowed_hosts;
                let parsed = url::Url::parse(&url).map_err(|e| {
                    ApiError::from(ylxy_core::CoreError::DisallowedUrl(e.to_string()))
                })?;
                let label = format!(
                    "lightapp-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)
                );
                tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::External(parsed))
                    .title(&title)
                    .inner_size(1024.0, 700.0)
                    .build()
                    .map_err(|e| {
                        ApiError::from(ylxy_core::CoreError::Platform(format!("无法打开窗口: {e}")))
                    })?;
                Ok(OpenLightAppResult {
                    launch_mode: "in_app".to_string(),
                    title,
                    launch_token: None,
                    opened_by_desktop: true,
                    desktop_session_shared: false,
                })
            }

            #[cfg(target_os = "android")]
            {
                let _ = &app;
                let token = issue_pending_launch(PendingLaunchEntry {
                    launch_mode: "in_app".to_string(),
                    url,
                    title: title.clone(),
                    cookies,
                    allowed_hosts,
                    created_at: Instant::now(),
                })?;
                Ok(OpenLightAppResult {
                    launch_mode: "in_app".to_string(),
                    title,
                    launch_token: Some(token),
                    opened_by_desktop: false,
                    desktop_session_shared: false,
                })
            }
        }
        LaunchTarget::External { url, title } => {
            #[cfg(not(target_os = "android"))]
            {
                let _ = &app;
                open_external_url_on_desktop(&url)?;
                Ok(OpenLightAppResult {
                    launch_mode: "external".to_string(),
                    title,
                    launch_token: None,
                    opened_by_desktop: true,
                    desktop_session_shared: false,
                })
            }

            #[cfg(target_os = "android")]
            {
                let _ = &app;
                let token = issue_pending_launch(PendingLaunchEntry {
                    launch_mode: "external".to_string(),
                    url,
                    title: title.clone(),
                    cookies: Vec::new(),
                    allowed_hosts: Vec::new(),
                    created_at: Instant::now(),
                })?;
                Ok(OpenLightAppResult {
                    launch_mode: "external".to_string(),
                    title,
                    launch_token: Some(token),
                    opened_by_desktop: false,
                    desktop_session_shared: false,
                })
            }
        }
    }
}

#[tauri::command]
async fn fetch_cas_challenge(state: State<'_, AppState>) -> Result<CasChallenge, ApiError> {
    state
        .service
        .fetch_cas_challenge()
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn login_cas(
    state: State<'_, AppState>,
    student_id: String,
    password: String,
    captcha: Option<String>,
) -> Result<AuthStatus, ApiError> {
    state
        .service
        .login(&student_id, &password, captcha.as_deref())
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn complete_webview_auth(
    state: State<'_, AppState>,
    auth_token: String,
) -> Result<AuthStatus, ApiError> {
    let (page_url, cookie_header, jwxt_url, jwxt_cookie_header) =
        consume_pending_auth_import(&auth_token).ok_or_else(|| {
            ApiError::from(ylxy_core::CoreError::InvalidInput(
                "认证令牌无效或已过期，请重新登录".into(),
            ))
        })?;
    state
        .service
        .import_webview_auth_bundle(
            &page_url,
            &cookie_header,
            jwxt_url.as_deref(),
            jwxt_cookie_header.as_deref(),
        )
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
fn logout(state: State<'_, AppState>) -> Result<AuthStatus, ApiError> {
    state.service.logout().map_err(ApiError::from)
}

#[tauri::command]
fn set_provider_mode(
    state: State<'_, AppState>,
    mode: ProviderMode,
) -> Result<AuthStatus, ApiError> {
    state
        .service
        .set_provider_mode(mode)
        .map_err(ApiError::from)
}

#[tauri::command]
fn update_endpoint_config(
    state: State<'_, AppState>,
    config: EndpointConfig,
) -> Result<EndpointConfig, ApiError> {
    state
        .service
        .update_endpoint_config(config)
        .map_err(ApiError::from)
}

#[tauri::command]
fn clear_cache(state: State<'_, AppState>) -> Result<(), ApiError> {
    state.service.clear_cache().map_err(ApiError::from)
}

#[tauri::command]
async fn fetch_library_overview(state: State<'_, AppState>) -> Result<LibraryOverview, ApiError> {
    state
        .service
        .fetch_library_overview()
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn search_library_catalog(
    state: State<'_, AppState>,
    keyword: String,
    page: Option<u32>,
    rows: Option<u32>,
) -> Result<LibrarySearchResult, ApiError> {
    state
        .service
        .search_library_catalog(&keyword, page.unwrap_or(1), rows.unwrap_or(20))
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn probe_jwxt_course_menus(state: State<'_, AppState>) -> Result<Vec<JwxtMenuProbeItem>, ApiError> {
    state.service.probe_jwxt_course_menus().await.map_err(ApiError::from)
}

#[tauri::command]
async fn query_free_classrooms(
    state: State<'_, AppState>,
    query: FreeClassroomQuery,
) -> Result<FreeClassroomResult, ApiError> {
    state
        .service
        .query_free_classrooms(query)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn fetch_campus_directory(
    state: State<'_, AppState>,
) -> Result<CampusDirectoryResult, ApiError> {
    state
        .service
        .fetch_campus_directory()
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn fetch_ywtb_catalog(state: State<'_, AppState>) -> Result<YwtbOverview, ApiError> {
    state
        .service
        .fetch_ywtb_catalog()
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn fetch_school_intro(state: State<'_, AppState>) -> Result<SchoolIntroOverview, ApiError> {
    state
        .service
        .fetch_school_intro()
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
async fn fetch_school_intro_module(
    state: State<'_, AppState>,
    module_type: String,
) -> Result<SchoolIntroDetail, ApiError> {
    state
        .service
        .fetch_school_intro_module(&module_type)
        .await
        .map_err(ApiError::from)
}

fn resolve_data_dir(app: &tauri::App) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        if let Ok(dir) = app.path().app_local_data_dir() {
            return dir;
        }
    }
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn load_platform_master_key(data_dir: &Path) -> Result<([u8; 32], bool, String), std::io::Error> {
    #[cfg(target_os = "android")]
    {
        let _ = data_dir;
        let (key, reset, backend) = android_jni::get_android_master_key().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "AndroidKeyStore 主密钥未在启动期注入",
            )
        })?;
        Ok((key, reset, backend))
    }
    #[cfg(windows)]
    {
        let (key, reset) = ylxy_core::platform_key::load_or_create_dpapi_key(
            &data_dir.join("master.key.dpapi"),
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok((key, reset, "windows_dpapi".to_string()))
    }
    #[cfg(all(not(target_os = "android"), not(windows)))]
    {
        let (key, reset) =
            ylxy_core::platform_key::load_or_create_cli_key(&data_dir.join("master.key"))
                .map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok((key, reset, "file_0600".to_string()))
    }
}

#[cfg(target_os = "android")]
static APP_SERVICE: OnceLock<Arc<AppService>> = OnceLock::new();

#[cfg(target_os = "android")]
pub(crate) fn get_app_service() -> Option<Arc<AppService>> {
    APP_SERVICE.get().cloned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt::try_init();
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = resolve_data_dir(app);
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("ylxy.db");
            let snapshot_path = data_dir.join("widget_timetable.json");

            let (master_key, wipe_sessions, key_backend) = load_platform_master_key(&data_dir)?;
            let db = Database::open(&db_path, master_key, key_backend, wipe_sessions)
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let service = Arc::new(AppService::new(db, snapshot_path));
            #[cfg(target_os = "android")]
            {
                let _ = APP_SERVICE.set(service.clone());
            }
            app.manage(AppState { service });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            probe_jwxt_course_menus,
            get_bootstrap_state,
            sync_all,
            get_timetable,
            get_scores,
            mark_scores_seen,
            calculate_gpa,
            get_exams,
            save_local_exam,
            delete_local_exam,
            export_exams_ics,
            export_timetable_ics,
            get_notifications,
            mark_notification_read,
            get_todos,
            save_local_todo,
            delete_local_todo,
            toggle_todo,
            get_light_apps,
            toggle_light_app_pin,
            open_light_app,
            fetch_cas_challenge,
            login_cas,
            complete_webview_auth,
            logout,
            set_provider_mode,
            update_endpoint_config,
            clear_cache,
            fetch_library_overview,
            search_library_catalog,
            query_free_classrooms,
            fetch_campus_directory,
            fetch_ywtb_catalog,
            fetch_school_intro,
            fetch_school_intro_module,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
