use anyhow::{Context, Result, ensure};
#[cfg(windows)]
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(windows)]
use std::path::PathBuf;
use std::{fs::File, io::Read};

pub const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(windows)]
#[derive(Debug, Serialize, Deserialize)]
pub struct Handoff {
    pub parent_pid: u32,
    pub executable: PathBuf,
    pub installer: PathBuf,
    pub sha256: String,
}

pub fn verify_file(path: &std::path::Path, expected: &str) -> Result<()> {
    ensure!(
        expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid SHA-256 checksum"
    );
    let mut file = File::open(path).context("Could not open staged installer")?;
    ensure!(
        file.metadata()?.len() <= MAX_INSTALLER_BYTES,
        "Installer exceeds size limit"
    );
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    ensure!(
        format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected),
        "Downloaded installer checksum does not match; please retry"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn altered_installer_is_rejected() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), b"abc").unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify_file(file.path(), expected).unwrap();
        std::fs::write(file.path(), b"abd").unwrap();
        assert!(verify_file(file.path(), expected).is_err());
    }
}
