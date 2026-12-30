pub mod auth;
pub mod db;
pub mod error;
pub mod gpa;
pub mod models;
pub mod platform_key;
pub mod providers;
pub mod schedule;
pub mod sync;

pub use db::Database;
pub use error::{ApiError, CoreError, CoreResult};
pub use models::*;
pub use sync::AppService;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::collections::HashSet;

    use crate::auth::{
        compute_portal_csrf, is_verified_post_login_url, parse_cas_login_html, rsa_encrypt_shapiro,
        validate_auth_url, validate_campus_url,
    };
    use crate::gpa::{calculate_gpa, score_to_point};
    use crate::providers::ylu_web::{
        map_term_id_to_xnm_xqm, parse_jwxt_exams_json, parse_jwxt_scores_json,
        parse_jwxt_timetable_json, parse_portal_apps_json, parse_portal_boda_news_json,
        parse_portal_schedule_json, parse_portal_todos_json, parse_zfsoft_bell_times,
        parse_zfsoft_jcs, parse_zfsoft_kssj, parse_zfsoft_zcd,
    };
    use crate::schedule::{
        bitmap_from_range, current_week_for_term, export_exams_to_ics, find_conflicts,
        format_weeks_bitmap, is_active_in_week,
    };

    #[test]
    fn test_rsa_encrypt_matches_live_cas_js() {
        let mod_hex = "00c724d1e5b808979a380701c7f0694054ba3301e445567f2c2fcdb925b178079864c50db8e8cc4c2166cb709d5499e964357df3a44e75b9b894cd0dff3c323bb109bb525cdde27ac05a71d156696874d1f53d20ed521620e63d077264ca9463f892ae37b261b0396f8bfcfe0f6f26c097762e0c0bee7822aa538bf4c9ab068443";
        let expected = "951be10fc74eff827227f5185351e0032ea128db6a57c6670084f6773a45ea417df1af33f3562c668ea292e62e868d4c5fa2f904299a9a644b650daa7b45dfc5a1dc8a6f95bec3e8bce52d86066f3cbd49836744957a823d010f9b80a4b9643502dafdfa7c274f47f2112d6438915a94f423c9c6e42e67886b425116e0717929";
        let got = rsa_encrypt_shapiro("Test@123!", "010001", mod_hex).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn test_strict_url_and_post_login_validation() {
        let hosts = EndpointConfig::default().allowed_hosts;
        assert!(validate_campus_url("https://cas.yulinu.edu.cn/lyuapServer/login", &hosts).is_ok());
        assert!(validate_campus_url("http://newportal.yulinu.edu.cn:4106/", &hosts).is_ok());
        assert!(validate_campus_url("http://jwc.yulinu.edu.cn/", &hosts).is_err()); // must be https
        assert!(validate_campus_url("https://evil.com/?next=cas.yulinu.edu.cn", &hosts).is_err());
        assert!(validate_campus_url("javascript:alert(1)", &hosts).is_err());
        assert!(validate_campus_url("https://user@cas.yulinu.edu.cn/", &hosts).is_err());

        assert!(!is_verified_post_login_url(
            "https://cas.yulinu.edu.cn/lyuapServer/login",
            &hosts
        ));
        assert!(!is_verified_post_login_url(
            "https://evil.com/?redirect=newportal.yulinu.edu.cn",
            &hosts
        ));
        assert!(is_verified_post_login_url(
            "http://newportal.yulinu.edu.cn:4106/index",
            &hosts
        ));
    }

    #[test]
    fn test_full_cookie_attributes_and_path_isolation() {
        let db = Database::open_in_memory().unwrap();
        db.upsert_cookie_record(&PersistedCookie {
            domain: "cas.yulinu.edu.cn".into(),
            path: "/lyuapServer".into(),
            name: "JSESSIONID".into(),
            value: "cas-sess".into(),
            secure: true,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: None,
        })
        .unwrap();
        db.upsert_cookie_record(&PersistedCookie {
            domain: "cas.yulinu.edu.cn".into(),
            path: "/other".into(),
            name: "JSESSIONID".into(),
            value: "other-sess".into(),
            secure: false,
            http_only: false,
            host_only: true,
            same_site: "unspecified".into(),
            expires_at: None,
        })
        .unwrap();
        assert_eq!(db.cookie_count().unwrap(), 2);
        // Subdomain must NOT match host_only cookie
        assert!(db.cookies_for_host("sub.cas.yulinu.edu.cn").unwrap().is_empty());
        assert_eq!(db.cookies_for_host("cas.yulinu.edu.cn").unwrap().len(), 2);
    }

    #[test]
    fn test_v1_to_v2_migration_removes_local_key_seed() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("legacy.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(include_str!("../migrations/001_init.sql"))
                .unwrap();
            conn.execute(
                "INSERT INTO meta (key, value, updated_at) VALUES ('local_key_seed', 'secret', 1)",
                [],
            )
            .unwrap();
        }
        let db = Database::open(&db_path, [7u8; 32], "test", false).unwrap();
        assert!(db.get_meta("local_key_seed").unwrap().is_none());
        let ver: i32 = rusqlite::Connection::open(&db_path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, db::SCHEMA_VERSION);
    }

    #[test]
    fn test_scores_is_new_preserved_across_repeated_sync() {
        let db = Database::open_in_memory().unwrap();
        let s1 = Score {
            id: "s1".into(),
            term_id: "t1".into(),
            course_code: "C1".into(),
            course_name: "高数".into(),
            credit: 4.0,
            score_raw: "90".into(),
            score_num: Some(90.0),
            gpa_point: None,
            course_type: "必修".into(),
            is_new: false,
        };
        let s2 = Score {
            id: "s2".into(),
            course_name: "Rust".into(),
            ..s1.clone()
        };
        db.apply_full_sync_tx(&[], &[], Some(std::slice::from_ref(&s1)), Some(&[]), &[], &[], &[], &[], 100)
            .unwrap();
        let new_cnt = db
            .apply_full_sync_tx(
                &[],
                &[],
                Some(&[s1.clone(), s2.clone()]),
                Some(&[]),
                &[],
                &[],
                &[],
                &[],
                200,
            )
            .unwrap();
        assert_eq!(new_cnt, 1);

        // Sync again without user marking seen: `s2` MUST stay `is_new = true`!
        db.apply_full_sync_tx(
            &[],
            &[],
            Some(&[s1.clone(), s2.clone()]),
            Some(&[]),
            &[],
            &[],
            &[],
            &[],
            300,
        )
        .unwrap();
        let rows = db.list_scores(None).unwrap();
        assert!(rows.iter().find(|r| r.id == "s2").unwrap().is_new);

        db.mark_scores_seen().unwrap();
        let after = db.list_scores(None).unwrap();
        assert!(after.iter().all(|r| !r.is_new));
    }

    #[cfg(windows)]
    #[test]
    fn test_windows_dpapi_key_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let key_file = tmp.path().join("master.key.dpapi");
        let (k1, reset1) = platform_key::load_or_create_dpapi_key(&key_file).unwrap();
        assert!(!reset1);
        let (k2, reset2) = platform_key::load_or_create_dpapi_key(&key_file).unwrap();
        assert!(!reset2);
        assert_eq!(k1, k2);
    }

    #[test]
    fn test_week_bitmap_and_conflicts() {
        let odd = bitmap_from_range(1, 15, 2);
        assert!(is_active_in_week(odd, 1));
        assert!(!is_active_in_week(odd, 2));
        assert_eq!(format_weeks_bitmap(odd), "1-15周(单)");

        let term = Term {
            term_id: "t1".into(),
            label: "T1".into(),
            start_date: "2026-09-07".into(),
            total_weeks: 18,
            is_current: true,
        };
        assert_eq!(
            current_week_for_term(&term, NaiveDate::from_ymd_opt(2026, 9, 14).unwrap()),
            2
        );

        let courses = vec![
            Course {
                id: "a".into(),
                term_id: "t1".into(),
                name: "A".into(),
                teacher: "".into(),
                location: "".into(),
                day_of_week: 1,
                start_section: 1,
                section_span: 2,
                weeks_bitmap: bitmap_from_range(1, 10, 1),
                color_index: 0,
                note: "".into(),
            },
            Course {
                id: "b".into(),
                term_id: "t1".into(),
                name: "B".into(),
                teacher: "".into(),
                location: "".into(),
                day_of_week: 1,
                start_section: 2,
                section_span: 2,
                weeks_bitmap: bitmap_from_range(1, 10, 1),
                color_index: 1,
                note: "".into(),
            },
        ];
        assert_eq!(find_conflicts(&courses, 3), vec![("a".into(), "b".into())]);
    }

    #[test]
    fn test_gpa_scales_and_exclusion() {
        assert_eq!(score_to_point(92.0, GpaScale::Standard4), 4.0);
        assert_eq!(score_to_point(55.0, GpaScale::Standard4), 0.0);
        assert_eq!(score_to_point(90.0, GpaScale::Scale5), 4.0);

        let scores = vec![
            Score {
                id: "1".into(),
                term_id: "t".into(),
                course_code: "C1".into(),
                course_name: "高数".into(),
                credit: 4.0,
                score_raw: "90".into(),
                score_num: Some(90.0),
                gpa_point: None,
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "2".into(),
                term_id: "t".into(),
                course_code: "C2".into(),
                course_name: "选修".into(),
                credit: 2.0,
                score_raw: "70".into(),
                score_num: Some(70.0),
                gpa_point: None,
                course_type: "选修".into(),
                is_new: false,
            },
        ];
        let all = calculate_gpa(&scores, GpaScale::Standard4, &HashSet::new());
        assert_eq!(all.total_credits, 6.0);
        assert!((all.gpa - 3.333).abs() < 0.01);
        let mut ex = HashSet::new();
        ex.insert("2".to_string());
        assert_eq!(calculate_gpa(&scores, GpaScale::Standard4, &ex).gpa, 4.0);
    }

    #[test]
    fn test_ics_export() {
        let ics = export_exams_to_ics(&[Exam {
            id: "ex1".into(),
            term_id: "t1".into(),
            course_name: "操作系统".into(),
            exam_date: "2027-01-04".into(),
            start_time: "09:00".into(),
            end_time: "11:00".into(),
            location: "逸夫楼 302".into(),
            seat_no: "23".into(),
            note: "闭卷".into(),
        }]);
        assert!(ics.contains("BEGIN:VCALENDAR"));
        assert!(ics.contains("DTSTART;TZID=Asia/Shanghai:20270104T090000"));
    }

    #[test]
    fn test_cas_html_parser_live_shape() {
        let html = r#"
            <form id="fm1" action="/lyuapServer/login;jsessionid=ABC">
              <input name="lt" value="LT-123" />
              <input name="execution" value="e1s1" />
              <input name="captcha" />
              <img src="captcha.jsp" />
            </form>
            <script>var key = new RSAKeyPair("010001", '', "deadbeef");</script>
        "#;
        let fields = parse_cas_login_html(html);
        assert_eq!(fields.lt.as_deref(), Some("LT-123"));
        assert_eq!(fields.execution.as_deref(), Some("e1s1"));
        assert_eq!(fields.rsa_exp_hex.as_deref(), Some("010001"));
        assert_eq!(fields.rsa_mod_hex.as_deref(), Some("deadbeef"));
        assert!(fields.has_captcha);
        assert_eq!(fields.captcha_src.as_deref(), Some("captcha.jsp"));
    }

    #[test]
    fn test_portal_csrf_and_json_parsers() {
        let csrf = compute_portal_csrf(1798553250444);
        assert_eq!(csrf.len(), 32);
        assert!(csrf.chars().all(|c| c.is_ascii_hexdigit()));

        let sched_json: serde_json::Value = serde_json::json!({
            "meta": { "success": true, "statusCode": 200, "message": "OK" },
            "data": {
                "xn": "2026", "xq": "1", "zs": "1", "xqj": "2",
                "weekcount": "18", "swskjc": "4", "xwskjc": "4", "wsskjc": "2",
                "resultsJsonArr": [
                    ["操作系统原理\n逸夫楼302\n张老师", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""],
                    ["", "", "", "", "", "", "", "", "", ""]
                ]
            }
        });
        let (terms, courses) = parse_portal_schedule_json(&sched_json).unwrap();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].term_id, "2026-1");
        assert_eq!(courses.len(), 1);
        assert_eq!(courses[0].name, "操作系统原理");

        let news_json: serde_json::Value = serde_json::json!({
            "meta": { "success": true },
            "data": r#"{"data":[{"title":"示例通知","date":"2026-12-29","url":"https://jwc.yulinu.edu.cn/1"}],"more_url":""}"#
        });
        let news = parse_portal_boda_news_json(&news_json).unwrap();
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].title, "示例通知");

        let todo_json: serde_json::Value = serde_json::json!({
            "meta": { "success": true },
            "data": { "data": r#"[{"title":"示例待办","dateTimes":"2027-01-05","url":"http://newportal.yulinu.edu.cn:4106/"}]"# }
        });
        let todos = parse_portal_todos_json(&todo_json).unwrap();
        assert_eq!(todos.len(), 1);

        let apps_json: serde_json::Value = serde_json::json!({
            "meta": { "success": true },
            "data": {
                "appList": [{
                    "appId": "a1", "appName": "教务系统", "appLink": "http://jwxt.yulinu.edu.cn/sso/lyiotlogin",
                    "typeName": { "zh_CN": "教学服务" }, "orderId": "1", "desc": "教务"
                }]
            }
        });
        let apps = parse_portal_apps_json(&apps_json).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].title, "教务系统");
    }

    #[tokio::test]
    async fn test_mock_swr_sync_and_concurrent_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [9u8; 32], "test", false).unwrap();
        let snap = tmp.path().join("widget_timetable.json");
        let svc = AppService::new(db, snap.clone());

        let svc2 = svc.clone();
        let (rep, tt) = tokio::join!(svc.sync_all(), async move { svc2.get_timetable(None) });
        let report = rep.unwrap();
        assert!(tt.is_ok());
        assert!(report.courses_count >= 10);
        assert!(report.widget_snapshot_updated);
        assert!(snap.exists());
    }

    #[test]
    fn test_circular_whitelist_injection_rejected() {
        use crate::auth::{sanitize_allowed_hosts, validate_auth_url};

        let db = Database::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let svc = AppService::new(db.clone(), tmp.path().join("widget.json"));

        // Attempt to inject attacker domain into allowed_hosts + cas_login_url
        let mut evil_cfg = EndpointConfig::default();
        evil_cfg.allowed_hosts.push("evil.com".into());
        evil_cfg.cas_login_url = "https://evil.com/login".into();
        assert!(matches!(
            svc.update_endpoint_config(evil_cfg),
            Err(CoreError::DisallowedUrl(_))
        ));

        // Direct sanitize_allowed_hosts rejection
        assert!(matches!(
            sanitize_allowed_hosts(&["cas.yulinu.edu.cn".into(), "attacker.example".into()]),
            Err(CoreError::DisallowedUrl(_))
        ));

        // Direct validate_campus_url rejects evil.com even if caller passes evil.com
        assert!(matches!(
            validate_campus_url("https://evil.com/", &["evil.com".into()]),
            Err(CoreError::DisallowedUrl(_))
        ));

        // Auth URL rejects non-auth campus host, cleartext http, and non-443 port
        assert!(validate_auth_url("https://cas.yulinu.edu.cn/lyuapServer/login").is_ok());
        assert!(validate_auth_url("https://jwc.yulinu.edu.cn/").is_err());
        assert!(validate_auth_url("http://cas.yulinu.edu.cn/lyuapServer/login").is_err());
        assert!(validate_auth_url("https://cas.yulinu.edu.cn:8443/lyuapServer/login").is_err());

        // WebVPN prefix validation
        let mut bad_vpn = EndpointConfig {
            webvpn_prefix: Some("http://webvpn.yulinu.edu.cn".into()),
            ..Default::default()
        };
        assert!(svc.update_endpoint_config(bad_vpn.clone()).is_err());
        bad_vpn.webvpn_prefix = Some("https://evil.com/vpn".into());
        assert!(svc.update_endpoint_config(bad_vpn.clone()).is_err());
        bad_vpn.webvpn_prefix = Some("https://user@webvpn.yulinu.edu.cn".into());
        assert!(svc.update_endpoint_config(bad_vpn).is_err());

        // Legacy poisoned DB entry is lossily sanitized on load
        let poisoned = serde_json::json!({
            "portalBase": "http://newportal.yulinu.edu.cn:4106",
            "campusBase": "http://59.75.98.24:8080",
            "casLoginUrl": "https://cas.yulinu.edu.cn/lyuapServer/login",
            "webvpnPrefix": null,
            "allowedHosts": ["cas.yulinu.edu.cn", "evil.com"]
        });
        db.set_meta("endpoint_config", &poisoned.to_string()).unwrap();
        let loaded = db.get_endpoint_config().unwrap();
        assert!(!loaded.allowed_hosts.iter().any(|h| h == "evil.com"));
        assert!(loaded.allowed_hosts.iter().any(|h| h == "cas.yulinu.edu.cn"));
    }

    #[test]
    fn test_redirect_hop_validation_blocks_external_host() {
        use crate::auth::validate_redirect_hop;
        let hosts = EndpointConfig::default().allowed_hosts;
        let base = url::Url::parse("https://cas.yulinu.edu.cn/lyuapServer/login").unwrap();

        assert!(matches!(
            validate_redirect_hop(&base, "https://evil.com/steal", &hosts),
            Err(CoreError::DisallowedUrl(_))
        ));
        assert!(matches!(
            validate_redirect_hop(&base, "javascript:alert(1)", &hosts),
            Err(CoreError::DisallowedUrl(_))
        ));
        assert!(matches!(
            validate_redirect_hop(&base, "https://user:pass@cas.yulinu.edu.cn/", &hosts),
            Err(CoreError::DisallowedUrl(_))
        ));
        assert!(validate_redirect_hop(&base, "/lyuapServer/login;jsessionid=123", &hosts).is_ok());
        assert!(
            validate_redirect_hop(&base, "http://newportal.yulinu.edu.cn:4106/shiro-cas", &hosts)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn test_cookie_expiration_preserved_across_restore_and_runtime_expiry() {
        use crate::auth::CasClient;
        let db = Database::open_in_memory().unwrap();
        let now = chrono::Utc::now().timestamp();

        // Expired cookie
        db.upsert_cookie_record(&PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "expired_sid".into(),
            value: "old".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: Some(now - 30),
        })
        .unwrap();
        // Short-lived cookie (1s remaining)
        db.upsert_cookie_record(&PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "short_sid".into(),
            value: "temp".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: Some(now + 1),
        })
        .unwrap();
        // Long-lived cookie (1h remaining)
        db.upsert_cookie_record(&PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "long_sid".into(),
            value: "keep".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: Some(now + 3600),
        })
        .unwrap();

        let cas = CasClient::new(db.clone(), EndpointConfig::default()).unwrap();
        let count_initial = cas.persist_cookies().unwrap();
        assert_eq!(count_initial, 2);
        let names: Vec<String> = db
            .list_cookies()
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert!(!names.contains(&"expired_sid".to_string()));
        assert!(names.contains(&"short_sid".to_string()));
        assert!(names.contains(&"long_sid".to_string()));

        // Wait past short_sid expiration to verify restored Max-Age enforces runtime expiry
        tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
        let count_after = cas.persist_cookies_async().await.unwrap();
        assert_eq!(count_after, 1);
        let names_after: Vec<String> = db
            .list_cookies()
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names_after, vec!["long_sid".to_string()]);
    }

    #[test]
    fn test_unsupported_modules_preserve_cached_exams_and_record_status() {
        let db = Database::open_in_memory().unwrap();
        let exam = Exam {
            id: "ex-keep".into(),
            term_id: "2026-1".into(),
            course_name: "编译原理".into(),
            exam_date: "2027-01-08".into(),
            start_time: "09:00".into(),
            end_time: "11:00".into(),
            location: "逸夫楼 101".into(),
            seat_no: "12".into(),
            note: "闭卷".into(),
        };
        let score = Score {
            id: "sc-keep".into(),
            term_id: "2026-1".into(),
            course_code: "CS401".into(),
            course_name: "编译原理".into(),
            credit: 3.0,
            score_raw: "91".into(),
            score_num: Some(91.0),
            gpa_point: Some(4.0),
            course_type: "必修".into(),
            is_new: false,
        };
        db.apply_full_sync_tx(
            &[],
            &[],
            Some(&[score]),
            Some(std::slice::from_ref(&exam)),
            &[],
            &[],
            &[],
            &[],
            100,
        )
        .unwrap();

        let reason = "尚未接入 jwxt.yulinu.edu.cn 教务接口";
        db.apply_full_sync_tx(
            &[],
            &[],
            None,
            None,
            &[],
            &[],
            &[],
            &[("scores", reason), ("exams", reason)],
            200,
        )
        .unwrap();

        assert_eq!(db.list_exams().unwrap(), vec![exam]);
        assert_eq!(db.list_scores(None).unwrap().len(), 1);

        let states = db.list_module_sync_states().unwrap();
        let scores_state = states.iter().find(|s| s.module == "scores").unwrap();
        let exams_state = states.iter().find(|s| s.module == "exams").unwrap();
        let tt_state = states.iter().find(|s| s.module == "timetable").unwrap();
        assert_eq!(scores_state.status, "unsupported");
        assert_eq!(scores_state.error_msg, reason);
        assert_eq!(exams_state.status, "unsupported");
        assert_eq!(exams_state.error_msg, reason);
        assert_eq!(tt_state.status, "ok");
    }

    #[test]
    fn test_week_schedule_bitmap_single_week_and_strict_parse_errors() {
        let sched_json = serde_json::json!({
            "meta": { "success": true },
            "data": {
                "xn": "2026", "xq": "1", "zs": "5", "xqj": "2", "weekcount": "18",
                "resultsJsonArr": [
                    ["操作系统原理\n逸夫楼302\n张老师", ""],
                    ["", ""]
                ]
            }
        });
        let (_, courses) = parse_portal_schedule_json(&sched_json).unwrap();
        assert_eq!(courses.len(), 1);
        assert_eq!(courses[0].id, "2026-1-w5-d1-s1");
        assert_eq!(courses[0].weeks_bitmap, 1u32 << 4);
        assert!(is_active_in_week(courses[0].weeks_bitmap, 5));
        assert!(!is_active_in_week(courses[0].weeks_bitmap, 4));
        assert!(!is_active_in_week(courses[0].weeks_bitmap, 6));
        assert!(courses[0].note.contains("单周接口"));

        // Missing resultsJsonArr
        let bad_sched_1 = serde_json::json!({
            "meta": { "success": true },
            "data": { "xn": "2026", "xq": "1", "zs": "5" }
        });
        assert!(matches!(
            parse_portal_schedule_json(&bad_sched_1),
            Err(CoreError::ParseChanged { module, .. }) if module == "timetable"
        ));
        // Non-array day entry
        let bad_sched_2 = serde_json::json!({
            "meta": { "success": true },
            "data": { "xn": "2026", "xq": "1", "zs": "5", "resultsJsonArr": ["not-an-array"] }
        });
        assert!(matches!(
            parse_portal_schedule_json(&bad_sched_2),
            Err(CoreError::ParseChanged { module, .. }) if module == "timetable"
        ));

        // bodaNews strict checks
        assert!(matches!(
            parse_portal_boda_news_json(&serde_json::json!({
                "meta": { "success": false }, "data": r#"{"data":[]}"#
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "notifications"
        ));
        assert!(matches!(
            parse_portal_boda_news_json(&serde_json::json!({
                "meta": { "success": true }, "data": r#"{"items":[]}"#
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "notifications"
        ));

        // todos strict checks
        assert!(parse_portal_todos_json(&serde_json::json!({
            "meta": { "success": true }, "data": { "data": null }
        }))
        .unwrap()
        .is_empty());
        assert!(parse_portal_todos_json(&serde_json::json!({
            "meta": { "success": true }, "data": { "data": "   " }
        }))
        .unwrap()
        .is_empty());
        assert!(matches!(
            parse_portal_todos_json(&serde_json::json!({
                "meta": { "success": false }, "data": { "data": "[]" }
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "todos"
        ));
        assert!(matches!(
            parse_portal_todos_json(&serde_json::json!({
                "meta": { "success": true }, "data": { "data": "{invalid" }
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "todos"
        ));
        assert!(matches!(
            parse_portal_todos_json(&serde_json::json!({
                "meta": { "success": true }, "data": { "data": "{}" }
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "todos"
        ));
        assert!(matches!(
            parse_portal_todos_json(&serde_json::json!({
                "meta": { "success": true }, "data": {}
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "todos"
        ));

        // apps strict check
        assert!(matches!(
            parse_portal_apps_json(&serde_json::json!({
                "meta": { "success": false }, "data": { "appList": [] }
            })),
            Err(CoreError::ParseChanged { module, .. }) if module == "light_apps"
        ));
    }

    #[tokio::test]
    async fn test_portal_auto_reauth_and_single_replay_on_mock_server() {
        use crate::auth::CasClient;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        #[derive(Clone, Copy)]
        enum Scenario {
            Redirect302ThenOk,
            HtmlLoginThenOk,
            Persistent401,
        }

        async fn run_scenario(scenario: Scenario) -> (CoreResult<serde_json::Value>, usize, usize, usize) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let api_hits = Arc::new(AtomicUsize::new(0));
            let auth_hits = Arc::new(AtomicUsize::new(0));
            let verify_hits = Arc::new(AtomicUsize::new(0));

            let api_h = api_hits.clone();
            let auth_h = auth_hits.clone();
            let verify_h = verify_hits.clone();

            let server = tokio::spawn(async move {
                for _ in 0..8 {
                    let Ok((mut sock, _)) = listener.accept().await else {
                        break;
                    };
                    let mut buf = [0u8; 4096];
                    let n = match sock.read(&mut buf).await {
                        Ok(n) if n > 0 => n,
                        _ => continue,
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");

                    let resp = if path.starts_with("/api/") {
                        let hit = api_h.fetch_add(1, Ordering::SeqCst);
                        match scenario {
                            Scenario::Redirect302ThenOk if hit == 0 => {
                                "HTTP/1.1 302 Found\r\nLocation: /lyuapServer/login\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                            }
                            Scenario::HtmlLoginThenOk if hit == 0 => {
                                let body = "<html><body><form id=\"fm1\">统一身份认证</form></body></html>";
                                format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(),
                                    body
                                )
                            }
                            Scenario::Persistent401 => {
                                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                            }
                            _ => {
                                let body = r#"{"meta":{"success":true,"statusCode":200},"data":"ok"}"#;
                                format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(),
                                    body
                                )
                            }
                        }
                    } else if path.starts_with("/auth") {
                        auth_h.fetch_add(1, Ordering::SeqCst);
                        "HTTP/1.1 200 OK\r\nSet-Cookie: sid=fresh; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    } else if path.starts_with("/tryLoginUserInfo") {
                        verify_h.fetch_add(1, Ordering::SeqCst);
                        let body = r#"{"meta":{"success":true},"data":{"userId":"u1","userName":"Tester","orgId":"org1"}}"#;
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            });

            let db = Database::open_in_memory().unwrap();
            let endpoints = EndpointConfig {
                portal_base: format!("http://127.0.0.1:{}", addr.port()),
                campus_base: format!("http://127.0.0.1:{}", addr.port()),
                cas_login_url: format!("http://127.0.0.1:{}/lyuapServer/login", addr.port()),
                webvpn_prefix: None,
                allowed_hosts: vec!["127.0.0.1".into()],
            };
            let cas = CasClient::new(db, endpoints).unwrap();
            let res = cas.portal_get_json("/api/test").await;
            server.abort();
            (
                res,
                api_hits.load(Ordering::SeqCst),
                auth_hits.load(Ordering::SeqCst),
                verify_hits.load(Ordering::SeqCst),
            )
        }

        // (a) 302 redirect to login triggers reauth and replays once to 200 JSON
        let (res_a, api_a, auth_a, ver_a) = run_scenario(Scenario::Redirect302ThenOk).await;
        assert_eq!(res_a.unwrap()["data"], "ok");
        assert_eq!(api_a, 2);
        assert_eq!(auth_a, 1);
        assert_eq!(ver_a, 1);

        // (b) 200 login HTML triggers reauth and replays once to 200 JSON
        let (res_b, api_b, auth_b, ver_b) = run_scenario(Scenario::HtmlLoginThenOk).await;
        assert_eq!(res_b.unwrap()["data"], "ok");
        assert_eq!(api_b, 2);
        assert_eq!(auth_b, 1);
        assert_eq!(ver_b, 1);

        // (c) persistent 401 returns AuthExpired without infinite looping
        let (res_c, api_c, auth_c, ver_c) = run_scenario(Scenario::Persistent401).await;
        assert!(matches!(res_c, Err(CoreError::AuthExpired)));
        assert_eq!(api_c, 2);
        assert_eq!(auth_c, 1);
        assert_eq!(ver_c, 1);
    }

    #[test]
    fn test_jwxt_exams_parser_and_strict_schema() {
        assert_eq!(
            parse_zfsoft_kssj("2027-01-04(09:00-11:00)"),
            ("2027-01-04".into(), "09:00".into(), "11:00".into())
        );
        assert_eq!(
            parse_zfsoft_kssj("2027-01-05 (14:30 - 16:30)"),
            ("2027-01-05".into(), "14:30".into(), "16:30".into())
        );
        assert_eq!(
            parse_zfsoft_kssj("2027-01-06 08:00-10:00"),
            ("2027-01-06".into(), "08:00".into(), "10:00".into())
        );
        assert_eq!(
            parse_zfsoft_kssj("2027-01-07（19:00-21:00）"),
            ("2027-01-07".into(), "19:00".into(), "21:00".into())
        );
        assert_eq!(
            parse_zfsoft_kssj(""),
            (String::new(), String::new(), String::new())
        );

        let fake_xh = "2099000001";
        let fake_sjbh = "SJ-SECRET-999";
        let payload = serde_json::json!({
            "items": [
                {
                    "kcmc": "软件工程",
                    "kssj": "2027-01-10(09:00-11:00)",
                    "cdxqmc": "榆林校区",
                    "cdmc": "逸夫楼302",
                    "jxdd": "备用教室",
                    "zwh": "18",
                    "xnm": "2026",
                    "xqmmc": "1",
                    "ksfs": "闭卷",
                    "khfs": "考试",
                    "ksmc": "期末考试",
                    "kch": "CS301",
                    "xh": fake_xh,
                    "sjbh": fake_sjbh
                },
                {
                    "kcmc": "计算机网络",
                    "kssj": "2027-01-12 14:00-16:00",
                    "cdxqmc": "",
                    "cdmc": "",
                    "jxdd": "教学楼B201",
                    "zwh": 7,
                    "xnm": "2026",
                    "xqmmc": "1",
                    "ksfs": "开卷",
                    "khfs": "",
                    "ksmc": "期末考试",
                    "kch": "CS302"
                }
            ],
            "totalCount": 2,
            "totalPage": 1
        });

        let exams = parse_jwxt_exams_json(&payload).unwrap();
        assert_eq!(exams.len(), 2);

        let e1 = &exams[0];
        assert_eq!(e1.id, "jwxt-exam-2026-1-CS301-2027-01-10-09:00");
        assert_eq!(e1.term_id, "2026-1");
        assert_eq!(e1.course_name, "软件工程");
        assert_eq!(e1.exam_date, "2027-01-10");
        assert_eq!(e1.start_time, "09:00");
        assert_eq!(e1.end_time, "11:00");
        assert_eq!(e1.location, "榆林校区 逸夫楼302");
        assert_eq!(e1.seat_no, "18");
        assert_eq!(e1.note, "期末考试 · 闭卷 · 考试");

        let e2 = &exams[1];
        assert_eq!(e2.id, "jwxt-exam-2026-1-CS302-2027-01-12-14:00");
        assert_eq!(e2.location, "教学楼B201");
        assert_eq!(e2.seat_no, "7");
        assert_eq!(e2.note, "期末考试 · 开卷");

        let serialized = serde_json::to_string(&exams).unwrap();
        assert!(!serialized.contains(fake_xh));
        assert!(!serialized.contains(fake_sjbh));

        // Strict schema: missing or non-array `items` must return ParseChanged { module: "exams" }
        assert!(matches!(
            parse_jwxt_exams_json(&serde_json::json!({ "totalCount": 0 })),
            Err(CoreError::ParseChanged { module, .. }) if module == "exams"
        ));
        assert!(matches!(
            parse_jwxt_exams_json(&serde_json::json!({ "items": "not-an-array" })),
            Err(CoreError::ParseChanged { module, .. }) if module == "exams"
        ));
    }

    #[test]
    fn test_jwxt_scores_parser_and_strict_schema() {
        let fake_xh = "2099000002";
        let fake_xh_id = "XHID-SECRET-888";
        let fake_key = "KEY-SECRET-777";
        let payload = serde_json::json!({
            "items": [
                {
                    "xnm": "2026",
                    "xnmmc": "2026-2027",
                    "xqmmc": "1",
                    "kch": "CS101",
                    "kcmc": "数据结构",
                    "ksxzdm": "01",
                    "xf": "4.0",
                    "cj": "92",
                    "bfzcj": "92",
                    "jd": "4.0",
                    "kcxzmc": "专业必修",
                    "cjsfzf": "0",
                    "xh": fake_xh,
                    "xh_id": fake_xh_id,
                    "key": fake_key
                },
                {
                    "xnm": "2026",
                    "xnmmc": "2026-2027",
                    "xqmmc": "1",
                    "kch": "PE102",
                    "kcmc": "大学体育",
                    "ksxzdm": "01",
                    "xf": 1.0,
                    "cj": "良好",
                    "bfzcj": "",
                    "jd": 3.5,
                    "kcxzmc": "",
                    "cjsfzf": "0"
                },
                {
                    "xnm": "2026",
                    "xnmmc": "2026-2027",
                    "xqmmc": "1",
                    "kch": "BAD1",
                    "kcmc": "作废课程1",
                    "ksxzdm": "01",
                    "xf": "2.0",
                    "cj": "50",
                    "cjsfzf": "1"
                },
                {
                    "xnm": "2026",
                    "xnmmc": "2026-2027",
                    "xqmmc": "1",
                    "kch": "BAD2",
                    "kcmc": "作废课程2",
                    "ksxzdm": "01",
                    "xf": "2.0",
                    "cj": "55",
                    "cjsfzf": "是"
                }
            ]
        });

        let scores = parse_jwxt_scores_json(&payload).unwrap();
        assert_eq!(scores.len(), 2);

        let s1 = &scores[0];
        assert_eq!(s1.id, "jwxt-score-2026-1-CS101-01");
        assert_eq!(s1.term_id, "2026-2027-1");
        assert_eq!(s1.course_code, "CS101");
        assert_eq!(s1.course_name, "数据结构");
        assert_eq!(s1.credit, 4.0);
        assert_eq!(s1.score_raw, "92");
        assert_eq!(s1.score_num, Some(92.0));
        assert_eq!(s1.gpa_point, Some(4.0));
        assert_eq!(s1.course_type, "专业必修");

        let s2 = &scores[1];
        assert_eq!(s2.id, "jwxt-score-2026-1-PE102-01");
        assert_eq!(s2.credit, 1.0);
        assert_eq!(s2.score_raw, "良好");
        assert_eq!(s2.score_num, None);
        assert_eq!(s2.gpa_point, Some(3.5));
        assert_eq!(s2.course_type, "课程");

        let serialized = serde_json::to_string(&scores).unwrap();
        assert!(!serialized.contains(fake_xh));
        assert!(!serialized.contains(fake_xh_id));
        assert!(!serialized.contains(fake_key));

        assert!(matches!(
            parse_jwxt_scores_json(&serde_json::json!({ "totalCount": 0 })),
            Err(CoreError::ParseChanged { module, .. }) if module == "scores"
        ));
        assert!(matches!(
            parse_jwxt_scores_json(&serde_json::json!({ "items": {} })),
            Err(CoreError::ParseChanged { module, .. }) if module == "scores"
        ));
    }

    #[test]
    fn test_zfsoft_zcd_and_full_semester_timetable_parser() {
        assert_eq!(parse_zfsoft_zcd("4-18周"), bitmap_from_range(4, 18, 1));
        assert_eq!(parse_zfsoft_zcd("第4周"), 1u32 << 3);
        assert_eq!(parse_zfsoft_zcd("5-17周(单)"), bitmap_from_range(5, 17, 2));
        assert_eq!(parse_zfsoft_zcd("10-16周(双)"), bitmap_from_range(10, 16, 2));
        let complex = parse_zfsoft_zcd("7-8周,10-12周(双),13-14周,16周");
        let expected_weeks: Vec<u8> = vec![7, 8, 10, 12, 13, 14, 16];
        for w in 1..=20 {
            assert_eq!(
                is_active_in_week(complex, w),
                expected_weeks.contains(&w),
                "week {w} mismatch"
            );
        }

        assert_eq!(parse_zfsoft_jcs("1-2"), Some((1, 2)));
        assert_eq!(parse_zfsoft_jcs("3-4节"), Some((3, 2)));
        assert_eq!(parse_zfsoft_jcs("5"), Some((5, 1)));
        assert_eq!(parse_zfsoft_jcs(""), None);

        let fake_xh = "2099000003";
        let payload = serde_json::json!({
            "xsxx": {
                "XNM": "2026",
                "XNMC": "2026-2027",
                "XQMMC": "1",
                "XQM": "3",
                "XH": fake_xh
            },
            "kbList": [
                {
                    "kch": "CS201",
                    "kcmc": "操作系统",
                    "xm": "王老师",
                    "cdmc": "逸夫楼302",
                    "xqj": "2",
                    "jcs": "1-2",
                    "zcd": "5-17周(单)",
                    "kcxz": "必修",
                    "khfsmc": "考试",
                    "xh": fake_xh
                },
                {
                    "kch": "CS201",
                    "kcmc": "操作系统",
                    "xm": "王老师",
                    "cdmc": "逸夫楼302",
                    "xqj": "2",
                    "jcs": "1-2",
                    "zcd": "10-16周(双)",
                    "kcxz": "必修",
                    "khfsmc": "考试"
                },
                {
                    "kch": "MA102",
                    "kcmc": "线性代数",
                    "xm": "李老师",
                    "cdmc": "教学楼A101",
                    "xqj": "4",
                    "jcs": "3-4节",
                    "zcd": "7-8周,10-12周(双),13-14周,16周",
                    "kcxz": "公共基础",
                    "khfsmc": "考查"
                }
            ]
        });

        let (terms, courses) = parse_jwxt_timetable_json(&payload, Some("2026-09-07")).unwrap();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].term_id, "2026-1");
        assert_eq!(terms[0].label, "2026-2027 学年第 1 学期");
        assert_eq!(terms[0].start_date, "2026-09-07");
        assert!(terms[0].is_current);

        assert_eq!(courses.len(), 3);
        assert_eq!(courses[0].id, "jwxt-2026-3-CS201-d2-s1-2");
        assert_eq!(courses[1].id, "jwxt-2026-3-CS201-d2-s1-2-1");
        assert_eq!(courses[0].day_of_week, 2);
        assert_eq!(courses[0].start_section, 1);
        assert_eq!(courses[0].section_span, 2);
        assert_eq!(courses[0].weeks_bitmap, bitmap_from_range(5, 17, 2));
        assert_eq!(courses[0].note, "必修 · 5-17周(单) · 考试");
        assert_eq!(courses[2].weeks_bitmap, complex);
        assert_eq!(courses[2].start_section, 3);
        assert_eq!(courses[2].section_span, 2);

        let serialized = serde_json::to_string(&courses).unwrap();
        assert!(!serialized.contains(fake_xh));

        let bell_times = parse_zfsoft_bell_times(&serde_json::json!([
            { "jcmc": "2", "qssj": "08:55:00", "jssj": "09:40:00" },
            { "jcmc": "第1节", "qssj": "08:00", "jssj": "08:45" }
        ]))
        .unwrap();
        assert_eq!(bell_times.len(), 2);
        assert_eq!(bell_times[0].section, 1);
        assert_eq!(bell_times[0].start, "08:00");
        assert_eq!(bell_times[1].section, 2);
        assert_eq!(bell_times[1].start, "08:55");

        assert!(matches!(
            parse_jwxt_timetable_json(&serde_json::json!({ "xsxx": {} }), None),
            Err(CoreError::ParseChanged { module, .. }) if module == "timetable"
        ));
        assert!(matches!(
            parse_jwxt_timetable_json(&serde_json::json!({ "kbList": "bad" }), None),
            Err(CoreError::ParseChanged { module, .. }) if module == "timetable"
        ));
    }

    #[tokio::test]
    async fn test_zfsoft_http_901_triggers_reauth_and_replay() {
        use crate::auth::CasClient;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn run_901(persistent: bool) -> (CoreResult<serde_json::Value>, usize, usize) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let api_hits = Arc::new(AtomicUsize::new(0));
            let sso_hits = Arc::new(AtomicUsize::new(0));

            let api_h = api_hits.clone();
            let sso_h = sso_hits.clone();
            let server = tokio::spawn(async move {
                for _ in 0..8 {
                    let Ok((mut sock, _)) = listener.accept().await else {
                        break;
                    };
                    let mut buf = [0u8; 4096];
                    let n = match sock.read(&mut buf).await {
                        Ok(n) if n > 0 => n,
                        _ => continue,
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");

                    let resp = if path.starts_with("/jwglxt/") {
                        let hit = api_h.fetch_add(1, Ordering::SeqCst);
                        if persistent || hit == 0 {
                            "HTTP/1.1 901 Session Timeout\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            let body = r#"{"items":[]}"#;
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            )
                        }
                    } else if path.contains("sso/lyiotlogin") {
                        sso_h.fetch_add(1, Ordering::SeqCst);
                        "HTTP/1.1 200 OK\r\nSet-Cookie: JSESSIONID=fresh; Path=/jwglxt\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            });

            let db = Database::open_in_memory().unwrap();
            let base = format!("http://127.0.0.1:{}", addr.port());
            let endpoints = EndpointConfig {
                portal_base: base.clone(),
                campus_base: base.clone(),
                cas_login_url: format!("{base}/lyuapServer/login"),
                webvpn_prefix: Some(base.clone()),
                allowed_hosts: vec!["127.0.0.1".into()],
            };
            let cas = CasClient::new(db, endpoints).unwrap();
            let target = format!("{base}/jwglxt/cjcx/cjcx_cxXsgrcj.html?doType=query&gnmkdm=N305005");
            let res = cas
                .jwxt_post_form_json(&target, &[("xnm", String::new())])
                .await;
            server.abort();
            (
                res,
                api_hits.load(Ordering::SeqCst),
                sso_hits.load(Ordering::SeqCst),
            )
        }

        // First 901 triggers SSO reauth and replays once to 200 JSON
        let (ok_res, ok_api, ok_sso) = run_901(false).await;
        assert!(ok_res.is_ok());
        assert_eq!(ok_api, 2);
        assert_eq!(ok_sso, 1);

        // Persistent 901 returns AuthExpired without infinite looping
        let (err_res, err_api, err_sso) = run_901(true).await;
        assert!(matches!(err_res, Err(CoreError::AuthExpired)));
        assert_eq!(err_api, 2);
        assert_eq!(err_sso, 1);
    }

    #[test]
    fn test_map_term_id_handles_two_and_three_segments() {
        assert_eq!(
            map_term_id_to_xnm_xqm("2026-1"),
            Some(("2026".into(), "3".into()))
        );
        assert_eq!(
            map_term_id_to_xnm_xqm("2026-2027-1"),
            Some(("2026".into(), "3".into()))
        );
        assert_eq!(
            map_term_id_to_xnm_xqm("2025-2026-2"),
            Some(("2025".into(), "12".into()))
        );
        assert_eq!(
            map_term_id_to_xnm_xqm("2026-3"),
            Some(("2026".into(), "16".into()))
        );
        assert_eq!(map_term_id_to_xnm_xqm("bad"), None);
    }

    #[test]
    fn test_partial_sync_error_preserves_cache_and_records_module_status() {
        let db = Database::open_in_memory().unwrap();
        let score = Score {
            id: "s-keep".into(),
            term_id: "2026-2027-1".into(),
            course_code: "CS101".into(),
            course_name: "数据结构".into(),
            credit: 4.0,
            score_raw: "95".into(),
            score_num: Some(95.0),
            gpa_point: Some(4.0),
            course_type: "必修".into(),
            is_new: false,
        };
        let notice = NotificationItem {
            id: "n-old".into(),
            source: "门户".into(),
            category: "公告".into(),
            title: "旧通知".into(),
            summary: String::new(),
            url: "http://newportal.yulinu.edu.cn:4106/".into(),
            published_at: "2026-12-01".into(),
            is_read: false,
        };

        db.apply_partial_sync_tx(
            None,
            Some(std::slice::from_ref(&score)),
            None,
            Some(&[notice]),
            None,
            None,
            &[("scores", "ok", ""), ("notifications", "ok", "")],
            Some("ylu_web"),
            100,
        )
        .unwrap();

        let new_notice = NotificationItem {
            id: "n-new".into(),
            source: "门户".into(),
            category: "公告".into(),
            title: "新通知".into(),
            summary: String::new(),
            url: "http://newportal.yulinu.edu.cn:4106/".into(),
            published_at: "2026-12-29".into(),
            is_read: false,
        };
        let auth_msg = "会话已过期，请在设置中重新点击网页认证或 CAS 登录";
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            Some(&[new_notice]),
            None,
            None,
            &[("scores", "error", auth_msg), ("notifications", "ok", "")],
            Some("ylu_web"),
            200,
        )
        .unwrap();

        // Cached score must be preserved while new notification is saved
        assert_eq!(db.list_scores(None).unwrap(), vec![score]);
        assert_eq!(db.list_notifications().unwrap().len(), 2);

        let states = db.list_module_sync_states().unwrap();
        let sc = states.iter().find(|s| s.module == "scores").unwrap();
        let nt = states.iter().find(|s| s.module == "notifications").unwrap();
        assert_eq!(sc.status, "error");
        assert_eq!(sc.error_msg, auth_msg);
        assert_eq!(nt.status, "ok");
        assert_eq!(db.get_meta("cache_mode").unwrap().as_deref(), Some("ylu_web"));
    }

    #[tokio::test]
    async fn test_portal_302_without_location_triggers_reauth_and_replay() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let api_hits = Arc::new(AtomicUsize::new(0));
        let auth_hits = Arc::new(AtomicUsize::new(0));
        let api_hits_srv = api_hits.clone();
        let auth_hits_srv = auth_hits.clone();

        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let api_hits = api_hits_srv.clone();
                let auth_hits = auth_hits_srv.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                    let resp = if path.starts_with("/api/test") {
                        let hit = api_hits.fetch_add(1, Ordering::SeqCst);
                        if hit == 0 {
                            // Exact Yulin University gateway behavior: 302 with NO Location header.
                            "HTTP/1.1 302 Found\r\nContent-Type: application/json;charset=utf-8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            let body = r#"{"meta":{"success":true},"data":"ok"}"#;
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        }
                    } else if path.starts_with("/auth") {
                        auth_hits.fetch_add(1, Ordering::SeqCst);
                        "HTTP/1.1 200 OK\r\nSet-Cookie: sid=renewed; Path=/; HttpOnly\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string()
                    } else if path.starts_with("/tryLoginUserInfo") {
                        let body = r#"{"meta":{"success":true},"data":{"userId":"u1","userName":"Test","orgId":"o1"}}"#;
                        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let db = Database::open_in_memory().unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: None,
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = crate::auth::CasClient::new(db, cfg).unwrap();
        let json = cas.portal_get_json("/api/test").await.unwrap();
        assert_eq!(json.pointer("/data").and_then(|v| v.as_str()), Some("ok"));
        assert_eq!(api_hits.load(Ordering::SeqCst), 2);
        assert_eq!(auth_hits.load(Ordering::SeqCst), 1);

        server.abort();
    }

    #[test]
    fn test_validate_auth_url_rejects_http_campus_urls() {
        assert!(validate_auth_url("https://cas.yulinu.edu.cn/lyuapServer/login").is_ok());
        assert!(validate_auth_url("http://newportal.yulinu.edu.cn:4106/auth").is_err());
        assert!(validate_auth_url("http://jwxt.yulinu.edu.cn/sso/lyiotlogin").is_err());
        assert!(validate_auth_url("https://evil.example.com/login").is_err());
    }

    #[tokio::test]
    async fn test_login_cas_rejects_excessive_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());
        let base_srv = base.clone();

        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let loc = format!("{base_srv}/hop");
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let db = Database::open_in_memory().unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: None,
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = crate::auth::CasClient::new(db, cfg).unwrap();
        let challenge = CasChallenge {
            login_url: format!("{base}/login"),
            execution: None,
            lt: None,
            action_url: format!("{base}/login"),
            rsa_exp_hex: Some("010001".into()),
            rsa_mod_hex: Some("00c724d1e5b808979a380701c7f0694054ba3301e445567f2c2fcdb925b178079864c50db8e8cc4c2166cb709d5499e964357df3a44e75b9b894cd0dff3c323bb109bb525cdde27ac05a71d156696874d1f53d20ed521620e63d077264ca9463f892ae37b261b0396f8bfcfe0f6f26c097762e0c0bee7822aa538bf4c9ab068443".into()),
            has_captcha: false,
            captcha_data_url: None,
        };
        let err = cas
            .login_cas("20260001", "secret", None, &challenge)
            .await
            .unwrap_err();
        assert!(
            matches!(err, CoreError::Network(ref m) if m.contains("登录重定向次数过多")),
            "unexpected error: {err:?}"
        );

        server.abort();
    }

    #[test]
    fn test_jwxt_timetable_heals_poisoned_portal_start_date() {
        let sample = serde_json::json!({
            "xsxx": { "XNM": "2026", "XNMC": "2026-2027", "XQM": "3", "XQMMC": "1" },
            "kbList": []
        });
        let (healed_terms, _) = parse_jwxt_timetable_json(&sample, Some("2026-12-28")).unwrap();
        assert_eq!(healed_terms[0].start_date, "2026-08-31");

        let (kept_terms, _) = parse_jwxt_timetable_json(&sample, Some("2026-09-07")).unwrap();
        assert_eq!(kept_terms[0].start_date, "2026-09-07");
    }

    #[tokio::test]
    async fn test_jwxt_exams_request_encodes_space_and_sends_json_headers() {
        use crate::providers::{ylu_web::YluWebProvider, CampusProvider, ModuleFetch};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());
        let captured = Arc::new(tokio::sync::Mutex::new(String::new()));
        let captured_srv = captured.clone();

        let server = tokio::spawn(async move {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            loop {
                let n = sock.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                let txt = String::from_utf8_lossy(&buf);
                if let Some(hdr_end) = txt.find("\r\n\r\n") {
                    let hdrs = &txt[..hdr_end];
                    let content_len = hdrs
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if buf.len() >= hdr_end + 4 + content_len {
                        break;
                    }
                }
            }
            *captured_srv.lock().await = String::from_utf8_lossy(&buf).into_owned();
            let body = r#"{"items":[{"kch":"CS101","kcmc":"编译原理","kssj":"2027-01-07(10:10-12:00)","cdmc":"教学楼101","zwh":"14","ksfs":"笔试","ksmc":"2026-2027-1期末考试","xnm":"2026","xqm":"3"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let db = Database::open_in_memory().unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = Arc::new(crate::auth::CasClient::new(db, cfg).unwrap());
        let provider = YluWebProvider::new(cas);
        let fetched = provider.fetch_exams().await.unwrap();
        let ModuleFetch::Data(exams) = fetched else {
            panic!("expected exam data");
        };
        assert_eq!(exams.len(), 1);
        assert_eq!(exams[0].course_name, "编译原理");

        let raw_req = captured.lock().await.clone();
        let lower_req = raw_req.to_ascii_lowercase();
        let body = raw_req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
        assert!(body.contains("queryModel.sortName=+"), "body was: {body}");
        assert!(!body.contains("%2B") && !body.contains("%2b"), "body was: {body}");
        assert!(lower_req.contains("accept: application/json"), "req: {raw_req}");
        assert!(lower_req.contains(&format!("origin: {base}")), "req: {raw_req}");
        assert!(
            lower_req.contains("layout=default") && lower_req.contains("referer:"),
            "req: {raw_req}"
        );

        server.abort();
    }

    #[tokio::test]
    async fn test_jwxt_non_json_html_error_includes_status_and_title() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let server = tokio::spawn(async move {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = "\n\n\n\n\n<html><head><title>系统提示</title></head><body>error</body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let db = Database::open_in_memory().unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = crate::auth::CasClient::new(db, cfg).unwrap();
        let target = format!("{base}/jwglxt/kwgl/kscx_cxXsksxxIndex.html?doType=query&gnmkdm=N358105");
        let err = cas
            .jwxt_post_form_json(&target, &[])
            .await
            .unwrap_err();
        match err {
            CoreError::ParseChanged { module, detail } => {
                assert_eq!(module, "jwxt_api");
                assert!(detail.contains("HTTP 200"), "detail: {detail}");
                assert!(detail.contains("系统提示"), "detail: {detail}");
            }
            other => panic!("unexpected error: {other:?}"),
        }

        server.abort();
    }

    #[tokio::test]
    async fn test_timetable_jwxt_failure_preserves_full_cache_as_error() {
        use crate::providers::{ylu_web::YluWebProvider, CampusProvider};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let resp = if path.contains("xskbcx_cxXsgrkb") {
                        let body = "<html><head><title>Error</title></head><body>boom</body></html>";
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    } else {
                        let body = r#"{"meta":{"success":true},"data":{"xn":"2026","xq":"1","zs":"1","xqj":"1","weekcount":"18","resultsJsonArr":[[""],[""],[""],[""],[""],[""],[""]]}}"#;
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let db = Database::open_in_memory().unwrap();
        let term = Term {
            term_id: "2026-1".into(),
            label: "2026-2027 学年第 1 学期".into(),
            start_date: "2026-08-31".into(),
            total_weeks: 18,
            is_current: true,
        };
        let course = Course {
            id: "jwxt-2026-3-CS101-d1-s1-2".into(),
            term_id: "2026-1".into(),
            name: "操作系统".into(),
            teacher: "张老师".into(),
            location: "101".into(),
            day_of_week: 1,
            start_section: 1,
            section_span: 2,
            weeks_bitmap: bitmap_from_range(1, 18, 1),
            color_index: 0,
            note: String::new(),
        };
        db.apply_partial_sync_tx(
            Some((std::slice::from_ref(&term), std::slice::from_ref(&course))),
            None,
            None,
            None,
            None,
            None,
            &[("timetable", "ok", "")],
            Some("ylu_web"),
            100,
        )
        .unwrap();

        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = Arc::new(crate::auth::CasClient::new(db, cfg).unwrap());
        let provider = YluWebProvider::new(cas);
        let err = provider.fetch_timetable().await.unwrap_err();
        assert!(
            matches!(err, CoreError::ParseChanged { ref module, .. } if module == "jwxt_api"),
            "expected jwxt_api ParseChanged so cached full timetable is kept, got: {err:?}"
        );

        server.abort();
    }

    #[tokio::test]
    async fn test_timetable_jwxt_failure_without_cache_returns_degraded() {
        use crate::providers::{ylu_web::YluWebProvider, CampusProvider, ModuleFetch};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let resp = if path.contains("xskbcx_cxXsgrkb") {
                        let body = "<html><head><title>Error</title></head><body>boom</body></html>";
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    } else if path.contains("queryAWeekSchedule") {
                        let body = r#"{"meta":{"success":true},"data":{"xn":"2026","xq":"1","zs":"1","xqj":"1","weekcount":"18","resultsJsonArr":[["高等数学|A101|李老师"],[""],[""],[""],[""],[""],[""]]}}"#;
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let db = Database::open_in_memory().unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = Arc::new(crate::auth::CasClient::new(db, cfg).unwrap());
        let provider = YluWebProvider::new(cas);
        let fetched = provider.fetch_timetable().await.unwrap();
        match fetched {
            ModuleFetch::Degraded { data: (_, courses), reason } => {
                assert_eq!(courses.len(), 1);
                assert!(reason.contains("已降级为门户单周课表"), "reason: {reason}");
            }
            other => panic!("expected Degraded fallback, got: {other:?}"),
        }

        server.abort();
    }
}
