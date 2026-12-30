use std::collections::HashSet;

use crate::models::{GpaScale, GpaSummary, Score};

/// Convert a numeric 0..=100 score into grade point on the selected scale.
pub fn score_to_point(score: f64, scale: GpaScale) -> f64 {
    if score < 60.0 {
        return 0.0;
    }
    match scale {
        GpaScale::Standard4 => match score {
            s if s >= 90.0 => 4.0,
            s if s >= 85.0 => 3.7,
            s if s >= 82.0 => 3.3,
            s if s >= 78.0 => 3.0,
            s if s >= 75.0 => 2.7,
            s if s >= 72.0 => 2.3,
            s if s >= 68.0 => 2.0,
            s if s >= 64.0 => 1.5,
            _ => 1.0,
        },
        GpaScale::Pku4 => {
            // Classic PKU smooth formula: 4 - 3 * (100 - x)^2 / 1600
            let clamped = score.clamp(60.0, 100.0);
            let point = 4.0 - 3.0 * (100.0 - clamped).powi(2) / 1600.0;
            (point * 100.0).round() / 100.0
        }
        GpaScale::Scale5 => {
            // Common Chinese 5.0 formula: (score - 50) / 10
            let point = ((score - 50.0) / 10.0).clamp(1.0, 5.0);
            (point * 100.0).round() / 100.0
        }
    }
}

/// Parse Chinese qualitative grade strings (优秀/良好/中等/及格/不及格) into numeric approximation.
pub fn parse_raw_score(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if let Ok(n) = trimmed.parse::<f64>() {
        return Some(n);
    }
    match trimmed {
        "优秀" | "优" | "A" | "A+" => Some(95.0),
        "良好" | "良" | "B+" | "B" => Some(85.0),
        "中等" | "中" | "C+" | "C" => Some(75.0),
        "及格" | "合格" | "D" | "P" => Some(65.0),
        "不及格" | "不合格" | "F" => Some(0.0),
        _ => None,
    }
}

/// Calculate credit-weighted GPA summary, respecting excluded course IDs.
pub fn calculate_gpa(
    scores: &[Score],
    scale: GpaScale,
    excluded_ids: &HashSet<String>,
) -> GpaSummary {
    let mut weighted_points = 0.0;
    let mut weighted_scores = 0.0;
    let mut total_credits = 0.0;
    let mut passed_credits = 0.0;
    let mut course_count = 0usize;
    let mut excluded_count = 0usize;

    for s in scores {
        if excluded_ids.contains(&s.id) {
            excluded_count += 1;
            continue;
        }
        if s.credit <= 0.0 {
            continue;
        }
        let numeric = s.score_num.or_else(|| parse_raw_score(&s.score_raw));
        let Some(num) = numeric else {
            continue;
        };
        let point = if scale == GpaScale::Standard4 {
            score_to_point(num, scale)
        } else {
            score_to_point(num, scale)
        };
        weighted_points += point * s.credit;
        weighted_scores += num * s.credit;
        total_credits += s.credit;
        if num >= 60.0 {
            passed_credits += s.credit;
        }
        course_count += 1;
    }

    let gpa = if total_credits > 0.0 {
        ((weighted_points / total_credits) * 1000.0).round() / 1000.0
    } else {
        0.0
    };
    let weighted_avg_score = if total_credits > 0.0 {
        ((weighted_scores / total_credits) * 100.0).round() / 100.0
    } else {
        0.0
    };

    GpaSummary {
        scale,
        gpa,
        weighted_avg_score,
        total_credits: (total_credits * 100.0).round() / 100.0,
        passed_credits: (passed_credits * 100.0).round() / 100.0,
        course_count,
        excluded_count,
    }
}
