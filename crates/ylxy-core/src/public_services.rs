use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

use crate::error::{CoreError, CoreResult};
use crate::models::{
    CampusContactItem, CampusDirectoryResult, FreeClassroomItem, FreeClassroomQuery,
    FreeClassroomResult, LibraryBookItem, LibraryHotBook, LibraryHotKeyword, LibraryOverview,
    LibrarySearchResult, SchoolIntroDetail, SchoolIntroModule, SchoolIntroOverview, YwtbOverview,
    YwtbServiceItem,
};

pub const LIBSP_BASE_URL: &str = "https://findyulinu.libsp.cn";
pub const LIBSP_MAPPING_PATH: &str = "findyulinu.libsp.cn";
pub const LIBSP_GROUP_CODE: &str = "201574";
pub const LIBSP_SOURCE_LABEL: &str = "findyulinu_libsp_public";

pub const CAMPUS_DIRECTORY_URL: &str =
    "https://dzbgs.yulinu.edu.cn/xingxi.jsp?urltype=news.NewsContentUrl&wbtreeid=1060&wbnewsid=5605";
pub const CAMPUS_DIRECTORY_SOURCE_LABEL: &str = "dzbgs_public";
pub const CAMPUS_DIRECTORY_CACHED_SOURCE_LABEL: &str = "dzbgs_cached";
pub const CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL: &str = "dzbgs_builtin_snapshot";

pub const YWTB_BASE_URL: &str = "http://ywtb.yulinu.edu.cn:5206";
pub const YWTB_SOURCE_LABEL: &str = "ywtb_public";

pub const SCHOOL_INTRO_BASE_URL: &str = "http://m.yulinu.edu.cn:8080";
pub const SCHOOL_INTRO_SOURCE_LABEL: &str = "ydxy_school_intro_public";
const ALLOWED_SCHOOL_INTRO_TYPES: &[&str] = &[
    "school_intro",
    "school_song",
    "school_motto",
    "school_histroy",
];

const MAX_HOT_LOANS: usize = 30;
const MAX_SEARCH_KEYWORD_CHARS: usize = 120;

/// Build a dedicated **cookie-free** HTTP/1.1 client with redirects disabled.
/// Public endpoints (`findyulinu.libsp.cn`, `dzbgs.yulinu.edu.cn`, `ywtb.yulinu.edu.cn:5206`)
/// must NEVER receive `CasClient` session cookies.
fn build_public_http_client() -> CoreResult<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .http1_only()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(CoreError::from)
}

fn libsp_headers(client: &reqwest::Client, method: reqwest::Method, url: &str) -> reqwest::RequestBuilder {
    client
        .request(method, url)
        .header("mappingPath", LIBSP_MAPPING_PATH)
        .header("groupCode", LIBSP_GROUP_CODE)
        .header("x-lang", "CHI")
        .header("content-language", "zh_CN")
        .header("Origin", LIBSP_BASE_URL)
        .header("Referer", format!("{LIBSP_BASE_URL}/"))
        .header("Accept", "application/json")
}

fn ywtb_get(client: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    client
        .get(url)
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Accept", "application/json")
}

fn val_to_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn val_to_u32(v: Option<&Value>) -> u32 {
    match v {
        Some(Value::Number(n)) => n
            .as_u64()
            .and_then(|u| u32::try_from(u).ok())
            .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u32))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u32>().unwrap_or(0),
        _ => 0,
    }
}

fn val_to_u64(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn val_to_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn check_libsp_success(val: &Value, module: &str) -> CoreResult<()> {
    if let Some(false) = val.get("success").and_then(Value::as_bool) {
        let msg = val_to_string(val.get("message"));
        return Err(CoreError::ParseChanged {
            module: module.to_string(),
            detail: if msg.is_empty() {
                "libsp 接口返回 success=false".into()
            } else {
                msg
            },
        });
    }
    Ok(())
}

fn parse_libsp_book_item(obj: &Value) -> LibraryBookItem {
    let call_no = {
        let c = val_to_string(obj.get("callNo"));
        if !c.is_empty() {
            c
        } else {
            val_to_string(obj.get("callNoOne"))
        }
    };
    let on_shelf_count = obj
        .get("onShelfCountI")
        .or_else(|| obj.get("onShelfCount"));
    let isbn = {
        let s = val_to_string(obj.get("isbn"));
        if !s.is_empty() {
            s
        } else {
            val_to_string(obj.get("isbns"))
        }
    };
    LibraryBookItem {
        record_id: val_to_string(obj.get("recordId")),
        title: val_to_string(obj.get("title")),
        author: val_to_string(obj.get("author")),
        publisher: val_to_string(obj.get("publisher")),
        isbn,
        publish_year: val_to_string(obj.get("publishYear")),
        call_no,
        physical_count: val_to_u32(obj.get("physicalCount")),
        on_shelf_count: val_to_u32(on_shelf_count),
        doc_name: val_to_string(obj.get("docName")),
        in_date: val_to_string(obj.get("inDate")),
    }
}

/// Parse `POST /find/index/getHotLoan` response. Slices `result` to top 30 items while
/// preserving `totalNum` (or full array length) as `total_hot_loans`.
pub fn parse_libsp_hot_loans(val: &Value) -> CoreResult<(usize, Vec<LibraryHotBook>)> {
    check_libsp_success(val, "library_hot_loans")?;
    let data = val.get("data").ok_or_else(|| CoreError::ParseChanged {
        module: "library_hot_loans".into(),
        detail: "缺少 data 字段".into(),
    })?;
    let result_arr = data
        .get("result")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "library_hot_loans".into(),
            detail: "缺少 data.result 数组".into(),
        })?;
    let total = data
        .get("totalNum")
        .and_then(|v| {
            let n = val_to_u64(Some(v)) as usize;
            if n > 0 { Some(n) } else { None }
        })
        .unwrap_or(result_arr.len());

    let items = result_arr
        .iter()
        .take(MAX_HOT_LOANS)
        .filter_map(|item| {
            let title = val_to_string(item.get("title"));
            if title.is_empty() {
                return None;
            }
            let loan_count = val_to_u32(item.get("loanCount").or_else(|| item.get("cnt")));
            Some(LibraryHotBook {
                record_id: val_to_string(item.get("recordId")),
                title,
                author: val_to_string(item.get("author")),
                isbn: val_to_string(item.get("isbn")),
                call_no: val_to_string(item.get("callNo")),
                publisher: val_to_string(item.get("publish").or_else(|| item.get("publisher"))),
                pub_date: val_to_string(item.get("pubDate")),
                loan_count,
                can_loan_count: val_to_u32(item.get("canLoanCount")),
                item_count: val_to_u32(item.get("itemCount")),
                loan_rate: val_to_f64(item.get("loanRate")),
            })
        })
        .collect();
    Ok((total, items))
}

/// Parse `POST /find/index/getNewBook` response.
pub fn parse_libsp_new_books(val: &Value) -> CoreResult<Vec<LibraryBookItem>> {
    check_libsp_success(val, "library_new_books")?;
    let data = val.get("data").ok_or_else(|| CoreError::ParseChanged {
        module: "library_new_books".into(),
        detail: "缺少 data 字段".into(),
    })?;
    let arr = data
        .get("searchResult")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "library_new_books".into(),
            detail: "缺少 data.searchResult 数组".into(),
        })?;
    Ok(arr
        .iter()
        .map(parse_libsp_book_item)
        .filter(|b| !b.title.is_empty())
        .collect())
}

/// Parse `POST /find/unify/search` response.
pub fn parse_libsp_search(val: &Value) -> CoreResult<(usize, Vec<LibraryBookItem>)> {
    check_libsp_success(val, "library_search")?;
    let data = val.get("data").ok_or_else(|| CoreError::ParseChanged {
        module: "library_search".into(),
        detail: "缺少 data 字段".into(),
    })?;
    let arr = data
        .get("searchResult")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "library_search".into(),
            detail: "缺少 data.searchResult 数组".into(),
        })?;
    let total = data
        .get("numFound")
        .map(|v| val_to_u64(Some(v)) as usize)
        .unwrap_or(arr.len());
    let items = arr
        .iter()
        .map(parse_libsp_book_item)
        .filter(|b| !b.title.is_empty())
        .collect();
    Ok((total, items))
}

/// Parse `GET /find/popularSearch/getTopTen` response.
pub fn parse_libsp_top_ten(val: &Value) -> CoreResult<Vec<LibraryHotKeyword>> {
    check_libsp_success(val, "library_top_ten")?;
    let arr = val
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "library_top_ten".into(),
            detail: "缺少 data 数组".into(),
        })?;
    Ok(arr
        .iter()
        .filter_map(|item| {
            let keyword = val_to_string(item.get("searchContent"));
            if keyword.is_empty() {
                return None;
            }
            Some(LibraryHotKeyword {
                keyword,
                count: val_to_u32(item.get("count")),
            })
        })
        .collect())
}

async fn post_libsp_json(client: &reqwest::Client, path: &str, body: Value) -> CoreResult<Value> {
    let url = format!("{LIBSP_BASE_URL}{path}");
    let resp = libsp_headers(client, reqwest::Method::POST, &url)
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::Network(format!("图书馆接口返回 HTTP {status}")));
    }
    resp.json::<Value>().await.map_err(CoreError::from)
}

async fn get_libsp_json(client: &reqwest::Client, path: &str) -> CoreResult<Value> {
    let url = format!("{LIBSP_BASE_URL}{path}");
    let resp = libsp_headers(client, reqwest::Method::GET, &url)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::Network(format!("图书馆接口返回 HTTP {status}")));
    }
    resp.json::<Value>().await.map_err(CoreError::from)
}

/// Fetch live unauthenticated library overview (hot loans, new books, top-10 search keywords).
pub async fn fetch_library_overview_live() -> CoreResult<LibraryOverview> {
    let client = build_public_http_client()?;
    let hot_body = json!({
        "docCodes": [],
        "libCodes": [],
        "statRange": 7,
        "page": 1,
        "rows": MAX_HOT_LOANS
    });
    let new_body = json!({
        "time": "2",
        "libCode": "",
        "docCode": "1",
        "disCode": "",
        "callNo": null,
        "searchWord": "",
        "page": 1,
        "rows": 20,
        "sortField": "in_date",
        "sortClause": "desc",
        "opacSearchLangCode": "",
        "campusId": [],
        "locationId": ""
    });

    let (hot_res, new_res, kw_res) = tokio::join!(
        post_libsp_json(&client, "/find/index/getHotLoan", hot_body),
        post_libsp_json(&client, "/find/index/getNewBook", new_body),
        get_libsp_json(&client, "/find/popularSearch/getTopTen"),
    );

    let (total_hot_loans, hot_loans) = parse_libsp_hot_loans(&hot_res?)?;
    let new_books = parse_libsp_new_books(&new_res?)?;
    let hot_keywords = parse_libsp_top_ten(&kw_res?)?;

    Ok(LibraryOverview {
        hot_loans,
        new_books,
        hot_keywords,
        total_hot_loans,
        source: LIBSP_SOURCE_LABEL.to_string(),
    })
}

/// Search the public Yulin University Library catalog (`POST /find/unify/search`).
pub async fn search_library_catalog_live(
    keyword: &str,
    page: u32,
    rows: u32,
) -> CoreResult<LibrarySearchResult> {
    let trimmed = keyword.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_SEARCH_KEYWORD_CHARS {
        return Err(CoreError::InvalidInput(format!(
            "检索关键词需为 1-{MAX_SEARCH_KEYWORD_CHARS} 个字符"
        )));
    }
    let page = page.max(1);
    let rows = rows.clamp(1, 50);

    let client = build_public_http_client()?;
    let body = json!({
        "docCode": [null],
        "searchField": "title",
        "searchFieldContent": trimmed,
        "matchMode": "2",
        "resourceType": [],
        "subject": [],
        "discode1": [],
        "publisher": [],
        "libCode": [],
        "locationId": [],
        "eCollectionIds": [],
        "curLocationId": [],
        "campusId": [],
        "kindNo": [],
        "collectionName": [],
        "author": [],
        "langCode": [],
        "countryCode": [],
        "publishBegin": null,
        "publishEnd": null,
        "coreInclude": [],
        "ddType": [],
        "verifyStatus": [],
        "group": [],
        "sortField": "relevance",
        "sortClause": "asc",
        "page": page,
        "rows": rows,
        "onlyOnShelf": null,
        "searchItems": null
    });

    let val = post_libsp_json(&client, "/find/unify/search", body).await?;
    let (total, items) = parse_libsp_search(&val)?;
    Ok(LibrarySearchResult {
        total,
        items,
        source: LIBSP_SOURCE_LABEL.to_string(),
    })
}

/// Detect any 11-digit mainland mobile phone sequence (`1[3-9]\d{9}`) as zero-PII defense-in-depth.
fn contains_mobile_number(input: &str) -> bool {
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let run = &bytes[start..i];
            if run.len() == 11 && run[0] == b'1' && (b'3'..=b'9').contains(&run[1]) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

fn clean_cell_text(raw: &str) -> String {
    raw.replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_institutional_landline(raw: &str) -> Option<String> {
    let cleaned = clean_cell_text(raw);
    if cleaned.is_empty() || contains_mobile_number(&cleaned) {
        return None;
    }
    let digits: String = cleaned.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 7 {
        return Some(format!("0912-{digits}"));
    }
    if digits.len() == 11 && digits.starts_with("0912") {
        return Some(format!("0912-{}", &digits[4..]));
    }
    None
}

/// Parse the official institutional office phone table from `dzbgs.yulinu.edu.cn`.
/// Rejects any 11-digit mobile phone pattern (`1[3-9]\d{9}`), deduplicates by `(department, phone)`,
/// and appends the two verified leadership mailboxes.
pub fn parse_campus_directory_html(html: &str) -> CoreResult<Vec<CampusContactItem>> {
    let doc = Html::parse_document(html);
    let row_sel = Selector::parse("div#vsb_content table tr")
        .map_err(|e| CoreError::ParseChanged {
            module: "campus_directory".into(),
            detail: format!("选择器解析失败: {e}"),
        })?;
    let cell_sel = Selector::parse("td").map_err(|e| CoreError::ParseChanged {
        module: "campus_directory".into(),
        detail: format!("td 选择器解析失败: {e}"),
    })?;

    let mut items = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for row in doc.select(&row_sel) {
        let cells: Vec<String> = row
            .select(&cell_sel)
            .map(|td| clean_cell_text(&td.text().collect::<String>()))
            .collect();
        if cells.len() != 2 {
            continue;
        }
        let department = cells[0].trim().to_string();
        if department.is_empty() || contains_mobile_number(&department) {
            continue;
        }
        let Some(phone) = normalize_institutional_landline(&cells[1]) else {
            continue;
        };
        let key = (department.clone(), phone.clone());
        if !seen.insert(key) {
            continue;
        }
        items.push(CampusContactItem {
            id: format!("dzbgs-{phone}-{}", items.len() + 1),
            name: department.clone(),
            department,
            phone,
            email: String::new(),
            source: CAMPUS_DIRECTORY_SOURCE_LABEL.to_string(),
        });
    }

    for (id, name, department, email) in [
        (
            "dzbgs-mailbox-shuji",
            "书记信箱",
            "党政办公室（书记信箱）",
            "shuji@yulinu.edu.cn",
        ),
        (
            "dzbgs-mailbox-yuanzhang",
            "校长信箱",
            "党政办公室（校长信箱）",
            "yuanzhang@yulinu.edu.cn",
        ),
    ] {
        items.push(CampusContactItem {
            id: id.to_string(),
            name: name.to_string(),
            department: department.to_string(),
            phone: "0912-3891714".to_string(),
            email: email.to_string(),
            source: CAMPUS_DIRECTORY_SOURCE_LABEL.to_string(),
        });
    }

    Ok(items)
}

/// Built-in snapshot of the 24 live-verified institutional office landlines from
/// `dzbgs.yulinu.edu.cn` (zero mobile numbers / zero personal PII) plus the 2 official
/// leadership mailboxes. Used as an offline/IP-gate fallback when the dynamic page returns
/// HTTP 302 -> `auth.htm` from off-campus/VPN IPs.
pub fn builtin_campus_directory_snapshot() -> CampusDirectoryResult {
    const LANDLINES: &[(&str, &str)] = &[
        ("党政办公室", "0912-3893644"),
        ("组织部", "0912-3899054"),
        ("宣传部", "0912-3896135"),
        ("纪委办公室", "0912-3896035"),
        ("学工部（学生处 武装部）", "0912-3893616"),
        ("工会", "0912-3893602"),
        ("团委", "0912-3894438"),
        ("教师工作部（人事处）", "0912-3891194"),
        ("教务处", "0912-3893617"),
        ("科研处", "0912-3893621"),
        ("发展规划处", "0912-3687201"),
        ("研究生处", "0912-3868816"),
        ("国有资产管理处", "0912-3899330"),
        ("国资处", "0912-3526381"),
        ("审计处", "0912-3893044"),
        ("财务处", "0912-3893637"),
        ("保卫处", "0912-3896769"),
        ("离退休人员工作部", "0912-3591056"),
        ("国际交流与合作处", "0912-3893982"),
        ("后勤管理处", "0912-3895950"),
        ("教师发展中心", "0912-3648519"),
        ("网络信息中心", "0912-3891660"),
        ("图书馆", "0912-3891363"),
        ("学报编辑部", "0912-3891811"),
    ];

    let mut items: Vec<CampusContactItem> = LANDLINES
        .iter()
        .enumerate()
        .map(|(idx, (department, phone))| CampusContactItem {
            id: format!("dzbgs-{phone}-{}", idx + 1),
            name: (*department).to_string(),
            department: (*department).to_string(),
            phone: (*phone).to_string(),
            email: String::new(),
            source: CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL.to_string(),
        })
        .collect();

    for (id, name, department, email) in [
        (
            "dzbgs-mailbox-shuji",
            "书记信箱",
            "党政办公室（书记信箱）",
            "shuji@yulinu.edu.cn",
        ),
        (
            "dzbgs-mailbox-yuanzhang",
            "校长信箱",
            "党政办公室（校长信箱）",
            "yuanzhang@yulinu.edu.cn",
        ),
    ] {
        items.push(CampusContactItem {
            id: id.to_string(),
            name: name.to_string(),
            department: department.to_string(),
            phone: "0912-3891714".to_string(),
            email: email.to_string(),
            source: CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL.to_string(),
        });
    }

    CampusDirectoryResult {
        items,
        source: CAMPUS_DIRECTORY_SNAPSHOT_SOURCE_LABEL.to_string(),
        source_url: CAMPUS_DIRECTORY_URL.to_string(),
    }
}

/// Fetch live public institutional phone directory from `dzbgs.yulinu.edu.cn`.
pub async fn fetch_campus_directory_live() -> CoreResult<CampusDirectoryResult> {
    let client = build_public_http_client()?;
    let resp = client
        .get(CAMPUS_DIRECTORY_URL)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await?;
    let status = resp.status();
    if status.is_redirection() {
        let loc = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if loc.to_ascii_lowercase().contains("auth.htm") {
            return Err(CoreError::Network(
                "校园黄页动态页受校内/IP 访问限制 (HTTP 302 -> auth.htm)".into(),
            ));
        }
    }
    if !status.is_success() {
        return Err(CoreError::Network(format!(
            "校园黄页页面返回 HTTP {status}"
        )));
    }
    let html = resp.text().await?;
    let items = parse_campus_directory_html(&html)?;
    Ok(CampusDirectoryResult {
        items,
        source: CAMPUS_DIRECTORY_SOURCE_LABEL.to_string(),
        source_url: CAMPUS_DIRECTORY_URL.to_string(),
    })
}

fn check_ywtb_success(val: &Value, module: &str) -> CoreResult<()> {
    if let Some(false) = val.pointer("/meta/success").and_then(Value::as_bool) {
        let msg = val_to_string(val.pointer("/meta/message"));
        return Err(CoreError::ParseChanged {
            module: module.to_string(),
            detail: if msg.is_empty() {
                "一网通办接口返回 meta.success=false".into()
            } else {
                msg
            },
        });
    }
    Ok(())
}

fn is_ywtb_placeholder(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case("string")
}

/// Parse `GET /api/swzx_wz/affairDepartment?pageNum=1&pageSize=50`.
/// Filters out placeholder `{ departmentId: "string", departmentName: "string" }`.
pub fn parse_ywtb_affair_departments(val: &Value) -> CoreResult<(usize, Vec<YwtbServiceItem>)> {
    check_ywtb_success(val, "ywtb_departments")?;
    let list = val
        .pointer("/data/list")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "ywtb_departments".into(),
            detail: "缺少 data.list 数组".into(),
        })?;

    let mut departments_count = 0usize;
    let mut services = Vec::new();
    let mut seen_ids = HashSet::new();

    for dept in list {
        let dept_id = val_to_string(dept.get("departmentId"));
        let dept_name = val_to_string(dept.get("departmentName"));
        if dept_id.is_empty()
            || dept_name.is_empty()
            || is_ywtb_placeholder(&dept_id)
            || is_ywtb_placeholder(&dept_name)
        {
            continue;
        }
        departments_count += 1;

        if let Some(affairs) = dept.get("affairs").and_then(Value::as_array) {
            for affair in affairs {
                let id = val_to_string(affair.get("id"));
                let name = val_to_string(affair.get("name"));
                if name.is_empty() || is_ywtb_placeholder(&id) || is_ywtb_placeholder(&name) {
                    continue;
                }
                let dedup_key = if !id.is_empty() {
                    id.clone()
                } else {
                    format!("{dept_name}:{name}")
                };
                if !seen_ids.insert(dedup_key) {
                    continue;
                }
                services.push(YwtbServiceItem {
                    id,
                    name,
                    department: dept_name.clone(),
                    category: "部门服务".to_string(),
                });
            }
        }
    }

    Ok((departments_count, services))
}

/// Parse `GET /api/swzx_wz/website/hot`.
pub fn parse_ywtb_hot_affairs(val: &Value) -> CoreResult<Vec<YwtbServiceItem>> {
    check_ywtb_success(val, "ywtb_hot")?;
    let list = val
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "ywtb_hot".into(),
            detail: "缺少 data 数组".into(),
        })?;

    Ok(list
        .iter()
        .filter_map(|item| {
            let id = val_to_string(item.get("id"));
            let name = val_to_string(item.get("name"));
            if name.is_empty() || is_ywtb_placeholder(&name) {
                return None;
            }
            let category = val_to_string(item.get("typeName"));
            Some(YwtbServiceItem {
                id,
                name,
                department: String::new(),
                category: if category.is_empty() {
                    "热门事项".to_string()
                } else {
                    category
                },
            })
        })
        .collect())
}

/// Parse `GET /api/swzx_wz/analyse/affair/all`. Returns `(total_handled, today_apply)`.
pub fn parse_ywtb_stats(val: &Value) -> CoreResult<(u64, u64)> {
    check_ywtb_success(val, "ywtb_stats")?;
    let data = val.get("data").ok_or_else(|| CoreError::ParseChanged {
        module: "ywtb_stats".into(),
        detail: "缺少 data 对象".into(),
    })?;
    let total_handled = val_to_u64(data.get("total"));
    let today_apply = val_to_u64(data.get("todayApply"));
    Ok((total_handled, today_apply))
}

async fn get_ywtb_json(client: &reqwest::Client, path: &str) -> CoreResult<Value> {
    let url = format!("{YWTB_BASE_URL}{path}");
    let resp = ywtb_get(client, &url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::Network(format!(
            "一网通办接口返回 HTTP {status}"
        )));
    }
    resp.json::<Value>().await.map_err(CoreError::from)
}

/// Fetch live public 一网通办 catalog, hot services, and aggregate counts.
/// Never calls the affair detail endpoint and never reads `chargeMan`.
pub async fn fetch_ywtb_catalog_live() -> CoreResult<YwtbOverview> {
    let client = build_public_http_client()?;
    let (dept_res, hot_res, stats_res) = tokio::join!(
        get_ywtb_json(&client, "/api/swzx_wz/affairDepartment?pageNum=1&pageSize=50"),
        get_ywtb_json(&client, "/api/swzx_wz/website/hot"),
        get_ywtb_json(&client, "/api/swzx_wz/analyse/affair/all"),
    );

    let (departments_count, services) = parse_ywtb_affair_departments(&dept_res?)?;
    let hot_services = parse_ywtb_hot_affairs(&hot_res?)?;
    let (total_handled, today_apply) = parse_ywtb_stats(&stats_res?)?;

    Ok(YwtbOverview {
        departments_count,
        services,
        hot_services,
        total_handled,
        today_apply,
        source: YWTB_SOURCE_LABEL.to_string(),
    })
}

/// Compute ZFSoft V9 week bitmask (`1..=30` -> `1u64 << (week - 1)`).
pub fn compute_zfsoft_week_mask(week: u8) -> CoreResult<u64> {
    if !(1..=30).contains(&week) {
        return Err(CoreError::InvalidInput(format!(
            "周次必须在 1-30 之间，收到: {week}"
        )));
    }
    Ok(1u64 << (week - 1))
}

/// Compute ZFSoft V9 class-section bitmask (non-empty, each `1..=12`).
pub fn compute_zfsoft_section_mask(sections: &[u8]) -> CoreResult<u64> {
    if sections.is_empty() {
        return Err(CoreError::InvalidInput("请至少选择一个节次".into()));
    }
    let mut mask = 0u64;
    for &s in sections {
        if !(1..=12).contains(&s) {
            return Err(CoreError::InvalidInput(format!(
                "节次必须在 1-12 之间，收到: {s}"
            )));
        }
        mask |= 1u64 << (s - 1);
    }
    Ok(mask)
}

/// Parse ZFSoft V9 `cdjy/cdjy_cxKxcdlb.html?doType=query` JSON response.
/// Live responses report the total in `totalResult`; falls back to `totalCount` then `items.len()`.
/// Accepts either numeric or string values for `totalResult`/`totalCount` and `zws`.
pub fn parse_jwxt_free_classrooms_json(val: &Value) -> CoreResult<(usize, Vec<FreeClassroomItem>)> {
    let items_arr = val
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "free_classrooms".into(),
            detail: "缺少 items 数组".into(),
        })?;
    let total = val
        .get("totalResult")
        .or_else(|| val.get("totalCount"))
        .map(|v| val_to_u64(Some(v)) as usize)
        .unwrap_or(items_arr.len());

    let items = items_arr
        .iter()
        .filter_map(|item| {
            let room_id = val_to_string(item.get("cdbh"));
            let name = val_to_string(item.get("cdmc"));
            if room_id.is_empty() && name.is_empty() {
                return None;
            }
            let building = {
                let b = val_to_string(item.get("jxlmc"));
                if !b.is_empty() {
                    b
                } else {
                    val_to_string(item.get("lh"))
                }
            };
            Some(FreeClassroomItem {
                room_id,
                name,
                building,
                campus: val_to_string(item.get("xqmc")),
                category: val_to_string(item.get("cdlbmc")),
                seats: val_to_u32(item.get("zws")),
                borrow_type: val_to_string(item.get("cdjylx")),
            })
        })
        .collect();

    Ok((total, items))
}

pub fn mock_library_overview() -> LibraryOverview {
    LibraryOverview {
        hot_loans: vec![
            LibraryHotBook {
                record_id: "mock-lib-1".into(),
                title: "深入理解计算机系统".into(),
                author: "Randal E. Bryant".into(),
                isbn: "978-7-111-54493-7".into(),
                call_no: "TP301/B915".into(),
                publisher: "机械工业出版社".into(),
                pub_date: "2016".into(),
                loan_count: 128,
                can_loan_count: 3,
                item_count: 8,
                loan_rate: 0.63,
            },
            LibraryHotBook {
                record_id: "mock-lib-2".into(),
                title: "Rust 程序设计语言".into(),
                author: "Steve Klabnik".into(),
                isbn: "978-7-121-40900-4".into(),
                call_no: "TP312.8/K63".into(),
                publisher: "电子工业出版社".into(),
                pub_date: "2021".into(),
                loan_count: 96,
                can_loan_count: 2,
                item_count: 5,
                loan_rate: 0.6,
            },
        ],
        new_books: vec![LibraryBookItem {
            record_id: "mock-new-1".into(),
            title: "操作系统导论（演示新书）".into(),
            author: "Remzi H. Arpaci-Dusseau".into(),
            publisher: "人民邮电出版社".into(),
            isbn: "978-7-115-50788-4".into(),
            publish_year: "2025".into(),
            call_no: "TP316/A772".into(),
            physical_count: 4,
            on_shelf_count: 4,
            doc_name: "中文图书".into(),
            in_date: "2026-12-15".into(),
        }],
        hot_keywords: vec![
            LibraryHotKeyword {
                keyword: "计算机".into(),
                count: 42,
            },
            LibraryHotKeyword {
                keyword: "高等数学".into(),
                count: 35,
            },
            LibraryHotKeyword {
                keyword: "数据结构".into(),
                count: 29,
            },
        ],
        total_hot_loans: 2,
        source: "mock".into(),
    }
}

pub fn mock_library_search(keyword: &str) -> LibrarySearchResult {
    let kw = keyword.trim().to_lowercase();
    let all = vec![
        LibraryBookItem {
            record_id: "mock-lib-1".into(),
            title: "深入理解计算机系统".into(),
            author: "Randal E. Bryant".into(),
            publisher: "机械工业出版社".into(),
            isbn: "978-7-111-54493-7".into(),
            publish_year: "2016".into(),
            call_no: "TP301/B915".into(),
            physical_count: 8,
            on_shelf_count: 3,
            doc_name: "中文图书".into(),
            in_date: "2025-09-01".into(),
        },
        LibraryBookItem {
            record_id: "mock-lib-2".into(),
            title: "Rust 程序设计语言".into(),
            author: "Steve Klabnik".into(),
            publisher: "电子工业出版社".into(),
            isbn: "978-7-121-40900-4".into(),
            publish_year: "2021".into(),
            call_no: "TP312.8/K63".into(),
            physical_count: 5,
            on_shelf_count: 2,
            doc_name: "中文图书".into(),
            in_date: "2026-03-10".into(),
        },
    ];
    let items: Vec<LibraryBookItem> = if kw.is_empty() {
        all
    } else {
        all.into_iter()
            .filter(|b| {
                b.title.to_lowercase().contains(&kw)
                    || b.author.to_lowercase().contains(&kw)
                    || b.publisher.to_lowercase().contains(&kw)
            })
            .collect()
    };
    let total = items.len();
    LibrarySearchResult {
        total,
        items,
        source: "mock".into(),
    }
}

pub fn mock_campus_directory() -> CampusDirectoryResult {
    CampusDirectoryResult {
        items: vec![
            CampusContactItem {
                id: "mock-dir-1".into(),
                name: "党政办公室".into(),
                department: "党政办公室".into(),
                phone: "0912-3893644".into(),
                email: String::new(),
                source: "mock".into(),
            },
            CampusContactItem {
                id: "mock-dir-2".into(),
                name: "教务处".into(),
                department: "教务处".into(),
                phone: "0912-3893617".into(),
                email: String::new(),
                source: "mock".into(),
            },
            CampusContactItem {
                id: "mock-dir-3".into(),
                name: "网络信息中心".into(),
                department: "网络信息中心".into(),
                phone: "0912-3891660".into(),
                email: String::new(),
                source: "mock".into(),
            },
            CampusContactItem {
                id: "dzbgs-mailbox-shuji".into(),
                name: "书记信箱".into(),
                department: "党政办公室（书记信箱）".into(),
                phone: "0912-3891714".into(),
                email: "shuji@yulinu.edu.cn".into(),
                source: "mock".into(),
            },
            CampusContactItem {
                id: "dzbgs-mailbox-yuanzhang".into(),
                name: "校长信箱".into(),
                department: "党政办公室（校长信箱）".into(),
                phone: "0912-3891714".into(),
                email: "yuanzhang@yulinu.edu.cn".into(),
                source: "mock".into(),
            },
        ],
        source: "mock".into(),
        source_url: CAMPUS_DIRECTORY_URL.into(),
    }
}

pub fn mock_ywtb_catalog() -> YwtbOverview {
    let services = vec![
        YwtbServiceItem {
            id: "mock-ywtb-1".into(),
            name: "教务系统".into(),
            department: "教务处".into(),
            category: "部门服务".into(),
        },
        YwtbServiceItem {
            id: "mock-ywtb-2".into(),
            name: "后勤报修系统".into(),
            department: "后勤管理处".into(),
            category: "部门服务".into(),
        },
        YwtbServiceItem {
            id: "mock-ywtb-3".into(),
            name: "图书管理系统".into(),
            department: "图书馆".into(),
            category: "部门服务".into(),
        },
    ];
    let hot_services = vec![YwtbServiceItem {
        id: "mock-ywtb-hot-1".into(),
        name: "学籍证明申请（演示）".into(),
        department: String::new(),
        category: "热门事项".into(),
    }];
    YwtbOverview {
        departments_count: 3,
        services,
        hot_services,
        total_handled: 1119,
        today_apply: 6,
        source: "mock".into(),
    }
}

pub fn mock_free_classrooms(query: &FreeClassroomQuery) -> FreeClassroomResult {
    let all = vec![
        FreeClassroomItem {
            room_id: "MOCK-YF-302".into(),
            name: "逸夫楼 302".into(),
            building: "逸夫楼".into(),
            campus: "新校区".into(),
            category: "多媒体教室".into(),
            seats: 120,
            borrow_type: "可自习".into(),
        },
        FreeClassroomItem {
            room_id: "MOCK-ZX-204".into(),
            name: "知行楼 204".into(),
            building: "知行楼".into(),
            campus: "新校区".into(),
            category: "普通教室".into(),
            seats: 80,
            borrow_type: "可自习".into(),
        },
    ];
    let building_filter = query
        .building
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let items: Vec<FreeClassroomItem> = all
        .into_iter()
        .filter(|r| match &building_filter {
            Some(f) => r.building.to_lowercase().contains(f) || r.name.to_lowercase().contains(f),
            None => true,
        })
        .collect();
    let total = items.len();
    FreeClassroomResult {
        term_xnm: query.xnm.clone().unwrap_or_else(|| "2026".into()),
        term_xqm: query.xqm.clone().unwrap_or_else(|| "3".into()),
        week: query.week,
        day_of_week: query.day_of_week,
        sections: query.sections.clone(),
        total,
        items,
        source: "mock".into(),
    }
}

fn validate_school_intro_type(module_type: &str) -> CoreResult<&'static str> {
    let norm = module_type.trim();
    ALLOWED_SCHOOL_INTRO_TYPES
        .iter()
        .copied()
        .find(|allowed| *allowed == norm)
        .ok_or_else(|| CoreError::InvalidInput(format!("不支持的学校简介模块: {norm}")))
}

fn extract_query_param(raw_url: &str, key: &str) -> Option<String> {
    let (_, query) = raw_url.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn safe_school_intro_image_url(raw: Option<&Value>) -> Option<String> {
    let id = val_to_string(raw);
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return None;
    }
    Some(format!("{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/image/{id}"))
}

/// Parse `GET /mobileapi_ydxy/open/schoolIntro/index` JSON response.
pub fn parse_school_intro_index(val: &Value) -> CoreResult<SchoolIntroOverview> {
    if val_to_string(val.get("code")) != "0" {
        let msg = val_to_string(val.get("msg"));
        return Err(CoreError::ParseChanged {
            module: "school_intro".into(),
            detail: if msg.is_empty() {
                "schoolIntro 接口返回异常状态码".into()
            } else {
                msg
            },
        });
    }
    let data = val.get("data").ok_or_else(|| CoreError::ParseChanged {
        module: "school_intro".into(),
        detail: "缺少 data 对象".into(),
    })?;
    let banner_url = safe_school_intro_image_url(data.get("banner"));
    let module_arr = data
        .get("module")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ParseChanged {
            module: "school_intro".into(),
            detail: "缺少 data.module 数组".into(),
        })?;

    let modules = module_arr
        .iter()
        .filter_map(|item| {
            let name = val_to_string(item.get("NAME"));
            let raw_url = val_to_string(item.get("URL"));
            let raw_type = extract_query_param(&raw_url, "type")?;
            let allowed_type = validate_school_intro_type(&raw_type).ok()?;
            if name.is_empty() {
                return None;
            }
            Some(SchoolIntroModule {
                module_type: allowed_type.to_string(),
                name,
                icon_url: safe_school_intro_image_url(item.get("ICON")),
                detail_url: format!(
                    "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type={allowed_type}"
                ),
            })
        })
        .collect();

    Ok(SchoolIntroOverview {
        banner_url,
        modules,
        source: SCHOOL_INTRO_SOURCE_LABEL.to_string(),
    })
}

/// Extract safe plain-text paragraphs from a public `schoolIntro/module` HTML document.
/// Strips scripts/styles/images so the UI never injects untrusted HTML via `v-html`.
pub fn parse_school_intro_module_html(module_type: &str, html: &str) -> CoreResult<SchoolIntroDetail> {
    let allowed_type = validate_school_intro_type(module_type)?;
    let doc = Html::parse_document(html);
    let title_sel = Selector::parse("title").expect("valid title selector");
    let p_sel = Selector::parse("article p, .weui-article p, section p")
        .expect("valid paragraph selector");
    let title = doc
        .select(&title_sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| match allowed_type {
            "school_intro" => "校旗".to_string(),
            "school_song" => "学校精神".to_string(),
            "school_motto" => "校训".to_string(),
            _ => "学校简介".to_string(),
        });

    let mut paragraphs = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&p_sel) {
        let text = el
            .text()
            .collect::<Vec<_>>()
            .join("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() || !seen.insert(text.clone()) {
            continue;
        }
        paragraphs.push(text);
    }

    Ok(SchoolIntroDetail {
        module_type: allowed_type.to_string(),
        title,
        paragraphs,
        detail_url: format!(
            "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type={allowed_type}"
        ),
        source: SCHOOL_INTRO_SOURCE_LABEL.to_string(),
    })
}

/// Fetch live public school-intro module index (cookie-free, no redirects).
pub async fn fetch_school_intro_live() -> CoreResult<SchoolIntroOverview> {
    let client = build_public_http_client()?;
    let url = format!("{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/index");
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::Network(format!(
            "学校简介接口返回 HTTP {status}"
        )));
    }
    let val = resp.json::<Value>().await?;
    parse_school_intro_index(&val)
}

/// Fetch and safely parse one whitelisted public school-intro module page into plain text.
pub async fn fetch_school_intro_module_live(module_type: &str) -> CoreResult<SchoolIntroDetail> {
    let allowed_type = validate_school_intro_type(module_type)?;
    let client = build_public_http_client()?;
    let url = format!(
        "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type={allowed_type}"
    );
    let resp = client
        .get(&url)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::Network(format!(
            "学校简介模块返回 HTTP {status}"
        )));
    }
    let html = resp.text().await?;
    parse_school_intro_module_html(allowed_type, &html)
}

pub fn mock_school_intro() -> SchoolIntroOverview {
    SchoolIntroOverview {
        banner_url: None,
        modules: vec![
            SchoolIntroModule {
                module_type: "school_motto".into(),
                name: "校训".into(),
                icon_url: None,
                detail_url: format!(
                    "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type=school_motto"
                ),
            },
            SchoolIntroModule {
                module_type: "school_histroy".into(),
                name: "学校简介".into(),
                icon_url: None,
                detail_url: format!(
                    "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type=school_histroy"
                ),
            },
        ],
        source: "mock".into(),
    }
}

pub fn mock_school_intro_module(module_type: &str) -> CoreResult<SchoolIntroDetail> {
    let allowed_type = validate_school_intro_type(module_type)?;
    let (title, paragraphs) = match allowed_type {
        "school_motto" => (
            "校训",
            vec![
                "读书勿忘救国 救国勿忘读书".to_string(),
                "离线演示模式：切换为实网模式可获取校方公开简介内容。".to_string(),
            ],
        ),
        "school_intro" => (
            "校旗",
            vec!["离线演示模式：校旗公开页可通过系统浏览器查看图文。".to_string()],
        ),
        "school_song" => (
            "学校精神",
            vec!["离线演示模式：切换为实网模式可获取学校精神公开内容。".to_string()],
        ),
        _ => (
            "学校简介",
            vec!["离线演示模式：切换为实网模式可获取学校简介公开内容。".to_string()],
        ),
    };
    Ok(SchoolIntroDetail {
        module_type: allowed_type.to_string(),
        title: title.to_string(),
        paragraphs,
        detail_url: format!(
            "{SCHOOL_INTRO_BASE_URL}/mobileapi_ydxy/open/schoolIntro/module?type={allowed_type}"
        ),
        source: "mock".into(),
    })
}

pub fn parse_jwxt_course_menus_html(html: &str) -> Vec<crate::models::JwxtMenuProbeItem> {
    use crate::models::JwxtMenuProbeItem;
    fn add(out: &mut Vec<JwxtMenuProbeItem>, code: &str, raw: &str, title: &str) {
        if code.is_empty() || !code.bytes().all(|b| b.is_ascii_alphanumeric()) { return; }
        let path = raw.split(['?', '#']).next().unwrap_or("").trim();
        if path.is_empty() || path.starts_with("//") || path.contains(':') || path.contains('\\')
            || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
            || path.split('/').any(|p| p == "..") { return; }
        let title = Html::parse_fragment(title).root_element().text().collect::<Vec<_>>()
            .join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        let hay = format!("{} {} {}", title, path, code).to_lowercase();
        if !["选课","开课","全校","课表","培养方案","教学任务","xsxk","zzxk","kbcx","bjkb","jxrw"]
            .iter().any(|k| hay.contains(k)) { return; }
        if !out.iter().any(|i| i.gnmkdm == code && i.path == path) {
            out.push(JwxtMenuProbeItem { gnmkdm: code.into(), title, path: path.into() });
        }
    }
    let mut out = Vec::new();
    for rest in html.split("clickMenu(").skip(1) {
        let mut input = rest.trim_start();
        let mut args = Vec::new();
        for _ in 0..3 {
            let Some(q) = input.chars().next().filter(|c| *c == '\'' || *c == '"') else { break };
            let Some(end) = input[1..].find(q) else { break };
            args.push(&input[1..1+end]);
            input = input[2+end..].trim_start();
            if !input.starts_with(',') { break; }
            input = input[1..].trim_start();
        }
        if args.len() == 3 { add(&mut out, args[0], args[1], args[2]); }
    }
    let doc = Html::parse_document(html);
    if let Ok(sel) = Selector::parse("a[href]") {
        for a in doc.select(&sel) {
            let href = a.value().attr("href").unwrap_or("");
            let Some((_, query)) = href.split_once('?') else { continue };
            if let Some(code) = query.split('&').find_map(|p| p.strip_prefix("gnmkdm=")) {
                add(&mut out, code, href, &a.text().collect::<String>());
            }
        }
    }
    out.sort_by(|a,b| a.gnmkdm.cmp(&b.gnmkdm).then(a.path.cmp(&b.path)));
    out
}
