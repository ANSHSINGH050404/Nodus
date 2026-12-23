//! Capture writes keep a recovery copy when the destination cannot be written.
use crate::{notes::NoteId, recovery::RecoveryStore};
use anyhow::Result;
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn write(
    root: &Path,
    title: &str,
    contents: &str,
    recovery: Option<&RecoveryStore>,
) -> Result<NoteId> {
    let result = (|| {
        let inbox = super::safe_join(root, Path::new("Inbox"))?;
        match fs::create_dir(&inbox) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        super::create_note_with_contents(root, Path::new("Inbox"), title, contents)
    })();
    match result {
        Ok(note) => Ok(note),
        Err(error) => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let note = NoteId::parse(format!(
                "Capture recovery {stamp}-{}.md",
                std::process::id()
            ));
            let retained = recovery
                .zip(note.as_ref())
                .is_some_and(|(store, note)| store.capture_draft(note, contents, "").is_ok());
            Err(anyhow::anyhow!(
                "{error}. {}",
                if retained {
                    "Capture text is available in Recovery and trash."
                } else {
                    "Capture text could not be written to Recovery and trash. It remains in the capture dialog."
                }
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_capture_preserves_existing_files_and_keeps_the_whole_text_in_recovery() {
        let root = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let recovery = RecoveryStore::at(root.path(), storage.path()).unwrap();
        fs::write(root.path().join("Inbox"), "existing attachment").unwrap();
        let text = "# Important\n\nA café 🙂 and **unknown Markdown**.\n";
        assert!(write(root.path(), "Important", text, Some(&recovery)).is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("Inbox")).unwrap(),
            "existing attachment"
        );
        let drafts = recovery.list_drafts().unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(recovery.read_draft(&drafts[0].id).unwrap().contents, text);
        let destination = super::super::safe_join(root.path(), drafts[0].note.as_path()).unwrap();
        assert_eq!(destination.parent(), Some(root.path()));
    }
    #[test]
    fn capture_writes_an_ordinary_note_even_if_recovery_storage_is_unavailable() {
        let root = tempfile::tempdir().unwrap();
        let note = write(root.path(), "Thought", "# Thought\n\nBody\n", None).unwrap();
        assert_eq!(note, NoteId::parse("Inbox/Thought.md").unwrap());
        assert_eq!(
            super::super::read_note(&note.to_absolute(root.path())).unwrap(),
            "# Thought\n\nBody\n"
        );
    }
}
