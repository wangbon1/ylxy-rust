use chrono::Local;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use ylxy_core::{
    schedule::{courses_for_week, format_weeks_bitmap},
    AppService, Database, GpaScale,
};

#[derive(Parser)]
#[command(name = "ylxy-cli", version, about = "智慧榆苑 Rust 核心引擎调试工具")]
struct Cli {
    /// SQLite database path
    #[arg(long, default_value = "ylxy-dev.db")]
    db: PathBuf,

    /// Widget snapshot output path
    #[arg(long, default_value = "widget_timetable.json")]
    snapshot: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 执行 Mock 演示数据同步并导出桌面小组件快照
    DemoSync,
    /// 查看指定周次课表
    Timetable {
        #[arg(long)]
        week: Option<u8>,
    },
    /// 计算当前成绩 GPA
    Gpa {
        #[arg(long, default_value = "standard4")]
        scale: String,
    },
    /// 查看考试安排并可选导出 .ics
    Exams {
        #[arg(long)]
        export_ics: Option<PathBuf>,
    },
    /// 查看通知与待办
    Notices,
    /// 测试实时拉取榆林学院 CAS 登录表单与验证码状态（只读，不提交密码）
    CheckCas,
    /// 打印当前端点配置与数据库摘要
    CheckConfig,
    /// 查看本地缓存的轻应用与模块同步状态（不输出原始 URL/令牌）
    LightApps,
    /// 只读探测教务系统空闲教室接口并返回脱敏后的 JSON 结构大纲
    ProbeJwxtClassrooms {
        #[arg(long)]
        xnm: String,
        #[arg(long)]
        xqm: String,
        #[arg(long, default_value = "N2155")]
        gnmkdm: String,
        #[arg(long, default_value = "")]
        lh: String,
        #[arg(long, default_value = "1")]
        zcd: String,
        #[arg(long, default_value = "1")]
        xqj: String,
        #[arg(long, default_value = "3")]
        jcd: String,
    },
    /// 查看图书馆借阅排行、新书通报与热搜关键词（默认当前数据库模式，--live 实时读取公开接口）
    LibraryHot {
        #[arg(long)]
        live: bool,
    },
    /// 查看学校公开办公电话与领导信箱（默认当前数据库模式，--live 实时读取公开页面）
    CampusDirectory {
        #[arg(long)]
        live: bool,
    },
    /// 查看一网通办公开服务目录与热门事项（默认当前数据库模式，--live 实时读取公开接口）
    YwtbCatalog {
        #[arg(long)]
        live: bool,
    },
}

fn describe_value_type(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".to_string(),
        serde_json::Value::Bool(_) => "bool".to_string(),
        serde_json::Value::Number(_) => "number".to_string(),
        serde_json::Value::String(_) => "string".to_string(),
        serde_json::Value::Array(items) => format!("array({})", items.len()),
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
            keys.sort_unstable();
            format!("object{{{}}}", keys.join(","))
        }
    }
}

fn summarize_json_schema(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = serde_json::Map::new();
            for key in keys {
                let child = &map[key];
                let entry = match child {
                    serde_json::Value::Array(items) => {
                        let mut arr_info = serde_json::Map::new();
                        arr_info.insert(
                            "type".to_string(),
                            serde_json::Value::String(format!("array({})", items.len())),
                        );
                        if let Some(first) = items.first() {
                            match first {
                                serde_json::Value::Object(first_map) => {
                                    let mut fkeys: Vec<&String> = first_map.keys().collect();
                                    fkeys.sort();
                                    let mut fields = serde_json::Map::new();
                                    for fk in fkeys {
                                        fields.insert(
                                            fk.clone(),
                                            serde_json::Value::String(describe_value_type(
                                                &first_map[fk],
                                            )),
                                        );
                                    }
                                    arr_info.insert(
                                        "firstItem".to_string(),
                                        serde_json::Value::Object(fields),
                                    );
                                }
                                other => {
                                    arr_info.insert(
                                        "firstItem".to_string(),
                                        serde_json::Value::String(describe_value_type(other)),
                                    );
                                }
                            }
                        }
                        serde_json::Value::Object(arr_info)
                    }
                    serde_json::Value::Object(nested) => {
                        let mut nkeys: Vec<&String> = nested.keys().collect();
                        nkeys.sort();
                        let mut fields = serde_json::Map::new();
                        for nk in nkeys {
                            fields.insert(
                                nk.clone(),
                                serde_json::Value::String(describe_value_type(&nested[nk])),
                            );
                        }
                        serde_json::Value::Object(fields)
                    }
                    other => serde_json::Value::String(describe_value_type(other)),
                };
                out.insert(key.clone(), entry);
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(items) => {
            let mut arr_info = serde_json::Map::new();
            arr_info.insert(
                "type".to_string(),
                serde_json::Value::String(format!("array({})", items.len())),
            );
            if let Some(first) = items.first() {
                arr_info.insert("firstItem".to_string(), summarize_json_schema(first));
            }
            serde_json::Value::Object(arr_info)
        }
        other => serde_json::Value::String(describe_value_type(other)),
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();
    let key_file = cli.db.with_extension("key");
    let (master_key, wipe_sessions) =
        ylxy_core::platform_key::load_or_create_cli_key(&key_file).expect("无法加载平台主密钥");
    let backend = if cfg!(windows) { "windows_dpapi" } else { "file_0600" };
    let db = Database::open(&cli.db, master_key, backend, wipe_sessions).expect("无法打开本地数据库");
    let svc = AppService::new(db, cli.snapshot.clone());

    match cli.command {
        Commands::DemoSync => {
            let report = svc.sync_all().await.expect("同步失败");
            println!("=== 同步完成 ===");
            println!("模式: {:?}", report.mode);
            println!("课程: {} 门 | 成绩: {} 门 (新增 {}) | 考试: {} 场", report.courses_count, report.scores_count, report.new_scores_count, report.exams_count);
            println!("通知: {} 条 | 待办: {} 项 | 轻应用: {} 个", report.notifications_count, report.todos_count, report.light_apps_count);
            println!("小组件快照已更新: {} ({})", report.widget_snapshot_updated, cli.snapshot.display());
        }
        Commands::Timetable { week } => {
            let tt = svc.get_timetable(None).expect("读取课表失败");
            let w = week.unwrap_or(tt.current_week);
            let label = tt.term.as_ref().map(|t| t.label.as_str()).unwrap_or("未同步学期");
            println!("=== {label} · 第 {w} 周课表 ===");
            let active = courses_for_week(&tt.courses, w);
            if active.is_empty() {
                println!("本周无课程（可先运行 `demo-sync`）");
                return;
            }
            let day_names = ["", "周一", "周二", "周三", "周四", "周五", "周六", "周日"];
            for c in active {
                let end = c.start_section + c.section_span.saturating_sub(1);
                println!(
                    "{} 第{}-{}节 | {} @ {} ({}) [{}]",
                    day_names.get(c.day_of_week as usize).unwrap_or(&"?"),
                    c.start_section,
                    end,
                    c.name,
                    c.location,
                    c.teacher,
                    format_weeks_bitmap(c.weeks_bitmap)
                );
            }
        }
        Commands::Gpa { scale } => {
            let s = match scale.to_lowercase().as_str() {
                "pku4" => GpaScale::Pku4,
                "scale5" => GpaScale::Scale5,
                _ => GpaScale::Standard4,
            };
            let summary = svc.calculate_gpa(None, s, &[]).expect("计算 GPA 失败");
            println!("=== GPA 统计 ({:?}) ===", summary.scale);
            println!("GPA: {:.3} | 加权均分: {:.2}", summary.gpa, summary.weighted_avg_score);
            println!("总学分: {:.1} | 通过学分: {:.1} | 课程数: {}", summary.total_credits, summary.passed_credits, summary.course_count);
        }
        Commands::Exams { export_ics } => {
            let exams = svc.get_exams().expect("读取考试失败");
            println!("=== 考试安排 ({} 场) ===", exams.len());
            for e in &exams {
                println!(
                    "{} {}-{} | {} @ {} (座位: {})",
                    e.exam_date, e.start_time, e.end_time, e.course_name, e.location, e.seat_no
                );
            }
            if let Some(out_path) = export_ics {
                let ics = svc.export_exams_ics().expect("导出 ICS 失败");
                std::fs::write(&out_path, ics).expect("写入 ICS 失败");
                println!("已导出日历文件: {}", out_path.display());
            }
        }
        Commands::Notices => {
            let notices = svc.get_notifications().expect("读取通知失败");
            let todos = svc.get_todos().expect("读取待办失败");
            println!("=== 统一通知 ({} 条) ===", notices.len());
            for n in notices {
                let flag = if n.is_read { "已读" } else { "未读" };
                println!("[{flag}][{}] {} ({})", n.source, n.title, n.published_at);
            }
            println!("\n=== 待办事项 ({} 项) ===", todos.len());
            for t in todos {
                let flag = if t.completed { "x" } else { " " };
                println!("[{flag}] {} (截止: {})", t.title, t.due_at.as_deref().unwrap_or("无"));
            }
        }
        Commands::CheckCas => {
            let ch = svc.fetch_cas_challenge().await.expect("拉取 CAS 登录页失败");
            println!("=== CAS 登录挑战 ===");
            println!("登录 URL: {}", ch.login_url);
            println!("提交 Action: {}", ch.action_url);
            println!("lt: {:?}", ch.lt.as_deref().map(|s| &s[..s.len().min(16)]));
            println!("execution: {:?}", ch.execution);
            println!("RSA exp: {:?} | mod len: {:?}", ch.rsa_exp_hex, ch.rsa_mod_hex.as_ref().map(|s| s.len()));
            println!("需要验证码: {} | 图片已拉取: {}", ch.has_captcha, ch.captcha_data_url.is_some());
        }
        Commands::CheckConfig => {
            let boot = svc.bootstrap_state().expect("读取状态失败");
            println!("版本: {}", env!("CARGO_PKG_VERSION"));
            println!("数据库: {}", boot.db_path);
            println!("当前时间: {}", Local::now().format("%Y-%m-%d %H:%M:%S"));
            println!("模式: {:?} | 已登录: {} | Cookie 数: {}", boot.auth.mode, boot.auth.logged_in, boot.auth.cookie_count);
            println!("门户地址: {}", boot.endpoints.portal_base);
            println!("校内地址: {}", boot.endpoints.campus_base);
            println!("CAS 登录: {}", boot.endpoints.cas_login_url);
            println!("白名单域名: {:?}", boot.endpoints.allowed_hosts);
        }
        Commands::LightApps => {
            let apps = svc.get_light_apps().expect("读取轻应用失败");
            println!("=== 已缓存轻应用 ({} 个) ===", apps.len());
            for app in &apps {
                let pin = if app.pinned { "置顶" } else { "普通" };
                println!("[{pin}][{}] {}", app.category, app.title);
            }
            let statuses = svc.get_module_statuses().expect("读取模块同步状态失败");
            println!("\n=== 模块同步状态 ({} 项) ===", statuses.len());
            for st in &statuses {
                println!(
                    "{} | status={} | synced_at={} | error={}",
                    st.module, st.status, st.synced_at, st.error_msg
                );
            }
        }
        Commands::ProbeJwxtClassrooms {
            xnm,
            xqm,
            gnmkdm,
            lh,
            zcd,
            xqj,
            jcd,
        } => {
            let raw = svc
                .probe_jwxt_free_classrooms(&xnm, &xqm, &gnmkdm, &lh, &zcd, &xqj, &jcd)
                .await
                .expect("探测空闲教室失败");
            let schema = summarize_json_schema(&raw);
            println!(
                "{}",
                serde_json::to_string_pretty(&schema).expect("序列化结构大纲失败")
            );
        }
        Commands::LibraryHot { live } => {
            let overview = if live {
                ylxy_core::public_services::fetch_library_overview_live().await
            } else {
                svc.fetch_library_overview().await
            }
            .expect("读取图书馆概览失败");
            println!(
                "=== 图书馆借阅排行 ({}/{}) [{}] ===",
                overview.hot_loans.len(),
                overview.total_hot_loans,
                overview.source
            );
            for (idx, b) in overview.hot_loans.iter().take(15).enumerate() {
                println!(
                    "{:>2}. {} | {} | 借阅 {} | 可借 {}/{}",
                    idx + 1,
                    b.title,
                    b.call_no,
                    b.loan_count,
                    b.can_loan_count,
                    b.item_count
                );
            }
            println!("\n=== 新书通报 ({}) ===", overview.new_books.len());
            for b in overview.new_books.iter().take(10) {
                println!("- {} ({}, {})", b.title, b.call_no, b.in_date);
            }
            println!("\n=== 热搜关键词 ({}) ===", overview.hot_keywords.len());
            for k in &overview.hot_keywords {
                println!("- {} ({})", k.keyword, k.count);
            }
        }
        Commands::CampusDirectory { live } => {
            let dir = if live {
                ylxy_core::public_services::fetch_campus_directory_live().await
            } else {
                svc.fetch_campus_directory().await
            }
            .expect("读取校园黄页失败");
            println!("=== 校方公开办公电话 ({} 条) [{}] ===", dir.items.len(), dir.source);
            for c in &dir.items {
                if c.email.is_empty() {
                    println!("- {} | {}", c.department, c.phone);
                } else {
                    println!("- {} | {} | {}", c.department, c.phone, c.email);
                }
            }
        }
        Commands::YwtbCatalog { live } => {
            let cat = if live {
                ylxy_core::public_services::fetch_ywtb_catalog_live().await
            } else {
                svc.fetch_ywtb_catalog().await
            }
            .expect("读取一网通办目录失败");
            println!(
                "=== 一网通办 [{}] | 部门: {} | 服务: {} | 累计办理: {} | 今日申请: {} ===",
                cat.source,
                cat.departments_count,
                cat.services.len(),
                cat.total_handled,
                cat.today_apply
            );
            println!("--- 热门事项 ({}) ---", cat.hot_services.len());
            for h in &cat.hot_services {
                println!("- [{}] {}", h.category, h.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_parses_light_apps() {
        let cli = Cli::try_parse_from(["ylxy-cli", "light-apps"]).unwrap();
        assert!(matches!(cli.command, Commands::LightApps));
    }

    #[test]
    fn test_cli_parses_probe_jwxt_classrooms_defaults_and_flags() {
        let default_cli =
            Cli::try_parse_from(["ylxy-cli", "probe-jwxt-classrooms", "--xnm", "2026", "--xqm", "3"])
                .unwrap();
        match default_cli.command {
            Commands::ProbeJwxtClassrooms {
                xnm,
                xqm,
                gnmkdm,
                lh,
                zcd,
                xqj,
                jcd,
            } => {
                assert_eq!(xnm, "2026");
                assert_eq!(xqm, "3");
                assert_eq!(gnmkdm, "N2155");
                assert_eq!(lh, "");
                assert_eq!(zcd, "1");
                assert_eq!(xqj, "1");
                assert_eq!(jcd, "3");
            }
            _ => panic!("expected ProbeJwxtClassrooms"),
        }

        let full_cli = Cli::try_parse_from([
            "ylxy-cli",
            "probe-jwxt-classrooms",
            "--xnm",
            "2026",
            "--xqm",
            "12",
            "--gnmkdm",
            "N2156",
            "--lh",
            "01",
            "--zcd",
            "4",
            "--xqj",
            "2",
            "--jcd",
            "12",
        ])
        .unwrap();
        match full_cli.command {
            Commands::ProbeJwxtClassrooms {
                xnm,
                xqm,
                gnmkdm,
                lh,
                zcd,
                xqj,
                jcd,
            } => {
                assert_eq!(xnm, "2026");
                assert_eq!(xqm, "12");
                assert_eq!(gnmkdm, "N2156");
                assert_eq!(lh, "01");
                assert_eq!(zcd, "4");
                assert_eq!(xqj, "2");
                assert_eq!(jcd, "12");
            }
            _ => panic!("expected ProbeJwxtClassrooms"),
        }
    }

    #[test]
    fn test_schema_redaction_never_leaks_values_or_pii() {
        let payload = serde_json::json!({
            "totalCount": 42,
            "currentPage": 1,
            "hasMore": true,
            "emptyField": null,
            "secretToken": "SENSITIVE_TOKEN_VALUE",
            "studentName": "张三",
            "items": [
                {
                    "cdbh": "ROOM-302-SECRET",
                    "cdmc": "逸夫楼302",
                    "zws": 120,
                    "available": true,
                    "memo": null,
                    "tags": ["multimedia", "private-note"],
                    "meta": {
                        "owner": "李四",
                        "phone": "13800138000"
                    }
                }
            ],
            "nested": {
                "campus": "榆林学院秘密校区",
                "code": 9999
            }
        });

        let summary = summarize_json_schema(&payload);
        let rendered = serde_json::to_string_pretty(&summary).unwrap();

        // Structure and types preserved
        assert_eq!(summary["totalCount"], "number");
        assert_eq!(summary["hasMore"], "bool");
        assert_eq!(summary["emptyField"], "null");
        assert_eq!(summary["secretToken"], "string");
        assert_eq!(summary["items"]["type"], "array(1)");
        assert_eq!(summary["items"]["firstItem"]["cdbh"], "string");
        assert_eq!(summary["items"]["firstItem"]["zws"], "number");
        assert_eq!(summary["items"]["firstItem"]["available"], "bool");
        assert_eq!(summary["items"]["firstItem"]["memo"], "null");
        assert_eq!(summary["items"]["firstItem"]["tags"], "array(2)");
        assert_eq!(
            summary["items"]["firstItem"]["meta"],
            "object{owner,phone}"
        );
        assert_eq!(summary["nested"]["campus"], "string");
        assert_eq!(summary["nested"]["code"], "number");

        // Zero raw values or PII leaked
        for forbidden in [
            "42",
            "120",
            "9999",
            "true",
            "SENSITIVE_TOKEN_VALUE",
            "张三",
            "ROOM-302-SECRET",
            "逸夫楼302",
            "multimedia",
            "private-note",
            "李四",
            "13800138000",
            "榆林学院秘密校区",
        ] {
            assert!(
                !rendered.contains(forbidden),
                "schema output leaked raw value: {forbidden}\n{rendered}"
            );
        }
    }

    #[test]
    fn test_cli_parses_batch2_public_subcommands() {
        let lib_default = Cli::try_parse_from(["ylxy-cli", "library-hot"]).unwrap();
        assert!(matches!(lib_default.command, Commands::LibraryHot { live: false }));
        let lib_live = Cli::try_parse_from(["ylxy-cli", "library-hot", "--live"]).unwrap();
        assert!(matches!(lib_live.command, Commands::LibraryHot { live: true }));

        let dir_default = Cli::try_parse_from(["ylxy-cli", "campus-directory"]).unwrap();
        assert!(matches!(dir_default.command, Commands::CampusDirectory { live: false }));
        let dir_live = Cli::try_parse_from(["ylxy-cli", "campus-directory", "--live"]).unwrap();
        assert!(matches!(dir_live.command, Commands::CampusDirectory { live: true }));

        let ywtb_default = Cli::try_parse_from(["ylxy-cli", "ywtb-catalog"]).unwrap();
        assert!(matches!(ywtb_default.command, Commands::YwtbCatalog { live: false }));
        let ywtb_live = Cli::try_parse_from(["ylxy-cli", "ywtb-catalog", "--live"]).unwrap();
        assert!(matches!(ywtb_live.command, Commands::YwtbCatalog { live: true }));
    }

    #[test]
    fn test_cli_version_matches_cargo_pkg_version() {
        use clap::CommandFactory;
        assert_eq!(Cli::command().get_version(), Some(env!("CARGO_PKG_VERSION")));
    }
}
