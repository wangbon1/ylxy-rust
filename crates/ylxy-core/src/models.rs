use serde::{Deserialize, Serialize};

/// Data provider mode: offline demo mock vs real campus web endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMode {
    #[default]
    Mock,
    YluWeb,
}

/// Configurable campus endpoint URLs (defaults verified against public `cas.yulinu.edu.cn`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointConfig {
    /// Unified campus portal discovered in CAS redirect script.
    pub portal_base: String,
    /// Intranet campus base discovered in APK resources.
    pub campus_base: String,
    /// Verified live Yulin University CAS login endpoint.
    pub cas_login_url: String,
    /// Optional WebVPN URL prefix for off-campus access.
    pub webvpn_prefix: Option<String>,
    /// Strict allowed hostnames for clean Light-App WebView container and Auth verification.
    pub allowed_hosts: Vec<String>,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            portal_base: "http://newportal.yulinu.edu.cn:4106".to_string(),
            campus_base: "http://59.75.98.24:8080".to_string(),
            cas_login_url: "https://cas.yulinu.edu.cn/lyuapServer/login".to_string(),
            webvpn_prefix: None,
            allowed_hosts: vec![
                "cas.yulinu.edu.cn".to_string(),
                "newportal.yulinu.edu.cn".to_string(),
                "jwxt.yulinu.edu.cn".to_string(),
                "ywtb.yulinu.edu.cn".to_string(),
                "yjsgl.yulinu.edu.cn".to_string(),
                "jwc.yulinu.edu.cn".to_string(),
                "idp.yulinu.edu.cn".to_string(),
                "yulinu.edu.cn".to_string(),
                "ydxy.ly-sky.com".to_string(),
                "ly-sky.com".to_string(),
                "59.75.98.24".to_string(),
                "59.75.98.3".to_string(),
            ],
        }
    }
}

impl EndpointConfig {
    /// Rewrite an endpoint URL through WebVPN when configured.
    pub fn resolve_url(&self, raw_url: &str) -> String {
        if let Some(prefix) = &self.webvpn_prefix {
            let trimmed = prefix.trim().trim_end_matches('/');
            if !trimmed.is_empty() && !raw_url.starts_with(trimmed) {
                return format!("{trimmed}/{raw_url}");
            }
        }
        raw_url.to_string()
    }
}

/// Persisted full-fidelity HTTP cookie record (encrypted at rest via platform key).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedCookie {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    pub secure: bool,
    pub http_only: bool,
    pub host_only: bool,
    pub same_site: String,
    pub expires_at: Option<i64>,
}

/// Verified authenticated user context returned by `POST /tryLoginUserInfo`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalUserContext {
    pub user_id: String,
    pub display_name: String,
    pub org_id: String,
    pub department_name: Option<String>,
}

/// Live CAS challenge fetched from `cas.yulinu.edu.cn/lyuapServer/login` (including captcha image).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CasChallenge {
    pub login_url: String,
    pub action_url: String,
    pub lt: Option<String>,
    pub execution: Option<String>,
    pub rsa_exp_hex: Option<String>,
    pub rsa_mod_hex: Option<String>,
    pub has_captcha: bool,
    /// Base64 data URL (`data:image/jpeg;base64,...`) fetched using the same JSESSIONID.
    pub captcha_data_url: Option<String>,
}

/// Academic term metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    pub term_id: String,
    pub label: String,
    /// Monday of week 1, formatted `YYYY-MM-DD`.
    pub start_date: String,
    pub total_weeks: u8,
    pub is_current: bool,
}

/// Single course schedule entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub term_id: String,
    pub name: String,
    pub teacher: String,
    pub location: String,
    /// 1 = Monday .. 7 = Sunday.
    pub day_of_week: u8,
    /// 1-indexed start section (e.g. 1, 3, 5, 7, 9).
    pub start_section: u8,
    /// Number of contiguous sections (e.g. 2 for 1-2).
    pub section_span: u8,
    /// Bitmask where bit `w - 1` indicates active on teaching week `w` (1..=30).
    pub weeks_bitmap: u32,
    /// Palette slot (0..=7) for stable coloring.
    pub color_index: u8,
    pub note: String,
}

/// Compact read-only snapshot written to `widget_timetable.json` for the Android Home Widget.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTimetableSnapshot {
    pub term_label: String,
    pub start_date: String,
    pub total_weeks: u8,
    pub updated_at: i64,
    pub section_times: Vec<SectionTime>,
    pub courses: Vec<WidgetCourseItem>,
    #[serde(default)]
    pub exams: Vec<WidgetExamItem>,
    #[serde(default)]
    pub todos: Vec<WidgetTodoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetExamItem {
    pub id: String,
    pub course_name: String,
    pub exam_date: String,
    pub start_time: String,
    pub end_time: String,
    pub location: String,
    pub seat_no: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTodoItem {
    pub id: String,
    pub title: String,
    pub category: String,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionTime {
    pub section: u8,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetCourseItem {
    pub id: String,
    pub name: String,
    pub location: String,
    pub teacher: String,
    pub day_of_week: u8,
    pub start_section: u8,
    pub section_span: u8,
    pub weeks_bitmap: u32,
    pub color_index: u8,
}

/// Full timetable payload returned to UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimetableData {
    pub term: Option<Term>,
    pub terms: Vec<Term>,
    pub current_week: u8,
    pub courses: Vec<Course>,
    pub section_times: Vec<SectionTime>,
}

/// Single graded course record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub id: String,
    pub term_id: String,
    pub course_code: String,
    pub course_name: String,
    pub credit: f64,
    pub score_raw: String,
    pub score_num: Option<f64>,
    pub gpa_point: Option<f64>,
    pub course_type: String,
    pub is_new: bool,
}

/// GPA calculation scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpaScale {
    #[default]
    Standard4,
    Pku4,
    Scale5,
}

/// Aggregated GPA statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpaSummary {
    pub scale: GpaScale,
    pub gpa: f64,
    pub weighted_avg_score: f64,
    pub total_credits: f64,
    pub passed_credits: f64,
    pub course_count: usize,
    pub excluded_count: usize,
}

/// Upcoming exam record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Exam {
    pub id: String,
    pub term_id: String,
    pub course_name: String,
    pub exam_date: String,
    pub start_time: String,
    pub end_time: String,
    pub location: String,
    pub seat_no: String,
    pub note: String,
}

/// Unified campus notification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotificationItem {
    pub id: String,
    pub source: String,
    pub category: String,
    pub title: String,
    pub summary: String,
    pub url: String,
    pub published_at: String,
    pub is_read: bool,
}

/// Unified todo item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub id: String,
    pub source: String,
    pub title: String,
    pub category: String,
    pub completed: bool,
    pub due_at: Option<String>,
    pub target_url: String,
}

/// Campus light-app shortcut entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LightApp {
    pub id: String,
    pub title: String,
    pub category: String,
    pub url: String,
    pub icon_key: String,
    pub description: String,
    pub pinned: bool,
    pub sort_order: i32,
}

/// Persisted authentication status exposed to UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub logged_in: bool,
    pub student_id: Option<String>,
    pub display_name: Option<String>,
    pub mode: ProviderMode,
    pub cookie_count: usize,
    pub last_sync_at: Option<i64>,
    pub key_backend: String,
}

/// Per-module sync status exposed to UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSyncStatus {
    pub module: String,
    pub synced_at: i64,
    pub status: String,
    pub error_msg: String,
}

/// Summary of one atomic SWR synchronization run.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub synced_at: i64,
    pub mode: ProviderMode,
    pub courses_count: usize,
    pub scores_count: usize,
    pub new_scores_count: usize,
    pub exams_count: usize,
    pub notifications_count: usize,
    pub todos_count: usize,
    pub light_apps_count: usize,
    pub widget_snapshot_updated: bool,
    pub module_statuses: Vec<ModuleSyncStatus>,
}

/// Cookie item passed strictly inside Rust -> JNI native memory (never exposed to JS!).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCookieItem {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    pub secure: bool,
    pub http_only: bool,
}

/// Fast cold-start bootstrap payload read strictly from local SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    pub auth: AuthStatus,
    pub endpoints: EndpointConfig,
    pub timetable: TimetableData,
    pub scores: Vec<Score>,
    pub gpa: GpaSummary,
    pub exams: Vec<Exam>,
    pub notifications: Vec<NotificationItem>,
    pub todos: Vec<TodoItem>,
    pub light_apps: Vec<LightApp>,
    pub widget_snapshot_path: Option<String>,
    pub widget_updated_at: Option<i64>,
    pub db_path: String,
    pub module_statuses: Vec<ModuleSyncStatus>,
}

/// Hot-loan book entry from `findyulinu.libsp.cn` (`getHotLoan`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryHotBook {
    pub record_id: String,
    pub title: String,
    pub author: String,
    pub isbn: String,
    pub call_no: String,
    pub publisher: String,
    pub pub_date: String,
    pub loan_count: u32,
    pub can_loan_count: u32,
    pub item_count: u32,
    pub loan_rate: f64,
}

/// Book item returned by library new-book and unified search endpoints.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryBookItem {
    pub record_id: String,
    pub title: String,
    pub author: String,
    pub publisher: String,
    pub isbn: String,
    pub publish_year: String,
    pub call_no: String,
    pub physical_count: u32,
    pub on_shelf_count: u32,
    pub doc_name: String,
    pub in_date: String,
}

/// Top-10 hot search keyword from `findyulinu.libsp.cn`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryHotKeyword {
    pub keyword: String,
    pub count: u32,
}

/// Aggregated unauthenticated library overview.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub hot_loans: Vec<LibraryHotBook>,
    pub new_books: Vec<LibraryBookItem>,
    pub hot_keywords: Vec<LibraryHotKeyword>,
    pub total_hot_loans: usize,
    pub source: String,
}

/// Paginated unified library catalog search result.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySearchResult {
    pub total: usize,
    pub items: Vec<LibraryBookItem>,
    pub source: String,
}

/// Input parameters for querying ZFSoft V9 free classrooms.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeClassroomQuery {
    pub xnm: Option<String>,
    pub xqm: Option<String>,
    #[serde(default)]
    pub campus_id: Option<String>,
    pub week: u8,
    pub day_of_week: u8,
    pub sections: Vec<u8>,
    pub building: Option<String>,
    pub gnmkdm: Option<String>,
}

/// Single classroom record returned by ZFSoft V9 `cdjy_cxKxcdlb.html`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeClassroomItem {
    pub room_id: String,
    pub name: String,
    pub building: String,
    pub campus: String,
    pub category: String,
    pub seats: u32,
    pub borrow_type: String,
}

/// Free classroom query response with resolved academic term metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeClassroomResult {
    pub term_xnm: String,
    pub term_xqm: String,
    pub week: u8,
    pub day_of_week: u8,
    pub sections: Vec<u8>,
    pub total: usize,
    pub items: Vec<FreeClassroomItem>,
    pub source: String,
}

/// Public institutional office phone or leadership mailbox entry (zero personal PII).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampusContactItem {
    pub id: String,
    pub name: String,
    pub department: String,
    pub phone: String,
    pub email: String,
    pub source: String,
}

/// Institutional campus directory result.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampusDirectoryResult {
    pub items: Vec<CampusContactItem>,
    pub source: String,
    pub source_url: String,
}

/// Public service entry from 一网通办 (`ywtb.yulinu.edu.cn:5206`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YwtbServiceItem {
    pub id: String,
    pub name: String,
    pub department: String,
    pub category: String,
}

/// Aggregated public overview from 一网通办.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YwtbOverview {
    pub departments_count: usize,
    pub services: Vec<YwtbServiceItem>,
    pub hot_services: Vec<YwtbServiceItem>,
    pub total_handled: u64,
    pub today_apply: u64,
    pub source: String,
}

/// Public school-introduction module entry from `mobileapi_ydxy/open/schoolIntro/index`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolIntroModule {
    pub module_type: String,
    pub name: String,
    pub icon_url: Option<String>,
    pub detail_url: String,
}

/// Public overview payload for school introduction.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolIntroOverview {
    pub banner_url: Option<String>,
    pub modules: Vec<SchoolIntroModule>,
    pub source: String,
}

/// Safe plain-text detail parsed from a school introduction module HTML page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolIntroDetail {
    pub module_type: String,
    pub title: String,
    pub paragraphs: Vec<String>,
    pub detail_url: String,
    pub source: String,
}

/// Default 12-section university bell schedule (Yulin University style).
pub fn default_section_times() -> Vec<SectionTime> {
    [
        (1, "08:00", "08:45"),
        (2, "08:55", "09:40"),
        (3, "10:00", "10:45"),
        (4, "10:55", "11:40"),
        (5, "14:00", "14:45"),
        (6, "14:55", "15:40"),
        (7, "16:00", "16:45"),
        (8, "16:55", "17:40"),
        (9, "19:00", "19:45"),
        (10, "19:55", "20:40"),
        (11, "20:50", "21:35"),
        (12, "21:40", "22:25"),
    ]
    .into_iter()
    .map(|(section, start, end)| SectionTime {
        section,
        start: start.to_string(),
        end: end.to_string(),
    })
    .collect()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JwxtMenuProbeItem {
    pub gnmkdm: String,
    pub title: String,
    pub path: String,
}
