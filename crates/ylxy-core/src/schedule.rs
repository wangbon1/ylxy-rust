use chrono::{Datelike, Duration, NaiveDate};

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
    let weeks: Vec<u8> = (1..=30).filter(|&w| is_active_in_week(weeks_bitmap, w)).collect();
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
pub fn courses_for_week<'a>(courses: &'a [Course], week: u8) -> Vec<&'a Course> {
    let mut out: Vec<&Course> = courses
        .iter()
        .filter(|c| is_active_in_week(c.weeks_bitmap, week))
        .collect();
    out.sort_by_key(|c| (c.day_of_week, c.start_section));
    out
}

/// Filter courses active on a specific `(week, day_of_week)`.
pub fn courses_for_day<'a>(courses: &'a [Course], week: u8, day_of_week: u8) -> Vec<&'a Course> {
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
        "X-WR-CALNAME:智慧榆苑考试安排".to_string(),
    ];

    for exam in exams {
        let date_compact = exam.exam_date.replace('-', "");
        let start_compact = exam.start_time.replace(':', "");
        let end_compact = exam.end_time.replace(':', "");
        let uid = format!("{}@ylxy-rust.local", exam.id);
        let desc = if exam.seat_no.is_empty() {
            exam.note.clone()
        } else {
            format!("座位号: {} {}", exam.seat_no, exam.note).trim().to_string()
        };

        lines.push("BEGIN:VEVENT".to_string());
        lines.push(format!("UID:{uid}"));
        lines.push(format!("DTSTART;TZID=Asia/Shanghai:{date_compact}T{start_compact}00"));
        lines.push(format!("DTEND;TZID=Asia/Shanghai:{date_compact}T{end_compact}00"));
        lines.push(format!("SUMMARY:考试：{}", escape_ics(&exam.course_name)));
        lines.push(format!("LOCATION:{}", escape_ics(&exam.location)));
        if !desc.is_empty() {
            lines.push(format!("DESCRIPTION:{}", escape_ics(&desc)));
        }
        lines.push("BEGIN:VALARM".to_string());
        lines.push("TRIGGER:-PT60M".to_string());
        lines.push("ACTION:DISPLAY".to_string());
        lines.push(format!("DESCRIPTION:即将开始：{}", escape_ics(&exam.course_name)));
        lines.push("END:VALARM".to_string());
        lines.push("END:VEVENT".to_string());
    }

    lines.push("END:VCALENDAR".to_string());
    lines.join("\r\n") + "\r\n"
}

fn escape_ics(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}
