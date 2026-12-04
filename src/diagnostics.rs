use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 256 * 1024;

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
}

fn record_in(directory: &Path, event: &str) -> Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join("app.jsonl");
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
        let _ = fs::remove_file(directory.join("app.previous.jsonl"));
        fs::rename(&path, directory.join("app.previous.jsonl"))?;
    }
    let event = Event {
        timestamp: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
        event,
    };
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    serde_json::to_writer(&mut file, &event)?;
    writeln!(file)?;
    Ok(())
}

pub fn initialize() {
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
}
