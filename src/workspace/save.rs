//! A guarded note save that can run entirely on a worker, including index COW.
use std::{path::PathBuf, sync::Arc, time::SystemTime};

use super::{content_revision, modified_time, read_note, safe_join, write_note_if_unchanged};
use crate::{
    history::HistoryStore,
    index::{IndexRevision, SharedNoteIndex},
    markdown::WikiLink,
    notes::NoteId,
};

pub(crate) struct SaveRequest {
    pub root: PathBuf,
    pub note: NoteId,
    pub text: String,
    pub expected_revision: [u8; 32],
    pub history: HistoryStore,
    pub index: SharedNoteIndex,
}

pub(crate) struct SavedNote {
    pub revision: [u8; 32],
    pub mtime: Option<SystemTime>,
    pub base_index: IndexRevision,
    pub index: SharedNoteIndex,
    pub links: Vec<WikiLink>,
}

pub(crate) enum SaveError {
    Conflict(String),
    Storage(anyhow::Error),
}

impl SaveRequest {
    pub(crate) fn run(mut self) -> Result<SavedNote, SaveError> {
        super::fs::validate_workspace_root(&self.root).map_err(SaveError::Storage)?;
        let path = safe_join(&self.root, self.note.as_path()).map_err(SaveError::Storage)?;
        let disk = read_note(&path).map_err(SaveError::Storage)?;
        if content_revision(&disk) != self.expected_revision {
            return Err(SaveError::Conflict(disk));
        }
        if disk != self.text {
            self.history
                .capture_before_write(&self.note, &disk)
                .map_err(SaveError::Storage)?;
            if let Err(error) =
                write_note_if_unchanged(&self.root, &self.note, &self.text, self.expected_revision)
            {
                if let Ok(latest) =
                    safe_join(&self.root, self.note.as_path()).and_then(|path| read_note(&path))
                    && content_revision(&latest) != self.expected_revision
                {
                    return Err(SaveError::Conflict(latest));
                }
                return Err(SaveError::Storage(error));
            }
        }
        let revision = content_revision(&self.text);
        let mtime = modified_time(&path);
        let base_index = self.index.revision_token();
        let text: Arc<str> = Arc::from(self.text);
        let signals = crate::markdown::extract_note_signals(&text);
        let links = signals.links.clone();
        self.index.update_prepared(self.note, text, signals);
        Ok(SavedNote {
            revision,
            mtime,
            base_index,
            index: self.index,
            links,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{index::NoteIndex, workspace::atomic_write};

    #[test]
    fn worker_save_preserves_concurrent_reader_and_refuses_external_revision() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("A.md");
        atomic_write(&path, "before").unwrap();
        let note = NoteId::parse("A.md").unwrap();
        let index: SharedNoteIndex = NoteIndex::build([(note.clone(), "before".into())]).into();
        let reader = index.clone();
        let request = SaveRequest {
            root: std::fs::canonicalize(temp.path()).unwrap(),
            note: note.clone(),
            text: "after #tag".into(),
            expected_revision: content_revision("before"),
            history: HistoryStore::at(temp.path().join("history")),
            index,
        };
        let saved = match std::thread::spawn(move || request.run()).join().unwrap() {
            Ok(saved) => saved,
            Err(_) => panic!("save failed"),
        };
        assert_eq!(read_note(&path).unwrap(), "after #tag");
        assert_eq!(reader.links().source(&note), Some("before"));
        assert_eq!(saved.index.links().source(&note), Some("after #tag"));
        atomic_write(&path, "external").unwrap();
        let request = SaveRequest {
            root: std::fs::canonicalize(temp.path()).unwrap(),
            note,
            text: "must not overwrite".into(),
            expected_revision: saved.revision,
            history: HistoryStore::at(temp.path().join("history")),
            index: saved.index,
        };
        assert!(matches!(request.run(), Err(SaveError::Conflict(text)) if text == "external"));
        assert_eq!(read_note(&path).unwrap(), "external");
    }

    #[test]
    fn failed_history_capture_leaves_disk_and_reader_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("A.md");
        let history_path = temp.path().join("blocked-history");
        atomic_write(&path, "before").unwrap();
        atomic_write(&history_path, "keep").unwrap();
        let note = NoteId::parse("A.md").unwrap();
        let index: SharedNoteIndex = NoteIndex::build([(note.clone(), "before".into())]).into();
        let reader = index.clone();
        let request = SaveRequest {
            root: std::fs::canonicalize(temp.path()).unwrap(),
            note: note.clone(),
            text: "must not write".into(),
            expected_revision: content_revision("before"),
            history: HistoryStore::at(history_path),
            index,
        };
        assert!(matches!(request.run(), Err(SaveError::Storage(_))));
        assert_eq!(read_note(&path).unwrap(), "before");
        assert_eq!(reader.links().source(&note), Some("before"));
    }
}
