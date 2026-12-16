//! Où en est la journée, à une heure donnée.

use crate::model::Course;

pub const DAY_START: f32 = 8.0;
pub const DAY_END: f32 = 17.0;

#[derive(Clone, Debug, PartialEq)]
pub enum DayState<'a> {
    /// Aucun cours ce jour-là, ou tous annulés.
    Empty,
    Before {
        next: &'a Course,
    },
    During {
        course: &'a Course,
        left_min: u32,
    },
    Break {
        next: &'a Course,
        in_min: u32,
        label: &'static str,
    },
    Finished,
}

pub fn day_state<'a>(courses: &[&'a Course], hour: f32) -> DayState<'a> {
    let mut day: Vec<&Course> = courses.iter().copied().filter(|c| !c.canceled()).collect();
    day.sort_by_key(|c| c.start);
    if day.is_empty() {
        return DayState::Empty;
    }
    let minutes = |until: f32| ((until - hour) * 60.0).round().max(1.0) as u32;
    if let Some(course) = day.iter().find(|c| c.start_hour() <= hour && hour < c.end_hour()) {
        return DayState::During { course, left_min: minutes(course.end_hour()) };
    }
    match day.iter().position(|c| c.start_hour() > hour) {
        Some(0) => DayState::Before { next: day[0] },
        Some(i) => DayState::Break {
            next: day[i],
            in_min: minutes(day[i].start_hour()),
            label: match hour {
                h if h < 11.0 => "Pause matinale",
                h if h < 14.0 => "Pause méridienne",
                _ => "Pause de l'après-midi",
            },
        },
        None => DayState::Finished,
    }
}

/// `10.5` devient `10:30`.
pub fn clock(hour: f32) -> String {
    let minutes = (hour * 60.0).round() as u32;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

pub fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

/// Colonne et nombre de colonnes de chaque cours, pour afficher côte à côte ceux qui se chevauchent.
pub fn columns(courses: &[&Course]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..courses.len()).collect();
    order.sort_by_key(|&i| (courses[i].start, courses[i].end));
    let mut result = vec![(0, 1); courses.len()];
    let mut group: Vec<usize> = Vec::new();
    let mut ends: Vec<chrono::NaiveDateTime> = Vec::new();
    for i in order {
        let course = courses[i];
        if ends.iter().all(|end| *end <= course.start) {
            group.clear();
            ends.clear();
        }
        let column = ends.iter().position(|end| *end <= course.start).unwrap_or(ends.len());
        if column == ends.len() {
            ends.push(course.end);
        } else {
            ends[column] = course.end;
        }
        group.push(i);
        result[i].0 = column;
        for &g in &group {
            result[g].1 = ends.len();
        }
    }
    result
}
