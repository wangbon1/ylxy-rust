use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Timelike};

use crate::models::{Course, Exam, SectionTime, Term};

/// Build a bitmask for an inclusive range of teaching weeks (1..=30).
pub fn bitmap_from_range(start_week: u8, end_week: u8, step: u8) -> u32 {
    let mut mask = 0u32;
    let step = step.max(1);
    let mut w = start_week.max(1);
    while w <= end_week.min(30) {
        mask |= 1u32 << (w - 1);
        w = w.saturating_add(step);
    }
    mask
}

/// Build a bitmask from an explicit slice of teaching weeks (1..=30).
pub fn bitmap_from_weeks(weeks: &[u8]) -> u32 {
    let mut mask = 0u32;
    for &w in weeks {
        if (1..=30).contains(&w) {
            mask |= 1u32 << (w - 1);
        }
    }
    mask
}

/// Check whether a course runs during `week` (1-indexed).
pub fn is_active_in_week(weeks_bitmap: u32, week: u8) -> bool {
    if !(1..=30).contains(&week) {
        return false;
    }
    (weeks_bitmap & (1u32 << (week - 1))) != 0
}

/// Compute human-readable week expression, e.g. `1-16周` or `1-15周(单)`.
pub fn format_weeks_bitmap(weeks_bitmap: u32) -> String {
    let weeks: Vec<u8> = (1..=30)
        .filter(|&w| is_active_in_week(weeks_bitmap, w))
        .collect();
    if weeks.is_empty() {
        return "未排周次".to_string();
    }
    if weeks.len() == 1 {
        return format!("第{}周", weeks[0]);
    }
    // Check odd-only / even-only contiguous pattern
    let all_odd = weeks.iter().all(|w| w % 2 == 1);
    let all_even = weeks.iter().all(|w| w % 2 == 0);
    if (all_odd || all_even) && weeks.windows(2).all(|p| p[1] - p[0] == 2) {
        let tag = if all_odd { "单" } else { "双" };
        return format!("{}-{}周({tag})", weeks[0], weeks[weeks.len() - 1]);
    }
    // General contiguous ranges
    let mut ranges = Vec::new();
    let mut start = weeks[0];
    let mut prev = weeks[0];
    for &w in &weeks[1..] {
        if w == prev + 1 {
            prev = w;
        } else {
            ranges.push(if start == prev {
                format!("{start}")
            } else {
                format!("{start}-{prev}")
            });
            start = w;
            prev = w;
        }
    }
    ranges.push(if start == prev {
        format!("{start}")
    } else {
        format!("{start}-{prev}")
    });
    format!("{}周", ranges.join(", "))
}

/// Compute current 1-indexed teaching week for `term` relative to `today`.
/// Clamps to `1..=term.total_weeks` for UI convenience.
pub fn current_week_for_term(term: &Term, today: NaiveDate) -> u8 {
    let Ok(start) = NaiveDate::parse_from_str(&term.start_date, "%Y-%m-%d") else {
        return 1;
    };
    let days = (today - start).num_days();
    if days < 0 {
        return 1;
    }
    let week = (days / 7) + 1;
    week.clamp(1, term.total_weeks.max(1) as i64) as u8
}

/// Return date of a given `(week, day_of_week)` (1-indexed Monday=1..Sunday=7).
pub fn date_for_week_day(term: &Term, week: u8, day_of_week: u8) -> Option<NaiveDate> {
    let start = NaiveDate::parse_from_str(&term.start_date, "%Y-%m-%d").ok()?;
    let offset = (week.saturating_sub(1) as i64) * 7 + (day_of_week.saturating_sub(1) as i64);
    Some(start + Duration::days(offset))
}

/// Filter courses active in a given week.
pub fn courses_for_week(courses: &[Course], week: u8) -> Vec<&Course> {
    let mut out: Vec<&Course> = courses
        .iter()
        .filter(|c| is_active_in_week(c.weeks_bitmap, week))
        .collect();
    out.sort_by_key(|c| (c.day_of_week, c.start_section));
    out
}

/// Filter courses active on a specific `(week, day_of_week)`.
pub fn courses_for_day(courses: &[Course], week: u8, day_of_week: u8) -> Vec<&Course> {
    let mut out: Vec<&Course> = courses
        .iter()
        .filter(|c| c.day_of_week == day_of_week && is_active_in_week(c.weeks_bitmap, week))
        .collect();
    out.sort_by_key(|c| c.start_section);
    out
}

/// Detect overlapping course pairs within the same week and day.
pub fn find_conflicts(courses: &[Course], week: u8) -> Vec<(String, String)> {
    let active = courses_for_week(courses, week);
    let mut conflicts = Vec::new();
    for i in 0..active.len() {
        for j in (i + 1)..active.len() {
            let a = active[i];
            let b = active[j];
            if a.day_of_week != b.day_of_week {
                continue;
            }
            let a_end = a.start_section + a.section_span.saturating_sub(1);
            let b_end = b.start_section + b.section_span.saturating_sub(1);
            if a.start_section <= b_end && b.start_section <= a_end {
                conflicts.push((a.id.clone(), b.id.clone()));
            }
        }
    }
    conflicts
}

/// Find the next upcoming course starting after `now_hhmm` (e.g. `"09:15"`) today.
pub fn next_upcoming_course<'a>(
    courses: &'a [Course],
    term: &Term,
    today: NaiveDate,
    now_hhmm: &str,
    section_times: &[SectionTime],
) -> Option<(&'a Course, String)> {
    let week = current_week_for_term(term, today);
    let dow = today.weekday().number_from_monday() as u8;
    let day_courses = courses_for_day(courses, week, dow);
    for c in day_courses {
        if let Some(st) = section_times.iter().find(|s| s.section == c.start_section) {
            if st.start.as_str() >= now_hhmm {
                return Some((c, st.start.clone()));
            }
        }
    }
    None
}

/// Generate a standard RFC 5545 `.ics` calendar file for exams.
pub fn export_exams_to_ics(exams: &[Exam]) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//YLXY Rust//Campus Exam Schedule//ZH".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "X-WR-TIMEZONE:Asia/Shanghai".to_string(),
        "X-WR-CALNAME:智慧榆苑考试安排".to_string(),
    ];

    for exam in exams {
        let Ok(date) = NaiveDate::parse_from_str(&exam.exam_date, "%Y-%m-%d") else {
            continue;
        };
        let uid = format!("{}@ylxy-rust.local", escape_ics(&exam.id));
        let desc = if exam.seat_no.is_empty() {
            exam.note.clone()
        } else {
            format!("座位号: {} {}", exam.seat_no, exam.note)
                .trim()
                .to_string()
        };

        lines.push("BEGIN:VEVENT".to_string());
        lines.push(format!("UID:{uid}"));
        lines.push(ics_stamp());
        let start = parse_ics_time(&exam.start_time);
        let mut timed = false;
        if let Some(start) = start {
            let end = parse_ics_time(&exam.end_time)
                .filter(|end| *end > start)
                .unwrap_or_else(|| {
                    let candidate = start + Duration::hours(2);
                    if candidate <= start {
                        NaiveTime::from_hms_opt(23, 59, 0).unwrap()
                    } else {
                        candidate
                    }
                });
            if end > start {
                lines.push(format!(
                    "DTSTART;TZID=Asia/Shanghai:{}T{}",
                    date.format("%Y%m%d"),
                    start.format("%H%M%S")
                ));
                lines.push(format!(
                    "DTEND;TZID=Asia/Shanghai:{}T{}",
                    date.format("%Y%m%d"),
                    end.format("%H%M%S")
                ));
                timed = true;
            }
        }
        if !timed {
            let Some(next) = date.succ_opt() else {
                lines.pop();
                lines.pop();
                lines.pop();
                continue;
            };
            lines.push(format!("DTSTART;VALUE=DATE:{}", date.format("%Y%m%d")));
            lines.push(format!("DTEND;VALUE=DATE:{}", next.format("%Y%m%d")));
        }
        lines.push(format!("SUMMARY:考试：{}", escape_ics(&exam.course_name)));
        lines.push(format!("LOCATION:{}", escape_ics(&exam.location)));
        if !desc.is_empty() {
            lines.push(format!("DESCRIPTION:{}", escape_ics(&desc)));
        }
        if timed {
            lines.push("BEGIN:VALARM".to_string());
            lines.push("TRIGGER:-PT60M".to_string());
            lines.push("ACTION:DISPLAY".to_string());
            lines.push(format!(
                "DESCRIPTION:即将开始：{}",
                escape_ics(&exam.course_name)
            ));
            lines.push("END:VALARM".to_string());
        }
        lines.push("END:VEVENT".to_string());
    }

    lines.push("END:VCALENDAR".to_string());
    serialize_ics(&lines)
}

fn parse_ics_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(s.trim(), "%H:%M:%S"))
        .ok()
}

fn ics_stamp() -> String {
    format!("DTSTAMP:{}", chrono::Utc::now().format("%Y%m%dT%H%M%SZ"))
}

/// Export each active teaching day independently for calendar interoperability.
pub fn export_timetable_to_ics(
    term: &Term,
    courses: &[Course],
    section_times: &[SectionTime],
    remind_minutes: Option<u16>,
) -> String {
    let reminder = match remind_minutes.unwrap_or(15) {
        m @ (0 | 10 | 15 | 30) => m,
        _ => 15,
    };
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//YLXY Rust//Campus Timetable//ZH".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "X-WR-TIMEZONE:Asia/Shanghai".to_string(),
        format!("X-WR-CALNAME:{}", escape_ics(&term.label)),
    ];
    for course in courses {
        if !(1..=7).contains(&course.day_of_week) || course.section_span == 0 {
            continue;
        }
        let Some(last) = course.start_section.checked_add(course.section_span - 1) else {
            continue;
        };
        let Some(start) = section_times
            .iter()
            .find(|s| s.section == course.start_section)
            .and_then(|s| parse_ics_time(&s.start))
        else {
            continue;
        };
        let Some(end) = section_times
            .iter()
            .find(|s| s.section == last)
            .and_then(|s| parse_ics_time(&s.end))
        else {
            continue;
        };
        if end <= start || start.nanosecond() != 0 || end.nanosecond() != 0 {
            continue;
        }
        for week in 1..=term.total_weeks {
            if !is_active_in_week(course.weeks_bitmap, week) {
                continue;
            }
            let Some(date) = date_for_week_day(term, week, course.day_of_week) else {
                continue;
            };
            lines.push("BEGIN:VEVENT".to_string());
            lines.push(format!(
                "UID:tt-{}-w{week}@ylxy-rust.local",
                escape_ics(&course.id)
            ));
            lines.push(ics_stamp());
            lines.push(format!(
                "DTSTART;TZID=Asia/Shanghai:{}T{}",
                date.format("%Y%m%d"),
                start.format("%H%M%S")
            ));
            lines.push(format!(
                "DTEND;TZID=Asia/Shanghai:{}T{}",
                date.format("%Y%m%d"),
                end.format("%H%M%S")
            ));
            lines.push(format!("SUMMARY:{}", escape_ics(&course.name)));
            lines.push(format!("LOCATION:{}", escape_ics(&course.location)));
            if !course.teacher.is_empty() || !course.note.is_empty() {
                lines.push(format!(
                    "DESCRIPTION:{}",
                    escape_ics(&[course.teacher.as_str(), course.note.as_str()].into_iter().filter(|v| !v.trim().is_empty()).collect::<Vec<_>>().join("\n"))
                ));
            }
            if reminder != 0 {
                lines.push("BEGIN:VALARM".to_string());
                lines.push(format!("TRIGGER:-PT{reminder}M"));
                lines.push("ACTION:DISPLAY".to_string());
                lines.push(format!("DESCRIPTION:{}", escape_ics(&course.name)));
                lines.push("END:VALARM".to_string());
            }
            lines.push("END:VEVENT".to_string());
        }
    }
    lines.push("END:VCALENDAR".to_string());
    serialize_ics(&lines)
}

// RFC 5545 content lines are folded at 75 octets without splitting UTF-8.
fn serialize_ics(lines: &[String]) -> String {
    let mut output = String::new();
    for line in lines {
        let mut width = 0;
        for ch in line.chars() {
            if width + ch.len_utf8() > 75 {
                output.push_str("\r\n ");
                width = 1;
            }
            output.push(ch);
            width += ch.len_utf8();
        }
        output.push_str("\r\n");
    }
    output
}

fn escape_ics(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}
