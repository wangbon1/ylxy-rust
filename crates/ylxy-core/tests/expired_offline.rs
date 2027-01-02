use ylxy_core::{AppService, CoreError, Database, ProviderMode, Score};

#[test]
fn expired_module_preserves_offline_cache_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let key = [0x6b; 32];
    let score = Score {
        id: "synthetic".into(), term_id: "test".into(),
        course_code: "TEST".into(), course_name: "测试课程".into(),
        credit: 1.0, score_raw: "90".into(), score_num: Some(90.0),
        gpa_point: Some(4.0), course_type: "必修".into(), is_new: false,
    };
    {
        let db = Database::open(&path, key, "test", false).unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        db.apply_partial_sync_tx(None, Some(std::slice::from_ref(&score)),
            None, None, None, None, &[("scores", "ok", "")], Some("ylu_web"), 100).unwrap();
        let expired = CoreError::AuthExpired.to_string();
        db.apply_partial_sync_tx(None, None, None, None, None, None,
            &[("scores", "error", &expired)], Some("ylu_web"), 200).unwrap();
    }
    let db = Database::open(&path, key, "test", false).unwrap();
    assert_eq!(db.list_scores(None).unwrap(), vec![score.clone()]);
    let states = db.list_module_sync_states().unwrap();
    let state = states.iter().find(|s| s.module == "scores").unwrap();
    assert_eq!(state.status, "error");
    assert!(state.error_msg.contains("重新登录"));
    AppService::new(db.clone(), dir.path().join("widget.json")).logout().unwrap();
    drop(db);
    let reopened = Database::open(&path, key, "test", false).unwrap();
    assert!(!AppService::new(reopened.clone(), dir.path().join("widget.json"))
        .get_auth_status().unwrap().logged_in);
    assert_eq!(reopened.list_scores(None).unwrap(), vec![score]);
}
