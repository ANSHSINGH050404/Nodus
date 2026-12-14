use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        mpsc::{self, Sender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 256 * 1024;
static STARTUP: OnceLock<Instant> = OnceLock::new();
static WRITER: OnceLock<Option<Sender<String>>> = OnceLock::new();

/// Reference point for startup timing. Set once from the binary entry point.
pub fn startup_instant() -> Instant {
    *STARTUP.get_or_init(Instant::now)
}

pub fn startup_elapsed() -> Duration {
    startup_instant().elapsed()
}

pub fn directory() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("this system has no local-data directory")?
        .join("Nodus")
        .join("diagnostics"))
}

#[derive(Serialize)]
struct Event<'a> {
    timestamp: u64,
    version: &'static str,
    os: &'static str,
    architecture: &'static str,
    event: &'a str,
    // Timing metadata is optional so a plain startup event keeps its shape.
    // Values are durations and counts only; never note text or paths.
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note_count: Option<usize>,
}

fn event_json(
    event: &str,
    duration: Option<Duration>,
    note_count: Option<usize>,
) -> Result<String> {
    let event = Event {
        timestamp: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
        event,
        duration_ms: duration.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
        note_count,
    };
    Ok(serde_json::to_string(&event)?)
}

fn append_in(directory: &Path, line: &str) -> Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join("app.jsonl");
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
        let _ = fs::remove_file(directory.join("app.previous.jsonl"));
        fs::rename(&path, directory.join("app.previous.jsonl"))?;
    }
    let mut line = line.to_owned();
    line.push('\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    Ok(())
}

fn record_in(directory: &Path, event: &str) -> Result<()> {
    record_event_in(directory, event, None, None)
}

fn record_event_in(
    directory: &Path,
    event: &str,
    duration: Option<Duration>,
    note_count: Option<usize>,
) -> Result<()> {
    append_in(directory, &event_json(event, duration, note_count)?)
}

/// The writer thread is started on first use and owns all interaction
/// appends, so recording a timing never touches the UI thread's disk.
fn writer() -> Option<&'static Sender<String>> {
    WRITER
        .get_or_init(|| {
            let (sender, receiver) = mpsc::channel::<String>();
            let spawned = std::thread::Builder::new()
                .name("nodus-diagnostics".into())
                .spawn(move || {
                    for line in receiver {
                        if let Ok(directory) = directory() {
                            let _ = append_in(&directory, &line);
                        }
                    }
                });
            spawned.ok().map(|_| sender)
        })
        .as_ref()
}

/// Record an allowlisted startup or interaction timing. The optional count
/// never contains note identity, text or paths. Lines are queued to a
/// background writer; a missing writer drops the event rather than blocking
/// the interaction.
pub fn record_timing(event: &str, duration: Duration, note_count: Option<usize>) {
    if let Ok(line) = event_json(event, Some(duration), note_count)
        && let Some(writer) = writer()
    {
        let _ = writer.send(line);
    }
}

pub fn initialize() {
    STARTUP.get_or_init(Instant::now);
    if let Ok(directory) = directory() {
        let _ = record_in(&directory, "startup");
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(directory) = directory() {
            // Panic payloads can contain private note text or paths.
            let _ = record_in(&directory, "panic");
        }
        previous(info);
    }));
}

pub fn report_url() -> String {
    format!(
        "https://github.com/ANSHSINGH050404/Nodus/issues/new?template=bug_report.yml&title=Bug%20report&version={}&platform={}%20{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostics_are_local_bounded_and_contain_only_allowlisted_metadata() {
        let dir = tempfile::tempdir().unwrap();
        record_in(dir.path(), "startup").unwrap();
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("app.jsonl")).unwrap())
                .unwrap();
        assert_eq!(value["event"], "startup");
        assert_eq!(value.as_object().unwrap().len(), 5);
        fs::write(
            dir.path().join("app.jsonl"),
            vec![b'x'; MAX_LOG_BYTES as usize],
        )
        .unwrap();
        record_in(dir.path(), "panic").unwrap();
        assert!(fs::metadata(dir.path().join("app.previous.jsonl")).is_ok());
        let current = fs::read_to_string(dir.path().join("app.jsonl")).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&current).unwrap()["event"],
            "panic"
        );
    }

    #[test]
    fn timing_events_are_allowlisted_metadata_only() {
        let dir = tempfile::tempdir().unwrap();
        record_event_in(
            dir.path(),
            "workspace_scan",
            Some(Duration::from_millis(42)),
            Some(10_000),
        )
        .unwrap();
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join("app.jsonl")).unwrap())
                .unwrap();
        assert_eq!(value["event"], "workspace_scan");
        assert_eq!(value["duration_ms"], 42);
        assert_eq!(value["note_count"], 10_000);
        assert_eq!(value.as_object().unwrap().len(), 7);
        for forbidden in ["path", "title", "text", "workspace", "query"] {
            assert!(value.get(forbidden).is_none(), "{forbidden} leaked");
        }
    }
}
