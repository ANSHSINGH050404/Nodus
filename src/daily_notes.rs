//! Daily note preferences, calendar dates, and source-aware unfinished tasks.

use anyhow::{Result, bail};
use pulldown_cmark::{Event, Options, Parser};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fmt, ops::Range};

use crate::notes::{NoteId, is_safe_file_name};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DailyPreferences {
    pub folder: String,
    pub template: String,
}

impl Default for DailyPreferences {
    fn default() -> Self {
        Self {
            folder: "Daily".into(),
            template: String::new(),
        }
    }
}

impl DailyPreferences {
    pub fn validate(&self) -> Result<()> {
        let folder = self.folder.replace('\\', "/");
        crate::workspace::ensure_visible_destination(std::path::Path::new(&folder))?;
        if folder.is_empty()
            || folder
                .split('/')
                .any(|part| !is_safe_file_name(part) || part.ends_with([' ', '.']))
        {
            bail!("Daily note folder must be a relative folder without empty or parent components");
        }
        if self.template.len() > 256 * 1024 || self.template.contains('\0') {
            bail!("Daily note template must be valid text smaller than 256 KiB");
        }
        Ok(())
    }

    pub fn note_for_date(&self, date: DailyDate) -> Result<NoteId> {
        self.validate()?;
        NoteId::parse(format!("{}/{date}.md", self.folder.replace('\\', "/")))
            .ok_or_else(|| anyhow::anyhow!("Invalid daily note path"))
    }

    pub fn date_of(&self, note: &NoteId) -> Option<DailyDate> {
        self.validate().ok()?;
        let path = note.to_string();
        let folder = self.folder.replace('\\', "/");
        let file = path.strip_prefix(&format!("{folder}/"))?;
        if file.contains('/') {
            return None;
        }
        DailyDate::parse(file.strip_suffix(".md")?)
    }

    pub fn render_template(&self, date: DailyDate) -> Result<String> {
        self.validate()?;
        Ok(self
            .template
            .replace("{{date}}", &date.to_string())
            .replace("{{title}}", &date.to_string()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DailyDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl DailyDate {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        ((1..=9999).contains(&year) && day >= 1 && day <= days_in_month(year, month)?)
            .then_some(Self { year, month, day })
    }

    pub fn parse(text: &str) -> Option<Self> {
        if text.len() != 10
            || text.as_bytes()[4] != b'-'
            || text.as_bytes()[7] != b'-'
            || !text
                .bytes()
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        {
            return None;
        }
        Self::new(
            text[..4].parse().ok()?,
            text[5..7].parse().ok()?,
            text[8..].parse().ok()?,
        )
    }

    pub fn previous(self) -> Option<Self> {
        if self.day > 1 {
            return Self::new(self.year, self.month, self.day - 1);
        }
        let (year, month) = self.adjacent_month(-1)?;
        Self::new(year, month, days_in_month(year, month)?)
    }

    pub fn next(self) -> Option<Self> {
        if self.day < days_in_month(self.year, self.month)? {
            return Self::new(self.year, self.month, self.day + 1);
        }
        let (year, month) = self.adjacent_month(1)?;
        Self::new(year, month, 1)
    }

    pub fn adjacent_month(self, direction: i32) -> Option<(u16, u8)> {
        let index = i32::from(self.year) * 12 + i32::from(self.month) - 1 + direction;
        let year = u16::try_from(index.div_euclid(12)).ok()?;
        let month = (index.rem_euclid(12) + 1) as u8;
        Self::new(year, month, 1).map(|date| (date.year, date.month))
    }

    /// Monday-based weekday, zero for Monday.
    pub fn weekday(self) -> usize {
        let y = i32::from(self.year) - 1;
        let before_year = 365 * y + y / 4 - y / 100 + y / 400;
        let before_month: i32 = (1..self.month)
            .map(|m| i32::from(days_in_month(self.year, m).unwrap()))
            .sum();
        ((before_year + before_month + i32::from(self.day) - 1) % 7) as usize
    }
}

impl fmt::Display for DailyDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub fn days_in_month(year: u16, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(
            if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
                29
            } else {
                28
            },
        ),
        _ => None,
    }
}

/// Six Monday-first calendar weeks, including blank cells outside this month.
pub fn calendar_month(year: u16, month: u8) -> Option<Vec<Option<DailyDate>>> {
    let first = DailyDate::new(year, month, 1)?;
    let mut cells = vec![None; 42];
    for day in 1..=days_in_month(year, month)? {
        cells[first.weekday() + usize::from(day) - 1] = DailyDate::new(year, month, day);
    }
    Some(cells)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyTask {
    pub note: NoteId,
    pub date: DailyDate,
    pub line: usize,
    pub text: String,
    pub marker: Range<usize>,
    pub revision: [u8; 32],
}

pub fn unfinished_tasks(
    note: &NoteId,
    source: &str,
    preferences: &DailyPreferences,
) -> Vec<DailyTask> {
    let Some(date) = preferences.date_of(note) else {
        return Vec::new();
    };
    let body = without_frontmatter(source.strip_prefix('\u{feff}').unwrap_or(source));
    let offset = source.len() - body.len();
    let revision: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    Parser::new_ext(body, Options::ENABLE_TASKLISTS)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            if event != Event::TaskListMarker(false) {
                return None;
            }
            let raw = body.get(range.clone())?;
            let start =
                offset + range.start + raw.len() - raw.trim_start_matches([' ', '\t']).len();
            let marker = start..start + 3;
            if source.get(marker.clone()) != Some("[ ]") {
                return None;
            }
            let end = source[start..]
                .find('\n')
                .map_or(source.len(), |i| start + i);
            Some(DailyTask {
                note: note.clone(),
                date,
                line: source[..start].bytes().filter(|b| *b == b'\n').count() + 1,
                text: source[start + 3..end].trim().to_string(),
                marker,
                revision,
            })
        })
        .collect()
}

/// Validates the entire source revision before producing the single-character edit.
pub fn complete_task_edit(source: &str, task: &DailyTask) -> Result<(Range<usize>, &'static str)> {
    let revision: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    if revision != task.revision || source.get(task.marker.clone()) != Some("[ ]") {
        bail!("This daily note changed. Refresh the task list before completing the task");
    }
    Ok((task.marker.start + 1..task.marker.start + 2, "x"))
}

fn without_frontmatter(source: &str) -> &str {
    let mut lines = source.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return source;
    }
    let mut offset = source.find('\n').map_or(source.len(), |i| i + 1);
    for line in lines {
        offset += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return &source[offset..];
        }
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_handles_leap_years_boundaries_and_weekdays() {
        assert!(DailyDate::parse("1900-02-29").is_none());
        assert_eq!(
            DailyDate::parse("2000-02-29")
                .unwrap()
                .next()
                .unwrap()
                .to_string(),
            "2000-03-01"
        );
        assert_eq!(
            DailyDate::parse("2026-01-01")
                .unwrap()
                .previous()
                .unwrap()
                .to_string(),
            "2025-12-31"
        );
        assert_eq!(DailyDate::parse("2026-12-03").unwrap().weekday(), 3);
        assert!(DailyDate::parse("2026-2-03").is_none());
        assert!(DailyDate::parse("0001-01-01").unwrap().previous().is_none());
        let cells = calendar_month(2026, 2).unwrap();
        assert_eq!(cells.iter().flatten().count(), 28);
        assert_eq!(cells[6].unwrap().day, 1);
    }

    #[test]
    fn preferences_validate_paths_and_render_without_touching_existing_notes() {
        let prefs = DailyPreferences {
            folder: "Journal/Daily".into(),
            template: "# {{title}}\n{{date}}\n- [ ] Review".into(),
        };
        let date = DailyDate::parse("2026-12-03").unwrap();
        assert_eq!(
            prefs.note_for_date(date).unwrap().to_string(),
            "Journal/Daily/2026-12-03.md"
        );
        assert_eq!(
            prefs.render_template(date).unwrap(),
            "# 2026-12-03\n2026-12-03\n- [ ] Review"
        );
        for folder in [
            "../Daily",
            "/Daily",
            "C:\\Daily",
            "Daily//notes",
            "Daily/CON",
            "Daily/notes.",
        ] {
            assert!(
                DailyPreferences {
                    folder: folder.into(),
                    ..Default::default()
                }
                .validate()
                .is_err(),
                "{folder}"
            );
        }
        assert!(
            prefs
                .date_of(&NoteId::parse("Journal/Daily/nested/2026-12-03.md").unwrap())
                .is_none()
        );
    }

    #[test]
    fn tasks_preserve_source_offsets_skip_code_and_reject_stale_revisions() {
        let prefs = DailyPreferences::default();
        let note = NoteId::parse("Daily/2026-12-03.md").unwrap();
        let source = "\u{feff}---\r\n- [ ] metadata\r\n---\r\n- [ ] 同じ\r\n  - [x] done\r\n```\r\n- [ ] code\r\n```\r\n";
        let tasks = unfinished_tasks(&note, source, &prefs);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].line, 4);
        assert_eq!(tasks[0].text, "同じ");
        let (range, replacement) = complete_task_edit(source, &tasks[0]).unwrap();
        let mut edited = source.to_string();
        edited.replace_range(range, replacement);
        assert!(edited.contains("- [x] 同じ\r\n"));
        assert!(complete_task_edit(&edited, &tasks[0]).is_err());
        assert!(complete_task_edit(&format!("{source}external edit"), &tasks[0]).is_err());
        assert!(
            unfinished_tasks(
                &NoteId::parse("Project/2026-12-03.md").unwrap(),
                source,
                &prefs
            )
            .is_empty()
        );
    }

    #[test]
    fn tasks_beyond_reading_view_limit_are_included() {
        let source = format!("{}\n- [ ] late task\n", "paragraph\n\n".repeat(600));
        assert_eq!(
            unfinished_tasks(
                &NoteId::parse("Daily/2026-12-03.md").unwrap(),
                &source,
                &DailyPreferences::default()
            )
            .len(),
            1
        );
    }
}
