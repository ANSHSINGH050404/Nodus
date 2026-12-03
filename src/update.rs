//! Release discovery and verified update downloads. Windows hands installation to
//! a separate helper after the application has saved and exited.

use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
#[cfg(windows)]
use std::path::PathBuf;
use std::{sync::Mutex, time::Duration};

#[path = "update_handoff.rs"]
mod handoff;

pub const REPO: &str = "ANSHSINGH050404/Nodus";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub checksum_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Blocking network work; callers must run this on the background executor.
pub fn check() -> Result<Option<UpdateInfo>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("Nodus/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let body = agent
        .get(&format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("Could not reach the update server")?
        .body_mut()
        .read_to_string()
        .context("Could not read the update response")?;
    parse_release(&body, current_version())
}

fn parse_release(body: &str, current: &str) -> Result<Option<UpdateInfo>> {
    let release: Release = serde_json::from_str(body).context("Invalid update response")?;
    let latest = Version::parse(release.tag_name.trim_start_matches('v'))?;
    let current = Version::parse(current)?;
    if latest <= current {
        return Ok(None);
    }

    let filename = asset_filename(&latest.to_string(), std::env::consts::OS);
    let installer_url = filename
        .as_ref()
        .and_then(|name| release.assets.iter().find(|asset| asset.name == *name))
        .map(|asset| asset.browser_download_url.clone());
    let checksum_url = filename
        .as_ref()
        .and_then(|name| {
            release
                .assets
                .iter()
                .find(|asset| asset.name == format!("{name}.sha256"))
        })
        .map(|asset| asset.browser_download_url.clone());
    if let (Some(name), Some(url)) = (&filename, &installer_url) {
        validate_asset_url(url, &latest.to_string(), name)?;
    }
    if let (Some(name), Some(url)) = (&filename, &checksum_url) {
        validate_asset_url(url, &latest.to_string(), &format!("{name}.sha256"))?;
    }

    Ok(Some(UpdateInfo {
        version: latest.to_string(),
        release_url: format!(
            "https://github.com/{}/releases/tag/{}",
            REPO, release.tag_name
        ),
        installer_url,
        checksum_url,
    }))
}

fn asset_filename(version: &str, os: &str) -> Option<String> {
    match os {
        "windows" => Some(format!("Nodus-Setup-{version}.exe")),
        "macos" => Some(format!("Nodus-{version}-macOS-universal.dmg")),
        "linux" if std::env::consts::ARCH == "x86_64" => {
            Some(format!("Nodus-{version}-Linux-x86_64.tar.gz"))
        }
        _ => None,
    }
}

fn validate_asset_url(url: &str, version: &str, filename: &str) -> Result<()> {
    let expected = format!("https://github.com/{REPO}/releases/download/v{version}/{filename}");
    ensure!(
        url == expected,
        "Update asset has an unexpected download URL"
    );
    Ok(())
}

#[derive(Debug)]
pub struct StagedUpdate {
    version: String,
    #[cfg(windows)]
    installer: PathBuf,
    #[cfg(windows)]
    sha256: String,
    directory: Mutex<Option<tempfile::TempDir>>,
    helper_process: Mutex<Option<std::process::Child>>,
}

impl StagedUpdate {
    pub fn version(&self) -> &str {
        &self.version
    }
}

impl Drop for StagedUpdate {
    fn drop(&mut self) {
        if self
            .helper_process
            .get_mut()
            .ok()
            .is_some_and(|process| process.is_some())
        {
            if let Ok(owner) = self.directory.get_mut() {
                if let Some(directory) = owner.take() {
                    let _ = directory.keep();
                }
            }
        }
    }
}

/// Blocking work; run on the background executor. Download verification finishes
/// before this returns a restartable update.
pub fn download(info: &UpdateInfo, on_progress: impl Fn(u8)) -> Result<StagedUpdate> {
    ensure!(
        cfg!(windows),
        "In-app installation is currently supported on Windows. Download this release from its release page for your platform."
    );
    Version::parse(&info.version).context("Invalid update version")?;
    let filename = format!("Nodus-Setup-{}.exe", info.version);
    let url = info
        .installer_url
        .as_deref()
        .context("This release has no installer for your platform")?;
    let checksum_url = info
        .checksum_url
        .as_deref()
        .context("This release has no checksum; download it manually from the release page")?;
    validate_asset_url(url, &info.version, &filename)?;
    validate_asset_url(checksum_url, &info.version, &format!("{filename}.sha256"))?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(15 * 60)))
        .user_agent(concat!("Nodus/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let checksum = agent
        .get(checksum_url)
        .call()?
        .body_mut()
        .with_config()
        .limit(4096)
        .read_to_string()?;
    let mut checksum_parts = checksum.split_whitespace();
    let sha256 = checksum_parts
        .next()
        .context("Empty checksum response")?
        .to_owned();
    let checksum_filename = checksum_parts
        .next()
        .context("Checksum has no filename")?
        .trim_start_matches('*');
    ensure!(
        checksum_filename == filename && checksum_parts.next().is_none(),
        "Checksum does not identify this installer"
    );
    let directory = tempfile::Builder::new().prefix("nodus-update-").tempdir()?;
    let installer = directory.path().join(&filename);
    let partial = directory.path().join("download.partial");
    let mut response = agent
        .get(url)
        .call()
        .context("Could not download the update")?;
    let length = response
        .headers()
        .get("Content-Length")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());
    if let Some(length) = length {
        ensure!(
            length > 0 && length <= handoff::MAX_INSTALLER_BYTES,
            "Invalid installer download size"
        );
    }
    let mut reader = response.body_mut().as_reader();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&partial)?;
    let mut buffer = [0; 64 * 1024];
    let mut received = 0u64;
    let mut last_progress = 0;
    on_progress(0);
    loop {
        use std::io::{Read, Write};
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        received += count as u64;
        ensure!(
            received <= handoff::MAX_INSTALLER_BYTES,
            "Installer exceeds size limit"
        );
        output.write_all(&buffer[..count])?;
        if let Some(total) = length {
            let progress = ((received.saturating_mul(100) / total).min(99)) as u8;
            if progress != last_progress {
                on_progress(progress);
                last_progress = progress;
            }
        }
    }
    ensure!(
        received > 0 && length.is_none_or(|length| length == received),
        "Installer download was incomplete"
    );
    output.sync_all()?;
    drop(output);
    handoff::verify_file(&partial, &sha256)?;
    std::fs::rename(&partial, &installer)?;
    on_progress(100);
    Ok(StagedUpdate {
        version: info.version.clone(),
        #[cfg(windows)]
        installer,
        #[cfg(windows)]
        sha256,
        directory: Mutex::new(Some(directory)),
        helper_process: Mutex::new(None),
    })
}

/// Start the helper, wait for it to capture this process handle, and transfer
/// staging ownership. The caller may quit only after success.
#[cfg(windows)]
pub fn launch_install(staged: &StagedUpdate) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let mut process = staged
        .helper_process
        .lock()
        .map_err(|_| anyhow::anyhow!("Update helper lock poisoned"))?;
    ensure!(
        process.is_none(),
        "Update helper is already waiting for Nodus to close"
    );
    let owner = staged
        .directory
        .lock()
        .map_err(|_| anyhow::anyhow!("Update staging lock poisoned"))?;
    let directory = owner
        .as_ref()
        .context("Update was already handed to the installer")?;
    handoff::verify_file(&staged.installer, &staged.sha256)?;
    let executable = std::fs::canonicalize(std::env::current_exe()?)?;
    let install_directory = executable
        .parent()
        .context("Application has no install directory")?;
    ensure!(
        install_directory.join("unins000.exe").is_file()
            && install_directory.join("unins000.dat").is_file(),
        "This is a development or portable build. Install Nodus using the Windows installer before using in-app installation."
    );
    let source = executable
        .parent()
        .context("Application has no install directory")?
        .join("nodus-updater.exe");
    ensure!(
        source.is_file(),
        "Update helper is missing. Install the latest Nodus manually once to enable in-app installation."
    );
    let helper = directory.path().join("nodus-updater.exe");
    std::fs::copy(&source, &helper)?;
    let manifest_path = directory.path().join("handoff.json");
    let manifest = handoff::Handoff {
        parent_pid: std::process::id(),
        executable,
        installer: staged.installer.clone(),
        sha256: staged.sha256.clone(),
    };
    let mut file = std::fs::File::create(&manifest_path)?;
    serde_json::to_writer(&mut file, &manifest)?;
    file.sync_all()?;
    let ready = directory.path().join("ready");
    if ready.exists() {
        std::fs::remove_file(&ready)?;
    }
    let mut child = std::process::Command::new(&helper)
        .arg(&manifest_path)
        .creation_flags(0x08000000)
        .spawn()
        .context("Could not start update helper")?;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !ready.exists() {
        if let Some(status) = child.try_wait()? {
            anyhow::bail!(
                "Update helper exited before handoff ({status}). See update-error.log in the application data folder."
            );
        }
        if std::time::Instant::now() >= deadline {
            child
                .kill()
                .context("Could not cancel timed out update helper")?;
            child.wait()?;
            anyhow::bail!("Update helper did not become ready; Nodus was left running");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    *process = Some(child);
    Ok(())
}

pub fn cancel_install(staged: &StagedUpdate) -> Result<()> {
    let mut process = staged
        .helper_process
        .lock()
        .map_err(|_| anyhow::anyhow!("Update helper lock poisoned"))?;
    if let Some(child) = process.as_mut() {
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
        child.wait()?;
    }
    *process = None;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_install(_: &StagedUpdate) -> Result<()> {
    anyhow::bail!(
        "In-app installation is currently supported on Windows. Install the package from the release page for your platform."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_assets_and_release_urls_are_exact() {
        assert_eq!(
            asset_filename("1.2.3", "windows").as_deref(),
            Some("Nodus-Setup-1.2.3.exe")
        );
        assert_eq!(
            asset_filename("1.2.3", "macos").as_deref(),
            Some("Nodus-1.2.3-macOS-universal.dmg")
        );
        assert!(asset_filename("1.2.3", "unknown").is_none());
        assert!(
            validate_asset_url(
                "https://github.com/other/repo/releases/download/v1.2.3/Nodus-Setup-1.2.3.exe",
                "1.2.3",
                "Nodus-Setup-1.2.3.exe"
            )
            .is_err()
        );
        assert!(validate_asset_url("http://github.com/ANSHSINGH050404/Nodus/releases/download/v1.2.3/Nodus-Setup-1.2.3.exe", "1.2.3", "Nodus-Setup-1.2.3.exe").is_err());
    }

    #[test]
    fn tampered_release_asset_url_is_rejected() {
        let body = r#"{"tag_name":"v1.2.3","assets":[{"name":"Nodus-Setup-1.2.3.exe","browser_download_url":"https://example.com/installer.exe"},{"name":"Nodus-1.2.3-macOS-universal.dmg","browser_download_url":"https://example.com/installer.dmg"},{"name":"Nodus-1.2.3-Linux-x86_64.tar.gz","browser_download_url":"https://example.com/installer.tar.gz"}]}"#;
        assert!(parse_release(body, "0.2.0").is_err());
    }
    #[test]
    fn newer_release_is_detected_and_errors_are_not_up_to_date() {
        let body = r#"{"tag_name":"v0.2.1","assets":[{"name":"Nodus-Setup-0.2.1.exe","browser_download_url":"https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.1/Nodus-Setup-0.2.1.exe"}]}"#;
        assert_eq!(
            parse_release(body, "0.2.0").unwrap().unwrap().version,
            "0.2.1"
        );
        assert!(parse_release(body, "0.2.1").unwrap().is_none());
        assert!(parse_release("rate limited", "0.2.0").is_err());
    }
    #[test]
    #[ignore = "requires GitHub network access"]
    fn live_update_server() {
        check().expect("real update request must succeed");
    }
}
