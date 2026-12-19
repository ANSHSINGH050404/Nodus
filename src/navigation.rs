//! Bounded navigation history, including positions for jumps within a note.

#[path = "navigation/switcher.rs"]
pub mod switcher;

use crate::{notes::NoteId, persistence::NotePosition};

#[derive(Clone, Debug, PartialEq)]
struct Visit {
    note: NoteId,
    position: Option<NotePosition>,
}

#[derive(Clone, Debug, Default)]
pub struct NavigationHistory {
    entries: Vec<Visit>,
    cursor: Option<usize>,
}

impl NavigationHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.cursor = None;
    }

    pub fn visit(&mut self, note: NoteId) {
        if self
            .cursor
            .and_then(|index| self.entries.get(index))
            .is_some_and(|visit| visit.note == note)
        {
            return;
        }
        self.push(note);
    }

    /// A deliberate section jump creates a return point even in the same note.
    /// The destination is captured once the viewport has applied its scroll.
    pub fn visit_section(&mut self, note: NoteId) {
        self.push(note);
    }

    fn push(&mut self, note: NoteId) {
        if let Some(index) = self.cursor {
            self.entries.truncate(index + 1);
        } else {
            self.entries.clear();
        }
        self.entries.push(Visit {
            note,
            position: None,
        });
        if self.entries.len() > 100 {
            self.entries.drain(0..self.entries.len() - 100);
        }
        self.cursor = Some(self.entries.len() - 1);
    }

    pub fn remember_position(&mut self, note: NoteId, position: NotePosition) {
        self.visit(note);
        if let Some(index) = self.cursor {
            self.entries[index].position = Some(position);
        }
    }

    pub fn current_position(&self) -> Option<NotePosition> {
        self.entries.get(self.cursor?)?.position
    }

    pub fn can_back(&self) -> bool {
        self.cursor.is_some_and(|index| index > 0)
    }
    pub fn can_forward(&self) -> bool {
        self.cursor
            .is_some_and(|index| index + 1 < self.entries.len())
    }

    pub fn back(&mut self) -> Option<NoteId> {
        let index = self.cursor?.checked_sub(1)?;
        self.cursor = Some(index);
        Some(self.entries[index].note.clone())
    }

    pub fn forward(&mut self) -> Option<NoteId> {
        let index = self.cursor? + 1;
        if index >= self.entries.len() {
            return None;
        }
        self.cursor = Some(index);
        Some(self.entries[index].note.clone())
    }

    pub fn remove_note(&mut self, note: &NoteId) {
        let mut entries = Vec::with_capacity(self.entries.len());
        let mut cursor = None;
        for (index, visit) in self.entries.iter().enumerate() {
            if &visit.note == note {
                continue;
            }
            if entries.last() != Some(visit) {
                entries.push(visit.clone());
            }
            if self.cursor == Some(index) {
                cursor = Some(entries.len() - 1);
            }
        }
        if cursor.is_none() && !entries.is_empty() {
            cursor = Some(entries.len() - 1);
        }
        self.entries = entries;
        self.cursor = cursor;
    }

    pub fn rename_note(&mut self, old: &NoteId, new: &NoteId) {
        for visit in &mut self.entries {
            if &visit.note == old {
                visit.note = new.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::EditorMode;

    fn note(name: &str) -> NoteId {
        NoteId::parse(name).unwrap()
    }
    fn position(cursor: usize) -> NotePosition {
        NotePosition {
            cursor,
            scroll_y: cursor as f32,
            mode: Some(EditorMode::Source),
            ..Default::default()
        }
    }

    #[test]
    fn back_and_forward_restore_distinct_sections_of_one_note() {
        let mut history = NavigationHistory::new();
        history.remember_position(note("A.md"), position(4));
        history.visit_section(note("A.md"));
        history.remember_position(note("A.md"), position(1200));
        assert_eq!(history.back(), Some(note("A.md")));
        assert_eq!(history.current_position(), Some(position(4)));
        assert_eq!(history.forward(), Some(note("A.md")));
        assert_eq!(history.current_position(), Some(position(1200)));
    }

    #[test]
    fn branch_rename_and_removal_preserve_other_section_positions() {
        let mut history = NavigationHistory::new();
        history.remember_position(note("A.md"), position(4));
        history.visit_section(note("A.md"));
        history.remember_position(note("A.md"), position(1200));
        history.visit(note("B.md"));
        history.rename_note(&note("A.md"), &note("Renamed.md"));
        history.remove_note(&note("B.md"));
        assert_eq!(history.back(), Some(note("Renamed.md")));
        assert_eq!(history.current_position(), Some(position(4)));
        history.visit(note("C.md"));
        assert!(!history.can_forward());
        assert_eq!(history.back(), Some(note("Renamed.md")));
        assert_eq!(history.current_position(), Some(position(4)));
    }

    #[test]
    fn section_history_remains_bounded_and_clear_drops_positions() {
        let mut history = NavigationHistory::new();
        for i in 0..150 {
            history.visit_section(note("A.md"));
            history.remember_position(note("A.md"), position(i));
        }
        let mut count = 1;
        while history.back().is_some() {
            count += 1;
        }
        assert_eq!(count, 100);
        assert_eq!(history.current_position(), Some(position(50)));
        history.clear();
        assert_eq!(history.current_position(), None);
        assert!(!history.can_back());
        assert!(!history.can_forward());
    }
}
