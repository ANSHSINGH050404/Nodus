pub mod app;
pub mod audio;
pub mod backlinks;
pub mod backup;
pub mod developer_workspace;
pub mod diagnostics;
pub mod extensions;
pub mod graph;
pub mod history;
pub mod index;
pub mod markdown;
pub mod navigation;
pub mod notes;
pub mod persistence;
pub mod plugins;
mod process;
pub mod project_views;
pub mod recovery;
pub mod search;
pub mod tags;
pub mod themes;
pub mod update;
pub mod vault_health;
pub mod workspace;

pub use index::NoteIndex;
pub use notes::{NoteBuffer, NoteId};
pub use workspace::{FileKind, FileNode, Workspace};
pub mod daily_notes;

pub mod note_rename;
pub mod preferences;

pub mod resume;
