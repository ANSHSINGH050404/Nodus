//! Built-in plugin settings and Markdown projections. No runtime code loading.
use crate::{daily_notes::DailyDate, markdown::reading::TaskMarker};
use pulldown_cmark::{Event, Options, Parser, Tag};

use std::{
    ops::Range,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// All implementations ship with Nodus. User files can never add entries.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Kind {
    Word,
    Prompt,
    Calendar,
    Tasks,
    Board,
    Template,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Word,
        Self::Prompt,
        Self::Calendar,
        Self::Tasks,
        Self::Board,
        Self::Template,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Word => "nodus.word-count",
            Self::Prompt => "nodus.writing-prompt",
            Self::Calendar => "nodus.calendar",
            Self::Tasks => "nodus.tasks",
            Self::Board => "nodus.kanban",
            Self::Template => "nodus.advanced-templates",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Word => "Word Count",
            Self::Prompt => "Writing Prompt",
            Self::Calendar => "Calendar",
            Self::Tasks => "Tasks",
            Self::Board => "Kanban",
            Self::Template => "Advanced Templates",
        }
    }
    pub fn reads_note(self) -> bool {
        !matches!(self, Self::Calendar | Self::Prompt)
    }
    pub fn panel(self) -> bool {
        !matches!(self, Self::Word | Self::Prompt)
    }
    pub fn configurable(self) -> bool {
        matches!(self, Self::Word | Self::Prompt)
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Word => "Count words and estimate reading time for the note or selection.",
            Self::Prompt => "Cycle through writing ideas without reading your notes.",
            Self::Calendar => "Browse a month and open or create a daily note on a chosen date.",
            Self::Tasks => "Filter Markdown tasks, jump to the source and check them off.",
            Self::Board => {
                "Organize Markdown bullets under headings and move cards between columns."
            }
            Self::Template => {
                "Preview and insert a template using a custom name and UTC date or time."
            }
        }
    }
    pub fn category(self) -> &'static str {
        match self {
            Self::Word => "Statistics",
            Self::Prompt | Self::Template => "Writing",
            _ => "Planning",
        }
    }
    pub fn access(self) -> &'static str {
        match self {
            Self::Calendar => {
                "Shows daily note dates. Opening a date can create a file in the configured daily folder."
            }
            Self::Prompt => "Displays writing prompts. No access to note contents.",
            Self::Word => {
                "Reads the active note and selection, including unsaved text, to display statistics."
            }
            _ => {
                "Reads the active note and selection, including unsaved text. Editing requires a separate opt-in for the current note. Changes use normal autosave."
            }
        }
    }
    pub fn matches(self, query: &str) -> bool {
        let text = format!(
            "{} {} {} {}",
            self.label(),
            self.category(),
            self.id(),
            self.description()
        )
        .to_lowercase();
        query
            .split_whitespace()
            .all(|part| text.contains(&part.to_lowercase()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Installation {
    #[serde(alias = "updated")]
    pub expanded: bool,
    // Preserve exact path spelling on case-sensitive filesystems. The app supplies
    // only the canonical workspace root, never a note or a workspace-owned ID.
    pub workspaces: BTreeSet<String>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Plugins(pub BTreeMap<String, Installation>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Install,
    Enable,
    Disable,
    Uninstall,
    Configure(bool),
}

impl Plugins {
    pub fn entry(&self, kind: Kind) -> Option<&Installation> {
        self.0.get(kind.id())
    }
    pub fn enabled(&self, kind: Kind, root: Option<&str>) -> bool {
        self.entry(kind)
            .zip(root)
            .is_some_and(|(item, path)| item.workspaces.contains(path))
    }
    pub fn apply(&mut self, kind: Kind, change: Change, root: Option<&str>) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        let id = kind.id();
        if change == Change::Install {
            ensure!(!self.0.contains_key(id), "Already installed");
            self.0.insert(id.to_owned(), Installation::default());
            return Ok(());
        }
        let item = self.0.get_mut(id).context("Install this plugin first")?;
        match change {
            Change::Install => unreachable!(),
            Change::Enable | Change::Disable => {
                let root = root
                    .filter(|s| !s.is_empty())
                    .context("Open a workspace first")?;
                if change == Change::Enable {
                    item.workspaces.insert(root.into());
                } else {
                    item.workspaces.remove(root);
                }
            }
            Change::Uninstall => {
                self.0.remove(id);
            }
            Change::Configure(value) => {
                ensure!(kind.configurable(), "This plugin has no display options");
                item.expanded = value;
            }
        }
        Ok(())
    }
}

pub const IDEAS: [&str; 6] = [
    "What surprised you today?",
    "Describe a familiar place from memory.",
    "What question would you like to answer tomorrow?",
    "What did you change your mind about this week?",
    "Tell a story from the perspective of a lost key.",
    "What small step would make tomorrow easier?",
];

pub fn word_status(text: &str, selection: Range<usize>, characters: bool) -> String {
    let (label, source) = if selection.is_empty() {
        ("Note", text)
    } else {
        ("Selection", &text[selection])
    };
    let words = source.split_whitespace().count();
    let mut result = format!(
        "{label} · {words} {} · {} min read",
        if words == 1 { "word" } else { "words" },
        words.div_ceil(200)
    );
    if characters {
        let n = source.chars().count();
        result.push_str(&format!(
            " · {n} {}",
            if n == 1 { "character" } else { "characters" }
        ));
    }
    result
}

pub struct Task {
    pub label: String,
    pub line: usize,
    pub marker: TaskMarker,
}
pub struct Card {
    pub label: String,
    pub line: usize,
    pub movable: bool,
}
pub struct Column {
    pub title: String,
    pub line: usize,
    pub cards: Vec<Card>,
}
#[derive(Default)]
pub struct Outline {
    pub tasks: Vec<Task>,
    pub columns: Vec<Column>,
}

fn short(text: &str) -> String {
    let mut chars = text.trim().chars();
    let mut text = chars.by_ref().take(100).collect::<String>();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

impl Outline {
    pub fn parse(source: &str) -> Self {
        let mut result = Self::default();
        let lines = source.lines().collect::<Vec<_>>();
        let mut offsets = vec![0];
        offsets.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        let options = Options::ENABLE_TASKLISTS | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
        let mut depth = 0usize;
        for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
            let line = offsets.partition_point(|&offset| offset <= range.start) - 1;
            let raw = lines.get(line).copied().unwrap_or("");
            match event {
                Event::Start(tag) => {
                    match tag {
                        Tag::Heading { .. } if depth == 0 && raw.starts_with('#') => {
                            result.columns.push(Column {
                                title: short(raw.trim_start_matches('#')),
                                line,
                                cards: vec![],
                            });
                        }
                        Tag::Item if depth == 1 => {
                            if let Some(col) = result.columns.last_mut() {
                                let flat = ["- ", "* ", "+ "].iter().any(|s| raw.starts_with(*s))
                                    && !source[range].trim_end().contains(['\r', '\n']);
                                col.cards.push(Card {
                                    label: short(raw.split_once(' ').map_or(raw, |(_, body)| body)),
                                    line,
                                    movable: flat,
                                });
                            }
                        }
                        _ => {}
                    }
                    depth += 1;
                }
                Event::End(_) => depth = depth.saturating_sub(1),
                Event::TaskListMarker(checked) => {
                    let label = short(raw.get(range.end - offsets[line]..).unwrap_or(""));
                    result.tasks.push(Task {
                        label,
                        line,
                        marker: TaskMarker { range, checked },
                    });
                }
                _ => {}
            }
        }
        result
    }

    // Rotate line contents, keeping separators and the final newline exactly as found.
    // Only a plain, single-line bullet can move. Leave complex list items intact.
    pub fn move_card(
        &self,
        source: &str,
        from: usize,
        index: usize,
        to: usize,
    ) -> Option<(Range<usize>, String)> {
        let card = self.columns.get(from)?.cards.get(index)?;
        let dest = self.columns.get(to)?;
        if !card.movable || from == to {
            return None;
        }
        // A paragraph directly after the heading could turn into a lazy
        // continuation of the moved bullet. Only insert at a clear boundary.
        let after = dest.line + 1;
        let occupied = source
            .lines()
            .nth(after)
            .is_some_and(|line| !line.trim().is_empty());
        if occupied
            && !dest.cards.first().is_some_and(|c| c.line == after)
            && !self
                .columns
                .get(to + 1)
                .is_some_and(|col| col.line == after)
        {
            return None;
        }
        let start = card.line.min(dest.line + 1);
        let end = card.line.max(dest.line);
        let mut parts = Vec::new();
        let mut separators = Vec::new();
        let mut offset = 0;
        for (i, line) in source.split_inclusive('\n').enumerate().take(end + 1) {
            if i < start {
                offset += line.len();
                continue;
            }
            let body = line
                .strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line);
            parts.push(body);
            separators.push(&line[body.len()..]);
        }
        if parts.len() != end - start + 1 || parts.len() < 2 {
            return None;
        }
        if card.line < dest.line {
            parts.rotate_left(1)
        } else {
            parts.rotate_right(1)
        }
        let mut output = String::new();
        for (part, sep) in parts.into_iter().zip(separators) {
            output.push_str(part);
            output.push_str(sep);
        }
        Some((offset..offset + output.len(), output))
    }
}

#[derive(Clone, Copy)]
pub struct Clock {
    pub day: DailyDate,
    pub hour: u8,
    pub minute: u8,
}

impl Clock {
    pub fn now() -> Self {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut days = seconds / 86400;
        let mut year = 1970;
        while year < 9999 {
            let count = 337 + u64::from(crate::daily_notes::days_in_month(year, 2).unwrap_or(28));
            if days < count {
                break;
            }
            days -= count;
            year += 1;
        }
        let mut month = 1;
        while month < 12 {
            let count = u64::from(crate::daily_notes::days_in_month(year, month).unwrap_or(31));
            if days < count {
                break;
            }
            days -= count;
            month += 1;
        }
        Self {
            day: DailyDate {
                year,
                month,
                day: (days.min(30) + 1) as u8,
            },
            hour: (seconds / 3600 % 24) as u8,
            minute: (seconds / 60 % 60) as u8,
        }
    }
}

pub fn expand(source: &str, name: &str, time: Clock) -> String {
    // One pass so placeholders supplied as a name stay literal.
    let date = time.day.to_string();
    let clock = format!("{:02}:{:02}", time.hour, time.minute);
    let mut result = String::new();
    let mut tail = source;
    while let Some((before, token)) = tail.split_once("{{") {
        result.push_str(before);
        let Some((key, after)) = token.split_once("}}") else {
            result.push_str("{{");
            result.push_str(token);
            return result;
        };
        match key {
            "name" => result.push_str(name),
            "date" => result.push_str(&date),
            "year" => result.push_str(&date[..4]),
            "time" => result.push_str(&clock),
            _ => {
                result.push_str("{{");
                result.push_str(key);
                result.push_str("}}");
            }
        }
        tail = after;
    }
    result.push_str(tail);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_preserve_legacy_preferences_and_workspace_grants() {
        use Change::*;
        let mut state: Plugins = serde_json::from_str(
            r#"{"nodus.word-count":{"updated":true,"pinned":true,"workspaces":["/Notes"]}}"#,
        )
        .unwrap();
        assert!(state.entry(Kind::Word).unwrap().expanded);
        assert!(state.enabled(Kind::Word, Some("/Notes")));
        assert!(!state.enabled(Kind::Word, Some("/notes")));
        state.apply(Kind::Word, Configure(false), None).unwrap();
        let serialized = serde_json::to_string(&state).unwrap();
        assert!(!serialized.contains("updated"));
        assert!(!serialized.contains("pinned"));
        let mut state: Plugins = serde_json::from_str(&serialized).unwrap();
        assert!(!state.entry(Kind::Word).unwrap().expanded);
        assert!(state.enabled(Kind::Word, Some("/Notes")));
        state.apply(Kind::Word, Uninstall, None).unwrap();
        state.apply(Kind::Word, Install, None).unwrap();
        assert!(!state.enabled(Kind::Word, Some("/Notes")));
        assert!(state.apply(Kind::Tasks, Configure(true), None).is_err());
        state.apply(Kind::Tasks, Install, None).unwrap();
        assert!(state.apply(Kind::Tasks, Configure(true), None).is_err());
        assert!(state.apply(Kind::Tasks, Enable, None).is_err());
        state.apply(Kind::Tasks, Enable, Some("B")).unwrap();
        state.apply(Kind::Tasks, Disable, Some("B")).unwrap();
        assert!(!state.enabled(Kind::Tasks, Some("B")));
    }

    #[test]
    fn bundled_catalog_has_unique_entries_and_counts_utf8_selections() {
        assert_eq!(
            Kind::ALL
                .map(Kind::id)
                .into_iter()
                .collect::<BTreeSet<_>>()
                .len(),
            6
        );
        assert!(Kind::Template.matches("writing NAME"));
        assert_eq!(
            word_status("é 🌷", 3..7, true),
            "Selection · 1 word · 1 min read · 1 character"
        );
    }

    #[test]
    fn projection_ignores_fences_and_preserves_offsets() {
        let source = "---\na: x\n---\n## 工作\n- [ ] todo\n  - [X] nested\n\n~~~md\n# Hidden\n- [ ] nope\n~~~\n## Done\n- [x] ✓";
        let model = Outline::parse(source);
        assert_eq!(model.columns.len(), 2);
        assert_eq!(model.tasks.len(), 3);
        assert_eq!(&source[model.tasks[1].marker.range.clone()], "[X]");
        assert!(model.move_card(source, 0, 0, 1).is_none());
        assert_eq!(model.columns[0].cards.len(), 1);
    }

    #[test]
    fn moves_are_reversible_without_line_ending_changes() {
        for ending in ["", "\r\n"] {
            let original = format!(
                "---\r\na: 🌻\r\n---\r\n## Plan\r\n- [ ] first\r\n- next\r\n## Done\r\n- café{ending}"
            );
            let mut source = original.clone();
            for (from, to) in [(0, 1), (1, 0)] {
                let model = Outline::parse(&source);
                let (range, replacement) = model.move_card(&source, from, 0, to).unwrap();
                source.replace_range(range, &replacement);
                assert_eq!(
                    Outline::parse(&source).columns[to].cards[0].label,
                    "[ ] first"
                );
            }
            assert_eq!(source, original);
        }
    }

    #[test]
    fn board_does_not_absorb_a_column_description() {
        let source = "## Plan\n- first\n## Later\nThis is prose.\n";
        let board = Outline::parse(source);
        assert!(board.move_card(source, 0, 0, 1).is_none());
        let cleared = source.replace("Later\n", "Later\n\n");
        assert!(
            Outline::parse(&cleared)
                .move_card(&cleared, 0, 0, 1)
                .is_some()
        );
    }

    #[test]
    fn template_fields_are_literal_and_nonrecursive() {
        let time = Clock {
            day: DailyDate::new(2024, 2, 29).unwrap(),
            hour: 5,
            minute: 9,
        };
        assert_eq!(
            expand(
                "{{name}} {{date}} {{year}} {{time}} {{other}} {{",
                "🌷{{year}}",
                time
            ),
            "🌷{{year}} 2024-02-29 2024 05:09 {{other}} {{"
        );
    }
}
