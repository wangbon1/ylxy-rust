use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    default_section_times, Course, EndpointConfig, Exam, LightApp, ModuleSyncStatus,
    NotificationItem, PersistedCookie, ProviderMode, Score, Term, TodoItem, WidgetCourseItem,
    WidgetExamItem, WidgetTimetableSnapshot, WidgetTodoItem,
};
use crate::providers::mock::{
    MOCK_COURSE_IDS, MOCK_DISPLAY_NAME, MOCK_EXAM_IDS, MOCK_LIGHT_APP_IDS, MOCK_NOTIFICATION_IDS,
    MOCK_SCORE_IDS, MOCK_STUDENT_ID, MOCK_TERM_IDS, MOCK_TODO_IDS,
};

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");
const MIGRATION_002: &str = include_str!("../migrations/002_v2_security_sync.sql");
const MIGRATION_003: &str = include_str!("../migrations/003_cookie_aad.sql");
pub const SCHEMA_VERSION: i32 = 3;
const COOKIE_AAD_VERSION_LEGACY: i32 = 0;
const COOKIE_AAD_VERSION_V1: i32 = 1;
const COOKIE_AAD_VERSION_V2: i32 = 2;

fn is_reserved_local_id(id: &str) -> bool {
    id.get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("local:"))
}

fn validate_local_id(id: &str) -> CoreResult<()> {
    if !id.starts_with("local:")
        || id.len() <= 6
        || id.len() > 100
        || !id[6..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(CoreError::InvalidInput("仅允许操作本地自建记录".into()));
    }
    Ok(())
}

fn local_id() -> String {
    format!("local:{:032x}", rand::random::<u128>())
}

fn required_local_text(value: &str) -> CoreResult<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 200 {
        return Err(CoreError::InvalidInput("名称须为 1 至 200 个字符".into()));
    }
    Ok(value)
}

/// Thread-safe SQLite repository with OS-backed external master key (`AndroidKeyStore` / `DPAPI`).
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    snapshot_lock: Arc<Mutex<()>>,
    path: PathBuf,
    master_key: [u8; 32],
    key_backend: String,
}

impl Database {
    /// Open or create the SQLite database using an externally managed 32-byte master key.
    /// No key material is ever written inside SQLite.
    pub fn open(
        path: impl AsRef<Path>,
        master_key: [u8; 32],
        key_backend: impl Into<String>,
        wipe_sessions: bool,
    ) -> CoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        run_migrations(&mut conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            snapshot_lock: Arc::new(Mutex::new(())),
            path,
            master_key,
            key_backend: key_backend.into(),
        };
        if wipe_sessions {
            db.clear_session()?;
        }
        Ok(db)
    }

    /// Open an in-memory database for unit tests.
    pub fn open_in_memory() -> CoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        run_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            snapshot_lock: Arc::new(Mutex::new(())),
            path: PathBuf::from(":memory:"),
            master_key: [0x42u8; 32],
            key_backend: "test_memory".to_string(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn key_backend(&self) -> &str {
        &self.key_backend
    }

    fn lock(&self) -> CoreResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| CoreError::Storage("数据库锁已损坏".to_string()))
    }

    // ---------------- Meta ----------------

    pub fn get_meta(&self, key: &str) -> CoreResult<Option<String>> {
        let conn = self.lock()?;
        conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(CoreError::from)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> CoreResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO meta (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn delete_meta(&self, key: &str) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM meta WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn get_provider_mode(&self) -> CoreResult<ProviderMode> {
        match self.get_meta("provider_mode")?.as_deref() {
            Some("ylu_web") => Ok(ProviderMode::YluWeb),
            _ => Ok(ProviderMode::Mock),
        }
    }

    pub fn set_provider_mode(&self, mode: ProviderMode) -> CoreResult<()> {
        let v = match mode {
            ProviderMode::Mock => "mock",
            ProviderMode::YluWeb => "ylu_web",
        };
        self.set_meta("provider_mode", v)?;
        let _ = self.delete_meta("section_times_json");
        if self.get_meta("cache_mode")?.as_deref() != Some(v) {
            let _ = self.delete_meta("cache_mode");
        }
        Ok(())
    }

    pub fn get_endpoint_config(&self) -> CoreResult<EndpointConfig> {
        let mut cfg: EndpointConfig = match self.get_meta("endpoint_config")? {
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => EndpointConfig::default(),
        };
        cfg.allowed_hosts = crate::auth::filter_allowed_hosts_lossy(&cfg.allowed_hosts);
        Ok(cfg)
    }

    pub fn set_endpoint_config(&self, cfg: &EndpointConfig) -> CoreResult<()> {
        let json = serde_json::to_string(cfg)?;
        self.set_meta("endpoint_config", &json)
    }

    pub fn get_last_sync_at(&self) -> CoreResult<Option<i64>> {
        Ok(self
            .get_meta("last_sync_at")?
            .and_then(|s| s.parse::<i64>().ok()))
    }

    pub fn get_student_profile(&self) -> CoreResult<(Option<String>, Option<String>)> {
        Ok((
            self.get_meta("student_id")?,
            self.get_meta("display_name")?,
        ))
    }

    pub fn set_student_profile(
        &self,
        student_id: Option<&str>,
        name: Option<&str>,
    ) -> CoreResult<()> {
        if let Some(id) = student_id {
            self.set_meta("student_id", id)?;
        }
        if let Some(n) = name {
            self.set_meta("display_name", n)?;
        }
        Ok(())
    }

    pub fn clear_session(&self) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM session_cookies", [])?;
        conn.execute(
            "DELETE FROM meta WHERE key IN ('student_id', 'display_name', 'logged_in', 'portal_user_id', 'portal_org_id')",
            [],
        )?;
        Ok(())
    }

    // ---------------- AES-256-GCM Cookie Storage (Full Attributes + Per-Row AAD) ----------------

    pub fn encrypt_secret(&self, plaintext: &str) -> CoreResult<String> {
        self.encrypt_secret_with_aad(plaintext, &[])
    }

    pub fn decrypt_secret(&self, encoded: &str) -> CoreResult<String> {
        self.decrypt_secret_with_aad(encoded, &[])
    }

    pub fn encrypt_secret_with_aad(&self, plaintext: &str, aad: &[u8]) -> CoreResult<String> {
        let cipher = Aes256Gcm::new_from_slice(&self.master_key)
            .map_err(|e| CoreError::Crypto(e.to_string()))?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext.as_bytes(),
                    aad,
                },
            )
            .map_err(|e| CoreError::Crypto(e.to_string()))?;
        let mut combined = Vec::with_capacity(12 + ct.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ct);
        Ok(B64.encode(combined))
    }

    pub fn decrypt_secret_with_aad(&self, encoded: &str, aad: &[u8]) -> CoreResult<String> {
        let combined = B64
            .decode(encoded)
            .map_err(|e| CoreError::Crypto(format!("Base64 解码失败: {e}")))?;
        if combined.len() < 13 {
            return Err(CoreError::Crypto("密文长度无效".to_string()));
        }
        let (nonce_bytes, ct) = combined.split_at(12);
        let cipher = Aes256Gcm::new_from_slice(&self.master_key)
            .map_err(|e| CoreError::Crypto(e.to_string()))?;
        let pt = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), Payload { msg: ct, aad })
            .map_err(|e| CoreError::Crypto(format!("AES-GCM 解密失败: {e}")))?;
        String::from_utf8(pt).map_err(|e| CoreError::Crypto(e.to_string()))
    }

    /// Atomically replace all persisted cookies with the latest full-attribute snapshot from `CookieStore`.
    pub fn replace_cookies(&self, cookies: &[PersistedCookie]) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM session_cookies", [])?;
        for c in cookies {
            if let Some(exp) = c.expires_at {
                if exp <= now {
                    continue;
                }
            }
            let (domain, path, name) = normalize_cookie_identity(&c.domain, &c.path, &c.name);
            let aad = cookie_aad_v2(
                &domain,
                &path,
                &name,
                c.secure,
                c.http_only,
                c.host_only,
                &c.same_site,
                c.expires_at,
            );
            let ct = self.encrypt_secret_with_aad(&c.value, &aad)?;
            tx.execute(
                "INSERT INTO session_cookies
                 (domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, updated_at, aad_version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    domain,
                    path,
                    name,
                    ct,
                    c.secure as i32,
                    c.http_only as i32,
                    c.host_only as i32,
                    c.same_site,
                    c.expires_at,
                    now,
                    COOKIE_AAD_VERSION_V2
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_cookie_record(&self, c: &PersistedCookie) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let (domain, path, name) = normalize_cookie_identity(&c.domain, &c.path, &c.name);
        let aad = cookie_aad_v2(
            &domain,
            &path,
            &name,
            c.secure,
            c.http_only,
            c.host_only,
            &c.same_site,
            c.expires_at,
        );
        let ct = self.encrypt_secret_with_aad(&c.value, &aad)?;
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO session_cookies
             (domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, updated_at, aad_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(domain, path, name) DO UPDATE SET
               ciphertext = excluded.ciphertext,
               secure = excluded.secure,
               http_only = excluded.http_only,
               host_only = excluded.host_only,
               same_site = excluded.same_site,
               expires_at = excluded.expires_at,
               updated_at = excluded.updated_at,
               aad_version = excluded.aad_version",
            params![
                domain,
                path,
                name,
                ct,
                c.secure as i32,
                c.http_only as i32,
                c.host_only as i32,
                c.same_site,
                c.expires_at,
                now,
                COOKIE_AAD_VERSION_V2
            ],
        )?;
        Ok(())
    }

    pub fn list_cookies(&self) -> CoreResult<Vec<PersistedCookie>> {
        let mut conn = self.lock()?;
        let rows = {
            let mut stmt = conn.prepare(
                "SELECT domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, aad_version
                 FROM session_cookies ORDER BY domain, path, name",
            )?;
            let collected = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i32>(4)? != 0,
                        r.get::<_, i32>(5)? != 0,
                        r.get::<_, i32>(6)? != 0,
                        r.get::<_, String>(7)?,
                        r.get::<_, Option<i64>>(8)?,
                        r.get::<_, i32>(9)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            collected
        };
        let now = Utc::now().timestamp();
        let mut out = Vec::new();
        let mut upgrades: Vec<(i32, PersistedCookie)> = Vec::new();
        for (domain, path, name, ct, secure, http_only, host_only, same_site, expires_at, aad_version) in rows {
            if let Some(exp) = expires_at {
                if exp <= now {
                    continue;
                }
            }
            let decrypted = match aad_version {
                COOKIE_AAD_VERSION_V2 => {
                    // Strict verification binding ALL security attributes; NEVER fall back to v1/v0.
                    let aad = cookie_aad_v2(
                        &domain,
                        &path,
                        &name,
                        secure,
                        http_only,
                        host_only,
                        &same_site,
                        expires_at,
                    );
                    match self.decrypt_secret_with_aad(&ct, &aad) {
                        Ok(v) => Some(v),
                        Err(_) => {
                            tracing::warn!(
                                domain = %domain,
                                path = %path,
                                name = %name,
                                "Rejected cookie row failing AES-GCM v2 AAD verification"
                            );
                            None
                        }
                    }
                }
                COOKIE_AAD_VERSION_V1 => {
                    let aad = cookie_aad_v1(&domain, &path, &name);
                    match self.decrypt_secret_with_aad(&ct, &aad) {
                        Ok(v) => {
                            upgrades.push((
                                COOKIE_AAD_VERSION_V1,
                                PersistedCookie {
                                    domain: domain.clone(),
                                    path: path.clone(),
                                    name: name.clone(),
                                    value: v.clone(),
                                    secure,
                                    http_only,
                                    host_only,
                                    same_site: same_site.clone(),
                                    expires_at,
                                },
                            ));
                            Some(v)
                        }
                        Err(_) => {
                            tracing::warn!(
                                domain = %domain,
                                path = %path,
                                name = %name,
                                "Rejected legacy v1 cookie row failing AAD verification"
                            );
                            None
                        }
                    }
                }
                COOKIE_AAD_VERSION_LEGACY => {
                    match self.decrypt_secret_with_aad(&ct, &[]) {
                        Ok(v) => {
                            upgrades.push((
                                COOKIE_AAD_VERSION_LEGACY,
                                PersistedCookie {
                                    domain: domain.clone(),
                                    path: path.clone(),
                                    name: name.clone(),
                                    value: v.clone(),
                                    secure,
                                    http_only,
                                    host_only,
                                    same_site: same_site.clone(),
                                    expires_at,
                                },
                            ));
                            Some(v)
                        }
                        Err(_) => None,
                    }
                }
                _ => {
                    tracing::warn!(
                        aad_version,
                        "Rejected cookie row with unsupported aad_version"
                    );
                    None
                }
            };
            if let Some(value) = decrypted {
                out.push(PersistedCookie {
                    domain,
                    path,
                    name,
                    value,
                    secure,
                    http_only,
                    host_only,
                    same_site,
                    expires_at,
                });
            }
        }
        if !upgrades.is_empty() {
            let tx = conn.transaction()?;
            for (prev_ver, c) in upgrades {
                // Bind v2 AAD to the exact stored PK columns and all security attributes.
                let aad = cookie_aad_v2(
                    &c.domain,
                    &c.path,
                    &c.name,
                    c.secure,
                    c.http_only,
                    c.host_only,
                    &c.same_site,
                    c.expires_at,
                );
                let re_ct = self.encrypt_secret_with_aad(&c.value, &aad)?;
                tx.execute(
                    "UPDATE session_cookies
                     SET ciphertext = ?1, aad_version = ?2, updated_at = ?3
                     WHERE domain = ?4 AND path = ?5 AND name = ?6 AND aad_version = ?7",
                    params![
                        re_ct,
                        COOKIE_AAD_VERSION_V2,
                        now,
                        c.domain,
                        c.path,
                        c.name,
                        prev_ver
                    ],
                )?;
            }
            tx.commit()?;
        }
        Ok(out)
    }

    pub fn cookies_for_host(&self, host: &str) -> CoreResult<Vec<PersistedCookie>> {
        let target = host.trim().to_lowercase();
        let all = self.list_cookies()?;
        Ok(all
            .into_iter()
            .filter(|c| {
                let d = c.domain.trim_start_matches('.');
                if c.host_only {
                    target == d
                } else {
                    target == d || target.ends_with(&format!(".{d}"))
                }
            })
            .collect())
    }

    pub fn cookie_count(&self) -> CoreResult<usize> {
        let conn = self.lock()?;
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM session_cookies", [], |r| r.get(0))?;
        Ok(count as usize)
    }

    // ---------------- Atomic Full Sync Transaction ----------------

    /// Apply a complete fetched campus batch inside a **single SQLite transaction**.
    ///
    /// Guarantees:
    /// - No partial update (e.g. new timetable + old scores) on error.
    /// - `scores` are UPSERTed by stable `id`, preserving `is_new = 1` until explicitly cleared
    ///   by `mark_scores_seen()` (subsequent syncs do NOT wipe unread new-grade badges).
    /// - Passing `None` for `scores`/`exams` preserves existing cached records and records
    ///   `status = 'unsupported'` in `module_sync_state`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_full_sync_tx(
        &self,
        terms: &[Term],
        courses: &[Course],
        scores: Option<&[Score]>,
        exams: Option<&[Exam]>,
        notifications: &[NotificationItem],
        todos: &[TodoItem],
        light_apps: &[LightApp],
        unsupported_reasons: &[(&str, &str)],
        synced_at: i64,
    ) -> CoreResult<usize> {
        let mut outcomes: Vec<(&str, &str, &str)> = Vec::with_capacity(6);
        for module in ["timetable", "scores", "exams", "notifications", "todos", "light_apps"] {
            let unsupported = unsupported_reasons
                .iter()
                .find(|(m, _)| *m == module)
                .map(|(_, reason)| *reason)
                .or_else(|| {
                    if (module == "scores" && scores.is_none())
                        || (module == "exams" && exams.is_none())
                    {
                        Some("该模块暂未接入")
                    } else {
                        None
                    }
                });
            let (status, error_msg) = match unsupported {
                Some(reason) => ("unsupported", reason),
                None => ("ok", ""),
            };
            outcomes.push((module, status, error_msg));
        }
        self.apply_partial_sync_tx(
            Some((terms, courses)),
            scores,
            exams,
            Some(notifications),
            Some(todos),
            Some(light_apps),
            &outcomes,
            None,
            synced_at,
        )
    }

    /// Apply a batch of fetched campus modules inside a **single SQLite transaction**.
    ///
    /// Passing `None` for any module preserves its existing cached rows while recording
    /// its status (`ok` / `unsupported` / `error`) in `module_sync_state`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_partial_sync_tx(
        &self,
        timetable: Option<(&[Term], &[Course])>,
        scores: Option<&[Score]>,
        exams: Option<&[Exam]>,
        notifications: Option<&[NotificationItem]>,
        todos: Option<&[TodoItem]>,
        light_apps: Option<&[LightApp]>,
        module_outcomes: &[(&str, &str, &str)],
        cache_mode: Option<&str>,
        synced_at: i64,
    ) -> CoreResult<usize> {
        // Reserve the local namespace even for malformed provider responses.
        if exams.is_some_and(|rows| rows.iter().any(|r| is_reserved_local_id(&r.id)))
            || todos.is_some_and(|rows| rows.iter().any(|r| is_reserved_local_id(&r.id)))
        {
            return Err(CoreError::InvalidInput("同步数据使用了保留的本地 ID".into()));
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        // Terms & courses
        if let Some((terms, courses)) = timetable {
            tx.execute("DELETE FROM terms", [])?;
            tx.execute("DELETE FROM courses", [])?;
            for t in terms {
                tx.execute(
                    "INSERT INTO terms (term_id, label, start_date, total_weeks, is_current)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![t.term_id, t.label, t.start_date, t.total_weeks, t.is_current as i32],
                )?;
            }
            for c in courses {
                tx.execute(
                    "INSERT INTO courses (id, term_id, name, teacher, location, day_of_week, start_section, section_span, weeks_bitmap, color_index, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        c.id, c.term_id, c.name, c.teacher, c.location, c.day_of_week,
                        c.start_section, c.section_span, c.weeks_bitmap, c.color_index, c.note
                    ],
                )?;
            }
        }

        // Scores (in `ylu_web` mode, replace stale rows authoritatively while preserving `is_new`
        // on surviving IDs and ignoring leftover mock rows when deciding baseline vs new scores).
        let is_ylu_mode = cache_mode == Some("ylu_web");
        let mut new_scores_count = 0usize;
        if let Some(scores) = scores {
            if is_ylu_mode {
                let existing_scores: HashMap<String, bool> = {
                    let mut stmt = tx.prepare("SELECT id, is_new FROM scores")?;
                    let rows = stmt
                        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? != 0)))?
                        .collect::<Result<HashMap<_, _>, _>>()?;
                    rows
                };
                let had_existing_real_scores = existing_scores
                    .keys()
                    .any(|id| !MOCK_SCORE_IDS.contains(&id.as_str()));
                let mut seen_new_score_ids: HashSet<&str> = HashSet::new();
                tx.execute("DELETE FROM scores", [])?;
                for s in scores {
                    let is_new_val = if let Some(&prev) = existing_scores.get(&s.id) {
                        prev
                    } else if had_existing_real_scores {
                        if seen_new_score_ids.insert(s.id.as_str()) {
                            new_scores_count += 1;
                        }
                        true
                    } else {
                        s.is_new
                    };
                    tx.execute(
                        "INSERT INTO scores (id, term_id, course_code, course_name, credit, score_raw, score_num, gpa_point, course_type, is_new)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                         ON CONFLICT(id) DO UPDATE SET
                           term_id = excluded.term_id,
                           course_code = excluded.course_code,
                           course_name = excluded.course_name,
                           credit = excluded.credit,
                           score_raw = excluded.score_raw,
                           score_num = excluded.score_num,
                           gpa_point = excluded.gpa_point,
                           course_type = excluded.course_type",
                        params![
                            s.id, s.term_id, s.course_code, s.course_name, s.credit,
                            s.score_raw, s.score_num, s.gpa_point, s.course_type, is_new_val as i32
                        ],
                    )?;
                }
            } else {
                let existing_score_ids: HashSet<String> = {
                    let mut stmt = tx.prepare("SELECT id FROM scores")?;
                    let ids = stmt
                        .query_map([], |r| r.get::<_, String>(0))?
                        .collect::<Result<HashSet<_>, _>>()?;
                    ids
                };
                let had_existing_scores = !existing_score_ids.is_empty();

                for s in scores {
                    let is_new_insert = if had_existing_scores {
                        !existing_score_ids.contains(&s.id)
                    } else {
                        s.is_new
                    };
                    if is_new_insert && had_existing_scores {
                        new_scores_count += 1;
                    }
                    tx.execute(
                        "INSERT INTO scores (id, term_id, course_code, course_name, credit, score_raw, score_num, gpa_point, course_type, is_new)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                         ON CONFLICT(id) DO UPDATE SET
                           term_id = excluded.term_id,
                           course_code = excluded.course_code,
                           course_name = excluded.course_name,
                           credit = excluded.credit,
                           score_raw = excluded.score_raw,
                           score_num = excluded.score_num,
                           gpa_point = excluded.gpa_point,
                           course_type = excluded.course_type",
                        params![
                            s.id, s.term_id, s.course_code, s.course_name, s.credit,
                            s.score_raw, s.score_num, s.gpa_point, s.course_type, is_new_insert as i32
                        ],
                    )?;
                }
            }
        }

        // Exams (only replace when supported / provided; preserve cached exams otherwise)
        if let Some(exams) = exams {
            tx.execute("DELETE FROM exams WHERE id NOT LIKE 'local:%'", [])?;
            for e in exams {
                tx.execute(
                    "INSERT INTO exams (id, term_id, course_name, exam_date, start_time, end_time, location, seat_no, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        e.id, e.term_id, e.course_name, e.exam_date, e.start_time,
                        e.end_time, e.location, e.seat_no, e.note
                    ],
                )?;
            }
        }

        // Notifications (replace stale rows in `ylu_web` mode while preserving local `is_read`
        // across deterministic IDs, legacy index-based IDs, and reordered portal responses)
        if let Some(notifications) = notifications {
            if is_ylu_mode {
                let mut existing_by_id: HashMap<String, bool> = HashMap::new();
                let mut existing_by_url: HashMap<String, bool> = HashMap::new();
                let mut existing_by_title_date: HashMap<(String, String), bool> = HashMap::new();
                {
                    let mut stmt = tx.prepare(
                        "SELECT id, url, title, published_at, is_read FROM notifications",
                    )?;
                    let rows = stmt.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, i32>(4)? != 0,
                        ))
                    })?;
                    for row in rows {
                        let (id, url, title, published_at, is_read) = row?;
                        existing_by_id.insert(id, is_read);
                        let trimmed_url = url.trim();
                        if !trimmed_url.is_empty() {
                            existing_by_url
                                .entry(trimmed_url.to_string())
                                .and_modify(|v| *v = *v || is_read)
                                .or_insert(is_read);
                        }
                        let trimmed_title = title.trim();
                        if !trimmed_title.is_empty() {
                            existing_by_title_date
                                .entry((
                                    trimmed_title.to_string(),
                                    published_at.trim().to_string(),
                                ))
                                .and_modify(|v| *v = *v || is_read)
                                .or_insert(is_read);
                        }
                    }
                }
                tx.execute("DELETE FROM notifications", [])?;
                for n in notifications {
                    let is_read = existing_by_id
                        .get(&n.id)
                        .copied()
                        .or_else(|| {
                            let u = n.url.trim();
                            if !u.is_empty() {
                                existing_by_url.get(u).copied()
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            let t = n.title.trim();
                            if !t.is_empty() {
                                existing_by_title_date
                                    .get(&(t.to_string(), n.published_at.trim().to_string()))
                                    .copied()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(n.is_read);
                    tx.execute(
                        "INSERT INTO notifications (id, source, category, title, summary, url, published_at, is_read)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(id) DO UPDATE SET
                           source = excluded.source,
                           category = excluded.category,
                           title = excluded.title,
                           summary = excluded.summary,
                           url = excluded.url,
                           published_at = excluded.published_at",
                        params![
                            n.id, n.source, n.category, n.title, n.summary, n.url,
                            n.published_at, is_read as i32
                        ],
                    )?;
                }
            } else {
                for n in notifications {
                    tx.execute(
                        "INSERT INTO notifications (id, source, category, title, summary, url, published_at, is_read)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(id) DO UPDATE SET
                           source = excluded.source,
                           category = excluded.category,
                           title = excluded.title,
                           summary = excluded.summary,
                           url = excluded.url,
                           published_at = excluded.published_at",
                        params![
                            n.id, n.source, n.category, n.title, n.summary, n.url,
                            n.published_at, n.is_read as i32
                        ],
                    )?;
                }
            }
        }

        // Todos (replace stale rows in `ylu_web` mode while preserving local `completed`
        // across deterministic IDs, legacy index-based IDs, and reordered portal responses)
        if let Some(todos) = todos {
            if is_ylu_mode {
                let mut existing_by_id: HashMap<String, bool> = HashMap::new();
                let mut existing_by_title_due: HashMap<(String, String), bool> = HashMap::new();
                {
                    let mut stmt = tx.prepare("SELECT id, title, due_at, completed FROM todos WHERE id NOT LIKE 'local:%'")?;
                    let rows = stmt.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i32>(3)? != 0,
                        ))
                    })?;
                    for row in rows {
                        let (id, title, due_at, completed) = row?;
                        existing_by_id.insert(id, completed);
                        let trimmed_title = title.trim();
                        if !trimmed_title.is_empty() {
                            existing_by_title_due
                                .entry((
                                    trimmed_title.to_string(),
                                    due_at.as_deref().unwrap_or("").trim().to_string(),
                                ))
                                .and_modify(|v| *v = *v || completed)
                                .or_insert(completed);
                        }
                    }
                }
                tx.execute("DELETE FROM todos WHERE id NOT LIKE 'local:%'", [])?;
                for t in todos {
                    let completed = existing_by_id
                        .get(&t.id)
                        .copied()
                        .or_else(|| {
                            let title_trimmed = t.title.trim();
                            if !title_trimmed.is_empty() {
                                existing_by_title_due
                                    .get(&(
                                        title_trimmed.to_string(),
                                        t.due_at.as_deref().unwrap_or("").trim().to_string(),
                                    ))
                                    .copied()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(t.completed);
                    tx.execute(
                        "INSERT INTO todos (id, source, title, category, completed, due_at, target_url)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT(id) DO UPDATE SET
                           source = excluded.source,
                           title = excluded.title,
                           category = excluded.category,
                           due_at = excluded.due_at,
                           target_url = excluded.target_url",
                        params![
                            t.id, t.source, t.title, t.category, completed as i32,
                            t.due_at, t.target_url
                        ],
                    )?;
                }
            } else {
                for t in todos {
                    tx.execute(
                        "INSERT INTO todos (id, source, title, category, completed, due_at, target_url)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT(id) DO UPDATE SET
                           source = excluded.source,
                           title = excluded.title,
                           category = excluded.category,
                           due_at = excluded.due_at,
                           target_url = excluded.target_url",
                        params![
                            t.id, t.source, t.title, t.category, t.completed as i32,
                            t.due_at, t.target_url
                        ],
                    )?;
                }
            }
        }

        // LightApps (replace stale rows in `ylu_web` mode while preserving local `pinned`)
        if let Some(light_apps) = light_apps {
            if is_ylu_mode {
                let existing_pinned: HashMap<String, bool> = {
                    let mut stmt = tx.prepare("SELECT id, pinned FROM light_apps")?;
                    let rows = stmt
                        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? != 0)))?
                        .collect::<Result<HashMap<_, _>, _>>()?;
                    rows
                };
                tx.execute("DELETE FROM light_apps", [])?;
                for a in light_apps {
                    let pinned = existing_pinned.get(&a.id).copied().unwrap_or(a.pinned);
                    tx.execute(
                        "INSERT INTO light_apps (id, title, category, url, icon_key, description, pinned, sort_order)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(id) DO UPDATE SET
                           title = excluded.title,
                           category = excluded.category,
                           url = excluded.url,
                           icon_key = excluded.icon_key,
                           description = excluded.description,
                           sort_order = excluded.sort_order",
                        params![
                            a.id, a.title, a.category, a.url, a.icon_key,
                            a.description, pinned as i32, a.sort_order
                        ],
                    )?;
                }
            } else {
                for a in light_apps {
                    tx.execute(
                        "INSERT INTO light_apps (id, title, category, url, icon_key, description, pinned, sort_order)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(id) DO UPDATE SET
                           title = excluded.title,
                           category = excluded.category,
                           url = excluded.url,
                           icon_key = excluded.icon_key,
                           description = excluded.description,
                           sort_order = excluded.sort_order",
                        params![
                            a.id, a.title, a.category, a.url, a.icon_key,
                            a.description, a.pinned as i32, a.sort_order
                        ],
                    )?;
                }
            }
        }

        let mut any_ok = false;
        for (module, status, error_msg) in module_outcomes {
            if *status == "ok" {
                any_ok = true;
            }
            tx.execute(
                "INSERT INTO module_sync_state (module, synced_at, status, error_msg)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(module) DO UPDATE SET
                   synced_at = excluded.synced_at,
                   status = excluded.status,
                   error_msg = excluded.error_msg",
                params![module, synced_at, status, error_msg],
            )?;
        }

        if any_ok {
            tx.execute(
                "INSERT INTO meta (key, value, updated_at) VALUES ('last_sync_at', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![synced_at.to_string(), synced_at],
            )?;
            if let Some(mode_str) = cache_mode {
                let allow_cache_mode_write = mode_str != "ylu_web" || !has_any_mock_rows(&tx)?;
                if allow_cache_mode_write {
                    tx.execute(
                        "INSERT INTO meta (key, value, updated_at) VALUES ('cache_mode', ?1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                        params![mode_str, synced_at],
                    )?;
                }
            }
        }

        tx.commit()?;
        Ok(new_scores_count)
    }

    pub fn list_module_sync_states(&self) -> CoreResult<Vec<ModuleSyncStatus>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT module, synced_at, status, error_msg
             FROM module_sync_state ORDER BY module ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ModuleSyncStatus {
                    module: r.get(0)?,
                    synced_at: r.get(1)?,
                    status: r.get(2)?,
                    error_msg: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ---------------- Queries ----------------

    pub fn list_terms(&self) -> CoreResult<Vec<Term>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT term_id, label, start_date, total_weeks, is_current
             FROM terms ORDER BY is_current DESC, term_id DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Term {
                    term_id: r.get(0)?,
                    label: r.get(1)?,
                    start_date: r.get(2)?,
                    total_weeks: r.get(3)?,
                    is_current: r.get::<_, i32>(4)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_courses(&self, term_id: Option<&str>) -> CoreResult<Vec<Course>> {
        let conn = self.lock()?;
        let map_row = |r: &rusqlite::Row<'_>| {
            Ok(Course {
                id: r.get(0)?,
                term_id: r.get(1)?,
                name: r.get(2)?,
                teacher: r.get(3)?,
                location: r.get(4)?,
                day_of_week: r.get(5)?,
                start_section: r.get(6)?,
                section_span: r.get(7)?,
                weeks_bitmap: r.get(8)?,
                color_index: r.get(9)?,
                note: r.get(10)?,
            })
        };
        let rows = match term_id {
            Some(tid) => {
                let mut stmt = conn.prepare(
                    "SELECT id, term_id, name, teacher, location, day_of_week, start_section, section_span, weeks_bitmap, color_index, note
                     FROM courses WHERE term_id = ?1 ORDER BY day_of_week, start_section",
                )?;
                let out = stmt
                    .query_map(params![tid], map_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                out
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, term_id, name, teacher, location, day_of_week, start_section, section_span, weeks_bitmap, color_index, note
                     FROM courses ORDER BY day_of_week, start_section",
                )?;
                let out = stmt
                    .query_map([], map_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                out
            }
        };
        Ok(rows)
    }

    pub fn list_scores(&self, term_id: Option<&str>) -> CoreResult<Vec<Score>> {
        let conn = self.lock()?;
        let map_row = |r: &rusqlite::Row<'_>| {
            Ok(Score {
                id: r.get(0)?,
                term_id: r.get(1)?,
                course_code: r.get(2)?,
                course_name: r.get(3)?,
                credit: r.get(4)?,
                score_raw: r.get(5)?,
                score_num: r.get(6)?,
                gpa_point: r.get(7)?,
                course_type: r.get(8)?,
                is_new: r.get::<_, i32>(9)? != 0,
            })
        };
        let rows = match term_id {
            Some(tid) => {
                let mut stmt = conn.prepare(
                    "SELECT id, term_id, course_code, course_name, credit, score_raw, score_num, gpa_point, course_type, is_new
                     FROM scores WHERE term_id = ?1 ORDER BY course_name",
                )?;
                let out = stmt
                    .query_map(params![tid], map_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                out
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, term_id, course_code, course_name, credit, score_raw, score_num, gpa_point, course_type, is_new
                     FROM scores ORDER BY term_id DESC, course_name",
                )?;
                let out = stmt
                    .query_map([], map_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                out
            }
        };
        Ok(rows)
    }

    pub fn mark_scores_seen(&self) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute("UPDATE scores SET is_new = 0 WHERE is_new != 0", [])?;
        Ok(())
    }

    pub fn save_local_exam(&self, exam: &Exam) -> CoreResult<()> {
        let name = required_local_text(&exam.course_name)?;
        if chrono::NaiveDate::parse_from_str(&exam.exam_date, "%Y-%m-%d").is_err()
            || [&exam.start_time, &exam.end_time]
                .iter()
                .any(|t| !t.is_empty() && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_err())
            || (!exam.start_time.is_empty()
                && !exam.end_time.is_empty()
                && exam.end_time < exam.start_time)
            || [&exam.location, &exam.seat_no, &exam.note]
                .iter()
                .any(|s| s.chars().count() > 1000)
        {
            return Err(CoreError::InvalidInput("考试日期、时间或备注无效".into()));
        }
        let conn = self.lock()?;
        if exam.id.is_empty() {
            conn.execute(
                "INSERT INTO exams (id, term_id, course_name, exam_date, start_time, end_time, location, seat_no, note)
                 VALUES (?1, 'local', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![local_id(), name, exam.exam_date, exam.start_time, exam.end_time, exam.location.trim(), exam.seat_no.trim(), exam.note.trim()],
            )?;
        } else {
            validate_local_id(&exam.id)?;
            let count = conn.execute(
                "UPDATE exams SET course_name=?2, exam_date=?3, start_time=?4, end_time=?5,
                 location=?6, seat_no=?7, note=?8 WHERE id=?1 AND id LIKE 'local:%'",
                params![
                    exam.id,
                    name,
                    exam.exam_date,
                    exam.start_time,
                    exam.end_time,
                    exam.location.trim(),
                    exam.seat_no.trim(),
                    exam.note.trim()
                ],
            )?;
            if count == 0 {
                return Err(CoreError::InvalidInput("本地考试不存在".into()));
            }
        }
        Ok(())
    }

    pub fn save_local_todo(&self, todo: &TodoItem) -> CoreResult<()> {
        let title = required_local_text(&todo.title)?;
        let category = required_local_text(&todo.category)?;
        if todo.due_at.as_ref().is_some_and(|s| {
            chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").is_err()
                && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_err()
        }) {
            return Err(CoreError::InvalidInput("截止时间格式无效".into()));
        }
        let conn = self.lock()?;
        if todo.id.is_empty() {
            conn.execute(
                "INSERT INTO todos (id, source, title, category, completed, due_at, target_url)
                 VALUES (?1, '本地自建', ?2, ?3, 0, ?4, '')",
                params![local_id(), title, category, todo.due_at],
            )?;
        } else {
            validate_local_id(&todo.id)?;
            let count = conn.execute(
                "UPDATE todos SET title=?2, category=?3, due_at=?4 WHERE id=?1 AND id LIKE 'local:%'",
                params![todo.id, title, category, todo.due_at],
            )?;
            if count == 0 {
                return Err(CoreError::InvalidInput("本地待办不存在".into()));
            }
        }
        Ok(())
    }

    pub fn delete_local_exam(&self, id: &str) -> CoreResult<()> {
        validate_local_id(id)?;
        let count = self.lock()?.execute(
            "DELETE FROM exams WHERE id=?1 AND id LIKE 'local:%'",
            params![id],
        )?;
        if count == 0 {
            return Err(CoreError::InvalidInput("本地考试不存在".into()));
        }
        Ok(())
    }

    pub fn delete_local_todo(&self, id: &str) -> CoreResult<()> {
        validate_local_id(id)?;
        let count = self.lock()?.execute(
            "DELETE FROM todos WHERE id=?1 AND id LIKE 'local:%'",
            params![id],
        )?;
        if count == 0 {
            return Err(CoreError::InvalidInput("本地待办不存在".into()));
        }
        Ok(())
    }

    pub fn list_exams(&self) -> CoreResult<Vec<Exam>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, term_id, course_name, exam_date, start_time, end_time, location, seat_no, note
             FROM exams ORDER BY exam_date ASC, start_time ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Exam {
                    id: r.get(0)?,
                    term_id: r.get(1)?,
                    course_name: r.get(2)?,
                    exam_date: r.get(3)?,
                    start_time: r.get(4)?,
                    end_time: r.get(5)?,
                    location: r.get(6)?,
                    seat_no: r.get(7)?,
                    note: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_notifications(&self) -> CoreResult<Vec<NotificationItem>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, source, category, title, summary, url, published_at, is_read
             FROM notifications ORDER BY published_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(NotificationItem {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    category: r.get(2)?,
                    title: r.get(3)?,
                    summary: r.get(4)?,
                    url: r.get(5)?,
                    published_at: r.get(6)?,
                    is_read: r.get::<_, i32>(7)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn find_notification(&self, id: &str) -> CoreResult<Option<NotificationItem>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, source, category, title, summary, url, published_at, is_read
             FROM notifications WHERE id = ?1",
            params![id],
            |r| {
                Ok(NotificationItem {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    category: r.get(2)?,
                    title: r.get(3)?,
                    summary: r.get(4)?,
                    url: r.get(5)?,
                    published_at: r.get(6)?,
                    is_read: r.get::<_, i32>(7)? != 0,
                })
            },
        )
        .optional()
        .map_err(CoreError::from)
    }

    pub fn mark_notification_read(&self, id: &str, is_read: bool) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE notifications SET is_read = ?1 WHERE id = ?2",
            params![is_read as i32, id],
        )?;
        Ok(())
    }

    pub fn list_todos(&self) -> CoreResult<Vec<TodoItem>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, source, title, category, completed, due_at, target_url
             FROM todos ORDER BY completed ASC, COALESCE(due_at, '9999-12-31') ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(TodoItem {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    title: r.get(2)?,
                    category: r.get(3)?,
                    completed: r.get::<_, i32>(4)? != 0,
                    due_at: r.get(5)?,
                    target_url: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn toggle_todo(&self, id: &str, completed: bool) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE todos SET completed = ?1 WHERE id = ?2",
            params![completed as i32, id],
        )?;
        Ok(())
    }

    pub fn list_light_apps(&self) -> CoreResult<Vec<LightApp>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, title, category, url, icon_key, description, pinned, sort_order
             FROM light_apps ORDER BY pinned DESC, sort_order ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(LightApp {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: r.get(2)?,
                    url: r.get(3)?,
                    icon_key: r.get(4)?,
                    description: r.get(5)?,
                    pinned: r.get::<_, i32>(6)? != 0,
                    sort_order: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn find_light_app(&self, id: &str) -> CoreResult<Option<LightApp>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, title, category, url, icon_key, description, pinned, sort_order
             FROM light_apps WHERE id = ?1",
            params![id],
            |r| {
                Ok(LightApp {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: r.get(2)?,
                    url: r.get(3)?,
                    icon_key: r.get(4)?,
                    description: r.get(5)?,
                    pinned: r.get::<_, i32>(6)? != 0,
                    sort_order: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(CoreError::from)
    }

    pub fn toggle_light_app_pin(&self, id: &str, pinned: bool) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE light_apps SET pinned = ?1 WHERE id = ?2",
            params![pinned as i32, id],
        )?;
        Ok(())
    }

    // ---------------- Consistent Widget Snapshot Export ----------------

    /// Read term + courses in a **single read transaction**, serialize under a dedicated lock,
    /// and atomically rename a unique temp file into `snapshot_path`.
    pub fn write_widget_timetable_snapshot(&self, snapshot_path: &Path) -> CoreResult<i64> {
        let _snap_guard = self
            .snapshot_lock
            .lock()
            .map_err(|_| CoreError::Storage("快照锁已损坏".to_string()))?;

        let (term_label, start_date, total_weeks, courses, exams, todos) = {
            let mut conn = self.lock()?;
            let tx = conn.transaction()?;

            let current_term: Option<Term> = tx
                .query_row(
                    "SELECT term_id, label, start_date, total_weeks, is_current
                     FROM terms ORDER BY is_current DESC, term_id DESC LIMIT 1",
                    [],
                    |r| {
                        Ok(Term {
                            term_id: r.get(0)?,
                            label: r.get(1)?,
                            start_date: r.get(2)?,
                            total_weeks: r.get(3)?,
                            is_current: r.get::<_, i32>(4)? != 0,
                        })
                    },
                )
                .optional()?;

            let (label, start, weeks, tid) = match current_term {
                Some(t) => (t.label, t.start_date, t.total_weeks, Some(t.term_id)),
                None => (
                    "未同步学期".to_string(),
                    Utc::now().format("%Y-%m-%d").to_string(),
                    20,
                    None,
                ),
            };

            let items: Vec<WidgetCourseItem> = match tid {
                Some(id) => {
                    let mut stmt = tx.prepare(
                        "SELECT id, name, location, teacher, day_of_week, start_section, section_span, weeks_bitmap, color_index
                         FROM courses WHERE term_id = ?1 ORDER BY day_of_week, start_section",
                    )?;
                    let rows = stmt
                        .query_map(params![id], |r| {
                            Ok(WidgetCourseItem {
                                id: r.get(0)?,
                                name: r.get(1)?,
                                location: r.get(2)?,
                                teacher: r.get(3)?,
                                day_of_week: r.get(4)?,
                                start_section: r.get(5)?,
                                section_span: r.get(6)?,
                                weeks_bitmap: r.get(7)?,
                                color_index: r.get(8)?,
                            })
                        })?
                        .collect::<Result<Vec<_>, _>>()?;
                    rows
                }
                None => Vec::new(),
            };

            let exams: Vec<WidgetExamItem> = {
                let mut stmt = tx.prepare(
                    "SELECT id, course_name, exam_date, start_time, end_time, location, seat_no
                     FROM exams ORDER BY exam_date ASC, start_time ASC, course_name ASC",
                )?;
                let rows = stmt
                    .query_map([], |r| {
                        Ok(WidgetExamItem {
                            id: r.get(0)?,
                            course_name: r.get(1)?,
                            exam_date: r.get(2)?,
                            start_time: r.get(3)?,
                            end_time: r.get(4)?,
                            location: r.get(5)?,
                            seat_no: r.get(6)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                rows
            };

            let todos: Vec<WidgetTodoItem> = {
                let mut stmt = tx.prepare(
                    "SELECT id, title, category, due_at
                     FROM todos
                     WHERE completed = 0
                     ORDER BY CASE WHEN due_at IS NULL OR TRIM(due_at) = '' THEN 1 ELSE 0 END,
                              due_at ASC, title ASC",
                )?;
                let rows = stmt
                    .query_map([], |r| {
                        Ok(WidgetTodoItem {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            category: r.get(2)?,
                            due_at: r.get(3)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                rows
            };

            tx.commit()?;
            (label, start, weeks, items, exams, todos)
        };

        let section_times = self
            .get_meta("section_times_json")?
            .and_then(|s| serde_json::from_str::<Vec<crate::models::SectionTime>>(&s).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(default_section_times);

        let now = Utc::now().timestamp();
        let snapshot = WidgetTimetableSnapshot {
            term_label,
            start_date,
            total_weeks,
            updated_at: now,
            section_times,
            courses,
            exams,
            todos,
        };

        if let Some(parent) = snapshot_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let pid = std::process::id();
        let nanos = Utc::now().timestamp_nanos_opt().unwrap_or(now);
        let tmp = snapshot_path.with_extension(format!("{pid}.{nanos}.tmp"));
        let json = serde_json::to_string(&snapshot)?;
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, snapshot_path)?;
        self.set_meta("widget_updated_at", &now.to_string())?;
        Ok(now)
    }

    /// Idempotently delete exact `MockProvider` seed rows across all 6 modules (and mock profile
    /// if no real `portal_user_id` is stored). Safe to run on existing devices upgraded to `ylu_web`.
    pub fn purge_mock_rows(&self) -> CoreResult<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut deleted = 0usize;
        deleted += delete_by_ids(&tx, "courses", "id", MOCK_COURSE_IDS)?;
        deleted += delete_by_ids(&tx, "scores", "id", MOCK_SCORE_IDS)?;
        deleted += delete_by_ids(&tx, "exams", "id", MOCK_EXAM_IDS)?;
        deleted += delete_by_ids(&tx, "notifications", "id", MOCK_NOTIFICATION_IDS)?;
        deleted += delete_by_ids(&tx, "todos", "id", MOCK_TODO_IDS)?;
        deleted += delete_by_ids(&tx, "light_apps", "id", MOCK_LIGHT_APP_IDS)?;

        for tid in MOCK_TERM_IDS {
            let has_real_course: i64 = tx.query_row(
                "SELECT COUNT(*) FROM courses WHERE term_id = ?1",
                params![tid],
                |r| r.get(0),
            )?;
            if has_real_course == 0 {
                deleted += tx.execute("DELETE FROM terms WHERE term_id = ?1", params![tid])?;
            }
        }

        let student_id: Option<String> = tx
            .query_row(
                "SELECT value FROM meta WHERE key = 'student_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let display_name: Option<String> = tx
            .query_row(
                "SELECT value FROM meta WHERE key = 'display_name'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let portal_user_id: Option<String> = tx
            .query_row(
                "SELECT value FROM meta WHERE key = 'portal_user_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let cookie_count: i64 =
            tx.query_row("SELECT COUNT(*) FROM session_cookies", [], |r| r.get(0))?;

        let is_mock_profile = student_id.as_deref() == Some(MOCK_STUDENT_ID)
            || display_name.as_deref() == Some(MOCK_DISPLAY_NAME);
        if is_mock_profile && portal_user_id.as_deref().unwrap_or("").trim().is_empty() {
            tx.execute(
                "DELETE FROM meta WHERE key IN ('student_id', 'display_name')",
                [],
            )?;
            if cookie_count == 0 {
                tx.execute("DELETE FROM meta WHERE key = 'logged_in'", [])?;
            }
            deleted += 1;
        }

        let cache_mode: Option<String> = tx
            .query_row(
                "SELECT value FROM meta WHERE key = 'cache_mode'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if cache_mode.as_deref() == Some("mock") {
            tx.execute(
                "DELETE FROM meta WHERE key IN ('cache_mode', 'section_times_json')",
                [],
            )?;
        }

        tx.commit()?;
        Ok(deleted)
    }

    pub fn clear_cache(&self) -> CoreResult<()> {
        let conn = self.lock()?;
        conn.execute_batch(
            "DELETE FROM terms;
             DELETE FROM courses;
             DELETE FROM scores;
             DELETE FROM exams WHERE id NOT LIKE 'local:%';
             DELETE FROM notifications;
             DELETE FROM todos WHERE id NOT LIKE 'local:%';
             DELETE FROM light_apps;
             DELETE FROM module_sync_state;
             DELETE FROM meta WHERE key IN ('last_sync_at', 'widget_updated_at', 'section_times_json', 'cache_mode');",
        )?;
        Ok(())
    }
}

fn delete_by_ids(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    col: &str,
    ids: &[&str],
) -> CoreResult<usize> {
    let mut total = 0usize;
    let sql = format!("DELETE FROM {table} WHERE {col} = ?1");
    for id in ids {
        total += tx.execute(&sql, params![id])?;
    }
    Ok(total)
}

fn count_matching_ids(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    col: &str,
    ids: &[&str],
) -> CoreResult<i64> {
    let mut total = 0i64;
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE {col} = ?1");
    for id in ids {
        let c: i64 = tx.query_row(&sql, params![id], |r| r.get(0))?;
        total += c;
    }
    Ok(total)
}

fn has_any_mock_rows(tx: &rusqlite::Transaction<'_>) -> CoreResult<bool> {
    Ok(count_matching_ids(tx, "courses", "id", MOCK_COURSE_IDS)? > 0
        || count_matching_ids(tx, "scores", "id", MOCK_SCORE_IDS)? > 0
        || count_matching_ids(tx, "exams", "id", MOCK_EXAM_IDS)? > 0
        || count_matching_ids(tx, "notifications", "id", MOCK_NOTIFICATION_IDS)? > 0
        || count_matching_ids(tx, "todos", "id", MOCK_TODO_IDS)? > 0
        || count_matching_ids(tx, "light_apps", "id", MOCK_LIGHT_APP_IDS)? > 0)
}

fn normalize_cookie_identity(domain: &str, path: &str, name: &str) -> (String, String, String) {
    let norm_domain = domain.to_lowercase();
    let norm_path = if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    };
    (norm_domain, norm_path, name.to_string())
}

fn cookie_aad_v1(domain: &str, path: &str, name: &str) -> Vec<u8> {
    format!("ylxy-cookie-aad-v1\0{domain}\0{path}\0{name}").into_bytes()
}

#[allow(clippy::too_many_arguments)]
fn cookie_aad_v2(
    domain: &str,
    path: &str,
    name: &str,
    secure: bool,
    http_only: bool,
    host_only: bool,
    same_site: &str,
    expires_at: Option<i64>,
) -> Vec<u8> {
    let exp = expires_at
        .map(|ts| ts.to_string())
        .unwrap_or_else(|| "none".to_string());
    format!(
        "ylxy-cookie-aad-v2\0{domain}\0{path}\0{name}\0{}\0{}\0{}\0{same_site}\0{exp}",
        secure as i32, http_only as i32, host_only as i32
    )
    .into_bytes()
}

/// Versioned schema migration runner backed by SQLite `PRAGMA user_version`.
fn run_migrations(conn: &mut Connection) -> CoreResult<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(MIGRATION_001)?;
    }
    if version < 2 {
        tx.execute_batch(MIGRATION_002)?;
    }
    if version < 3 {
        tx.execute_batch(MIGRATION_003)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}
