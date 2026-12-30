use async_trait::async_trait;
use chrono::{Datelike, Duration, Local, NaiveDate, Utc};
use md5::{Digest, Md5};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use crate::auth::CasClient;
use crate::error::{CoreError, CoreResult};
use crate::models::{Course, Exam, LightApp, NotificationItem, Score, SectionTime, Term, TodoItem};
use crate::providers::{CampusProvider, ModuleFetch};

// Verified student portal card IDs observed on `newportal.yulinu.edu.cn:4106`
const CARD_SCHEDULE: &str = "a0d93c08e65a499dba442557ba975d5d";
const CARD_BODA_NEWS: &str = "eea9c2f219544218bd05a210552be3c4";
const CARD_TODOS: &str = "8b14fd183f364ae48363656e5680210c";
const CARD_APPS: &str = "8c1614edd4714f22a23d465df7d17846";

/// Real Yulin University portal provider backed by HAR-verified API contracts on
/// `http://newportal.yulinu.edu.cn:4106` + `https://cas.yulinu.edu.cn/lyuapServer/login`
/// and ZFSoft timetable/scores/exams endpoints on `http://jwxt.yulinu.edu.cn`.
pub struct YluWebProvider {
    client: Arc<CasClient>,
    /// Fresh `(xnm, xqm)` calibrated during `fetch_timetable()` so `fetch_exams()` in the same
    /// `sync_all()` cycle sees the live term even before `apply_partial_sync_tx` writes SQLite.
    resolved_term: RwLock<Option<(String, String)>>,
}

impl YluWebProvider {
    pub fn new(client: Arc<CasClient>) -> Self {
        Self {
            client,
            resolved_term: RwLock::new(None),
        }
    }

    fn set_resolved_term(&self, xnm: &str, xqm: &str) {
        if !xnm.trim().is_empty() && !xqm.trim().is_empty() {
            if let Ok(mut guard) = self.resolved_term.write() {
                *guard = Some((xnm.trim().to_string(), xqm.trim().to_string()));
            }
        }
    }

    fn ts() -> i64 {
        Utc::now().timestamp()
    }
}

#[async_trait]
impl CampusProvider for YluWebProvider {
    async fn check_session(&self) -> CoreResult<bool> {
        Ok(self.client.verify_portal_session().await?.is_some())
    }

    async fn fetch_timetable(&self) -> CoreResult<ModuleFetch<(Vec<Term>, Vec<Course>)>> {
        let db = self.client.db().clone();
        let (mut xnm, mut xqm, mut saved_start_date, is_ylu_cache, has_ylu_full_cache) =
            tokio::task::spawn_blocking(move || -> CoreResult<_> {
                let is_ylu = db.get_meta("cache_mode")?.as_deref() == Some("ylu_web");
                let has_full = is_ylu
                    && db
                        .list_courses(None)?
                        .iter()
                        .any(|c| c.id.starts_with("jwxt-"));
                if is_ylu {
                    let terms = db.list_terms()?;
                    let current = terms
                        .iter()
                        .find(|t| t.is_current)
                        .or_else(|| terms.first());
                    if let Some(term) = current {
                        let start = (!term.start_date.trim().is_empty())
                            .then(|| term.start_date.trim().to_string());
                        if let Some((xn, xq)) = map_term_id_to_xnm_xqm(&term.term_id) {
                            return Ok((xn, xq, start, true, has_full));
                        }
                        let (inferred_xnm, inferred_xqm) = infer_current_xnm_xqm();
                        return Ok((inferred_xnm, inferred_xqm, start, true, has_full));
                    }
                }
                let (inferred_xnm, inferred_xqm) = infer_current_xnm_xqm();
                Ok((inferred_xnm, inferred_xqm, None, false, has_full))
            })
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))??;

        // Calibrate start_date (and current xnm/xqm if absent) from portal when no real ylu_web cache exists.
        let mut portal_fallback: Option<(Vec<Term>, Vec<Course>)> = None;
        if !is_ylu_cache || saved_start_date.is_none() {
            let path = format!(
                "/api/uppcard/kbsz/queryAWeekSchedule?_t={}&cardId={CARD_SCHEDULE}&results=",
                Self::ts()
            );
            if let Ok(json) = self.client.portal_get_json(&path).await {
                if let Ok((p_terms, p_courses)) = parse_portal_schedule_json(&json) {
                    if let Some(pt) = p_terms.first() {
                        if !pt.start_date.trim().is_empty() {
                            saved_start_date = Some(pt.start_date.trim().to_string());
                        }
                        if let Some((xn, xq)) = map_term_id_to_xnm_xqm(&pt.term_id) {
                            xnm = xn;
                            xqm = xq;
                        }
                    }
                    portal_fallback = Some((p_terms, p_courses));
                }
            }
        }

        let try_jwxt = |xnm: &str, xqm: &str| {
            let form = vec![
                ("xnm", xnm.to_string()),
                ("xqm", xqm.to_string()),
                ("kzlx", "ck".to_string()),
                ("xsdm", String::new()),
                ("kclbdm", String::new()),
                ("kclxdm", String::new()),
            ];
            async move {
                self.client
                    .jwxt_post_form_json("/jwglxt/kbcx/xskbcx_cxXsgrkb.html?gnmkdm=N2151", &form)
                    .await
            }
        };

        let mut used_xqm = xqm.clone();
        let mut jwxt_result = match try_jwxt(&xnm, &xqm).await {
            Ok(json) => parse_jwxt_timetable_json(&json, saved_start_date.as_deref()),
            Err(CoreError::AuthExpired) => return Err(CoreError::AuthExpired),
            Err(e) => Err(e),
        };

        if matches!(&jwxt_result, Ok((_, courses)) if courses.is_empty()) && xqm != "3" {
            used_xqm = "3".to_string();
            jwxt_result = match try_jwxt(&xnm, "3").await {
                Ok(json) => parse_jwxt_timetable_json(&json, saved_start_date.as_deref()),
                Err(CoreError::AuthExpired) => return Err(CoreError::AuthExpired),
                Err(e) => Err(e),
            };
        }

        let jwxt_err_to_report: Option<CoreError> = match jwxt_result {
            Ok((terms, courses)) if !courses.is_empty() => {
                if let Some((tx, tq)) = terms
                    .first()
                    .and_then(|t| map_term_id_to_xnm_xqm(&t.term_id))
                {
                    self.set_resolved_term(&tx, &tq);
                } else {
                    self.set_resolved_term(&xnm, &used_xqm);
                }
                // Best-effort fetch of real bell schedule times; silently ignore failures.
                let bell_form = vec![
                    ("xnm", xnm.clone()),
                    ("xqm", used_xqm),
                    ("xqh_id", String::new()),
                ];
                if let Ok(bell_json) = self
                    .client
                    .jwxt_post_form_json("/jwglxt/kbcx/xskbcx_cxRjc.html?gnmkdm=N2151", &bell_form)
                    .await
                {
                    if let Ok(bell_times) = parse_zfsoft_bell_times(&bell_json) {
                        if !bell_times.is_empty() {
                            if let Ok(serialized) = serde_json::to_string(&bell_times) {
                                let db_bell = self.client.db().clone();
                                let _ = tokio::task::spawn_blocking(move || {
                                    db_bell.set_meta("section_times_json", &serialized)
                                })
                                .await;
                            }
                        }
                    }
                }
                return Ok(ModuleFetch::Data((terms, courses)));
            }
            Ok(_) => None,
            Err(e) => Some(e),
        };

        let reason = match &jwxt_err_to_report {
            Some(e) => format!("教务整学期课表接口异常（{e}）"),
            None => "教务整学期课表返回为空".to_string(),
        };

        // Never overwrite an existing full-semester JWXT cache with portal single-week data.
        if has_ylu_full_cache {
            return Err(jwxt_err_to_report.unwrap_or_else(|| CoreError::ParseChanged {
                module: "timetable".into(),
                detail: "教务整学期课表返回为空，已保留本地缓存".into(),
            }));
        }

        // First-time fallback to portal single-week schedule must be flagged as degraded.
        let fb = match portal_fallback {
            Some(fb) => fb,
            None => {
                let path = format!(
                    "/api/uppcard/kbsz/queryAWeekSchedule?_t={}&cardId={CARD_SCHEDULE}&results=",
                    Self::ts()
                );
                let json = self.client.portal_get_json(&path).await?;
                parse_portal_schedule_json(&json)?
            }
        };
        if let Some((tx, tq)) = fb
            .0
            .first()
            .and_then(|t| map_term_id_to_xnm_xqm(&t.term_id))
        {
            self.set_resolved_term(&tx, &tq);
        }
        Ok(ModuleFetch::Degraded {
            data: fb,
            reason: format!("{reason}，已降级为门户单周课表（缺少整学期数据）"),
        })
    }

    async fn fetch_scores(&self) -> CoreResult<ModuleFetch<Vec<Score>>> {
        let nd = Utc::now().timestamp_millis().to_string();
        let form = vec![
            ("xnm", String::new()),
            ("xqm", String::new()),
            ("sfzgcj", String::new()),
            ("cxbkjgcj", String::new()),
            ("kcbj", String::new()),
            ("pkey", String::new()),
            ("zd_fzdm", "N305005-xs".to_string()),
            ("_search", "false".to_string()),
            ("nd", nd),
            ("queryModel.showCount", "5000".to_string()),
            ("queryModel.currentPage", "1".to_string()),
            // Space encodes to `queryModel.sortName=+` in application/x-www-form-urlencoded (matches jqGrid HAR).
            ("queryModel.sortName", " ".to_string()),
            ("queryModel.sortOrder", "asc".to_string()),
            ("time", "1".to_string()),
        ];

        let json = self
            .client
            .jwxt_post_form_json(
                "/jwglxt/cjcx/cjcx_cxXsgrcj.html?doType=query&gnmkdm=N305005",
                &form,
            )
            .await?;
        Ok(ModuleFetch::Data(parse_jwxt_scores_json(&json)?))
    }

    async fn fetch_exams(&self) -> CoreResult<ModuleFetch<Vec<Exam>>> {
        let in_memory_term = self
            .resolved_term
            .read()
            .ok()
            .and_then(|guard| guard.clone());
        let (xnm, xqm) = if let Some(pair) = in_memory_term {
            pair
        } else {
            let db = self.client.db().clone();
            tokio::task::spawn_blocking(move || -> CoreResult<(String, String)> {
                if db.get_meta("cache_mode")?.as_deref() == Some("ylu_web") {
                    let terms = db.list_terms()?;
                    let current = terms
                        .iter()
                        .find(|t| t.is_current)
                        .or_else(|| terms.first());
                    if let Some(term) = current {
                        if let Some((xn, mapped_xqm)) = map_term_id_to_xnm_xqm(&term.term_id) {
                            if !mapped_xqm.is_empty() {
                                return Ok((xn, mapped_xqm));
                            }
                        }
                    }
                }
                Ok(infer_current_xnm_xqm())
            })
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))??
        };

        let nd = Utc::now().timestamp_millis().to_string();
        let form = vec![
            ("xnm", xnm),
            ("xqm", xqm),
            ("ksmcdmb_id", String::new()),
            ("kch", String::new()),
            ("kc", String::new()),
            ("ksrq", String::new()),
            ("kkbm_id", String::new()),
            ("_search", "false".to_string()),
            ("nd", nd),
            ("queryModel.showCount", "50".to_string()),
            ("queryModel.currentPage", "1".to_string()),
            // Space encodes to `queryModel.sortName=+` in application/x-www-form-urlencoded (matches browser HAR).
            ("queryModel.sortName", " ".to_string()),
            ("queryModel.sortOrder", "asc".to_string()),
            ("time", "1".to_string()),
        ];

        let json = self
            .client
            .jwxt_post_form_json(
                "/jwglxt/kwgl/kscx_cxXsksxxIndex.html?doType=query&gnmkdm=N358105",
                &form,
            )
            .await?;
        Ok(ModuleFetch::Data(parse_jwxt_exams_json(&json)?))
    }

    async fn fetch_notifications(&self) -> CoreResult<Vec<NotificationItem>> {
        let path = format!(
            "/api/uppcard/bodaNews/findBodaNews/?_t={}&cardId={CARD_BODA_NEWS}",
            Self::ts()
        );
        let json = self.client.portal_get_json(&path).await?;
        parse_portal_boda_news_json(&json)
    }

    async fn fetch_todos(&self) -> CoreResult<Vec<TodoItem>> {
        let path = format!(
            "/api/upp/contentDisplay/queryAppointCard/{CARD_TODOS}?_t={}",
            Self::ts()
        );
        let json = self.client.portal_get_json(&path).await?;
        parse_portal_todos_json(&json)
    }

    async fn fetch_light_apps(&self) -> CoreResult<Vec<LightApp>> {
        let path = format!(
            "/api/uppcard/serviceTypeShow/selectAppByCardId?_t={}&cardId={CARD_APPS}",
            Self::ts()
        );
        let json = self.client.portal_get_json(&path).await?;
        let portal_base = self
            .client
            .endpoints()
            .resolve_url(self.client.endpoints().portal_base.trim_end_matches('/'));
        parse_portal_apps_json(&json, &portal_base)
    }
}

/// Parse `/api/uppcard/kbsz/queryAWeekSchedule` JSON response.
pub fn parse_portal_schedule_json(val: &Value) -> CoreResult<(Vec<Term>, Vec<Course>)> {
    if !val
        .pointer("/meta/success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return Err(CoreError::ParseChanged {
            module: "timetable".into(),
            detail: "queryAWeekSchedule 返回 meta.success != true".into(),
        });
    }
    let data = val
        .get("data")
        .ok_or_else(|| CoreError::ParseChanged {
            module: "timetable".into(),
            detail: "缺少 data 字段".into(),
        })?;

    let xn = data.get("xn").and_then(|v| v.as_str()).unwrap_or("2026");
    let xq = data.get("xq").and_then(|v| v.as_str()).unwrap_or("1");
    let zs = data
        .get("zs")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(1)
        .max(1);
    let xqj = data
        .get("xqj")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(1)
        .clamp(1, 7);
    let total_weeks = data
        .get("weekcount")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(18)
        .max(1);

    let today = Local::now().date_naive();
    let week1_monday = today - Duration::days((zs - 1) * 7 + (xqj - 1));
    let term_id = format!("{xn}-{xq}");
    let label = format!("{xn} 学年 第 {xq} 学期");

    let terms = vec![Term {
        term_id: term_id.clone(),
        label,
        start_date: week1_monday.format("%Y-%m-%d").to_string(),
        total_weeks,
        is_current: true,
    }];

    let mut courses = Vec::new();
    let week_mask = if (1..=30).contains(&zs) {
        1u32 << ((zs - 1) as u32)
    } else {
        1u32
    };

    let days = data
        .get("resultsJsonArr")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "timetable".into(),
            detail: "queryAWeekSchedule 缺少 resultsJsonArr 数组".into(),
        })?;

    let mut color_idx = 0u8;
    for (day_i, sections) in days.iter().enumerate() {
        let sec_arr = sections.as_array().ok_or_else(|| CoreError::ParseChanged {
            module: "timetable".into(),
            detail: format!("resultsJsonArr[{day_i}] 不是数组"),
        })?;
        for (sec_i, cell) in sec_arr.iter().enumerate() {
            let raw = match cell {
                Value::String(s) => s.trim().to_string(),
                Value::Object(_) | Value::Array(_) => cell.to_string(),
                _ => String::new(),
            };
            if raw.is_empty() {
                continue;
            }
            let (name, teacher, location) = parse_schedule_cell(&raw);
            courses.push(Course {
                id: format!("{term_id}-w{zs}-d{}-s{}", day_i + 1, sec_i + 1),
                term_id: term_id.clone(),
                name,
                teacher,
                location,
                day_of_week: (day_i + 1) as u8,
                start_section: (sec_i + 1) as u8,
                section_span: 1,
                weeks_bitmap: week_mask,
                color_index: color_idx % 8,
                note: format!("融合门户第 {zs} 周课表（单周接口）"),
            });
            color_idx = color_idx.wrapping_add(1);
        }
    }

    Ok((terms, courses))
}

fn parse_schedule_cell(raw: &str) -> (String, String, String) {
    if let Ok(obj) = serde_json::from_str::<Value>(raw) {
        let name = obj
            .get("kcmc")
            .or_else(|| obj.get("courseName"))
            .or_else(|| obj.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(raw)
            .to_string();
        let teacher = obj
            .get("xm")
            .or_else(|| obj.get("teacher"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let location = obj
            .get("cdmc")
            .or_else(|| obj.get("location"))
            .or_else(|| obj.get("jxdd"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        return (name, teacher, location);
    }
    let parts: Vec<&str> = raw
        .split(['\n', '|', ';'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    match parts.as_slice() {
        [n] => (n.to_string(), String::new(), String::new()),
        [n, loc] => (n.to_string(), String::new(), loc.to_string()),
        [n, loc, t, ..] => (n.to_string(), t.to_string(), loc.to_string()),
        _ => (raw.to_string(), String::new(), String::new()),
    }
}

/// Parse `/api/uppcard/bodaNews/findBodaNews/` JSON response.
pub fn parse_portal_boda_news_json(val: &Value) -> CoreResult<Vec<NotificationItem>> {
    if !val
        .pointer("/meta/success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return Err(CoreError::ParseChanged {
            module: "notifications".into(),
            detail: "bodaNews 返回 meta.success != true".into(),
        });
    }
    let raw_data = val
        .get("data")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "notifications".into(),
            detail: "bodaNews 缺少 data JSON 字符串".into(),
        })?;
    let inner: Value = serde_json::from_str(raw_data).map_err(|e| CoreError::ParseChanged {
        module: "notifications".into(),
        detail: format!("bodaNews data 解析失败: {e}"),
    })?;
    let list = inner
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "notifications".into(),
            detail: "bodaNews 内层缺少 data 数组".into(),
        })?
        .clone();

    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let items = list
        .into_iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim().to_string();
            if title.is_empty() {
                return None;
            }
            let url = item
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let date = item
                .get("date")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let canonical_key = if !url.trim().is_empty() {
                url.trim().to_string()
            } else {
                format!("{}|{}", title.trim(), date.trim())
            };
            let digest = Md5::digest(canonical_key.as_bytes());
            let hex16: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            let base_id = format!("boda-{hex16}");
            let count = seen_ids.entry(base_id.clone()).or_insert(0);
            *count += 1;
            let id = if *count == 1 {
                base_id
            } else {
                format!("{base_id}-{}", *count)
            };
            Some(NotificationItem {
                id,
                source: "校内新闻/通知".into(),
                category: "校内公告".into(),
                title,
                summary: String::new(),
                url,
                published_at: date,
                is_read: false,
            })
        })
        .collect();
    Ok(items)
}

/// Parse `/api/upp/contentDisplay/queryAppointCard/8b14fd183f364ae48363656e5680210c` JSON response.
pub fn parse_portal_todos_json(val: &Value) -> CoreResult<Vec<TodoItem>> {
    if !val
        .pointer("/meta/success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return Err(CoreError::ParseChanged {
            module: "todos".into(),
            detail: "todos 返回 meta.success != true".into(),
        });
    }
    if val.get("data").is_none() {
        return Err(CoreError::ParseChanged {
            module: "todos".into(),
            detail: "todos 缺少 data 字段".into(),
        });
    }
    let raw_data = match val.pointer("/data/data") {
        Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::String(s)) if s.trim().is_empty() => return Ok(Vec::new()),
        Some(Value::String(s)) => s.as_str(),
        _ => {
            return Err(CoreError::ParseChanged {
                module: "todos".into(),
                detail: "todos 缺少或非法 data.data 字段".into(),
            });
        }
    };
    let inner: Value = serde_json::from_str(raw_data).map_err(|e| CoreError::ParseChanged {
        module: "todos".into(),
        detail: format!("todos data.data 解析失败: {e}"),
    })?;
    let list = inner
        .as_array()
        .ok_or_else(|| CoreError::ParseChanged {
            module: "todos".into(),
            detail: "todos data.data 不是 JSON 数组".into(),
        })?
        .clone();
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let items = list
        .into_iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim().to_string();
            if title.is_empty() {
                return None;
            }
            let due_at = item
                .get("dateTimes")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string());
            let target_url = item
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let canonical_key = format!(
                "{}|{}|{}",
                title.trim(),
                due_at.as_deref().unwrap_or("").trim(),
                target_url.trim()
            );
            let digest = Md5::digest(canonical_key.as_bytes());
            let hex16: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            let base_id = format!("todo-{hex16}");
            let count = seen_ids.entry(base_id.clone()).or_insert(0);
            *count += 1;
            let id = if *count == 1 {
                base_id
            } else {
                format!("{base_id}-{}", *count)
            };
            Some(TodoItem {
                id,
                source: "融合门户".into(),
                title,
                category: "待办".into(),
                completed: false,
                due_at,
                target_url,
            })
        })
        .collect();
    Ok(items)
}

/// Normalize a portal `appLink` URL against `portal_base`, resolving relative paths (`/path`,
/// `//host/...`) and rejecting empty, `#`, or non-HTTP(S) schemes such as `javascript:`.
fn normalize_portal_app_url(raw: &str, portal_base: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "#" {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
    {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        return Some(parsed.to_string());
    }
    if trimmed.starts_with("//") || trimmed.starts_with('/') || !trimmed.contains(':') {
        let base_str = if portal_base.ends_with('/') {
            portal_base.to_string()
        } else {
            format!("{portal_base}/")
        };
        let base = url::Url::parse(&base_str).ok()?;
        let resolved = base.join(trimmed).ok()?;
        let scheme = resolved.scheme().to_ascii_lowercase();
        if scheme == "http" || scheme == "https" {
            return Some(resolved.to_string());
        }
    }
    None
}

/// Parse `/api/uppcard/serviceTypeShow/selectAppByCardId` JSON response.
pub fn parse_portal_apps_json(val: &Value, portal_base: &str) -> CoreResult<Vec<LightApp>> {
    if !val
        .pointer("/meta/success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return Err(CoreError::ParseChanged {
            module: "light_apps".into(),
            detail: "selectAppByCardId 返回 meta.success != true".into(),
        });
    }
    let list = val
        .pointer("/data/appList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "light_apps".into(),
            detail: "selectAppByCardId 缺少 data.appList".into(),
        })?;

    let apps: Vec<LightApp> = list
        .iter()
        .enumerate()
        .filter_map(|(idx, a)| {
            let id = a.get("appId")?.as_str()?.to_string();
            let title = a.get("appName")?.as_str()?.trim().to_string();
            let raw_url = a.get("appLink")?.as_str()?;
            let url = normalize_portal_app_url(raw_url, portal_base)?;
            if title.is_empty() {
                return None;
            }
            let category = a
                .pointer("/typeName/zh_CN")
                .and_then(|v| v.as_str())
                .unwrap_or("校内服务")
                .to_string();
            let description = a
                .get("desc")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sort_order = a
                .get("orderId")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(idx as i32);
            let icon_key = if title.contains("课表") {
                "calendar"
            } else if title.contains("教务") {
                "book"
            } else if title.contains("图书") {
                "library"
            } else if title.contains("办事") {
                "wrench"
            } else if title.contains("论文") {
                "mail"
            } else if title.contains("考勤") {
                "door"
            } else {
                "globe"
            }
            .to_string();
            Some(LightApp {
                id,
                title,
                category,
                url,
                icon_key,
                description,
                pinned: idx < 3,
                sort_order,
            })
        })
        .collect();
    if !list.is_empty() && apps.is_empty() {
        return Err(CoreError::ParseChanged {
            module: "light_apps".into(),
            detail: "selectAppByCardId 返回非空 appList 但未能解析出任何有效轻应用".into(),
        });
    }
    Ok(apps)
}

fn value_to_trimmed_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn value_to_f64(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                t.parse::<f64>().ok()
            }
        }
        _ => None,
    }
}

fn map_xq_to_xqm(xq: &str) -> &'static str {
    match xq.trim() {
        "1" => "3",
        "2" => "12",
        "3" => "16",
        _ => "",
    }
}

/// Map a term ID (`"2026-1"`, `"2026-2027-1"`, `"2025-2026-2"`) to ZFSoft `(xnm, xqm)`.
pub fn map_term_id_to_xnm_xqm(term_id: &str) -> Option<(String, String)> {
    let trimmed = term_id.trim();
    let (head, xq) = trimmed.rsplit_once('-')?;
    let first_seg = head.split('-').next()?.trim();
    if first_seg.len() != 4 || !first_seg.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((first_seg.to_string(), map_xq_to_xqm(xq).to_string()))
}

fn infer_current_xnm_xqm() -> (String, String) {
    let today = Local::now().date_naive();
    let year = today.year();
    let month = today.month();
    if month >= 8 {
        (year.to_string(), "3".to_string())
    } else if month == 1 {
        ((year - 1).to_string(), "3".to_string())
    } else {
        ((year - 1).to_string(), "12".to_string())
    }
}

/// Return a sanitized term start date (`YYYY-MM-DD`). Accepts `candidate` only when it is within
/// 45 days of the canonical semester anchor (Monday of Sept 1 for term 1, Mar 1 for term 2),
/// preventing poisoned portal single-week dates (e.g. `zs=1` on `2026-12-30`) from shifting the grid.
pub fn sanitize_term_start_date(candidate: Option<&str>, xnm: &str, xqmmc: &str) -> String {
    let fallback = fallback_term_start_date(xnm, xqmmc);
    let Some(raw) = candidate.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback;
    };
    let Ok(cand) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") else {
        return fallback;
    };
    let Ok(anchor) = NaiveDate::parse_from_str(&fallback, "%Y-%m-%d") else {
        return fallback;
    };
    if (cand - anchor).num_days().abs() <= 45 {
        raw.to_string()
    } else {
        fallback
    }
}

fn fallback_term_start_date(xnm: &str, xqmmc: &str) -> String {
    if let Ok(year) = xnm.trim().parse::<i32>() {
        let anchor = if xqmmc.trim() == "2" {
            NaiveDate::from_ymd_opt(year + 1, 3, 1)
        } else {
            NaiveDate::from_ymd_opt(year, 9, 1)
        };
        if let Some(d) = anchor {
            let offset = (d.weekday().num_days_from_monday()) as i64;
            return (d - Duration::days(offset)).format("%Y-%m-%d").to_string();
        }
    }
    let today = Local::now().date_naive();
    let offset = (today.weekday().num_days_from_monday()) as i64;
    (today - Duration::days(offset)).format("%Y-%m-%d").to_string()
}

/// Parse ZFSoft `zcd` week expression (e.g. `"4-18周"`, `"第4周"`, `"5-17周(单)"`,
/// `"10-16周(双)"`, `"7-8周,10-12周(双),13-14周,16周"`) into a 30-bit teaching week bitmap.
pub fn parse_zfsoft_zcd(zcd: &str) -> u32 {
    let mut mask = 0u32;
    for seg in zcd.split([',', '，', '、']) {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        let odd_only = trimmed.contains('单');
        let even_only = trimmed.contains('双');
        let cleaned: String = trimmed
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '~')
            .collect();
        if cleaned.is_empty() {
            continue;
        }
        let range = cleaned.split_once('-').or_else(|| cleaned.split_once('~'));
        if let Some((start_s, end_s)) = range {
            let (Ok(start), Ok(end)) = (start_s.parse::<u8>(), end_s.parse::<u8>()) else {
                continue;
            };
            if start == 0 || end < start {
                continue;
            }
            for w in start.max(1)..=end.min(30) {
                if odd_only && w % 2 == 0 {
                    continue;
                }
                if even_only && w % 2 == 1 {
                    continue;
                }
                mask |= 1u32 << (w - 1);
            }
        } else if let Ok(w) = cleaned.parse::<u8>() {
            if (1..=30).contains(&w) {
                if odd_only && w % 2 == 0 {
                    continue;
                }
                if even_only && w % 2 == 1 {
                    continue;
                }
                mask |= 1u32 << (w - 1);
            }
        }
    }
    mask
}

/// Parse ZFSoft `jcs` section expression (e.g. `"1-2"`, `"3-4节"`, `"5"`) into `(start_section, section_span)`.
pub fn parse_zfsoft_jcs(jcs: &str) -> Option<(u8, u8)> {
    let cleaned: String = jcs
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '~')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    if let Some((start_s, end_s)) = cleaned.split_once('-').or_else(|| cleaned.split_once('~')) {
        let start = start_s.parse::<u8>().ok()?;
        let end = end_s.parse::<u8>().ok()?;
        if start == 0 || end < start {
            return None;
        }
        Some((start, end - start + 1))
    } else {
        let start = cleaned.parse::<u8>().ok()?;
        if start == 0 {
            return None;
        }
        Some((start, 1))
    }
}

/// Parse `/jwglxt/cjcx/cjcx_cxXsgrcj.html?doType=query&gnmkdm=N305005` JSON response.
/// Skips voided grades (`cjsfzf == "1"` / `"是"`) and uses anonymized IDs without `xh`/`xh_id`/`key`.
pub fn parse_jwxt_scores_json(val: &Value) -> CoreResult<Vec<Score>> {
    let items = val
        .get("items")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "scores".into(),
            detail: "cjcx_cxXsgrcj 缺少 items 数组".into(),
        })?;

    let mut scores = Vec::with_capacity(items.len());
    for item in items {
        let cjsfzf = value_to_trimmed_string(item.get("cjsfzf"));
        if cjsfzf == "1" || cjsfzf == "是" {
            continue;
        }
        let course_name = value_to_trimmed_string(item.get("kcmc"));
        if course_name.is_empty() {
            continue;
        }

        let xnm = value_to_trimmed_string(item.get("xnm"));
        let xnmmc = value_to_trimmed_string(item.get("xnmmc"));
        let xqmmc = value_to_trimmed_string(item.get("xqmmc"));
        let kch = value_to_trimmed_string(item.get("kch"));
        let ksxzdm = value_to_trimmed_string(item.get("ksxzdm"));

        let id = format!("jwxt-score-{xnm}-{xqmmc}-{kch}-{ksxzdm}");
        let xn_label = if !xnmmc.is_empty() { &xnmmc } else { &xnm };
        let term_id = match (xn_label.is_empty(), xqmmc.is_empty()) {
            (false, false) => format!("{xn_label}-{xqmmc}"),
            (false, true) => xn_label.to_string(),
            (true, false) => xqmmc.clone(),
            (true, true) => String::new(),
        };

        let credit = value_to_f64(item.get("xf")).unwrap_or(0.0);
        let score_raw = ["cj", "bfzcj", "cj2"]
            .into_iter()
            .map(|k| value_to_trimmed_string(item.get(k)))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let score_num = value_to_f64(item.get("bfzcj"))
            .or_else(|| value_to_f64(item.get("cj")))
            .or_else(|| value_to_f64(item.get("cj2")));
        let gpa_point = value_to_f64(item.get("jd"));
        let course_type_raw = value_to_trimmed_string(item.get("kcxzmc"));
        let course_type = if course_type_raw.is_empty() {
            "课程".to_string()
        } else {
            course_type_raw
        };

        scores.push(Score {
            id,
            term_id,
            course_code: kch,
            course_name,
            credit,
            score_raw,
            score_num,
            gpa_point,
            course_type,
            is_new: false,
        });
    }
    Ok(scores)
}

/// Parse `/jwglxt/kbcx/xskbcx_cxXsgrkb.html?gnmkdm=N2151` full-semester personal timetable JSON.
/// Uses anonymized IDs that never include `xh` and preserves `default_start_date` when supplied.
pub fn parse_jwxt_timetable_json(
    val: &Value,
    default_start_date: Option<&str>,
) -> CoreResult<(Vec<Term>, Vec<Course>)> {
    let kb_list = val
        .get("kbList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "timetable".into(),
            detail: "xskbcx_cxXsgrkb 缺少 kbList 数组".into(),
        })?;

    let xsxx = val.get("xsxx");
    let xnm = xsxx
        .map(|x| {
            let v = value_to_trimmed_string(x.get("XNM"));
            if !v.is_empty() {
                v
            } else {
                value_to_trimmed_string(x.get("xnm"))
            }
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| infer_current_xnm_xqm().0);
    let xnmc = xsxx
        .map(|x| {
            let v = value_to_trimmed_string(x.get("XNMC"));
            if !v.is_empty() {
                v
            } else {
                value_to_trimmed_string(x.get("xnmc"))
            }
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| xnm.clone());
    let xqmmc = xsxx
        .map(|x| {
            let v = value_to_trimmed_string(x.get("XQMMC"));
            if !v.is_empty() {
                v
            } else {
                value_to_trimmed_string(x.get("xqmmc"))
            }
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1".to_string());
    let term_xqm = xsxx
        .map(|x| value_to_trimmed_string(x.get("XQM")))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| map_xq_to_xqm(&xqmmc).to_string());

    let term_id = format!("{xnm}-{xqmmc}");
    let label = format!("{xnmc} 学年第 {xqmmc} 学期");
    let start_date = sanitize_term_start_date(default_start_date, &xnm, &xqmmc);

    let mut max_week = 18u8;
    let mut courses = Vec::with_capacity(kb_list.len());
    let mut seen_ids = HashSet::with_capacity(kb_list.len());
    let mut color_idx = 0u8;

    for (idx, item) in kb_list.iter().enumerate() {
        let name = value_to_trimmed_string(item.get("kcmc"));
        if name.is_empty() {
            continue;
        }
        let xqj = value_to_trimmed_string(item.get("xqj"))
            .parse::<u8>()
            .ok()
            .filter(|d| (1..=7).contains(d));
        let Some(day_of_week) = xqj else {
            continue;
        };
        let jcs_raw = value_to_trimmed_string(item.get("jcs"));
        let Some((start_section, section_span)) = parse_zfsoft_jcs(&jcs_raw) else {
            continue;
        };

        let zcd = value_to_trimmed_string(item.get("zcd"));
        let weeks_bitmap = parse_zfsoft_zcd(&zcd);
        if weeks_bitmap != 0 {
            let highest = (32 - weeks_bitmap.leading_zeros()) as u8;
            if highest > max_week {
                max_week = highest.min(30);
            }
        }

        let teacher = value_to_trimmed_string(item.get("xm"));
        let location = value_to_trimmed_string(item.get("cdmc"));
        let kch = value_to_trimmed_string(item.get("kch"));
        let item_xnm = {
            let v = value_to_trimmed_string(item.get("xnm"));
            if !v.is_empty() { v } else { xnm.clone() }
        };
        let item_xqm = {
            let v = value_to_trimmed_string(item.get("xqm"));
            if !v.is_empty() { v } else { term_xqm.clone() }
        };

        let base_id =
            format!("jwxt-{item_xnm}-{item_xqm}-{kch}-d{day_of_week}-s{start_section}-{section_span}");
        let id = if seen_ids.insert(base_id.clone()) {
            base_id
        } else {
            let fallback = format!("{base_id}-{idx}");
            seen_ids.insert(fallback.clone());
            fallback
        };

        let note = ["kcxz", "zcd", "khfsmc"]
            .into_iter()
            .map(|k| value_to_trimmed_string(item.get(k)))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");

        courses.push(Course {
            id,
            term_id: term_id.clone(),
            name,
            teacher,
            location,
            day_of_week,
            start_section,
            section_span,
            weeks_bitmap,
            color_index: color_idx % 8,
            note,
        });
        color_idx = color_idx.wrapping_add(1);
    }

    let terms = vec![Term {
        term_id,
        label,
        start_date,
        total_weeks: max_week,
        is_current: true,
    }];
    Ok((terms, courses))
}

/// Parse optional ZFSoft bell schedule response from `POST /jwglxt/kbcx/xskbcx_cxRjc.html?gnmkdm=N2151`.
pub fn parse_zfsoft_bell_times(val: &Value) -> CoreResult<Vec<SectionTime>> {
    let list = match val {
        Value::Array(arr) => arr,
        Value::Object(map) => map
            .get("items")
            .and_then(|v| v.as_array())
            .ok_or_else(|| CoreError::ParseChanged {
                module: "bell_times".into(),
                detail: "xskbcx_cxRjc 响应不是数组且缺少 items 字段".into(),
            })?,
        _ => {
            return Err(CoreError::ParseChanged {
                module: "bell_times".into(),
                detail: "xskbcx_cxRjc 响应不是有效 JSON 数组".into(),
            });
        }
    };

    let format_hhmm = |raw: String| -> String {
        let t = raw.trim();
        let bytes = t.as_bytes();
        if bytes.len() >= 5 && bytes[2] == b':' {
            t[..5].to_string()
        } else {
            t.to_string()
        }
    };

    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let jcmc = value_to_trimmed_string(item.get("jcmc"));
        let section_digits: String = jcmc.chars().filter(|c| c.is_ascii_digit()).collect();
        let Ok(section) = section_digits.parse::<u8>() else {
            continue;
        };
        let start = format_hhmm(value_to_trimmed_string(item.get("qssj")));
        let end = format_hhmm(value_to_trimmed_string(item.get("jssj")));
        if section == 0 || start.is_empty() || end.is_empty() {
            continue;
        }
        out.push(SectionTime {
            section,
            start,
            end,
        });
    }
    out.sort_by_key(|s| s.section);
    Ok(out)
}

/// Parse ZFSoft `kssj` field (e.g. `"2027-01-04(09:00-11:00)"`) into `(exam_date, start_time, end_time)`.
/// Also tolerates surrounding whitespace, full-width parentheses, or space-separated times without parentheses.
pub fn parse_zfsoft_kssj(raw: &str) -> (String, String, String) {
    let s = raw.trim();
    if s.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let normalized = s.replace('（', "(").replace('）', ")");
    let (date_part, time_part) = if let Some((d, rest)) = normalized.split_once('(') {
        (d.trim(), rest.trim_end_matches(')').trim())
    } else if let Some((d, rest)) = normalized.split_once(char::is_whitespace) {
        (d.trim(), rest.trim())
    } else {
        (normalized.as_str(), "")
    };
    let (start_time, end_time) = if time_part.is_empty() {
        ("", "")
    } else if let Some((st, et)) = time_part.split_once('-') {
        (st.trim(), et.trim())
    } else if let Some((st, et)) = time_part.split_once('~') {
        (st.trim(), et.trim())
    } else {
        (time_part, "")
    };
    (
        date_part.to_string(),
        start_time.to_string(),
        end_time.to_string(),
    )
}

/// Parse `/jwglxt/kwgl/kscx_cxXsksxxIndex.html?doType=query&gnmkdm=N358105` JSON response.
/// Uses anonymized stable IDs that never include student ID (`xh`) or paper number (`sjbh`).
pub fn parse_jwxt_exams_json(val: &Value) -> CoreResult<Vec<Exam>> {
    let items = val
        .get("items")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::ParseChanged {
            module: "exams".into(),
            detail: "kscx_cxXsksxxIndex 缺少 items 数组".into(),
        })?;

    let mut exams = Vec::with_capacity(items.len());
    for item in items {
        let course_name = value_to_trimmed_string(item.get("kcmc"));
        if course_name.is_empty() {
            continue;
        }
        let kssj = value_to_trimmed_string(item.get("kssj"));
        let (exam_date, start_time, end_time) = parse_zfsoft_kssj(&kssj);

        let cdxqmc = value_to_trimmed_string(item.get("cdxqmc"));
        let cdmc = value_to_trimmed_string(item.get("cdmc"));
        let location = match (cdxqmc.is_empty(), cdmc.is_empty()) {
            (false, false) => format!("{cdxqmc} {cdmc}"),
            (false, true) => cdxqmc,
            (true, false) => cdmc,
            (true, true) => value_to_trimmed_string(item.get("jxdd")),
        };

        let seat_no = value_to_trimmed_string(item.get("zwh"));
        let xnm = value_to_trimmed_string(item.get("xnm"));
        let xqmmc = value_to_trimmed_string(item.get("xqmmc"));
        let kch = value_to_trimmed_string(item.get("kch"));

        let term_id = match (xnm.is_empty(), xqmmc.is_empty()) {
            (false, false) => format!("{xnm}-{xqmmc}"),
            (false, true) => xnm.clone(),
            (true, false) => xqmmc.clone(),
            (true, true) => String::new(),
        };

        let note = ["ksmc", "ksfs", "khfs"]
            .into_iter()
            .map(|k| value_to_trimmed_string(item.get(k)))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");

        let id = format!("jwxt-exam-{xnm}-{xqmmc}-{kch}-{exam_date}-{start_time}");
        exams.push(Exam {
            id,
            term_id,
            course_name,
            exam_date,
            start_time,
            end_time,
            location,
            seat_no,
            note,
        });
    }
    Ok(exams)
}
