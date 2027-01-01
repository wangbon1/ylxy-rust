pub mod auth;
pub mod db;
pub mod error;
pub mod gpa;
pub mod models;
pub mod platform_key;
pub mod providers;
pub mod public_services;
pub mod schedule;
pub mod sync;

pub use db::Database;
pub use error::{ApiError, CoreError, CoreResult};
pub use models::*;
pub use sync::{resolve_builtin_service, AppService, BuiltinServiceSpec, LaunchTarget};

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
        assert!(validate_campus_url("http://jwxt.yulinu.edu.cn/", &hosts).is_ok());
        assert!(validate_campus_url("http://jwc.yulinu.edu.cn/", &hosts).is_err()); // unverified HTTP host must be HTTPS in Lane A
        assert!(validate_campus_url("https://jwc.yulinu.edu.cn/", &hosts).is_ok());
        assert!(validate_campus_url("http://cas.yulinu.edu.cn/lyuapServer/login", &hosts).is_err()); // CAS must be https
        assert!(validate_campus_url("http://idp.yulinu.edu.cn/", &hosts).is_err()); // IDP must be https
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
    fn timetable_calendar_expands_weeks_and_reminders() {
        let term = Term {
            term_id: "t".into(),
            label: "测试".into(),
            start_date: "2027-01-04".into(),
            total_weeks: 6,
            is_current: true,
        };
        let course = Course {
            id: "c".into(),
            term_id: "t".into(),
            name: "课程\r\nBEGIN:BAD".into(),
            teacher: "".into(),
            location: "".into(),
            day_of_week: 2,
            start_section: 1,
            section_span: 2,
            weeks_bitmap: schedule::bitmap_from_weeks(&[1, 3, 6]),
            color_index: 0,
            note: "".into(),
        };
        let times = vec![
            SectionTime { section: 1, start: "08:00".into(), end: "08:45".into() },
            SectionTime { section: 2, start: "08:55".into(), end: "09:40".into() },
        ];
        let ics = schedule::export_timetable_to_ics(&term, std::slice::from_ref(&course), &times, None);
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 3);
        for (week, date) in [(1, "20270105"), (3, "20270119"), (6, "20270209")] {
            assert!(ics.contains(&format!("UID:tt-c-w{week}@ylxy-rust.local")));
            assert!(ics.contains(&format!("DTSTART;TZID=Asia/Shanghai:{date}T080000")));
        }
        assert_eq!(ics.matches("TRIGGER:-PT15M").count(), 3);
        assert!(!ics.contains("\r\nBEGIN:BAD"));
        assert!(ics.contains("SUMMARY:课程\\nBEGIN:BAD"));
        let mut teacher_only = course.clone();
        teacher_only.teacher = "教师".into();
        teacher_only.note.clear();
        let teacher_ics = schedule::export_timetable_to_ics(&term, &[teacher_only], &times, Some(0));
        assert!(teacher_ics.contains("DESCRIPTION:教师\r\n"));
        let no_alarm = schedule::export_timetable_to_ics(&term, std::slice::from_ref(&course), &times, Some(0));
        assert!(!no_alarm.contains("VALARM"));
        let mut even = course;
        even.weeks_bitmap = schedule::bitmap_from_range(2, 6, 2);
        let ics = schedule::export_timetable_to_ics(&term, &[even], &times, Some(30));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 3);
        assert!(ics.contains("20270112T080000"));
        assert!(ics.contains("20270126T080000"));
        assert!(ics.contains("TRIGGER:-PT30M"));
    }

    #[test]
    fn exam_calendar_without_time_is_all_day() {
        let exam = Exam {
            id: "local".into(), term_id: "local".into(), course_name: "考试".into(),
            exam_date: "2028-02-29".into(), start_time: "".into(), end_time: "".into(),
            location: "".into(), seat_no: "".into(), note: "".into(),
        };
        let ics = export_exams_to_ics(std::slice::from_ref(&exam));
        assert!(ics.contains("DTSTART;VALUE=DATE:20280229\r\n"));
        assert!(ics.contains("DTEND;VALUE=DATE:20280301\r\n"));
        assert!(!ics.contains("VALARM"));
        let mut timed = exam;
        timed.start_time = "22:30".into();
        let ics = export_exams_to_ics(&[timed]);
        assert!(ics.contains("DTEND;TZID=Asia/Shanghai:20280229T235900"));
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
        let apps = parse_portal_apps_json(&apps_json, "http://newportal.yulinu.edu.cn:4106").unwrap();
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

    #[tokio::test]
    async fn test_bootstrap_rebuilds_missing_widget_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [7u8; 32], "test", false).unwrap();
        let snap = tmp.path().join("widget_timetable.json");
        let svc = AppService::new(db, snap.clone());
        svc.sync_all().await.unwrap();
        std::fs::remove_file(&snap).unwrap();
        let boot = svc.bootstrap_state().unwrap();
        assert!(snap.exists());
        assert!(boot.widget_updated_at.is_some());
    }

    #[tokio::test]
    async fn test_widget_snapshot_exports_exams_and_pending_todos() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [7u8; 32], "test", false).unwrap();
        let snap = tmp.path().join("widget_timetable.json");
        let svc = AppService::new(db.clone(), snap.clone());

        svc.sync_all().await.unwrap();
        let exams = svc.get_exams().unwrap();
        let todos = svc.get_todos().unwrap();
        assert!(!exams.is_empty());
        assert!(!todos.is_empty());

        let parsed: WidgetTimetableSnapshot =
            serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        assert_eq!(parsed.exams.len(), exams.len());
        let expected_pending: Vec<_> = todos.iter().filter(|t| !t.completed).collect();
        assert_eq!(parsed.todos.len(), expected_pending.len());
        assert!(parsed.todos.iter().all(|wt| expected_pending.iter().any(|t| t.id == wt.id)));

        // Toggle one uncompleted todo to completed -> snapshot updates immediately.
        let target_id = expected_pending[0].id.clone();
        svc.toggle_todo(&target_id, true).unwrap();
        let after_complete: WidgetTimetableSnapshot =
            serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        assert!(!after_complete.todos.iter().any(|t| t.id == target_id));
        assert_eq!(after_complete.todos.len(), expected_pending.len() - 1);

        // Toggle back to pending -> reappears in snapshot.
        svc.toggle_todo(&target_id, false).unwrap();
        let after_reopen: WidgetTimetableSnapshot =
            serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        assert!(after_reopen.todos.iter().any(|t| t.id == target_id));
        assert_eq!(after_reopen.todos.len(), expected_pending.len());
    }

    #[tokio::test]
    async fn test_local_records_survive_sync_and_clear_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [7u8; 32], "test", false).unwrap();
        let snapshot = tmp.path().join("widget_timetable.json");
        let svc = AppService::new(db.clone(), snapshot.clone());
        let exam = Exam {
            id: String::new(),
            term_id: String::new(),
            course_name: "自建考试".into(),
            exam_date: "2030-05-10".into(),
            start_time: "09:00".into(),
            end_time: "10:00".into(),
            location: "A101".into(),
            seat_no: String::new(),
            note: String::new(),
        };
        let todo = TodoItem {
            id: String::new(),
            source: String::new(),
            title: "自建待办".into(),
            category: "个人".into(),
            completed: false,
            due_at: Some("2030-05-09T12:00".into()),
            target_url: String::new(),
        };
        let exams = svc.save_local_exam(&exam).unwrap();
        let exam_id = exams
            .iter()
            .find(|e| e.id.starts_with("local:"))
            .unwrap()
            .id
            .clone();
        let todos = svc.save_local_todo(&todo).unwrap();
        let todo_id = todos
            .iter()
            .find(|t| t.id.starts_with("local:"))
            .unwrap()
            .id
            .clone();
        svc.sync_all().await.unwrap();
        let remote_exam = svc
            .get_exams()
            .unwrap()
            .into_iter()
            .find(|e| !e.id.starts_with("local:"));
        let remote_todo = svc
            .get_todos()
            .unwrap()
            .into_iter()
            .find(|t| !t.id.starts_with("local:"));
        if let Some(remote) = remote_exam {
            assert!(svc.delete_local_exam(&remote.id).is_err());
        }
        if let Some(remote) = remote_todo {
            assert!(svc.delete_local_todo(&remote.id).is_err());
        }
        db.apply_partial_sync_tx(
            None,
            None,
            Some(&[]),
            None,
            Some(&[]),
            None,
            &[],
            Some("ylu_web"),
            0,
        )
        .unwrap();
        assert!(svc.get_exams().unwrap().iter().any(|e| e.id == exam_id));
        assert!(svc.get_todos().unwrap().iter().any(|t| t.id == todo_id));
        for clear in [false, true] {
            if clear {
                svc.clear_cache().unwrap();
            }
            assert!(svc.get_exams().unwrap().iter().any(|e| e.id == exam_id));
            assert!(svc.get_todos().unwrap().iter().any(|t| t.id == todo_id));
            let widget: WidgetTimetableSnapshot =
                serde_json::from_str(&std::fs::read_to_string(&snapshot).unwrap()).unwrap();
            assert!(widget.exams.iter().any(|e| e.id == exam_id));
            assert!(widget.todos.iter().any(|t| t.id == todo_id));
        }
        assert!(svc.delete_local_exam("remote:1").is_err());
        assert!(svc.delete_local_todo("remote:1").is_err());
        let mut edited = exam;
        edited.id = exam_id.clone();
        edited.course_name = "修改考试".into();
        svc.save_local_exam(&edited).unwrap();
        assert!(svc
            .get_exams()
            .unwrap()
            .iter()
            .any(|e| e.id == exam_id && e.course_name == "修改考试"));
        let mut edited = todo;
        edited.id = todo_id.clone();
        edited.title = "修改待办".into();
        svc.save_local_todo(&edited).unwrap();
        assert!(svc
            .get_todos()
            .unwrap()
            .iter()
            .any(|t| t.id == todo_id && t.title == "修改待办"));
        svc.delete_local_exam(&exam_id).unwrap();
        svc.delete_local_todo(&todo_id).unwrap();
        let widget: WidgetTimetableSnapshot =
            serde_json::from_str(&std::fs::read_to_string(snapshot).unwrap()).unwrap();
        assert!(!widget.exams.iter().any(|e| e.id == exam_id));
        assert!(!widget.todos.iter().any(|t| t.id == todo_id));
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
            parse_portal_apps_json(
                &serde_json::json!({
                    "meta": { "success": false }, "data": { "appList": [] }
                }),
                "http://newportal.yulinu.edu.cn:4106"
            ),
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
            VerificationRejected,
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
                            Scenario::Persistent401 | Scenario::VerificationRejected => {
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
                        if matches!(scenario, Scenario::VerificationRejected) {
                            let _ = sock.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                            continue;
                        }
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

        // Failed verification must stop before replaying the API request.
        let (res_d, api_d, auth_d, ver_d) = run_scenario(Scenario::VerificationRejected).await;
        assert!(matches!(res_d, Err(CoreError::AuthExpired)));
        assert_eq!((api_d, auth_d, ver_d), (1, 1, 1));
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

        // Cached score must be preserved while notifications replace stale rows with latest snapshot
        assert_eq!(db.list_scores(None).unwrap(), vec![score]);
        let notifs = db.list_notifications().unwrap();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].id, "n-new");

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

    #[tokio::test]
    async fn test_set_provider_mode_mock_to_ylu_clears_all_tables_and_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [3u8; 32], "test", false).unwrap();
        let snap = tmp.path().join("widget_timetable.json");
        let svc = AppService::new(db.clone(), snap.clone());

        let rep = svc.sync_all().await.unwrap();
        assert!(rep.courses_count > 0);
        assert!(snap.exists());
        assert!(!db.list_scores(None).unwrap().is_empty());
        assert!(!db.list_exams().unwrap().is_empty());
        assert!(!db.list_notifications().unwrap().is_empty());
        assert!(!db.list_todos().unwrap().is_empty());
        assert!(!db.list_light_apps().unwrap().is_empty());
        assert_eq!(db.get_meta("student_id").unwrap().as_deref(), Some("2023041018"));

        let auth = svc.set_provider_mode(ProviderMode::YluWeb).unwrap();
        assert_eq!(auth.mode, ProviderMode::YluWeb);
        assert!(!auth.logged_in);
        assert!(auth.student_id.is_none());
        assert!(auth.display_name.is_none());
        assert!(db.list_terms().unwrap().is_empty());
        assert!(db.list_courses(None).unwrap().is_empty());
        assert!(db.list_scores(None).unwrap().is_empty());
        assert!(db.list_exams().unwrap().is_empty());
        assert!(db.list_notifications().unwrap().is_empty());
        assert!(db.list_todos().unwrap().is_empty());
        assert!(db.list_light_apps().unwrap().is_empty());
        assert!(db.list_module_sync_states().unwrap().is_empty());
        assert!(db.get_meta("cache_mode").unwrap().is_none());
        assert!(!snap.exists());
    }

    #[tokio::test]
    async fn test_upgrade_purge_removes_mock_rows_preserving_real_rows() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [4u8; 32], "test", false).unwrap();
        let snap = tmp.path().join("widget_timetable.json");

        // Simulate legacy install: synced mock data, then mode flipped directly to ylu_web
        {
            let svc_mock = AppService::new(db.clone(), snap.clone());
            svc_mock.sync_all().await.unwrap();
        }
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();

        // Mix real JWXT/portal rows alongside leftover mock rows
        let real_score = Score {
            id: "jwxt-score-2026-1-CS999-01".into(),
            term_id: "2026-2027-1".into(),
            course_code: "CS999".into(),
            course_name: "编译原理".into(),
            credit: 3.0,
            score_raw: "90".into(),
            score_num: Some(90.0),
            gpa_point: Some(4.0),
            course_type: "必修".into(),
            is_new: false,
        };
        let real_app = LightApp {
            id: "uuid-real-app".into(),
            title: "办事大厅".into(),
            category: "常用".into(),
            url: "http://ehall.yulinu.edu.cn/".into(),
            icon_key: "wrench".into(),
            description: String::new(),
            pinned: true,
            sort_order: 1,
        };
        db.apply_partial_sync_tx(
            None,
            Some(std::slice::from_ref(&real_score)),
            None,
            None,
            None,
            Some(std::slice::from_ref(&real_app)),
            &[("scores", "ok", ""), ("light_apps", "ok", "")],
            None,
            500,
        )
        .unwrap();

        // Initializing AppService in ylu_web mode self-heals mock rows without touching real rows
        let svc = AppService::new(db.clone(), snap.clone());
        let boot = svc.bootstrap_state().unwrap();
        assert_eq!(boot.scores.len(), 1);
        assert_eq!(boot.scores[0].id, "jwxt-score-2026-1-CS999-01");
        assert_eq!(boot.light_apps.len(), 1);
        assert_eq!(boot.light_apps[0].id, "uuid-real-app");
        assert!(boot.timetable.courses.is_empty());
        assert!(boot.exams.is_empty());
        assert!(boot.notifications.is_empty());
        assert!(boot.todos.is_empty());
        assert!(boot.auth.student_id.is_none());
        assert!(!snap.exists());
    }

    #[test]
    fn test_ylu_web_apply_partial_sync_prunes_stale_rows_and_preserves_flags() {
        let db = Database::open_in_memory().unwrap();

        // Seed leftover mock score row to confirm it does NOT trigger `is_new=1` on real baseline
        // and does NOT let `cache_mode` flip to ylu_web while mock rows remain in another table.
        let mock_score = Score {
            id: "s-2627-1".into(),
            term_id: "2026-2027-1".into(),
            course_code: "CS301".into(),
            course_name: "系统编程与 Rust 实践".into(),
            credit: 3.0,
            score_raw: "94".into(),
            score_num: Some(94.0),
            gpa_point: Some(4.0),
            course_type: "专业选修".into(),
            is_new: true,
        };
        let mock_exam = Exam {
            id: "e-os".into(),
            term_id: "2026-2027-1".into(),
            course_name: "操作系统原理".into(),
            exam_date: "2027-01-04".into(),
            start_time: "09:00".into(),
            end_time: "11:00".into(),
            location: "逸夫楼 302".into(),
            seat_no: "23".into(),
            note: String::new(),
        };
        db.apply_partial_sync_tx(
            None,
            Some(&[mock_score]),
            Some(&[mock_exam]),
            None,
            None,
            None,
            &[("scores", "ok", ""), ("exams", "ok", "")],
            Some("mock"),
            10,
        )
        .unwrap();

        // First real sync in ylu_web mode (exams fails -> mock exam still sits in table)
        let s1 = Score {
            id: "jwxt-score-2026-1-CS101-01".into(),
            term_id: "2026-2027-1".into(),
            course_code: "CS101".into(),
            course_name: "数据结构".into(),
            credit: 4.0,
            score_raw: "90".into(),
            score_num: Some(90.0),
            gpa_point: Some(4.0),
            course_type: "必修".into(),
            is_new: false,
        };
        let n1 = NotificationItem {
            id: "boda-1".into(),
            source: "门户".into(),
            category: "公告".into(),
            title: "通知一".into(),
            summary: String::new(),
            url: "https://jwc.yulinu.edu.cn/1".into(),
            published_at: "2026-12-20".into(),
            is_read: false,
        };
        let t1 = TodoItem {
            id: "todo-1".into(),
            source: "门户".into(),
            title: "待办一".into(),
            category: "待办".into(),
            completed: false,
            due_at: None,
            target_url: "http://newportal.yulinu.edu.cn:4106/".into(),
        };
        let a1 = LightApp {
            id: "app-1".into(),
            title: "教务".into(),
            category: "学习".into(),
            url: "http://jwxt.yulinu.edu.cn/".into(),
            icon_key: "book".into(),
            description: String::new(),
            pinned: false,
            sort_order: 1,
        };

        let new_cnt = db
            .apply_partial_sync_tx(
                None,
                Some(std::slice::from_ref(&s1)),
                None,
                Some(std::slice::from_ref(&n1)),
                Some(std::slice::from_ref(&t1)),
                Some(std::slice::from_ref(&a1)),
                &[
                    ("scores", "ok", ""),
                    ("exams", "error", "timeout"),
                    ("notifications", "ok", ""),
                    ("todos", "ok", ""),
                    ("light_apps", "ok", ""),
                ],
                Some("ylu_web"),
                100,
            )
            .unwrap();
        assert_eq!(new_cnt, 0);
        assert_eq!(db.list_scores(None).unwrap().len(), 1);
        assert!(!db.list_scores(None).unwrap()[0].is_new);
        // Must NOT flip cache_mode to ylu_web while mock exam row `e-os` still exists
        assert_ne!(db.get_meta("cache_mode").unwrap().as_deref(), Some("ylu_web"));

        // User mutates local flags
        db.mark_notification_read("boda-1", true).unwrap();
        db.toggle_todo("todo-1", true).unwrap();
        db.toggle_light_app_pin("app-1", true).unwrap();

        // Second sync: exams succeeds (clearing mock exam), plus new score/notice/todo/app replace stale ones
        let s2 = Score {
            id: "jwxt-score-2026-1-CS102-01".into(),
            course_code: "CS102".into(),
            course_name: "算法".into(),
            ..s1.clone()
        };
        let n2 = NotificationItem {
            id: "boda-2".into(),
            title: "通知二".into(),
            ..n1.clone()
        };
        let t2 = TodoItem {
            id: "todo-2".into(),
            title: "待办二".into(),
            ..t1.clone()
        };
        let a2 = LightApp {
            id: "app-2".into(),
            title: "图书".into(),
            ..a1.clone()
        };

        let new_cnt2 = db
            .apply_partial_sync_tx(
                None,
                Some(&[s1.clone(), s2.clone()]),
                Some(&[]),
                Some(&[n1.clone(), n2.clone()]),
                Some(&[t1.clone(), t2.clone()]),
                Some(&[a1.clone(), a2.clone()]),
                &[
                    ("scores", "ok", ""),
                    ("exams", "ok", ""),
                    ("notifications", "ok", ""),
                    ("todos", "ok", ""),
                    ("light_apps", "ok", ""),
                ],
                Some("ylu_web"),
                200,
            )
            .unwrap();
        assert_eq!(new_cnt2, 1);
        assert_eq!(db.get_meta("cache_mode").unwrap().as_deref(), Some("ylu_web"));
        let scores = db.list_scores(None).unwrap();
        assert!(!scores.iter().find(|r| r.id == s1.id).unwrap().is_new);
        assert!(scores.iter().find(|r| r.id == s2.id).unwrap().is_new);
        assert!(db.list_notifications().unwrap().iter().find(|r| r.id == "boda-1").unwrap().is_read);
        assert!(db.list_todos().unwrap().iter().find(|r| r.id == "todo-1").unwrap().completed);
        assert!(db.list_light_apps().unwrap().iter().find(|r| r.id == "app-1").unwrap().pinned);

        // Third sync removes old items and includes a duplicate score ID (must not fail or double-count)
        let dup_s3 = Score {
            id: "jwxt-score-2026-1-CS103-01".into(),
            course_code: "CS103".into(),
            course_name: "编译原理".into(),
            ..s1.clone()
        };
        let new_cnt3 = db
            .apply_partial_sync_tx(
                None,
                Some(&[s2.clone(), dup_s3.clone(), dup_s3.clone()]),
                None,
                Some(&[n2.clone(), n2.clone()]),
                Some(&[t2.clone(), t2.clone()]),
                Some(&[a2.clone(), a2.clone()]),
                &[
                    ("scores", "ok", ""),
                    ("notifications", "ok", ""),
                    ("todos", "ok", ""),
                    ("light_apps", "ok", ""),
                ],
                Some("ylu_web"),
                300,
            )
            .unwrap();
        assert_eq!(new_cnt3, 1);
        assert_eq!(db.list_scores(None).unwrap().len(), 2);
        assert!(db.list_scores(None).unwrap().iter().all(|r| r.is_new));
        assert_eq!(db.list_notifications().unwrap().len(), 1);
        assert_eq!(db.list_todos().unwrap().len(), 1);
        assert_eq!(db.list_light_apps().unwrap().len(), 1);
    }

    #[test]
    fn test_parse_portal_apps_resolves_relative_and_filters_unsafe_urls() {
        let payload = serde_json::json!({
            "meta": { "success": true },
            "data": {
                "appList": [
                    { "appId": "1", "appName": "绝对路径", "appLink": "/service/home" },
                    { "appId": "2", "appName": "协议相对", "appLink": "//ehall.yulinu.edu.cn/app" },
                    { "appId": "3", "appName": "完整地址", "appLink": "https://www.yulinu.edu.cn/" },
                    { "appId": "4", "appName": "JS注入", "appLink": "javascript:alert(1)" },
                    { "appId": "5", "appName": "空锚点", "appLink": "#" },
                    { "appId": "6", "appName": "空白", "appLink": "   " }
                ]
            }
        });
        let apps = parse_portal_apps_json(&payload, "http://newportal.yulinu.edu.cn:4106").unwrap();
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].url, "http://newportal.yulinu.edu.cn:4106/service/home");
        assert_eq!(apps[1].url, "http://ehall.yulinu.edu.cn/app");
        assert_eq!(apps[2].url, "https://www.yulinu.edu.cn/");
    }

    #[test]
    fn test_validate_campus_url_and_dual_lane_launch_target() {
        let hosts = EndpointConfig::default().allowed_hosts;

        // Verified campus cleartext HTTP hosts and ports >= 1024 allowed in Lane A
        assert!(validate_campus_url("http://newportal.yulinu.edu.cn:8088/portal", &hosts).is_ok());
        assert!(validate_campus_url("https://lib.yulinu.edu.cn/", &hosts).is_ok());
        assert!(validate_campus_url("https://ywtb.yulinu.edu.cn:8443/", &hosts).is_ok());
        assert!(validate_campus_url("http://59.75.98.24:9000/", &hosts).is_ok());
        // Unverified HTTP campus subdomain rejected by Lane A (routes to Lane B external, zero cookies)
        assert!(validate_campus_url("http://ehall.yulinu.edu.cn:8088/portal", &hosts).is_err());
        assert!(validate_campus_url("http://lib.yulinu.edu.cn/", &hosts).is_err());
        // Privileged non-HTTP port still rejected
        assert!(validate_campus_url("http://newportal.yulinu.edu.cn:22/", &hosts).is_err());
        // Auth hosts remain strictly HTTPS-only
        assert!(validate_campus_url("http://cas.yulinu.edu.cn/lyuapServer/login", &hosts).is_err());
        assert!(validate_campus_url("http://idp.yulinu.edu.cn/", &hosts).is_err());

        let db = Database::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let svc = AppService::new(db.clone(), tmp.path().join("widget.json"));
        let apps = vec![
            LightApp {
                id: "campus".into(),
                title: "教务".into(),
                category: "学习".into(),
                url: "http://jwxt.yulinu.edu.cn:8081/jwglxt/".into(),
                icon_key: "book".into(),
                description: String::new(),
                pinned: false,
                sort_order: 1,
            },
            LightApp {
                id: "carsi".into(),
                title: "CARSI资源服务".into(),
                category: "常用".into(),
                url: "https://ds.carsi.edu.cn/login".into(),
                icon_key: "globe".into(),
                description: String::new(),
                pinned: false,
                sort_order: 2,
            },
            LightApp {
                id: "loopback".into(),
                title: "本地".into(),
                category: "测试".into(),
                url: "http://127.0.0.1:8080/admin".into(),
                icon_key: "globe".into(),
                description: String::new(),
                pinned: false,
                sort_order: 3,
            },
            LightApp {
                id: "private-ip".into(),
                title: "私网".into(),
                category: "测试".into(),
                url: "http://192.168.1.1/".into(),
                icon_key: "globe".into(),
                description: String::new(),
                pinned: false,
                sort_order: 4,
            },
            LightApp {
                id: "js-bad".into(),
                title: "脚本".into(),
                category: "测试".into(),
                url: "javascript:alert(1)".into(),
                icon_key: "globe".into(),
                description: String::new(),
                pinned: false,
                sort_order: 5,
            },
            LightApp {
                id: "cas-http".into(),
                title: "CAS明文".into(),
                category: "测试".into(),
                url: "http://cas.yulinu.edu.cn/lyuapServer/login".into(),
                icon_key: "globe".into(),
                description: String::new(),
                pinned: false,
                sort_order: 6,
            },
            LightApp {
                id: "unverified-http".into(),
                title: "未验证HTTP子域".into(),
                category: "测试".into(),
                url: "http://lib.yulinu.edu.cn/opac".into(),
                icon_key: "library".into(),
                description: String::new(),
                pinned: false,
                sort_order: 7,
            },
        ];
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            None,
            None,
            Some(&apps),
            &[("light_apps", "ok", "")],
            Some("ylu_web"),
            100,
        )
        .unwrap();

        assert!(matches!(
            svc.resolve_launch_target(Some("campus"), None).unwrap(),
            LaunchTarget::InApp { .. }
        ));
        assert!(matches!(
            svc.resolve_launch_target(Some("carsi"), None).unwrap(),
            LaunchTarget::External { ref url, .. } if url == "https://ds.carsi.edu.cn/login"
        ));
        assert!(matches!(
            svc.resolve_launch_target(Some("unverified-http"), None).unwrap(),
            LaunchTarget::External { ref url, .. } if url == "http://lib.yulinu.edu.cn/opac"
        ));
        assert!(svc.resolve_launch_target(Some("loopback"), None).is_err());
        assert!(matches!(
            svc.resolve_launch_target(Some("private-ip"), None).unwrap(),
            LaunchTarget::External { ref url, .. } if url == "http://192.168.1.1/"
        ));
        for url in [
            "http://127.0.0.1/",
            "http://169.254.1.1/",
            "http://user@192.168.1.1/",
            "http://192.168.1.1:22/",
            "file:///tmp/a",
            "http://[::1]/",
        ] {
            assert!(crate::auth::validate_registered_app_external_url(url).is_err(), "{url}");
        }
        assert!(crate::auth::validate_external_http_url("http://192.168.98.128/").is_err());
        assert!(crate::auth::validate_registered_app_external_url("http://192.168.98.128/").is_ok());
        assert!(svc.resolve_launch_target(Some("js-bad"), None).is_err());
        assert!(svc.resolve_launch_target(Some("cas-http"), None).is_err());
        assert!(crate::auth::validate_external_http_url("http://localhost./").is_err());
        assert!(crate::auth::validate_external_http_url("http://foo.local./").is_err());
    }

    #[test]
    fn test_parse_jwxt_scores_fallback_cj_fields() {
        let payload = serde_json::json!({
            "items": [
                {
                    "xnm": "2026", "xnmmc": "2026-2027", "xqmmc": "1",
                    "kch": "C1", "kcmc": "课程A", "ksxzdm": "01",
                    "xf": "2", "cj": "", "bfzcj": "87", "jd": "3.7"
                },
                {
                    "xnm": "2026", "xnmmc": "2026-2027", "xqmmc": "1",
                    "kch": "C2", "kcmc": "课程B", "ksxzdm": "01",
                    "xf": "2", "cj": "", "bfzcj": "", "cj2": "合格", "jd": "2.0"
                }
            ]
        });
        let scores = parse_jwxt_scores_json(&payload).unwrap();
        assert_eq!(scores[0].score_raw, "87");
        assert_eq!(scores[0].score_num, Some(87.0));
        assert_eq!(scores[1].score_raw, "合格");
        assert_eq!(scores[1].score_num, None);
    }

    #[test]
    fn test_is_auth_expired_response_zfsoft_markers() {
        use crate::auth::is_auth_expired_response;
        assert!(is_auth_expired_response(
            reqwest::StatusCode::OK,
            None,
            Some("text/html; charset=utf-8"),
            "<html><title>提示</title><body>登录超时，请重新登录</body></html>"
        ));
        assert!(is_auth_expired_response(
            reqwest::StatusCode::OK,
            None,
            Some("text/html"),
            "<html><body>无权限访问该功能</body></html>"
        ));
        // Normal JSON containing similar text must NOT trigger false AuthExpired
        assert!(!is_auth_expired_response(
            reqwest::StatusCode::OK,
            None,
            Some("application/json"),
            r#"{"items":[{"title":"关于无权限访问的公告"}]}"#
        ));
    }

    #[test]
    fn test_cookie_aad_v1_roundtrip_tamper_rejected_and_legacy_v0_upgrades() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("cookies_v3.db");
        let master_key = [0x5Au8; 32];

        // Seed a v2 database with a legacy (empty-AAD) cookie row
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(include_str!("../migrations/001_init.sql"))
                .unwrap();
            conn.execute_batch(include_str!("../migrations/002_v2_security_sync.sql"))
                .unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
        }
        let temp_mem = Database::open(&db_path, master_key, "test", false).unwrap();
        let ver: i32 = rusqlite::Connection::open(&db_path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, db::SCHEMA_VERSION);
        assert_eq!(ver, 3);

        // Encrypt legacy v0 row (empty AAD) and legacy v1 row (domain+path+name AAD)
        let legacy_ct = temp_mem.encrypt_secret("legacy-sid-val").unwrap();
        let legacy_ct_upper = temp_mem.encrypt_secret("legacy-upper-val").unwrap();
        let v1_aad = b"ylxy-cookie-aad-v1\0newportal.yulinu.edu.cn\0/\0V1_SID";
        let legacy_v1_ct = temp_mem.encrypt_secret_with_aad("v1-sid-val", v1_aad).unwrap();
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "INSERT INTO session_cookies
                 (domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, updated_at, aad_version)
                 VALUES ('newportal.yulinu.edu.cn', '/', 'LEG_SID', ?1, 0, 1, 1, 'Lax', NULL, 100, 0)",
                rusqlite::params![legacy_ct],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO session_cookies
                 (domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, updated_at, aad_version)
                 VALUES ('NEWPORTAL.YULINU.EDU.CN', '', 'LEG_UPPER', ?1, 0, 1, 1, 'Lax', NULL, 100, 0)",
                rusqlite::params![legacy_ct_upper],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO session_cookies
                 (domain, path, name, ciphertext, secure, http_only, host_only, same_site, expires_at, updated_at, aad_version)
                 VALUES ('newportal.yulinu.edu.cn', '/', 'V1_SID', ?1, 1, 1, 1, 'Lax', NULL, 100, 1)",
                rusqlite::params![legacy_v1_ct],
            )
            .unwrap();
        }

        // Loading transparently decrypts legacy v0 + v1 cookies and upgrades them in-place to aad_version = 2
        let loaded = temp_mem.list_cookies().unwrap();
        assert_eq!(loaded.len(), 3);
        assert!(loaded.iter().any(|c| c.name == "LEG_SID" && c.value == "legacy-sid-val"));
        assert!(loaded.iter().any(|c| c.name == "LEG_UPPER" && c.value == "legacy-upper-val"));
        assert!(loaded.iter().any(|c| c.name == "V1_SID" && c.value == "v1-sid-val" && c.secure));
        let upgraded_v0: i32 = rusqlite::Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT aad_version FROM session_cookies WHERE name = 'LEG_SID'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let upgraded_v1: i32 = rusqlite::Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT aad_version FROM session_cookies WHERE name = 'V1_SID'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(upgraded_v0, 2);
        assert_eq!(upgraded_v1, 2);
        // Second load MUST still decrypt the upgraded uppercase-domain/empty-path row cleanly!
        let reloaded = temp_mem.list_cookies().unwrap();
        assert!(reloaded.iter().any(|c| c.name == "LEG_UPPER" && c.value == "legacy-upper-val"));
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute("DELETE FROM session_cookies WHERE name IN ('LEG_UPPER', 'V1_SID')", [])
                .unwrap();
        }

        // New cookie written via upsert_cookie_record uses aad_version = 2
        temp_mem
            .upsert_cookie_record(&PersistedCookie {
                domain: "jwxt.yulinu.edu.cn".into(),
                path: "/jwglxt".into(),
                name: "JSESSIONID".into(),
                value: "jwxt-sid-123".into(),
                secure: true,
                http_only: true,
                host_only: true,
                same_site: "Lax".into(),
                expires_at: None,
            })
            .unwrap();
        let new_ver: i32 = rusqlite::Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT aad_version FROM session_cookies WHERE name = 'JSESSIONID'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_ver, 2);
        assert_eq!(temp_mem.list_cookies().unwrap().len(), 2);

        // Tamper 0: flip `secure` (1 -> 0) on an aad_version = 2 row -> MUST fail verification!
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET secure = 0 WHERE name = 'JSESSIONID'",
                [],
            )
            .unwrap();
        }
        assert_eq!(temp_mem.list_cookies().unwrap().len(), 1);
        // Restore secure=1, flip `host_only` (1 -> 0) -> MUST fail verification!
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET secure = 1, host_only = 0 WHERE name = 'JSESSIONID'",
                [],
            )
            .unwrap();
        }
        assert_eq!(temp_mem.list_cookies().unwrap().len(), 1);
        // Restore host_only=1 -> works again
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET host_only = 1 WHERE name = 'JSESSIONID'",
                [],
            )
            .unwrap();
        }
        assert_eq!(temp_mem.list_cookies().unwrap().len(), 2);

        // Tamper 1: swap domain of an aad_version = 2 row -> MUST fail verification (no fallback)
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET domain = 'evil.example.com' WHERE name = 'JSESSIONID'",
                [],
            )
            .unwrap();
        }
        let after_domain_tamper = temp_mem.list_cookies().unwrap();
        assert_eq!(after_domain_tamper.len(), 1);
        assert_eq!(after_domain_tamper[0].name, "LEG_SID");

        // Tamper 2: swap path of the upgraded LEG_SID row -> MUST fail verification
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET path = '/other' WHERE name = 'LEG_SID'",
                [],
            )
            .unwrap();
        }
        assert!(temp_mem.list_cookies().unwrap().is_empty());

        // Tamper 3: write fresh cookie via replace_cookies, then rename cookie name -> MUST fail verification
        temp_mem
            .replace_cookies(&[PersistedCookie {
                domain: "cas.yulinu.edu.cn".into(),
                path: "/lyuapServer".into(),
                name: "TGC".into(),
                value: "tgc-val".into(),
                secure: true,
                http_only: true,
                host_only: true,
                same_site: "Lax".into(),
                expires_at: None,
            }])
            .unwrap();
        assert_eq!(temp_mem.list_cookies().unwrap().len(), 1);
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE session_cookies SET name = 'SWAPPED_NAME' WHERE name = 'TGC'",
                [],
            )
            .unwrap();
        }
        assert!(temp_mem.list_cookies().unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_concurrent_sync_all_and_single_flight_portal_reauth() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let auth_hits = Arc::new(AtomicUsize::new(0));
        let scores_fail = Arc::new(AtomicBool::new(false));
        let second_phase = Arc::new(AtomicBool::new(false));
        let auth_epoch_seen = Arc::new(AtomicBool::new(false));
        let captured_exam_body = Arc::new(tokio::sync::Mutex::new(String::new()));

        let auth_hits_srv = auth_hits.clone();
        let scores_fail_srv = scores_fail.clone();
        let second_phase_srv = second_phase.clone();
        let auth_epoch_srv = auth_epoch_seen.clone();
        let exam_body_srv = captured_exam_body.clone();

        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let auth_hits = auth_hits_srv.clone();
                let scores_fail = scores_fail_srv.clone();
                let second_phase = second_phase_srv.clone();
                let auth_ok = auth_epoch_srv.clone();
                let exam_body = exam_body_srv.clone();
                tokio::spawn(async move {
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
                            let content_len = txt[..hdr_end]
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
                    if buf.is_empty() {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let req_body = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");

                    let resp = if path.contains("/auth") {
                        auth_hits.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                        auth_ok.store(true, Ordering::SeqCst);
                        "HTTP/1.1 200 OK\r\nSet-Cookie: sid=fresh; Path=/; HttpOnly\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string()
                    } else if path.contains("/tryLoginUserInfo") {
                        let body = r#"{"meta":{"success":true},"data":{"userId":"u1","userName":"Tester","orgId":"o1"}}"#;
                        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    } else if path.contains("bodaNews")
                        || path.contains("queryAppointCard")
                        || path.contains("selectAppByCardId")
                    {
                        if !auth_ok.load(Ordering::SeqCst) {
                            // Delay slightly so all 3 concurrent portal calls hit 302 before reauth finishes.
                            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                            "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else if path.contains("bodaNews") {
                            let inner = if second_phase.load(Ordering::SeqCst) {
                                r#"{\"data\":[{\"title\":\"保留通知\",\"date\":\"2026-12-20\",\"url\":\"https://jwc.yulinu.edu.cn/1\"}]}"#
                            } else {
                                r#"{\"data\":[{\"title\":\"保留通知\",\"date\":\"2026-12-20\",\"url\":\"https://jwc.yulinu.edu.cn/1\"},{\"title\":\"已删通知\",\"date\":\"2026-12-19\",\"url\":\"https://jwc.yulinu.edu.cn/2\"}]}"#
                            };
                            let body = format!(r#"{{"meta":{{"success":true}},"data":"{inner}"}}"#);
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        } else if path.contains("queryAppointCard") {
                            let inner = if second_phase.load(Ordering::SeqCst) {
                                r#"[{\"title\":\"保留待办\",\"dateTimes\":\"2027-01-05\",\"url\":\"https://jwc.yulinu.edu.cn/\"}]"#
                            } else {
                                r#"[{\"title\":\"保留待办\",\"dateTimes\":\"2027-01-05\",\"url\":\"https://jwc.yulinu.edu.cn/\"},{\"title\":\"已删待办\",\"dateTimes\":\"2027-01-06\",\"url\":\"https://jwc.yulinu.edu.cn/\"}]"#
                            };
                            let body = format!(r#"{{"meta":{{"success":true}},"data":{{"data":"{inner}"}}}}"#);
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        } else {
                            let body = r#"{"meta":{"success":true},"data":{"appList":[{"appId":"a1","appName":"教务系统","appLink":"http://jwxt.yulinu.edu.cn/"}]}}"#;
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        }
                    } else if path.contains("xskbcx_cxXsgrkb") {
                        let body = r#"{"xsxx":{"XNM":"2025","XNMC":"2025-2026","XQMMC":"2","XQM":"12"},"kbList":[{"kch":"CS101","kcmc":"操作系统","xm":"张老师","cdmc":"101","xqj":"1","jcs":"1-2","zcd":"1-16周"}]}"#;
                        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    } else if path.contains("xskbcx_cxRjc") {
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]".to_string()
                    } else if path.contains("kscx_cxXsksxxIndex") {
                        *exam_body.lock().await = req_body.to_string();
                        let body = r#"{"items":[{"kch":"CS101","kcmc":"操作系统","kssj":"2026-06-20(09:00-11:00)","cdmc":"101","zwh":"1","xnm":"2025","xqmmc":"2"}]}"#;
                        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    } else if path.contains("cjcx_cxXsgrcj") {
                        if scores_fail.load(Ordering::SeqCst) {
                            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            let body = r#"{"items":[{"xnm":"2026","xnmmc":"2026-2027","xqmmc":"1","kch":"CS101","kcmc":"操作系统","ksxzdm":"01","xf":"3.0","cj":"91","bfzcj":"91","jd":"4.0"}]}"#;
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        }
                    } else {
                        let body = r#"{"meta":{"success":true},"data":{"xn":"2026","xq":"1","zs":"1","xqj":"1","weekcount":"18","resultsJsonArr":[[""],[""],[""],[""],[""],[""],[""]]}}"#;
                        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [8u8; 32], "test", false).unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = std::sync::Arc::new(crate::auth::CasClient::new(db.clone(), cfg).unwrap());
        let svc = AppService::new_with_cas_client(db.clone(), tmp.path().join("widget.json"), cas);
        let report1 = svc.sync_all().await.unwrap();
        assert_eq!(report1.courses_count, 1);
        assert_eq!(report1.scores_count, 1);
        assert_eq!(report1.exams_count, 1);
        assert_eq!(report1.notifications_count, 2);
        assert_eq!(report1.todos_count, 2);
        assert_eq!(report1.light_apps_count, 1);
        // Single-flight guarantee: 3 concurrent portal 302s triggered `/auth` EXACTLY once.
        assert_eq!(auth_hits.load(Ordering::SeqCst), 1);
        // Fresh-term handoff: `fetch_exams()` received `(xnm=2025, xqm=12)` directly from `fetch_timetable()`
        // even though SQLite had NO prior term cached on this first sync.
        let exam_req_body = captured_exam_body.lock().await.clone();
        assert!(
            exam_req_body.contains("xnm=2025") && exam_req_body.contains("xqm=12"),
            "expected fresh term 2025/12 in exam body, got: {exam_req_body}"
        );

        // User marks surviving notice as read & surviving todo as completed
        let keep_notif = db
            .list_notifications()
            .unwrap()
            .into_iter()
            .find(|n| n.title == "保留通知")
            .expect("missing 保留通知");
        let keep_todo = db
            .list_todos()
            .unwrap()
            .into_iter()
            .find(|t| t.title == "保留待办")
            .expect("missing 保留待办");
        db.mark_notification_read(&keep_notif.id, true).unwrap();
        db.toggle_todo(&keep_todo.id, true).unwrap();

        // Second sync: scores fails with HTTP 500 (isolated!), while notices/todos remove deleted items
        scores_fail.store(true, Ordering::SeqCst);
        second_phase.store(true, Ordering::SeqCst);
        let report2 = svc.sync_all().await.unwrap();
        assert_eq!(report2.notifications_count, 1);
        assert_eq!(report2.todos_count, 1);
        assert_eq!(db.list_scores(None).unwrap().len(), 1); // preserved on partial failure
        let sc_state = report2
            .module_statuses
            .iter()
            .find(|m| m.module == "scores")
            .unwrap();
        assert_eq!(sc_state.status, "error");
        let notifs = db.list_notifications().unwrap();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].title, "保留通知");
        assert!(notifs[0].is_read);
        let todos = db.list_todos().unwrap();
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].title, "保留待办");
        assert!(todos[0].completed);

        server.abort();
    }

    #[test]
    fn test_parse_portal_apps_rejects_all_invalid_non_empty_list() {
        let payload = serde_json::json!({
            "meta": { "success": true },
            "data": {
                "appList": [
                    { "appId": "1", "appName": "坏链接", "appLink": "javascript:alert(1)" },
                    { "appId": "2", "appName": "空链接", "appLink": "#" }
                ]
            }
        });
        assert!(matches!(
            parse_portal_apps_json(&payload, "http://newportal.yulinu.edu.cn:4106"),
            Err(CoreError::ParseChanged { module, .. }) if module == "light_apps"
        ));
        // Truly empty appList remains valid empty catalog
        let empty = serde_json::json!({ "meta": { "success": true }, "data": { "appList": [] } });
        assert!(parse_portal_apps_json(&empty, "http://newportal.yulinu.edu.cn:4106")
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn test_mode_switch_clears_real_session_and_discards_inflight_sync() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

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
                    // Slow down responses so mode switch fires mid-flight
                    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = if path.contains("xskbcx_cxXsgrkb") {
                        r#"{"xsxx":{"XNM":"2026","XNMC":"2026-2027","XQMMC":"1","XQM":"3"},"kbList":[]}"#
                    } else if path.contains("cjcx_cxXsgrcj") || path.contains("kscx_cxXsksxxIndex") {
                        r#"{"items":[]}"#
                    } else if path.contains("bodaNews") {
                        r#"{"meta":{"success":true},"data":"{\"data\":[{\"title\":\"实网通知\",\"date\":\"2026-12-20\",\"url\":\"https://jwc.yulinu.edu.cn/\"}]}"}"#
                    } else if path.contains("queryAppointCard") {
                        r#"{"meta":{"success":true},"data":{"data":"[]"}}"#
                    } else if path.contains("selectAppByCardId") {
                        r#"{"meta":{"success":true},"data":{"appList":[]}}"#
                    } else {
                        r#"{"meta":{"success":true},"data":{"xn":"2026","xq":"1","zs":"1","xqj":"1","weekcount":"18","resultsJsonArr":[[""],[""],[""],[""],[""],[""],[""]]}}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [11u8; 32], "test", false).unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        db.set_student_profile(Some("real-uid"), Some("Real User")).unwrap();
        db.set_meta("portal_user_id", "real-uid").unwrap();
        db.set_meta("portal_org_id", "org-1").unwrap();
        db.set_meta("logged_in", "1").unwrap();
        db.upsert_cookie_record(&PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "SID".into(),
            value: "real-session".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: None,
        })
        .unwrap();

        let cfg = EndpointConfig {
            portal_base: base.clone(),
            campus_base: base.clone(),
            cas_login_url: format!("{base}/login"),
            webvpn_prefix: Some(base.clone()),
            allowed_hosts: vec!["127.0.0.1".into()],
        };
        let cas = std::sync::Arc::new(crate::auth::CasClient::new(db.clone(), cfg).unwrap());
        let svc = AppService::new_with_cas_client(db.clone(), tmp.path().join("widget.json"), cas);

        let svc_sync = svc.clone();
        let sync_task = tokio::spawn(async move { svc_sync.sync_all().await });
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;

        // Switch ylu_web -> mock mid-flight: MUST clear real session & discard stale sync commit
        let auth = svc.set_provider_mode(ProviderMode::Mock).unwrap();
        assert_eq!(auth.mode, ProviderMode::Mock);
        assert!(!auth.logged_in);
        assert!(auth.student_id.is_none());
        assert_eq!(db.cookie_count().unwrap(), 0);
        assert!(db.get_meta("portal_user_id").unwrap().is_none());

        let sync_res = sync_task.await.unwrap();
        assert!(sync_res.is_err(), "stale in-flight sync should be discarded");
        assert!(db.list_notifications().unwrap().is_empty());

        server.abort();
    }

    #[test]
    fn test_cookie_epoch_discards_stale_snapshot_write() {
        let db = Database::open_in_memory().unwrap();
        let cas = crate::auth::CasClient::new(db.clone(), EndpointConfig::default()).unwrap();
        let stale_epoch = cas.cookie_epoch();
        let stale_cookie = PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "STALE".into(),
            value: "old".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: None,
        };
        // Simulate logout/clear_cookies happening after the async persist captured `stale_epoch`
        cas.clear_cookies().unwrap();
        let wrote = cas
            .persist_snapshot_if_epoch(stale_epoch, &[stale_cookie])
            .unwrap();
        assert!(!wrote);
        assert_eq!(db.cookie_count().unwrap(), 0);
    }

    #[test]
    fn test_builtin_service_registry_and_launch_lanes() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [12u8; 32], "test", false).unwrap();
        let svc = AppService::new(db, tmp.path().join("widget.json"));

        let expected_in_app = [
            ("builtin:jwxt", "教务系统", "http://jwxt.yulinu.edu.cn/sso/lyiotlogin"),
            ("builtin:yjsgl", "研究生系统", "http://yjsgl.yulinu.edu.cn/api/casLogin/yulin"),
            ("builtin:ywtb", "一网通办", "http://ywtb.yulinu.edu.cn:5206/#/index"),
        ];
        for (id, title, url) in expected_in_app {
            let spec = resolve_builtin_service(id).expect("missing in-app builtin");
            assert_eq!(spec.title, title);
            assert_eq!(spec.url, url);
            assert!(!spec.force_external);

            match svc.resolve_launch_target(Some(id), None).unwrap() {
                LaunchTarget::InApp {
                    url: resolved_url,
                    title: resolved_title,
                    ..
                } => {
                    assert_eq!(resolved_title, title);
                    assert_eq!(resolved_url, url);
                }
                other => panic!("expected InApp for {id}, got {other:?}"),
            }
        }

        let expected_external = [
            ("builtin:hqbx", "后勤报修", "https://hqbx.yulinu.edu.cn/"),
            ("public-guide:network-repair", "网络报修平台", "https://hqbx.yulinu.edu.cn/"),
            ("public-guide:service-hall", "网上办事大厅介绍", "https://nic.yulinu.edu.cn/zhxy/wsbsdt.htm"),
            (
                "builtin:library-borrow",
                "我的借阅",
                "https://tyrzfw.chaoxing.com/auth3/yulinu/cas/init?refer=https%3A%2F%2Ffindyulinu.libsp.cn%2Ffind%2Fsso%2Flogin%2Fyulinu%2F1%3Fpage%3DpersonalCenter",
            ),
            ("builtin:library-opac", "图书馆统一检索", "https://findyulinu.libsp.cn/"),
            ("builtin:xuexitong", "学习通", "https://ylxy.mh.chaoxing.com/"),
            ("builtin:mail", "学院邮箱", "http://mail.yulinu.edu.cn/"),
            (
                "builtin:campus-map",
                "校园地图",
                "https://m.amap.com/detail/index/poiid=B03900000C",
            ),
        ];
        for (id, title, url) in expected_external {
            let spec = resolve_builtin_service(id).expect("missing external builtin");
            assert_eq!(spec.title, title);
            assert_eq!(spec.url, url);
            assert!(spec.force_external);

            match svc.resolve_launch_target(Some(id), None).unwrap() {
                LaunchTarget::External {
                    url: resolved_url,
                    title: resolved_title,
                } => {
                    assert_eq!(resolved_title, title);
                    assert_eq!(resolved_url, url);
                }
                other => panic!("expected External for {id}, got {other:?}"),
            }
        }

        assert!(resolve_builtin_service("builtin:unknown").is_none());
    }

    #[tokio::test]
    async fn test_probe_jwxt_free_classrooms_rejects_gnmkdm_injection() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open(tmp.path().join("ylxy.db"), [13u8; 32], "test", false).unwrap();
        let svc = AppService::new(db, tmp.path().join("widget.json"));

        for bad in ["", "N2155&x=1", "../foo", "N2155;drop", "N2155?a=b", "N2155 "] {
            let err = svc
                .probe_jwxt_free_classrooms("2026", "3", bad, "", "1", "1", "3")
                .await
                .unwrap_err();
            assert!(
                matches!(err, CoreError::InvalidInput(_)),
                "expected InvalidInput for {bad:?}, got {err:?}"
            );
        }
    }

    #[test]
    fn test_error_intranet_host_classification() {
        assert!(error::is_intranet_host("59.75.98.3"));
        assert!(error::is_intranet_host("59.75.98.24"));
        assert!(error::is_intranet_host("192.168.1.1"));
        assert!(error::is_intranet_host("10.0.0.1"));
        assert!(error::is_intranet_host("172.16.0.1"));
        assert!(!error::is_intranet_host("cas.yulinu.edu.cn"));
        assert!(!error::is_intranet_host("8.8.8.8"));
        assert!(!error::is_intranet_host("192.169.1.1"));
    }

    #[test]
    fn test_libsp_parsers_slice_and_schema() {
        use crate::public_services::{
            parse_libsp_hot_loans, parse_libsp_new_books, parse_libsp_search, parse_libsp_top_ten,
        };

        let hot_items: Vec<serde_json::Value> = (1..=45)
            .map(|i| {
                serde_json::json!({
                    "recordId": i,
                    "title": format!("图书{i}"),
                    "author": "作者",
                    "isbn": "978-0",
                    "callNo": format!("TP{i}"),
                    "publish": "出版社",
                    "pubDate": "2024",
                    "loanCount": 100 - i,
                    "canLoanCount": 2,
                    "itemCount": 5,
                    "loanRate": 0.6
                })
            })
            .collect();
        let hot_val = serde_json::json!({
            "success": true,
            "data": { "totalNum": 145, "result": hot_items }
        });
        let (total, hot) = parse_libsp_hot_loans(&hot_val).unwrap();
        assert_eq!(total, 145);
        assert_eq!(hot.len(), 30);
        assert_eq!(hot[0].record_id, "1");
        assert_eq!(hot[0].loan_count, 99);

        let new_val = serde_json::json!({
            "success": true,
            "data": {
                "numFound": 1,
                "searchResult": [{
                    "recordId": 77,
                    "title": "新书示例",
                    "author": "张三",
                    "publisher": "高教社",
                    "isbn": "978-7",
                    "publishYear": "2026",
                    "callNoOne": "O13",
                    "physicalCount": 6,
                    "onShelfCountI": 4,
                    "docName": "中文图书",
                    "inDate": "2026-12-01"
                }]
            }
        });
        let new_books = parse_libsp_new_books(&new_val).unwrap();
        assert_eq!(new_books.len(), 1);
        assert_eq!(new_books[0].call_no, "O13");
        assert_eq!(new_books[0].on_shelf_count, 4);

        let (found, search_items) = parse_libsp_search(&serde_json::json!({
            "success": true,
            "data": { "numFound": 4233, "searchResult": new_val["data"]["searchResult"].clone() }
        }))
        .unwrap();
        assert_eq!(found, 4233);
        assert_eq!(search_items.len(), 1);

        let kw = parse_libsp_top_ten(&serde_json::json!({
            "success": true,
            "data": [{ "searchContent": "计算机", "count": 42 }]
        }))
        .unwrap();
        assert_eq!(kw.len(), 1);
        assert_eq!(kw[0].keyword, "计算机");
        assert_eq!(kw[0].count, 42);

        assert!(matches!(
            parse_libsp_hot_loans(&serde_json::json!({ "success": false, "message": "boom" })),
            Err(CoreError::ParseChanged { .. })
        ));
    }

    #[test]
    fn test_campus_directory_parser_normalizes_and_rejects_mobile_pii() {
        use crate::public_services::parse_campus_directory_html;

        let html = r#"
        <html><body>
          <div id="vsb_content">
            <table width="1160">
              <tr><td>部门</td><td>电话</td></tr>
              <tr><td>党政办公室</td><td>3893644</td></tr>
              <tr><td>党政办公室</td><td>3893644</td></tr>
              <tr><td>教务处</td><td>0912-3893617</td></tr>
              <tr><td>疑似个人手机</td><td>13800138000</td></tr>
              <tr><td>带空格手机</td><td>电话: 15912345678</td></tr>
              <tr><td>后勤管理处</td><td>3895950</td></tr>
            </table>
          </div>
        </body></html>
        "#;
        let items = parse_campus_directory_html(html).unwrap();
        // 3 valid institutional landlines (deduped) + 2 verified leadership mailboxes
        assert_eq!(items.len(), 5);
        assert!(items.iter().any(|c| c.department == "党政办公室" && c.phone == "0912-3893644"));
        assert!(items.iter().any(|c| c.department == "教务处" && c.phone == "0912-3893617"));
        assert!(items.iter().any(|c| c.department == "后勤管理处" && c.phone == "0912-3895950"));
        assert!(items.iter().any(|c| c.email == "shuji@yulinu.edu.cn" && c.phone == "0912-3891714"));
        assert!(items.iter().any(|c| c.email == "yuanzhang@yulinu.edu.cn" && c.phone == "0912-3891714"));
        assert!(!items.iter().any(|c| c.phone.contains("13800138000") || c.phone.contains("15912345678")));
        assert!(!items.iter().any(|c| c.department.contains("手机")));
    }

    #[test]
    fn test_ywtb_parsers_filter_placeholders() {
        use crate::public_services::{
            parse_ywtb_affair_departments, parse_ywtb_hot_affairs, parse_ywtb_stats,
        };

        let dept_val = serde_json::json!({
            "meta": { "success": true, "statusCode": 200 },
            "data": {
                "list": [
                    { "departmentId": "string", "departmentName": "string", "affairs": [{ "id": "x", "name": "占位" }] },
                    { "departmentId": "d1", "departmentName": "教务处", "affairs": [
                        { "id": "a1", "name": "教务系统" },
                        { "id": "a1", "name": "教务系统" },
                        { "id": "string", "name": "string" }
                    ]},
                    { "departmentId": "d2", "departmentName": "后勤管理处", "affairs": [
                        { "id": "a2", "name": "后勤报修系统" }
                    ]}
                ]
            }
        });
        let (depts, svcs) = parse_ywtb_affair_departments(&dept_val).unwrap();
        assert_eq!(depts, 2);
        assert_eq!(svcs.len(), 2);
        assert_eq!(svcs[0].name, "教务系统");
        assert_eq!(svcs[1].department, "后勤管理处");

        let hot = parse_ywtb_hot_affairs(&serde_json::json!({
            "meta": { "success": true },
            "data": [{ "id": "h1", "name": "请假审批", "typeName": "学生服务" }]
        }))
        .unwrap();
        assert_eq!(hot.len(), 1);
        assert_eq!(hot[0].category, "学生服务");

        let (total, today) = parse_ywtb_stats(&serde_json::json!({
            "meta": { "success": true },
            "data": { "total": 1119, "todayApply": 6 }
        }))
        .unwrap();
        assert_eq!(total, 1119);
        assert_eq!(today, 6);
    }

    #[test]
    fn test_jwxt_free_classroom_bitmasks_and_parser() {
        use crate::public_services::{
            compute_zfsoft_section_mask, compute_zfsoft_week_mask, parse_jwxt_free_classrooms_json,
        };

        assert_eq!(compute_zfsoft_week_mask(1).unwrap(), 1);
        assert_eq!(compute_zfsoft_week_mask(5).unwrap(), 16);
        assert!(compute_zfsoft_week_mask(0).is_err());
        assert!(compute_zfsoft_week_mask(31).is_err());

        assert_eq!(compute_zfsoft_section_mask(&[1, 2]).unwrap(), 3);
        assert_eq!(compute_zfsoft_section_mask(&[3, 4]).unwrap(), 12);
        assert!(compute_zfsoft_section_mask(&[]).is_err());
        assert!(compute_zfsoft_section_mask(&[0]).is_err());
        assert!(compute_zfsoft_section_mask(&[13]).is_err());

        let parsed_val = serde_json::json!({
            "totalResult": "12",
            "totalCount": "2",
            "items": [
                { "cdbh": "YF302", "cdmc": "逸夫楼302", "jxlmc": "逸夫楼", "xqmc": "新校区", "cdlbmc": "多媒体", "zws": 120, "cdjylx": "自习" },
                { "cdbh": "ZX204", "cdmc": "知行楼204", "lh": "ZX", "xqmc": "老校区", "cdlbmc": "普通教室", "zws": "80", "cdjylx": "可借" }
            ]
        });
        let (total, rooms) = parse_jwxt_free_classrooms_json(&parsed_val).unwrap();
        assert_eq!(total, 12);
        assert_eq!(rooms.len(), 2);
        assert_eq!(rooms[0].seats, 120);
        assert_eq!(rooms[0].building, "逸夫楼");
        assert_eq!(rooms[1].seats, 80);
        assert_eq!(rooms[1].building, "ZX");

        let legacy_val = serde_json::json!({
            "totalCount": "2",
            "items": [
                { "cdbh": "101", "cdmc": "101", "lh": "1", "xqmc": "校本部", "cdlbmc": "普通教室", "zws": 60 }
            ]
        });
        let (legacy_total, _) = parse_jwxt_free_classrooms_json(&legacy_val).unwrap();
        assert_eq!(legacy_total, 2);
    }

    #[test]
    fn test_school_intro_parsers_and_whitelist() {
        use crate::public_services::{parse_school_intro_index, parse_school_intro_module_html};

        let index_json = serde_json::json!({
            "code": "0",
            "msg": "ok",
            "data": {
                "banner": "48f2479f-98a5-48ad-bf98-c5d1979f6a29",
                "module": [
                    {
                        "URL": "/mobileapi_ydxy/open/schoolIntro/module?type=school_motto",
                        "NAME": "校训",
                        "ICON": null
                    },
                    {
                        "URL": "/mobileapi_ydxy/open/schoolIntro/module?type=evil_type",
                        "NAME": "恶意模块",
                        "ICON": "bad/../../path"
                    },
                    {
                        "URL": "/mobileapi_ydxy/open/schoolIntro/module?type=school_histroy",
                        "NAME": "学校简介",
                        "ICON": "0b5a4721-f2de-47d6-825f-147b620b0061"
                    }
                ]
            }
        });
        let overview = parse_school_intro_index(&index_json).unwrap();
        assert_eq!(
            overview.banner_url.as_deref(),
            Some("http://m.yulinu.edu.cn:8080/mobileapi_ydxy/open/image/48f2479f-98a5-48ad-bf98-c5d1979f6a29")
        );
        assert_eq!(overview.modules.len(), 2);
        assert_eq!(overview.modules[0].module_type, "school_motto");
        assert!(overview.modules[0].icon_url.is_none());
        assert_eq!(overview.modules[1].module_type, "school_histroy");
        assert!(overview.modules[1].icon_url.is_some());

        let html = r#"
        <html>
          <head><title>校训</title><script>alert(1)</script></head>
          <body>
            <article class="weui-article">
              <section>
                <p><img src="data:image/png;base64,AAA"/></p>
                <p><strong>读书勿忘救国 救国勿忘读书</strong></p>
                <p>读书勿忘救国 救国勿忘读书</p>
                <p>榆林学院从绥德师范走来。</p>
              </section>
            </article>
            <script>window.evil=true;</script>
          </body>
        </html>"#;
        let detail = parse_school_intro_module_html("school_motto", html).unwrap();
        assert_eq!(detail.title, "校训");
        assert_eq!(
            detail.paragraphs,
            vec!["读书勿忘救国 救国勿忘读书", "榆林学院从绥德师范走来。"]
        );
        assert!(parse_school_intro_module_html("../etc/passwd", html).is_err());
    }

    #[tokio::test]
    async fn test_import_webview_auth_bundle_replaces_without_cookie_accumulation() {
        let db = Database::open_in_memory().unwrap();
        // Seed a legacy trailing-slash `/jwglxt/` duplicate + old portal cookie
        db.upsert_cookie_record(&PersistedCookie {
            domain: "jwxt.yulinu.edu.cn".into(),
            path: "/jwglxt/".into(),
            name: "JSESSIONID".into(),
            value: "legacy-slash".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: None,
        })
        .unwrap();
        db.upsert_cookie_record(&PersistedCookie {
            domain: "newportal.yulinu.edu.cn".into(),
            path: "/".into(),
            name: "OLD_STALE".into(),
            value: "stale".into(),
            secure: false,
            http_only: true,
            host_only: true,
            same_site: "Lax".into(),
            expires_at: None,
        })
        .unwrap();

        let cas = std::sync::Arc::new(crate::auth::CasClient::new(db.clone(), EndpointConfig::default()).unwrap());
        let tmp = tempfile::tempdir().unwrap();
        let svc = AppService::new_with_cas_client(db.clone(), tmp.path().join("widget.json"), cas);
        // Mock mode skips remote portal verify while still testing atomic cookie replacement
        assert_eq!(db.get_provider_mode().unwrap(), ProviderMode::Mock);

        for round in 1..=3 {
            svc.import_webview_auth_bundle(
                "http://newportal.yulinu.edu.cn:4106/index",
                &format!("SESSION=sess-{round}; JSESSIONID=ps-{round}"),
                Some("http://jwxt.yulinu.edu.cn/jwglxt/xtgl/index_initMenu.html"),
                Some(&format!("route=r-{round}; JSESSIONID=jw-{round}")),
            )
            .await
            .unwrap();
            let cookies = db.list_cookies().unwrap();
            assert_eq!(cookies.len(), 4, "round {round} accumulated cookies: {cookies:?}");
            assert!(!cookies.iter().any(|c| c.name == "OLD_STALE"));
            assert!(!cookies.iter().any(|c| c.path == "/jwglxt/"));
            let jw_sid = cookies
                .iter()
                .find(|c| c.domain == "jwxt.yulinu.edu.cn" && c.name == "JSESSIONID")
                .expect("missing jwxt JSESSIONID");
            assert_eq!(jw_sid.path, "/jwglxt");
            assert_eq!(jw_sid.value, format!("jw-{round}"));
        }

        // Valid portal + login/invalid optional jwxt_url MUST NOT fail valid portal login
        svc.import_webview_auth_bundle(
            "http://newportal.yulinu.edu.cn:4106/index",
            "SESSION=portal-only",
            Some("http://jwxt.yulinu.edu.cn/jwglxt/xtgl/login_slogin.html"),
            Some("JSESSIONID=should-skip"),
        )
        .await
        .unwrap();
        let after_skip = db.list_cookies().unwrap();
        assert_eq!(after_skip.len(), 1);
        assert_eq!(after_skip[0].domain, "newportal.yulinu.edu.cn");
        assert_eq!(after_skip[0].value, "portal-only");
    }

    #[test]
    fn test_refresh_host_cookies_scopes_to_target_host_and_rejects_invalid_urls() {
        let db = Database::open_in_memory().unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        let cas = std::sync::Arc::new(crate::auth::CasClient::new(db.clone(), EndpointConfig::default()).unwrap());
        cas.replace_webview_auth_cookies(
            "http://newportal.yulinu.edu.cn:4106/index",
            "SESSION=portal-keep",
            Some("http://jwxt.yulinu.edu.cn/jwglxt/xtgl/index_initMenu.html"),
            Some("route=r-old; JSESSIONID=jw-old"),
        )
        .unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let svc = AppService::new_with_cas_client(db.clone(), tmp.path().join("widget.json"), cas);

        // Reject login URL and disallowed host
        assert!(svc
            .refresh_host_cookies(
                "https://cas.yulinu.edu.cn/lyuapServer/login",
                "JSESSIONID=bad"
            )
            .is_err());
        assert!(svc
            .refresh_host_cookies(
                "http://jwxt.yulinu.edu.cn/jwglxt/xtgl/login_slogin.html",
                "JSESSIONID=bad"
            )
            .is_err());
        assert!(svc
            .refresh_host_cookies("https://jwc.yulinu.edu.cn/index", "SID=bad")
            .is_err());

        // Refresh strictly jwxt host; newportal cookie MUST survive untouched
        let count = svc
            .refresh_host_cookies(
                "http://jwxt.yulinu.edu.cn/jwglxt/xtgl/index_initMenu.html",
                "route=r-new; JSESSIONID=jw-new",
            )
            .unwrap();
        assert_eq!(count, 3);
        let cookies = db.list_cookies().unwrap();
        assert_eq!(
            cookies
                .iter()
                .find(|c| c.domain == "newportal.yulinu.edu.cn" && c.name == "SESSION")
                .map(|c| c.value.as_str()),
            Some("portal-keep")
        );
        assert_eq!(
            cookies
                .iter()
                .find(|c| c.domain == "jwxt.yulinu.edu.cn" && c.name == "JSESSIONID")
                .map(|c| (c.path.as_str(), c.value.as_str())),
            Some(("/jwglxt", "jw-new"))
        );
        assert_eq!(
            cookies
                .iter()
                .find(|c| c.domain == "jwxt.yulinu.edu.cn" && c.name == "route")
                .map(|c| c.value.as_str()),
            Some("r-new")
        );
    }

    #[test]
    fn test_portal_notices_and_todos_deterministic_ids_and_legacy_read_preservation() {
        let news_v1 = serde_json::json!({
            "meta": { "success": true },
            "data": r#"{"data":[
                {"title":"旧公告","date":"2026-12-28","url":"https://jwc.yulinu.edu.cn/old"}
            ]}"#
        });
        let news_v2 = serde_json::json!({
            "meta": { "success": true },
            "data": r#"{"data":[
                {"title":"新插入公告","date":"2026-12-30","url":"https://jwc.yulinu.edu.cn/new"},
                {"title":"旧公告","date":"2026-12-28","url":"https://jwc.yulinu.edu.cn/old"}
            ]}"#
        });
        let parsed_n1 = parse_portal_boda_news_json(&news_v1).unwrap();
        let parsed_n2 = parse_portal_boda_news_json(&news_v2).unwrap();
        assert!(parsed_n1[0].id.starts_with("boda-"));
        assert_eq!(parsed_n1[0].id, parsed_n2[1].id, "ID must stay stable after prepend");

        let todos_v1 = serde_json::json!({
            "meta": { "success": true },
            "data": { "data": r#"[{"title":"旧待办","dateTimes":"2027-01-05","url":"http://newportal.yulinu.edu.cn:4106/t1"}]"# }
        });
        let todos_v2 = serde_json::json!({
            "meta": { "success": true },
            "data": { "data": r#"[
                {"title":"新待办","dateTimes":"2027-01-06","url":"http://newportal.yulinu.edu.cn:4106/t2"},
                {"title":"旧待办","dateTimes":"2027-01-05","url":"http://newportal.yulinu.edu.cn:4106/t1"}
            ]"# }
        });
        let parsed_t1 = parse_portal_todos_json(&todos_v1).unwrap();
        let parsed_t2 = parse_portal_todos_json(&todos_v2).unwrap();
        assert!(parsed_t1[0].id.starts_with("todo-"));
        assert_eq!(parsed_t1[0].id, parsed_t2[1].id, "Todo ID must stay stable after prepend");

        // Legacy index-based IDs upgraded to hash IDs MUST preserve is_read / completed!
        let db = Database::open_in_memory().unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        let legacy_notif = NotificationItem {
            id: "boda-0-2026-12-28".into(),
            source: "校内新闻/通知".into(),
            category: "校内公告".into(),
            title: "旧公告".into(),
            summary: String::new(),
            url: "https://jwc.yulinu.edu.cn/old".into(),
            published_at: "2026-12-28".into(),
            is_read: true,
        };
        let legacy_todo = TodoItem {
            id: "todo-0-旧待办".into(),
            source: "融合门户".into(),
            title: "旧待办".into(),
            category: "待办".into(),
            completed: true,
            due_at: Some("2027-01-05".into()),
            target_url: "http://newportal.yulinu.edu.cn:4106/t1".into(),
        };
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            Some(&[legacy_notif]),
            Some(&[legacy_todo]),
            None,
            &[("notifications", "ok", ""), ("todos", "ok", "")],
            Some("ylu_web"),
            100,
        )
        .unwrap();

        // Sync reordered v2 responses with new deterministic hash IDs
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            Some(&parsed_n2),
            Some(&parsed_t2),
            None,
            &[("notifications", "ok", ""), ("todos", "ok", "")],
            Some("ylu_web"),
            200,
        )
        .unwrap();

        let notifs = db.list_notifications().unwrap();
        let old_n = notifs.iter().find(|n| n.title == "旧公告").unwrap();
        let new_n = notifs.iter().find(|n| n.title == "新插入公告").unwrap();
        assert_eq!(old_n.id, parsed_n2[1].id);
        assert!(old_n.is_read, "legacy read state must survive upgrade + reorder");
        assert!(!new_n.is_read);

        let todos = db.list_todos().unwrap();
        let old_t = todos.iter().find(|t| t.title == "旧待办").unwrap();
        let new_t = todos.iter().find(|t| t.title == "新待办").unwrap();
        assert_eq!(old_t.id, parsed_t2[1].id);
        assert!(old_t.completed, "legacy completed state must survive upgrade + reorder");
        assert!(!new_t.completed);

        // Blank-title / blank-url rows MUST NOT falsely inherit is_read / completed
        let blank_read_notif = NotificationItem {
            id: "blank-old".into(),
            source: "s".into(),
            category: "c".into(),
            title: "   ".into(),
            summary: String::new(),
            url: "".into(),
            published_at: "2026-12-28".into(),
            is_read: true,
        };
        let blank_new_notif = NotificationItem {
            id: "blank-new".into(),
            is_read: false,
            ..blank_read_notif.clone()
        };
        let blank_done_todo = TodoItem {
            id: "blank-todo-old".into(),
            source: "s".into(),
            title: " ".into(),
            category: "c".into(),
            completed: true,
            due_at: Some("2027-01-05".into()),
            target_url: "".into(),
        };
        let blank_new_todo = TodoItem {
            id: "blank-todo-new".into(),
            completed: false,
            ..blank_done_todo.clone()
        };
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            Some(&[blank_read_notif]),
            Some(&[blank_done_todo]),
            None,
            &[("notifications", "ok", ""), ("todos", "ok", "")],
            Some("ylu_web"),
            300,
        )
        .unwrap();
        db.apply_partial_sync_tx(
            None,
            None,
            None,
            Some(&[blank_new_notif]),
            Some(&[blank_new_todo]),
            None,
            &[("notifications", "ok", ""), ("todos", "ok", "")],
            Some("ylu_web"),
            400,
        )
        .unwrap();
        assert!(!db.list_notifications().unwrap()[0].is_read);
        assert!(!db.list_todos().unwrap()[0].completed);
    }

    #[test]
    fn test_builtin_campus_directory_snapshot_and_fallback_cache() {
        use crate::public_services::{
            builtin_campus_directory_snapshot, CAMPUS_DIRECTORY_CACHED_SOURCE_LABEL,
            CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL,
        };
        use crate::sync::resolve_campus_directory_fallback;

        let snap = builtin_campus_directory_snapshot();
        assert_eq!(snap.source, CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL);
        assert_eq!(snap.items.len(), 26);
        for item in &snap.items {
            assert!(
                item.phone.starts_with("0912-"),
                "expected 0912- landline, got {:?}",
                item.phone
            );
            let digits: String = item.phone.chars().filter(|c| c.is_ascii_digit()).collect();
            let is_mobile = digits.len() == 11
                && digits.starts_with('1')
                && ('3'..='9').contains(&digits.chars().nth(1).unwrap());
            assert!(!is_mobile, "mobile number leaked: {}", item.phone);
        }

        let db = Database::open_in_memory().unwrap();
        let fallback_empty = resolve_campus_directory_fallback(&db);
        assert_eq!(fallback_empty.source, "dzbgs_builtin_snapshot");
        assert_eq!(fallback_empty.items.len(), 26);

        let cached_items = vec![CampusContactItem {
            id: "cached-1".into(),
            name: "教务处".into(),
            department: "教务处".into(),
            phone: "0912-3893617".into(),
            email: String::new(),
            source: "dzbgs_public".into(),
        }];
        db.set_meta(
            "campus_directory_cache_json",
            &serde_json::to_string(&cached_items).unwrap(),
        )
        .unwrap();
        let fallback_cached = resolve_campus_directory_fallback(&db);
        assert_eq!(fallback_cached.source, CAMPUS_DIRECTORY_CACHED_SOURCE_LABEL);
        assert_eq!(fallback_cached.items.len(), 1);
        assert_eq!(fallback_cached.items[0].phone, "0912-3893617");

        // Invalid JSON falls back cleanly to built-in snapshot
        db.set_meta("campus_directory_cache_json", "{invalid").unwrap();
        assert_eq!(
            resolve_campus_directory_fallback(&db).source,
            "dzbgs_builtin_snapshot"
        );
    }
}

#[cfg(test)]
mod jwxt_menu_probe_tests {
    use crate::public_services::parse_jwxt_course_menus_html;
    #[test]
    fn parses_only_redacted_relevant_menus() {
        let html = r#"<script>clickMenu('N253512','/xsxk/zzxkyzb_cxZzxkYzbIndex.html?xh=123456','自主选课');
        clickMenu('BAD','/password.html','修改密码');</script>
        <a href="/kbcx/index.html?gnmkdm=ABC123&amp;xh=123456">开课查询</a>
        <a href="/kbcx/index.html?gnmkdm=ABC123&amp;xh=999">开课查询</a>
        <a href="/score?gnmkdm=BAD2">成绩录入</a>"#;
        let items = parse_jwxt_course_menus_html(html);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| !i.path.contains('?') && !i.path.contains("123456")));
    }
}
