use ylxy_core::{auth::CasClient, AppService, Database, EndpointConfig, ProviderMode};

#[test]
fn webview_session_survives_reopen_but_logout_does_not() {
    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("ylxy.db");
    let key = [0x6bu8; 32];

    {
        let db = Database::open(&db_path, key, "test", false).unwrap();
        db.set_provider_mode(ProviderMode::YluWeb).unwrap();
        let cas = CasClient::new(db.clone(), EndpointConfig::default()).unwrap();
        assert_eq!(
            cas.replace_webview_auth_cookies(
                "http://newportal.yulinu.edu.cn:4106/index",
                "SESSION=synthetic-session",
                None,
                None,
            )
            .unwrap(),
            1
        );
        db.set_meta("logged_in", "1").unwrap();
        let svc = AppService::new(db.clone(), tmp.path().join("widget.json"));
        assert!(svc.get_auth_status().unwrap().logged_in);
    }

    {
        let db = Database::open(&db_path, key, "test", false).unwrap();
        let svc = AppService::new(db.clone(), tmp.path().join("widget.json"));
        let auth = svc.get_auth_status().unwrap();
        assert_eq!(auth.mode, ProviderMode::YluWeb);
        assert!(auth.logged_in);
        assert_eq!(auth.cookie_count, 1);
        let cas = CasClient::new(db, EndpointConfig::default()).unwrap();
        assert_eq!(cas.persist_cookies().unwrap(), 1);
        assert_eq!(svc.logout().unwrap().cookie_count, 0);
    }

    let db = Database::open(&db_path, key, "test", false).unwrap();
    let svc = AppService::new(db, tmp.path().join("widget.json"));
    assert!(!svc.get_auth_status().unwrap().logged_in);
}
