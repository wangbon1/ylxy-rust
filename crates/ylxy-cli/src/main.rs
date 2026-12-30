use chrono::Local;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use ylxy_core::{
    schedule::{courses_for_week, format_weeks_bitmap},
    AppService, Database, GpaScale,
};

#[derive(Parser)]
#[command(name = "ylxy-cli", about = "智慧榆苑 Rust 核心引擎调试工具")]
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
            println!("数据库: {}", boot.db_path);
            println!("当前时间: {}", Local::now().format("%Y-%m-%d %H:%M:%S"));
            println!("模式: {:?} | 已登录: {} | Cookie 数: {}", boot.auth.mode, boot.auth.logged_in, boot.auth.cookie_count);
            println!("门户地址: {}", boot.endpoints.portal_base);
            println!("校内地址: {}", boot.endpoints.campus_base);
            println!("CAS 登录: {}", boot.endpoints.cas_login_url);
            println!("白名单域名: {:?}", boot.endpoints.allowed_hosts);
        }
    }
}
