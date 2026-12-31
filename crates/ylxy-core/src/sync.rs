use chrono::{Datelike, Local, Utc};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use crate::auth::{
    host_matches_any, sanitize_allowed_hosts, validate_auth_url, validate_campus_url,
    validate_external_http_url, validate_registered_app_external_url, CasClient, BUILTIN_AUTH_HOSTS, BUILTIN_CAMPUS_HOSTS,
};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::gpa::calculate_gpa;
use crate::models::{
    default_section_times, AuthStatus, BootstrapState, CampusContactItem, CampusDirectoryResult,
    CasChallenge, EndpointConfig, Exam, FreeClassroomQuery, FreeClassroomResult, GpaScale,
    GpaSummary, LibraryOverview, LibrarySearchResult, LightApp, ModuleSyncStatus, NotificationItem,
    ProviderMode, SchoolIntroDetail, SchoolIntroOverview, Score, SyncReport, TimetableData,
    TodoItem, WebCookieItem, YwtbOverview,
};
use crate::providers::mock::{MockProvider, MOCK_DISPLAY_NAME, MOCK_STUDENT_ID};
use crate::providers::ylu_web::{map_term_id_to_xnm_xqm, YluWebProvider};
use crate::providers::{CampusProvider, ModuleFetch};
use crate::public_services::{
    builtin_campus_directory_snapshot, compute_zfsoft_section_mask, compute_zfsoft_week_mask,
    fetch_campus_directory_live, fetch_library_overview_live, fetch_school_intro_live,
    fetch_school_intro_module_live, fetch_ywtb_catalog_live, mock_campus_directory,
    mock_free_classrooms, mock_library_overview, mock_library_search, mock_school_intro,
    mock_school_intro_module, mock_ywtb_catalog, parse_jwxt_free_classrooms_json,
    search_library_catalog_live, CAMPUS_DIRECTORY_CACHED_SOURCE_LABEL, CAMPUS_DIRECTORY_URL,
};
use crate::schedule::{current_week_for_term, export_exams_to_ics, export_timetable_to_ics};

const CAMPUS_DIRECTORY_CACHE_KEY: &str = "campus_directory_cache_json";

/// Resolve cached campus directory from SQLite `meta`, falling back to the built-in
/// verified snapshot if no valid non-empty cache exists.
pub fn resolve_campus_directory_fallback(db: &Database) -> CampusDirectoryResult {
    if let Ok(Some(raw)) = db.get_meta(CAMPUS_DIRECTORY_CACHE_KEY) {
        if let Ok(items) = serde_json::from_str::<Vec<CampusContactItem>>(&raw) {
            if !items.is_empty() {
                return CampusDirectoryResult {
                    items,
                    source: CAMPUS_DIRECTORY_CACHED_SOURCE_LABEL.to_string(),
                    source_url: CAMPUS_DIRECTORY_URL.to_string(),
                };
            }
        }
    }
    builtin_campus_directory_snapshot()
}

/// Declarative metadata for a built-in campus service or public guide launcher entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinServiceSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    pub force_external: bool,
}

const BUILTIN_SERVICES: &[BuiltinServiceSpec] = &[
    BuiltinServiceSpec {
        id: "builtin:jwxt",
        title: "教务系统",
        url: "http://jwxt.yulinu.edu.cn/sso/lyiotlogin",
        force_external: false,
    },
    BuiltinServiceSpec {
        id: "builtin:yjsgl",
        title: "研究生系统",
        url: "http://yjsgl.yulinu.edu.cn/api/casLogin/yulin",
        force_external: false,
    },
    BuiltinServiceSpec {
        id: "builtin:hqbx",
        title: "后勤报修",
        url: "https://hqbx.yulinu.edu.cn/",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "public-guide:network-repair",
        title: "网络报修平台",
        url: "https://hqbx.yulinu.edu.cn/",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "public-guide:service-hall",
        title: "网上办事大厅介绍",
        url: "https://nic.yulinu.edu.cn/zhxy/wsbsdt.htm",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "builtin:library-borrow",
        title: "我的借阅",
        url: "https://tyrzfw.chaoxing.com/auth3/yulinu/cas/init?refer=https%3A%2F%2Ffindyulinu.libsp.cn%2Ffind%2Fsso%2Flogin%2Fyulinu%2F1%3Fpage%3DpersonalCenter",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "builtin:library-opac",
        title: "图书馆统一检索",
        url: "https://findyulinu.libsp.cn/",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "builtin:xuexitong",
        title: "学习通",
        url: "https://ylxy.mh.chaoxing.com/",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "builtin:mail",
        title: "学院邮箱",
        url: "http://mail.yulinu.edu.cn/",
        force_external: true,
    },
    BuiltinServiceSpec {
        id: "builtin:ywtb",
        title: "一网通办",
        url: "http://ywtb.yulinu.edu.cn:5206/#/index",
        force_external: false,
    },
    BuiltinServiceSpec {
        id: "builtin:campus-map",
        title: "校园地图",
        url: "https://m.amap.com/detail/index/poiid=B03900000C",
        force_external: true,
    },
];

/// Resolve a built-in service or public-guide launcher ID to its static spec.
pub fn resolve_builtin_service(id: &str) -> Option<BuiltinServiceSpec> {
    BUILTIN_SERVICES.iter().copied().find(|spec| spec.id == id)
}

/// Resolved target for launching a registered light-app or notification.
/// - `InApp`: trusted campus host; carries scoped cookies strictly inside native memory.
/// - `External`: public non-allowlisted HTTP(S) host; carries ZERO cookies.
#[derive(Debug, Clone)]
pub enum LaunchTarget {
    InApp {
        url: String,
        title: String,
        cookies: Vec<WebCookieItem>,
        allowed_hosts: Vec<String>,
    },
    External {
        url: String,
        title: String,
    },
}

/// High-level application service owning a persistent `CasClient` connection pool,
/// non-blocking `spawn_blocking` SQLite access, and atomic SWR transactions.
#[derive(Clone)]
pub struct AppService {
    db: Database,
    widget_snapshot_path: PathBuf,
    cas_client: Arc<RwLock<Option<Arc<CasClient>>>>,
    pending_challenge: Arc<RwLock<Option<CasChallenge>>>,
    mode_epoch: Arc<AtomicU64>,
}

impl AppService {
    pub fn new(db: Database, widget_snapshot_path: PathBuf) -> Self {
        let svc = Self {
            db,
            widget_snapshot_path,
            cas_client: Arc::new(RwLock::new(None)),
            pending_challenge: Arc::new(RwLock::new(None)),
            mode_epoch: Arc::new(AtomicU64::new(0)),
        };
        let _ = svc.purge_mock_if_ylu_mode();
        svc
    }

    #[cfg(test)]
    pub(crate) fn new_with_cas_client(
        db: Database,
        widget_snapshot_path: PathBuf,
        cas_client: Arc<CasClient>,
    ) -> Self {
        Self {
            db,
            widget_snapshot_path,
            cas_client: Arc::new(RwLock::new(Some(cas_client))),
            pending_challenge: Arc::new(RwLock::new(None)),
            mode_epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Idempotent self-healing helper for upgraded installs already in `ylu_web` mode
    /// that still carry leftover `MockProvider` rows or demo profile metadata.
    pub fn purge_mock_if_ylu_mode(&self) -> CoreResult<usize> {
        if self.db.get_provider_mode()? != ProviderMode::YluWeb {
            return Ok(0);
        }
        let deleted = self.db.purge_mock_rows()?;
        if deleted > 0 && self.db.list_courses(None)?.is_empty() {
            self.refresh_or_remove_empty_snapshot()?;
        }
        Ok(deleted)
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    pub fn widget_snapshot_path(&self) -> &PathBuf {
        &self.widget_snapshot_path
    }

    /// Reuse the persistent `CasClient` connection pool & live `CookieStore`.
    fn get_or_init_cas_client(&self) -> CoreResult<Arc<CasClient>> {
        if let Ok(guard) = self.cas_client.read() {
            if let Some(c) = guard.as_ref() {
                return Ok(c.clone());
            }
        }
        let cfg = self.db.get_endpoint_config()?;
        let fresh = Arc::new(CasClient::new(self.db.clone(), cfg)?);
        if let Ok(mut guard) = self.cas_client.write() {
            *guard = Some(fresh.clone());
        }
        Ok(fresh)
    }

    /// Reuse the persistent `CasClient` connection pool & live `CookieStore` (async, non-blocking init).
    async fn get_or_init_cas_client_async(&self) -> CoreResult<Arc<CasClient>> {
        if let Ok(guard) = self.cas_client.read() {
            if let Some(c) = guard.as_ref() {
                return Ok(c.clone());
            }
        }
        let svc = self.clone();
        tokio::task::spawn_blocking(move || svc.get_or_init_cas_client())
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
    }

    fn reset_cas_client(&self) {
        if let Ok(mut guard) = self.cas_client.write() {
            *guard = None;
        }
        if let Ok(mut guard) = self.pending_challenge.write() {
            *guard = None;
        }
    }

    fn active_provider(&self) -> CoreResult<(ProviderMode, Box<dyn CampusProvider>)> {
        let mode = self.db.get_provider_mode()?;
        let provider: Box<dyn CampusProvider> = match mode {
            ProviderMode::Mock => Box::new(MockProvider),
            ProviderMode::YluWeb => Box::new(YluWebProvider::new(self.get_or_init_cas_client()?)),
        };
        Ok((mode, provider))
    }

    pub fn bootstrap_state(&self) -> CoreResult<BootstrapState> {
        let _ = self.purge_mock_if_ylu_mode();
        let timetable = self.get_timetable(None)?;
        let scores = self.db.list_scores(None)?;
        let gpa = calculate_gpa(&scores, GpaScale::Standard4, &HashSet::new());
        let exams = self.db.list_exams()?;
        let notifications = self.db.list_notifications()?;
        let todos = self.db.list_todos()?;
        let light_apps = self.db.list_light_apps()?;
        let endpoints = self.db.get_endpoint_config()?;
        let auth = self.get_auth_status()?;
        if !self.widget_snapshot_path.exists()
            && (!timetable.terms.is_empty() || !timetable.courses.is_empty() || !exams.is_empty() || !todos.is_empty())
        {
            self.db.write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        }
        let widget_updated_at = self
            .db
            .get_meta("widget_updated_at")?
            .and_then(|s| s.parse::<i64>().ok());
        let module_statuses = self.db.list_module_sync_states()?;

        Ok(BootstrapState {
            auth,
            endpoints,
            timetable,
            scores,
            gpa,
            exams,
            notifications,
            todos,
            light_apps,
            widget_snapshot_path: Some(self.widget_snapshot_path.to_string_lossy().to_string()),
            widget_updated_at,
            db_path: self.db.path().to_string_lossy().to_string(),
            module_statuses,
        })
    }

    pub fn get_auth_status(&self) -> CoreResult<AuthStatus> {
        let mode = self.db.get_provider_mode()?;
        let (student_id, display_name) = self.db.get_student_profile()?;
        let cookie_count = self.db.cookie_count()?;
        let logged_in_flag = self.db.get_meta("logged_in")?.as_deref() == Some("1");
        let logged_in = match mode {
            ProviderMode::Mock => logged_in_flag || self.db.get_last_sync_at()?.is_some(),
            ProviderMode::YluWeb => logged_in_flag && cookie_count > 0,
        };
        let last_sync_at = self.db.get_last_sync_at()?;
        Ok(AuthStatus {
            logged_in,
            student_id,
            display_name,
            mode,
            cookie_count,
            last_sync_at,
            key_backend: self.db.key_backend().to_string(),
        })
    }

    /// Fault-tolerant atomic SWR synchronization:
    /// 1) Fetches all 6 modules independently over network (no DB lock held).
    /// 2) Successful modules commit together in a single SQLite transaction;
    ///    failed / unsupported modules preserve cached rows and record their status.
    /// 3) Only returns `Err` when all non-unsupported modules fail.
    pub async fn sync_all(&self) -> CoreResult<SyncReport> {
        let start_epoch = self.mode_epoch.load(Ordering::SeqCst);
        let svc_clone = self.clone();
        let (mode, provider) = tokio::task::spawn_blocking(move || -> CoreResult<_> {
            let _ = svc_clone.purge_mock_if_ylu_mode();
            svc_clone.active_provider()
        })
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))??;

        let fmt_err = |e: &CoreError| -> String {
            match e {
                CoreError::AuthExpired => {
                    "会话已过期，请在设置中重新点击网页认证或 CAS 登录".to_string()
                }
                _ => e.to_string(),
            }
        };

        // Fetch independent modules concurrently (no SQLite write lock held during network I/O).
        // `timetable` runs before `exams` within the JWXT lane so they don't race on term/session;
        // `scores` and the 3 portal modules (`notifications`, `todos`, `light_apps`) run in parallel.
        let ((timetable_res, exams_res), scores_res, notifications_res, todos_res, light_apps_res) =
            tokio::join!(
                async {
                    let tt = provider.fetch_timetable().await;
                    let ex = provider.fetch_exams().await;
                    (tt, ex)
                },
                provider.fetch_scores(),
                provider.fetch_notifications(),
                provider.fetch_todos(),
                provider.fetch_light_apps(),
            );

        let mut module_outcomes: Vec<(&'static str, &'static str, String)> = Vec::with_capacity(6);
        let mut first_error: Option<CoreError> = None;
        let mut ok_count = 0usize;

        let timetable = match timetable_res {
            Ok(ModuleFetch::Data(data)) => {
                ok_count += 1;
                module_outcomes.push(("timetable", "ok", String::new()));
                Some(data)
            }
            Ok(ModuleFetch::Degraded { data, reason }) => {
                ok_count += 1;
                module_outcomes.push(("timetable", "degraded", reason));
                Some(data)
            }
            Ok(ModuleFetch::Unsupported(reason)) => {
                module_outcomes.push(("timetable", "unsupported", reason));
                None
            }
            Err(e) => {
                module_outcomes.push(("timetable", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let scores = match scores_res {
            Ok(ModuleFetch::Data(data)) => {
                ok_count += 1;
                module_outcomes.push(("scores", "ok", String::new()));
                Some(data)
            }
            Ok(ModuleFetch::Degraded { data, reason }) => {
                ok_count += 1;
                module_outcomes.push(("scores", "degraded", reason));
                Some(data)
            }
            Ok(ModuleFetch::Unsupported(reason)) => {
                module_outcomes.push(("scores", "unsupported", reason));
                None
            }
            Err(e) => {
                module_outcomes.push(("scores", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let exams = match exams_res {
            Ok(ModuleFetch::Data(data)) => {
                ok_count += 1;
                module_outcomes.push(("exams", "ok", String::new()));
                Some(data)
            }
            Ok(ModuleFetch::Degraded { data, reason }) => {
                ok_count += 1;
                module_outcomes.push(("exams", "degraded", reason));
                Some(data)
            }
            Ok(ModuleFetch::Unsupported(reason)) => {
                module_outcomes.push(("exams", "unsupported", reason));
                None
            }
            Err(e) => {
                module_outcomes.push(("exams", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let notifications = match notifications_res {
            Ok(data) => {
                ok_count += 1;
                module_outcomes.push(("notifications", "ok", String::new()));
                Some(data)
            }
            Err(e) => {
                module_outcomes.push(("notifications", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let todos = match todos_res {
            Ok(data) => {
                ok_count += 1;
                module_outcomes.push(("todos", "ok", String::new()));
                Some(data)
            }
            Err(e) => {
                module_outcomes.push(("todos", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let light_apps = match light_apps_res {
            Ok(data) => {
                ok_count += 1;
                module_outcomes.push(("light_apps", "ok", String::new()));
                Some(data)
            }
            Err(e) => {
                module_outcomes.push(("light_apps", "error", fmt_err(&e)));
                if first_error.is_none() {
                    first_error = Some(e);
                }
                None
            }
        };

        let courses_count = timetable.as_ref().map(|(_, c)| c.len()).unwrap_or(0);
        let scores_count = scores.as_ref().map(|v| v.len()).unwrap_or(0);
        let exams_count = exams.as_ref().map(|v| v.len()).unwrap_or(0);
        let notifications_count = notifications.as_ref().map(|v| v.len()).unwrap_or(0);
        let todos_count = todos.as_ref().map(|v| v.len()).unwrap_or(0);
        let light_apps_count = light_apps.as_ref().map(|v| v.len()).unwrap_or(0);
        let has_timetable = timetable.is_some();
        let has_widget_data = has_timetable || exams.is_some() || todos.is_some();
        let now = Utc::now().timestamp();
        let mode_str = match mode {
            ProviderMode::Mock => "mock",
            ProviderMode::YluWeb => "ylu_web",
        };

        let db = self.db.clone();
        let snap = self.widget_snapshot_path.clone();
        let mode_epoch = self.mode_epoch.clone();
        let (new_scores_count, widget_snapshot_updated, module_statuses) =
            tokio::task::spawn_blocking(move || -> CoreResult<_> {
                if mode_epoch.load(Ordering::SeqCst) != start_epoch
                    || db.get_provider_mode()? != mode
                {
                    return Err(CoreError::InvalidInput(
                        "数据源模式或缓存状态已切换，本次过期同步结果已丢弃".into(),
                    ));
                }
                let outcome_refs: Vec<(&str, &str, &str)> = module_outcomes
                    .iter()
                    .map(|(m, s, msg)| (*m, *s, msg.as_str()))
                    .collect();
                let tt_ref = timetable
                    .as_ref()
                    .map(|(t, c)| (t.as_slice(), c.as_slice()));
                let new_count = db.apply_partial_sync_tx(
                    tt_ref,
                    scores.as_deref(),
                    exams.as_deref(),
                    notifications.as_deref(),
                    todos.as_deref(),
                    light_apps.as_deref(),
                    &outcome_refs,
                    Some(mode_str),
                    now,
                )?;
                if mode == ProviderMode::Mock
                    && ok_count > 0
                    && mode_epoch.load(Ordering::SeqCst) == start_epoch
                    && db.get_provider_mode()? == mode
                    && db.get_meta("student_id")?.is_none()
                {
                    db.set_student_profile(Some(MOCK_STUDENT_ID), Some(MOCK_DISPLAY_NAME))?;
                    db.set_meta("logged_in", "1")?;
                }
                let updated = if has_widget_data && mode_epoch.load(Ordering::SeqCst) == start_epoch {
                    db.write_widget_timetable_snapshot(&snap).is_ok()
                } else {
                    false
                };
                let statuses = db.list_module_sync_states()?;
                Ok((new_count, updated, statuses))
            })
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))??;

        if ok_count == 0 {
            if let Some(err) = first_error {
                return Err(err);
            }
        }

        Ok(SyncReport {
            synced_at: now,
            mode,
            courses_count,
            scores_count,
            new_scores_count,
            exams_count,
            notifications_count,
            todos_count,
            light_apps_count,
            widget_snapshot_updated,
            module_statuses,
        })
    }

    /// Fetch live CAS challenge (hidden `lt`, `execution`, RSA key, and `captcha.jsp` image).
    pub async fn fetch_cas_challenge(&self) -> CoreResult<CasChallenge> {
        let cas = self.get_or_init_cas_client_async().await?;
        let challenge = cas.fetch_cas_challenge().await?;
        if let Ok(mut guard) = self.pending_challenge.write() {
            *guard = Some(challenge.clone());
        }
        Ok(challenge)
    }

    /// Log in via Mock or live Yulin University CAS (RSA + user-entered captcha).
    pub async fn login(
        &self,
        student_id: &str,
        password: &str,
        captcha: Option<&str>,
    ) -> CoreResult<AuthStatus> {
        let db_mode = self.db.clone();
        let mode = tokio::task::spawn_blocking(move || db_mode.get_provider_mode())
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))??;
        match mode {
            ProviderMode::Mock => {
                let id = if student_id.trim().is_empty() {
                    "2023041018"
                } else {
                    student_id.trim()
                };
                let db = self.db.clone();
                let id_owned = id.to_string();
                let svc = self.clone();
                tokio::task::spawn_blocking(move || -> CoreResult<AuthStatus> {
                    db.set_student_profile(Some(&id_owned), Some(&format!("榆苑同学 ({id_owned})")))?;
                    db.set_meta("logged_in", "1")?;
                    svc.get_auth_status()
                })
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?
            }
            ProviderMode::YluWeb => {
                let cas = self.get_or_init_cas_client_async().await?;
                let challenge = match self
                    .pending_challenge
                    .read()
                    .ok()
                    .and_then(|g| g.clone())
                {
                    Some(c) => c,
                    None => self.fetch_cas_challenge().await?,
                };
                let user_ctx = cas
                    .login_cas(student_id, password, captcha, &challenge)
                    .await?;
                // Clear consumed challenge
                if let Ok(mut guard) = self.pending_challenge.write() {
                    *guard = None;
                }
                let db = self.db.clone();
                let svc = self.clone();
                tokio::task::spawn_blocking(move || -> CoreResult<AuthStatus> {
                    db.set_student_profile(Some(&user_ctx.user_id), Some(&user_ctx.display_name))?;
                    db.set_meta("portal_user_id", &user_ctx.user_id)?;
                    db.set_meta("portal_org_id", &user_ctx.org_id)?;
                    db.set_meta("logged_in", "1")?;
                    svc.get_auth_status()
                })
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?
            }
        }
    }

    /// Import cookies from manual Auth WebView, then **verify** the session against the portal
    /// before marking `logged_in = 1`.
    pub async fn import_webview_cookies(
        &self,
        page_url: &str,
        cookie_header: &str,
    ) -> CoreResult<AuthStatus> {
        self.import_webview_auth_bundle(page_url, cookie_header, None, None)
            .await
    }

    /// Import portal cookies and optional JWXT cookies captured in the two-stage Auth WebView,
    /// then verify the portal session before marking `logged_in = 1`.
    /// JWXT cookie import failure never blocks portal authentication.
    pub async fn import_webview_auth_bundle(
        &self,
        page_url: &str,
        cookie_header: &str,
        jwxt_url: Option<&str>,
        jwxt_cookie_header: Option<&str>,
    ) -> CoreResult<AuthStatus> {
        let cas = self.get_or_init_cas_client_async().await?;
        let page_url_owned = page_url.to_string();
        let cookie_header_owned = cookie_header.to_string();
        let jwxt_url_owned = jwxt_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let jwxt_cookie_owned = jwxt_cookie_header
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let cas_for_import = cas.clone();
        let db_mode = self.db.clone();
        let (imported, mode) = tokio::task::spawn_blocking(move || -> CoreResult<_> {
            let count = cas_for_import.replace_webview_auth_cookies(
                &page_url_owned,
                &cookie_header_owned,
                jwxt_url_owned.as_deref(),
                jwxt_cookie_owned.as_deref(),
            )?;
            let mode = db_mode.get_provider_mode()?;
            Ok((count, mode))
        })
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))??;

        if imported == 0 {
            return Err(CoreError::InvalidInput("未捕获到有效会话 Cookie".into()));
        }

        let user_ctx = match mode {
            ProviderMode::YluWeb => cas.verify_portal_session().await?,
            ProviderMode::Mock => None,
        };
        if mode == ProviderMode::YluWeb && user_ctx.is_none() {
            let db = self.db.clone();
            let _ = tokio::task::spawn_blocking(move || db.set_meta("logged_in", "0")).await;
            return Err(CoreError::AuthExpired);
        }

        let db = self.db.clone();
        let svc = self.clone();
        tokio::task::spawn_blocking(move || -> CoreResult<AuthStatus> {
            if let Some(ctx) = user_ctx {
                db.set_student_profile(Some(&ctx.user_id), Some(&ctx.display_name))?;
                db.set_meta("portal_user_id", &ctx.user_id)?;
                db.set_meta("portal_org_id", &ctx.org_id)?;
            }
            db.set_meta("logged_in", "1")?;
            svc.get_auth_status()
        })
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?
    }

    /// Refresh cookies strictly for a single verified campus host (`newportal` / `jwxt`)
    /// from native Android `LightAppActivity`. No-op (`Ok(0)`) outside `ylu_web` mode.
    pub fn refresh_host_cookies(&self, page_url: &str, cookie_header: &str) -> CoreResult<usize> {
        if self.db.get_provider_mode()? != ProviderMode::YluWeb {
            return Ok(0);
        }
        self.get_or_init_cas_client()?
            .refresh_host_cookies(page_url, cookie_header)
    }

    fn clear_active_cas_cookies(&self) -> CoreResult<()> {
        let maybe_client = self.cas_client.read().ok().and_then(|g| g.clone());
        if let Some(cas) = maybe_client {
            cas.clear_cookies()?;
        } else {
            self.db.clear_session()?;
        }
        Ok(())
    }

    pub fn logout(&self) -> CoreResult<AuthStatus> {
        self.mode_epoch.fetch_add(1, Ordering::SeqCst);
        self.clear_active_cas_cookies()?;
        self.reset_cas_client();
        self.get_auth_status()
    }

    pub fn set_provider_mode(&self, mode: ProviderMode) -> CoreResult<AuthStatus> {
        let prev_mode = self.db.get_provider_mode()?;
        self.mode_epoch.fetch_add(1, Ordering::SeqCst);
        self.db.set_provider_mode(mode)?;
        if prev_mode != mode {
            self.clear_cache()?;
            self.clear_active_cas_cookies()?;
        }
        self.reset_cas_client();
        self.get_auth_status()
    }

    pub fn update_endpoint_config(&self, mut cfg: EndpointConfig) -> CoreResult<EndpointConfig> {
        cfg.allowed_hosts = sanitize_allowed_hosts(&cfg.allowed_hosts)?;
        let builtin_hosts: Vec<String> = BUILTIN_CAMPUS_HOSTS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        validate_auth_url(&cfg.cas_login_url)?;
        validate_campus_url(&cfg.portal_base, &builtin_hosts)?;
        validate_campus_url(&cfg.campus_base, &builtin_hosts)?;
        if let Some(prefix) = &cfg.webvpn_prefix {
            let trimmed = prefix.trim();
            if !trimmed.is_empty() {
                let parsed = url::Url::parse(trimmed)
                    .map_err(|e| CoreError::DisallowedUrl(format!("WebVPN 前缀 URL 无效: {e}")))?;
                if parsed.scheme() != "https" {
                    return Err(CoreError::DisallowedUrl("WebVPN 前缀必须使用 HTTPS".into()));
                }
                if !parsed.username().is_empty() || parsed.password().is_some() {
                    return Err(CoreError::DisallowedUrl("WebVPN 前缀拒绝包含 userinfo".into()));
                }
                let host = parsed
                    .host_str()
                    .ok_or_else(|| CoreError::DisallowedUrl("WebVPN 前缀缺少主机名".into()))?;
                if !host_matches_any(host, &["yulinu.edu.cn"]) {
                    return Err(CoreError::DisallowedUrl(format!(
                        "WebVPN 主机 {host} 必须属于 yulinu.edu.cn"
                    )));
                }
            }
        }
        self.db.set_endpoint_config(&cfg)?;
        self.reset_cas_client();
        Ok(cfg)
    }

    pub fn get_timetable(&self, term_id: Option<&str>) -> CoreResult<TimetableData> {
        let terms = self.db.list_terms()?;
        let term = match term_id {
            Some(tid) => terms.iter().find(|t| t.term_id == tid).cloned(),
            None => terms
                .iter()
                .find(|t| t.is_current)
                .cloned()
                .or_else(|| terms.first().cloned()),
        };
        let courses = match &term {
            Some(t) => self.db.list_courses(Some(&t.term_id))?,
            None => Vec::new(),
        };
        let today = Local::now().date_naive();
        let current_week = term
            .as_ref()
            .map(|t| current_week_for_term(t, today))
            .unwrap_or(1);

        let section_times = self
            .db
            .get_meta("section_times_json")?
            .and_then(|s| serde_json::from_str::<Vec<crate::models::SectionTime>>(&s).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(default_section_times);

        Ok(TimetableData {
            term,
            terms,
            current_week,
            courses,
            section_times,
        })
    }

    pub fn get_scores(&self, term_id: Option<&str>) -> CoreResult<Vec<Score>> {
        self.db.list_scores(term_id)
    }

    pub fn mark_scores_seen(&self) -> CoreResult<()> {
        self.db.mark_scores_seen()
    }

    pub fn calculate_gpa(
        &self,
        term_id: Option<&str>,
        scale: GpaScale,
        excluded_ids: &[String],
    ) -> CoreResult<GpaSummary> {
        let scores = self.db.list_scores(term_id)?;
        let excluded: HashSet<String> = excluded_ids.iter().cloned().collect();
        Ok(calculate_gpa(&scores, scale, &excluded))
    }

    pub fn get_exams(&self) -> CoreResult<Vec<Exam>> {
        self.db.list_exams()
    }

    fn refresh_or_remove_empty_snapshot(&self) -> CoreResult<()> {
        let has_local = self
            .db
            .list_exams()?
            .iter()
            .any(|e| e.id.starts_with("local:"))
            || self
                .db
                .list_todos()?
                .iter()
                .any(|t| t.id.starts_with("local:"));
        if has_local {
            self.db
                .write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        } else {
            let _ = std::fs::remove_file(&self.widget_snapshot_path);
        }
        Ok(())
    }

    pub fn save_local_exam(&self, exam: &Exam) -> CoreResult<Vec<Exam>> {
        self.db.save_local_exam(exam)?;
        self.db
            .write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        self.db.list_exams()
    }

    pub fn delete_local_exam(&self, id: &str) -> CoreResult<Vec<Exam>> {
        self.db.delete_local_exam(id)?;
        self.db
            .write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        self.db.list_exams()
    }

    pub fn export_exams_ics(&self) -> CoreResult<String> {
        let exams = self.db.list_exams()?;
        Ok(export_exams_to_ics(&exams))
    }

    pub fn export_timetable_ics(
        &self,
        term_id: Option<&str>,
        remind_minutes: Option<u16>,
    ) -> CoreResult<String> {
        let timetable = self.get_timetable(term_id)?;
        let term = timetable.term.as_ref().ok_or_else(|| {
            crate::error::CoreError::InvalidInput("未找到学期".into())
        })?;
        Ok(export_timetable_to_ics(
            term,
            &timetable.courses,
            &timetable.section_times,
            remind_minutes,
        ))
    }

    pub fn get_notifications(&self) -> CoreResult<Vec<NotificationItem>> {
        self.db.list_notifications()
    }

    pub fn mark_notification_read(&self, id: &str, is_read: bool) -> CoreResult<()> {
        self.db.mark_notification_read(id, is_read)
    }

    pub fn get_todos(&self) -> CoreResult<Vec<TodoItem>> {
        self.db.list_todos()
    }

    pub fn save_local_todo(&self, todo: &TodoItem) -> CoreResult<Vec<TodoItem>> {
        self.db.save_local_todo(todo)?;
        self.db
            .write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        self.db.list_todos()
    }

    pub fn delete_local_todo(&self, id: &str) -> CoreResult<Vec<TodoItem>> {
        self.db.delete_local_todo(id)?;
        self.db
            .write_widget_timetable_snapshot(&self.widget_snapshot_path)?;
        self.db.list_todos()
    }

    pub fn toggle_todo(&self, id: &str, completed: bool) -> CoreResult<()> {
        self.db.toggle_todo(id, completed)?;
        let _ = self
            .db
            .write_widget_timetable_snapshot(&self.widget_snapshot_path);
        Ok(())
    }

    pub fn get_light_apps(&self) -> CoreResult<Vec<LightApp>> {
        self.db.list_light_apps()
    }

    pub fn toggle_light_app_pin(&self, id: &str, pinned: bool) -> CoreResult<()> {
        self.db.toggle_light_app_pin(id, pinned)
    }

    pub fn get_module_statuses(&self) -> CoreResult<Vec<ModuleSyncStatus>> {
        self.db.list_module_sync_states()
    }

    /// Read-only Batch-2 probe helper for standard ZFSoft free-classroom query endpoint.
    /// Validates `gnmkdm` strictly as non-empty ASCII alphanumeric to prevent query injection.
    #[allow(clippy::too_many_arguments)]
    pub async fn probe_jwxt_free_classrooms(
        &self,
        xnm: &str,
        xqm: &str,
        gnmkdm: &str,
        lh: &str,
        zcd: &str,
        xqj: &str,
        jcd: &str,
    ) -> CoreResult<serde_json::Value> {
        if gnmkdm.is_empty() || !gnmkdm.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(CoreError::InvalidInput(
                "gnmkdm 必须为非空 ASCII 字母数字".into(),
            ));
        }
        let path = format!("/jwglxt/cdjy/cdjy_cxKxcdlb.html?doType=query&gnmkdm={gnmkdm}");
        let form = [
            ("xnm", xnm.to_string()),
            ("xqm", xqm.to_string()),
            ("lh", lh.to_string()),
            ("zcd", zcd.to_string()),
            ("xqj", xqj.to_string()),
            ("jcd", jcd.to_string()),
            ("queryModel.showCount", "20".to_string()),
            ("queryModel.currentPage", "1".to_string()),
        ];
        self.get_or_init_cas_client_async()
            .await?
            .jwxt_post_form_json(&path, &form)
            .await
    }

    async fn current_provider_mode(&self) -> CoreResult<ProviderMode> {
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || db.get_provider_mode())
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
    }

    pub async fn fetch_library_overview(&self) -> CoreResult<LibraryOverview> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(mock_library_overview()),
            ProviderMode::YluWeb => fetch_library_overview_live().await,
        }
    }

    pub async fn search_library_catalog(
        &self,
        keyword: &str,
        page: u32,
        rows: u32,
    ) -> CoreResult<LibrarySearchResult> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(mock_library_search(keyword)),
            ProviderMode::YluWeb => search_library_catalog_live(keyword, page, rows).await,
        }
    }

    pub async fn fetch_campus_directory(&self) -> CoreResult<CampusDirectoryResult> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(mock_campus_directory()),
            ProviderMode::YluWeb => match fetch_campus_directory_live().await {
                Ok(result) => {
                    if let Ok(json) = serde_json::to_string(&result.items) {
                        let db = self.db.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = db.set_meta(CAMPUS_DIRECTORY_CACHE_KEY, &json);
                        })
                        .await;
                    }
                    Ok(result)
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "Live campus directory fetch failed; falling back to cache/builtin snapshot"
                    );
                    let db = self.db.clone();
                    let fallback = tokio::task::spawn_blocking(move || {
                        resolve_campus_directory_fallback(&db)
                    })
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                    Ok(fallback)
                }
            },
        }
    }

    pub async fn fetch_ywtb_catalog(&self) -> CoreResult<YwtbOverview> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(mock_ywtb_catalog()),
            ProviderMode::YluWeb => fetch_ywtb_catalog_live().await,
        }
    }

    pub async fn fetch_school_intro(&self) -> CoreResult<SchoolIntroOverview> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(mock_school_intro()),
            ProviderMode::YluWeb => fetch_school_intro_live().await,
        }
    }

    pub async fn fetch_school_intro_module(
        &self,
        module_type: &str,
    ) -> CoreResult<SchoolIntroDetail> {
        match self.current_provider_mode().await? {
            ProviderMode::Mock => mock_school_intro_module(module_type),
            ProviderMode::YluWeb => fetch_school_intro_module_live(module_type).await,
        }
    }

    /// Query ZFSoft V9 free classrooms (`cdjy_cxKxcdlb.html`).
    /// Validates `week`, `day_of_week`, `sections`, and `gnmkdm` strictly.
    pub async fn query_free_classrooms(
        &self,
        query: FreeClassroomQuery,
    ) -> CoreResult<FreeClassroomResult> {
        if !(1..=7).contains(&query.day_of_week) {
            return Err(CoreError::InvalidInput(format!(
                "星期必须在 1-7 之间，收到: {}",
                query.day_of_week
            )));
        }
        let zcd_mask = compute_zfsoft_week_mask(query.week)?;
        let jcd_mask = compute_zfsoft_section_mask(&query.sections)?;
        let gnmkdm = query
            .gnmkdm
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("N2155")
            .to_string();
        if !gnmkdm.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(CoreError::InvalidInput(
                "gnmkdm 必须为非空 ASCII 字母数字".into(),
            ));
        }

        if self.current_provider_mode().await? == ProviderMode::Mock {
            return Ok(mock_free_classrooms(&query));
        }

        let (xnm, xqm) = {
            let db = self.db.clone();
            let q_xnm = query
                .xnm
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let q_xqm = query
                .xqm
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            tokio::task::spawn_blocking(move || -> CoreResult<(String, String)> {
                if let (Some(x), Some(m)) = (q_xnm.clone(), q_xqm.clone()) {
                    return Ok((x, m));
                }
                let terms = db.list_terms()?;
                let current = terms
                    .iter()
                    .find(|t| t.is_current)
                    .or_else(|| terms.first());
                if let Some((dx, dm)) = current.and_then(|t| map_term_id_to_xnm_xqm(&t.term_id)) {
                    return Ok((q_xnm.unwrap_or(dx), q_xqm.unwrap_or(dm)));
                }
                let today = Local::now().date_naive();
                let (ix, im) = if today.month() >= 8 {
                    (today.year().to_string(), "3".to_string())
                } else if today.month() == 1 {
                    ((today.year() - 1).to_string(), "3".to_string())
                } else {
                    ((today.year() - 1).to_string(), "12".to_string())
                };
                Ok((q_xnm.unwrap_or(ix), q_xqm.unwrap_or(im)))
            })
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))??
        };

        let campus_id = query
            .campus_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("1")
            .to_string();
        if campus_id.len() > 40 || !campus_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(CoreError::InvalidInput(
                "xqh_id 校区代码必须为 ASCII 字母数字".into(),
            ));
        }

        let building_filter = query
            .building
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let lh_param = building_filter
            .as_deref()
            .filter(|s| {
                s.chars().count() <= 20
                    && s.chars()
                        .all(|c| !c.is_control() && !c.is_whitespace() && !"&=;?#/".contains(c))
            })
            .unwrap_or("");

        let path = format!("/jwglxt/cdjy/cdjy_cxKxcdlb.html?doType=query&gnmkdm={gnmkdm}");
        let form = [
            ("fwzt", "cx".to_string()),
            ("xqh_id", campus_id),
            ("xnm", xnm.clone()),
            ("xqm", xqm.clone()),
            ("cdlb_id", String::new()),
            ("cdejlb_id", String::new()),
            ("qszws", String::new()),
            ("jszws", String::new()),
            ("cdmc", String::new()),
            ("cd_id", String::new()),
            ("lh", lh_param.to_string()),
            ("jyfs", "0".to_string()),
            ("cdjylx", String::new()),
            ("sfkjy", String::new()),
            ("gnmkdm", gnmkdm),
            ("zcd", zcd_mask.to_string()),
            ("xqj", query.day_of_week.to_string()),
            ("jcd", jcd_mask.to_string()),
            ("queryModel.showCount", "50".to_string()),
            ("queryModel.currentPage", "1".to_string()),
            ("queryModel.sortName", "cdbh".to_string()),
            ("queryModel.sortOrder", "asc".to_string()),
        ];

        let raw = self
            .get_or_init_cas_client_async()
            .await?
            .jwxt_post_form_json(&path, &form)
            .await?;
        let (raw_total, mut items) = parse_jwxt_free_classrooms_json(&raw)?;
        let total = if let Some(filter) = building_filter {
            let fl = filter.to_lowercase();
            items.retain(|r| {
                r.building.to_lowercase().contains(&fl) || r.name.to_lowercase().contains(&fl)
            });
            items.len()
        } else {
            raw_total
        };

        Ok(FreeClassroomResult {
            term_xnm: xnm,
            term_xqm: xqm,
            week: query.week,
            day_of_week: query.day_of_week,
            sections: query.sections,
            total,
            items,
            source: "jwxt_v9".to_string(),
        })
    }

    /// Resolve a built-in service, registered light-app, or notification URL using a dual-lane
    /// launch policy:
    /// - Lane A (`LaunchTarget::InApp`): trusted campus allowlist (`validate_campus_url`), cookies
    ///   returned strictly for native memory injection.
    /// - Lane B (`LaunchTarget::External`): valid public HTTP(S) URL outside the campus allowlist
    ///   (e.g. CARSI / third-party SaaS), ZERO cookies. Auth hosts over HTTP are always rejected.
    pub fn resolve_launch_target(
        &self,
        app_id: Option<&str>,
        notification_id: Option<&str>,
    ) -> CoreResult<LaunchTarget> {
        let cfg = self.db.get_endpoint_config()?;
        if let (Some(id), None) = (app_id, notification_id) {
            if let Some(spec) = resolve_builtin_service(id) {
                if spec.force_external {
                    let external = validate_external_http_url(spec.url)?;
                    if external.scheme().eq_ignore_ascii_case("http")
                        && external
                            .host_str()
                            .map(|h| host_matches_any(h, BUILTIN_AUTH_HOSTS))
                            .unwrap_or(false)
                    {
                        return Err(CoreError::DisallowedUrl(format!(
                            "认证主机禁止使用 HTTP: {}",
                            spec.url
                        )));
                    }
                    return Ok(LaunchTarget::External {
                        url: external.to_string(),
                        title: spec.title.to_string(),
                    });
                } else {
                    let validated = validate_campus_url(spec.url, &cfg.allowed_hosts)?;
                    let cas = self.get_or_init_cas_client()?;
                    let cookies = cas.cookies_for_url(validated.as_str())?;
                    return Ok(LaunchTarget::InApp {
                        url: validated.to_string(),
                        title: spec.title.to_string(),
                        cookies,
                        allowed_hosts: cfg.allowed_hosts,
                    });
                }
            }
        }

        let (title, raw_url) = if let Some(id) = app_id {
            let app = self
                .db
                .find_light_app(id)?
                .ok_or_else(|| CoreError::InvalidInput("未找到指定的轻应用".into()))?;
            (app.title, app.url)
        } else if let Some(id) = notification_id {
            let notice = self
                .db
                .find_notification(id)?
                .ok_or_else(|| CoreError::InvalidInput("未找到指定的通知".into()))?;
            (notice.title, notice.url)
        } else {
            return Err(CoreError::InvalidInput("缺少应用或通知 ID".into()));
        };

        match validate_campus_url(&raw_url, &cfg.allowed_hosts) {
            Ok(validated) => {
                let cas = self.get_or_init_cas_client()?;
                let cookies = cas.cookies_for_url(validated.as_str())?;
                Ok(LaunchTarget::InApp {
                    url: validated.to_string(),
                    title,
                    cookies,
                    allowed_hosts: cfg.allowed_hosts,
                })
            }
            Err(campus_err) => {
                let external = if app_id.is_some() {
                    validate_registered_app_external_url(&raw_url)?
                } else {
                    validate_external_http_url(&raw_url)?
                };
                if external.scheme().eq_ignore_ascii_case("http")
                    && external
                        .host_str()
                        .map(|h| host_matches_any(h, BUILTIN_AUTH_HOSTS))
                        .unwrap_or(false)
                {
                    return Err(campus_err);
                }
                Ok(LaunchTarget::External {
                    url: external.to_string(),
                    title,
                })
            }
        }
    }

    pub fn clear_cache(&self) -> CoreResult<()> {
        self.mode_epoch.fetch_add(1, Ordering::SeqCst);
        self.db.clear_cache()?;
        let _ = self.db.delete_meta(CAMPUS_DIRECTORY_CACHE_KEY);
        self.refresh_or_remove_empty_snapshot()?;
        Ok(())
    }
}

impl AppService {
    pub async fn probe_jwxt_course_menus(&self) -> CoreResult<Vec<crate::models::JwxtMenuProbeItem>> {
        use crate::models::JwxtMenuProbeItem;
        match self.current_provider_mode().await? {
            ProviderMode::Mock => Ok(vec![
                JwxtMenuProbeItem { gnmkdm: "MOCK01".into(), title: "自主选课".into(), path: "/xsxk/mock.html".into() },
                JwxtMenuProbeItem { gnmkdm: "MOCK02".into(), title: "开课查询".into(), path: "/kbcx/mock.html".into() },
            ]),
            ProviderMode::YluWeb => {
                let html = self.get_or_init_cas_client_async().await?
                    .jwxt_get_html("/jwglxt/xtgl/index_initMenu.html").await?;
                Ok(crate::public_services::parse_jwxt_course_menus_html(&html))
            }
        }
    }
}
