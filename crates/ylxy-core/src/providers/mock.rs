use async_trait::async_trait;

use crate::error::CoreResult;
use crate::models::{Course, Exam, LightApp, NotificationItem, Score, Term, TodoItem};
use crate::providers::{CampusProvider, ModuleFetch};
use crate::schedule::bitmap_from_range;

/// Canonical mock seed identifiers used for mode isolation and upgrade self-healing.
pub const MOCK_STUDENT_ID: &str = "2023041018";
pub const MOCK_DISPLAY_NAME: &str = "榆苑体验账号";
pub const MOCK_TERM_IDS: &[&str] = &["2026-2027-1", "2025-2026-2"];
pub const MOCK_COURSE_IDS: &[&str] = &[
    "c-os-mon",
    "c-net-mon",
    "c-rust-tue",
    "c-db-tue",
    "c-eng-wed",
    "c-oslab-wed",
    "c-netlab-wed",
    "c-ai-thu",
    "c-se-thu",
    "c-pe-fri",
    "c-db-fri",
];
pub const MOCK_SCORE_IDS: &[&str] = &[
    "s-2627-1",
    "s-2627-2",
    "s-2526-1",
    "s-2526-2",
    "s-2526-3",
    "s-2526-4",
    "s-2526-5",
    "s-2526-6",
];
pub const MOCK_EXAM_IDS: &[&str] = &["e-os", "e-net", "e-db", "e-ai"];
pub const MOCK_NOTIFICATION_IDS: &[&str] = &["n-1", "n-2", "n-3", "n-4", "n-5"];
pub const MOCK_TODO_IDS: &[&str] = &["t-1", "t-2", "t-3", "t-4"];
pub const MOCK_LIGHT_APP_IDS: &[&str] = &[
    "app-portal",
    "app-jw",
    "app-cas",
    "app-campus",
    "app-home",
    "app-ly",
];

/// Realistic offline demo provider tailored for Yulin University (`榆林学院` / `榆林大学`).
pub struct MockProvider;

#[async_trait]
impl CampusProvider for MockProvider {
    async fn check_session(&self) -> CoreResult<bool> {
        Ok(true)
    }

    async fn fetch_timetable(&self) -> CoreResult<ModuleFetch<(Vec<Term>, Vec<Course>)>> {
        let terms = vec![
            Term {
                term_id: "2026-2027-1".to_string(),
                label: "2026-2027 学年第一学期".to_string(),
                start_date: "2026-09-07".to_string(),
                total_weeks: 18,
                is_current: true,
            },
            Term {
                term_id: "2025-2026-2".to_string(),
                label: "2025-2026 学年第二学期".to_string(),
                start_date: "2026-03-02".to_string(),
                total_weeks: 18,
                is_current: false,
            },
        ];

        let cur = "2026-2027-1";
        let full = bitmap_from_range(1, 18, 1);
        let odd = bitmap_from_range(1, 17, 2);
        let even = bitmap_from_range(2, 16, 2);
        let early = bitmap_from_range(1, 12, 1);

        let courses = vec![
            Course {
                id: "c-os-mon".into(),
                term_id: cur.into(),
                name: "操作系统原理".into(),
                teacher: "张明远".into(),
                location: "逸夫楼 302".into(),
                day_of_week: 1,
                start_section: 1,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 0,
                note: "带实验指导书".into(),
            },
            Course {
                id: "c-net-mon".into(),
                term_id: cur.into(),
                name: "计算机网络".into(),
                teacher: "李晓霞".into(),
                location: "信息楼 405".into(),
                day_of_week: 1,
                start_section: 5,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 1,
                note: "".into(),
            },
            Course {
                id: "c-rust-tue".into(),
                term_id: cur.into(),
                name: "系统编程与 Rust 实践".into(),
                teacher: "王浩".into(),
                location: "工程中心 B201".into(),
                day_of_week: 2,
                start_section: 3,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 2,
                note: "上机课，自带笔记本".into(),
            },
            Course {
                id: "c-db-tue".into(),
                term_id: cur.into(),
                name: "数据库系统概论".into(),
                teacher: "陈静".into(),
                location: "逸夫楼 214".into(),
                day_of_week: 2,
                start_section: 7,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 3,
                note: "".into(),
            },
            Course {
                id: "c-eng-wed".into(),
                term_id: cur.into(),
                name: "大学英语（四）".into(),
                teacher: "赵芳".into(),
                location: "博学楼 108".into(),
                day_of_week: 3,
                start_section: 1,
                section_span: 2,
                weeks_bitmap: early,
                color_index: 4,
                note: "".into(),
            },
            Course {
                id: "c-oslab-wed".into(),
                term_id: cur.into(),
                name: "操作系统实验".into(),
                teacher: "张明远".into(),
                location: "信息楼 503".into(),
                day_of_week: 3,
                start_section: 5,
                section_span: 2,
                weeks_bitmap: odd,
                color_index: 0,
                note: "单周实验".into(),
            },
            Course {
                id: "c-netlab-wed".into(),
                term_id: cur.into(),
                name: "网络协议抓包实验".into(),
                teacher: "李晓霞".into(),
                location: "信息楼 507".into(),
                day_of_week: 3,
                start_section: 5,
                section_span: 2,
                weeks_bitmap: even,
                color_index: 1,
                note: "双周实验".into(),
            },
            Course {
                id: "c-ai-thu".into(),
                term_id: cur.into(),
                name: "机器学习导论".into(),
                teacher: "刘强".into(),
                location: "科技楼 310".into(),
                day_of_week: 4,
                start_section: 3,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 5,
                note: "".into(),
            },
            Course {
                id: "c-se-thu".into(),
                term_id: cur.into(),
                name: "软件工程".into(),
                teacher: "孙丽".into(),
                location: "博学楼 305".into(),
                day_of_week: 4,
                start_section: 9,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 6,
                note: "晚课分组讨论".into(),
            },
            Course {
                id: "c-pe-fri".into(),
                term_id: cur.into(),
                name: "体育（羽毛球）".into(),
                teacher: "周磊".into(),
                location: "体育馆 2 号场".into(),
                day_of_week: 5,
                start_section: 3,
                section_span: 2,
                weeks_bitmap: full,
                color_index: 7,
                note: "".into(),
            },
            Course {
                id: "c-db-fri".into(),
                term_id: cur.into(),
                name: "数据库课程设计答辩".into(),
                teacher: "陈静".into(),
                location: "逸夫楼 401".into(),
                day_of_week: 5,
                start_section: 7,
                section_span: 2,
                weeks_bitmap: bitmap_from_range(16, 18, 1),
                color_index: 3,
                note: "16-18 周集中答辩".into(),
            },
        ];

        Ok(ModuleFetch::Data((terms, courses)))
    }

    async fn fetch_scores(&self) -> CoreResult<ModuleFetch<Vec<Score>>> {
        Ok(ModuleFetch::Data(vec![
            Score {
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
            },
            Score {
                id: "s-2627-2".into(),
                term_id: "2026-2027-1".into(),
                course_code: "CS302".into(),
                course_name: "软件工程".into(),
                credit: 2.5,
                score_raw: "88".into(),
                score_num: Some(88.0),
                gpa_point: Some(3.7),
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-1".into(),
                term_id: "2025-2026-2".into(),
                course_code: "CS201".into(),
                course_name: "数据结构与算法".into(),
                credit: 4.0,
                score_raw: "92".into(),
                score_num: Some(92.0),
                gpa_point: Some(4.0),
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-2".into(),
                term_id: "2025-2026-2".into(),
                course_code: "CS205".into(),
                course_name: "计算机组成原理".into(),
                credit: 3.5,
                score_raw: "86".into(),
                score_num: Some(86.0),
                gpa_point: Some(3.7),
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-3".into(),
                term_id: "2025-2026-2".into(),
                course_code: "MATH202".into(),
                course_name: "概率论与数理统计".into(),
                credit: 3.0,
                score_raw: "83".into(),
                score_num: Some(83.0),
                gpa_point: Some(3.3),
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-4".into(),
                term_id: "2025-2026-2".into(),
                course_code: "GEN118".into(),
                course_name: "陕北民歌赏析".into(),
                credit: 1.5,
                score_raw: "优秀".into(),
                score_num: Some(95.0),
                gpa_point: Some(4.0),
                course_type: "通识选修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-5".into(),
                term_id: "2025-2026-2".into(),
                course_code: "ENG203".into(),
                course_name: "大学英语（三）".into(),
                credit: 2.0,
                score_raw: "79".into(),
                score_num: Some(79.0),
                gpa_point: Some(3.0),
                course_type: "必修".into(),
                is_new: false,
            },
            Score {
                id: "s-2526-6".into(),
                term_id: "2025-2026-2".into(),
                course_code: "PE201".into(),
                course_name: "体育（篮球）".into(),
                credit: 1.0,
                score_raw: "85".into(),
                score_num: Some(85.0),
                gpa_point: Some(3.7),
                course_type: "必修".into(),
                is_new: false,
            },
        ]))
    }

    async fn fetch_exams(&self) -> CoreResult<ModuleFetch<Vec<Exam>>> {
        Ok(ModuleFetch::Data(vec![
            Exam {
                id: "e-os".into(),
                term_id: "2026-2027-1".into(),
                course_name: "操作系统原理".into(),
                exam_date: "2027-01-04".into(),
                start_time: "09:00".into(),
                end_time: "11:00".into(),
                location: "逸夫楼 302".into(),
                seat_no: "23".into(),
                note: "闭卷，携带学生证与身份证".into(),
            },
            Exam {
                id: "e-net".into(),
                term_id: "2026-2027-1".into(),
                course_name: "计算机网络".into(),
                exam_date: "2027-01-06".into(),
                start_time: "14:30".into(),
                end_time: "16:30".into(),
                location: "信息楼 405".into(),
                seat_no: "11".into(),
                note: "可带无编程功能计算器".into(),
            },
            Exam {
                id: "e-db".into(),
                term_id: "2026-2027-1".into(),
                course_name: "数据库系统概论".into(),
                exam_date: "2027-01-09".into(),
                start_time: "09:00".into(),
                end_time: "11:00".into(),
                location: "博学楼 208".into(),
                seat_no: "07".into(),
                note: "闭卷".into(),
            },
            Exam {
                id: "e-ai".into(),
                term_id: "2026-2027-1".into(),
                course_name: "机器学习导论".into(),
                exam_date: "2027-01-12".into(),
                start_time: "14:30".into(),
                end_time: "16:30".into(),
                location: "科技楼 310".into(),
                seat_no: "18".into(),
                note: "开卷，仅限纸质资料".into(),
            },
        ]))
    }

    async fn fetch_notifications(&self) -> CoreResult<Vec<NotificationItem>> {
        Ok(vec![
            NotificationItem {
                id: "n-1".into(),
                source: "教务处".into(),
                category: "教务".into(),
                title: "关于 2026-2027 学年第一学期期末考试安排的通知".into(),
                summary: "请各学院同学及时核对考试时间、考场与座位号，考前 20 分钟凭有效证件入场。".into(),
                url: "https://jwc.yulinu.edu.cn".into(),
                published_at: "2026-12-27 10:30".into(),
                is_read: false,
            },
            NotificationItem {
                id: "n-2".into(),
                source: "教务处".into(),
                category: "教务".into(),
                title: "下学期通识选修课预选将于本周五开启".into(),
                summary: "第一阶段选课时间为 2027 年 1 月 1 日 09:00 至 1 月 3 日 18:00，每人限选 2 门。".into(),
                url: "https://jwc.yulinu.edu.cn".into(),
                published_at: "2026-12-26 16:15".into(),
                is_read: false,
            },
            NotificationItem {
                id: "n-3".into(),
                source: "图书馆".into(),
                category: "校内公告".into(),
                title: "期末复习周图书馆延长开放至 23:00".into(),
                summary: "自即日起至考试周结束，二至四楼自习区及电子阅览室延长开放时间。".into(),
                url: "http://newportal.yulinu.edu.cn:4106".into(),
                published_at: "2026-12-25 09:00".into(),
                is_read: true,
            },
            NotificationItem {
                id: "n-4".into(),
                source: "学生处".into(),
                category: "学工".into(),
                title: "寒假离校去向登记提醒".into(),
                summary: "请所有在校生于放假前完成离校日期、返乡交通方式及紧急联系人登记。".into(),
                url: "http://newportal.yulinu.edu.cn:4106".into(),
                published_at: "2026-12-24 14:20".into(),
                is_read: false,
            },
            NotificationItem {
                id: "n-5".into(),
                source: "后勤保障处".into(),
                category: "后勤".into(),
                title: "北区宿舍热水系统周三上午例行检修".into(),
                summary: "预计停水时段为 08:30 - 11:30，请各位同学提前储水。".into(),
                url: "http://59.75.98.24:8080".into(),
                published_at: "2026-12-23 18:00".into(),
                is_read: true,
            },
        ])
    }

    async fn fetch_todos(&self) -> CoreResult<Vec<TodoItem>> {
        Ok(vec![
            TodoItem {
                id: "t-1".into(),
                source: "学工系统".into(),
                title: "填写寒假离校去向登记表".into(),
                category: "学工".into(),
                completed: false,
                due_at: Some("2027-01-05".into()),
                target_url: "http://newportal.yulinu.edu.cn:4106".into(),
            },
            TodoItem {
                id: "t-2".into(),
                source: "教务系统".into(),
                title: "完成本学期期末教学质量评价".into(),
                category: "教务".into(),
                completed: false,
                due_at: Some("2027-01-03".into()),
                target_url: "https://jwc.yulinu.edu.cn".into(),
            },
            TodoItem {
                id: "t-3".into(),
                source: "图书馆".into(),
                title: "归还或续借《Rust 程序设计语言》".into(),
                category: "图书".into(),
                completed: false,
                due_at: Some("2027-01-10".into()),
                target_url: "http://59.75.98.24:8080".into(),
            },
            TodoItem {
                id: "t-4".into(),
                source: "实验中心".into(),
                title: "提交计算机网络抓包实验报告".into(),
                category: "课程".into(),
                completed: true,
                due_at: Some("2026-12-28".into()),
                target_url: "http://newportal.yulinu.edu.cn:4106".into(),
            },
        ])
    }

    async fn fetch_light_apps(&self) -> CoreResult<Vec<LightApp>> {
        Ok(vec![
            LightApp {
                id: "app-portal".into(),
                title: "统一门户".into(),
                category: "常用".into(),
                url: "http://newportal.yulinu.edu.cn:4106".into(),
                icon_key: "globe".into(),
                description: "榆林学院一站式服务大厅".into(),
                pinned: true,
                sort_order: 1,
            },
            LightApp {
                id: "app-jw".into(),
                title: "教务处官网".into(),
                category: "学习".into(),
                url: "https://jwc.yulinu.edu.cn".into(),
                icon_key: "book".into(),
                description: "教务公告与系统入口".into(),
                pinned: true,
                sort_order: 2,
            },
            LightApp {
                id: "app-cas".into(),
                title: "统一认证".into(),
                category: "常用".into(),
                url: "https://cas.yulinu.edu.cn/lyuapServer/login".into(),
                icon_key: "card".into(),
                description: "榆林大学 CAS 登录中心".into(),
                pinned: true,
                sort_order: 3,
            },
            LightApp {
                id: "app-campus".into(),
                title: "校内服务".into(),
                category: "学习".into(),
                url: "http://59.75.98.24:8080".into(),
                icon_key: "library".into(),
                description: "校内移动校园 Web 入口".into(),
                pinned: false,
                sort_order: 4,
            },
            LightApp {
                id: "app-home".into(),
                title: "学校官网".into(),
                category: "常用".into(),
                url: "https://www.yulinu.edu.cn".into(),
                icon_key: "calendar".into(),
                description: "榆林学院官方网站".into(),
                pinned: false,
                sort_order: 5,
            },
            LightApp {
                id: "app-ly".into(),
                title: "移动门户".into(),
                category: "常用".into(),
                url: "https://ydxy.ly-sky.com:8098".into(),
                icon_key: "mail".into(),
                description: "联奕移动校园服务页".into(),
                pinned: false,
                sort_order: 6,
            },
        ])
    }
}
