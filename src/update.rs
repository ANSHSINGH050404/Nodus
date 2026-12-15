//! Release discovery and verified update downloads. Windows hands installation to
//! a separate helper after the application has saved and exited; Linux and macOS
//! stage a generated shell script that waits for this process to exit, swaps in
//! the new payload, and relaunches the application.

use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use std::path::{Path, PathBuf};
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
    #[cfg(unix)]
    payload: PathBuf,
    #[cfg(unix)]
    dest: PathBuf,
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
    #[cfg(windows)]
    return download_windows(info, on_progress);
    #[cfg(unix)]
    return download_unix(info, on_progress);
    #[cfg(not(any(windows, unix)))]
    {
        let _ = &on_progress;
        anyhow::bail!(
            "In-app installation is not supported on this platform. Download this release from its release page."
        )
    }
}

#[cfg(windows)]
fn download_windows(info: &UpdateInfo, on_progress: impl Fn(u8)) -> Result<StagedUpdate> {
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
    let agent = update_agent();
    let sha256 = fetch_checksum(&agent, checksum_url, &filename)?;
    let directory = tempfile::Builder::new().prefix("nodus-update-").tempdir()?;
    let installer = directory.path().join(&filename);
    let partial = directory.path().join("download.partial");
    download_verified(&agent, url, &partial, &on_progress)?;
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

fn update_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(15 * 60)))
        .user_agent(concat!("Nodus/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn fetch_checksum(agent: &ureq::Agent, checksum_url: &str, filename: &str) -> Result<String> {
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
    Ok(sha256)
}

fn download_verified(
    agent: &ureq::Agent,
    url: &str,
    partial: &Path,
    on_progress: &dyn Fn(u8),
) -> Result<()> {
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
        .open(partial)?;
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
    Ok(())
}

#[cfg(any(unix, test))]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(any(unix, test))]
fn path_str(path: &Path) -> Result<&str> {
    path.to_str()
        .context("Install or staging path is not valid UTF-8")
}

#[cfg(any(unix, test))]
#[allow(dead_code)]
fn app_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|ancestor| {
            ancestor
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".app"))
        })
        .map(Path::to_path_buf)
}

#[cfg(any(unix, test))]
#[allow(dead_code)]
fn validate_tar_names(names: &[&str]) -> Result<()> {
    ensure!(!names.is_empty(), "Update package is empty");
    for name in names {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        ensure!(
            !name.starts_with('/'),
            "Update package contains an absolute path"
        );
        ensure!(
            !name.split('/').any(|part| part == ".."),
            "Update package contains a path outside its folder"
        );
    }
    Ok(())
}

#[cfg(any(unix, test))]
#[allow(dead_code)]
fn validate_tar_types(listing: &str) -> Result<()> {
    let mut saw_entry = false;
    for line in listing.lines() {
        let Some(kind) = line.chars().next() else {
            continue;
        };
        saw_entry = true;
        ensure!(
            kind != 'l' && kind != 'h',
            "Update package contains links, which are not allowed"
        );
    }
    ensure!(saw_entry, "Update package is empty");
    Ok(())
}

#[cfg(any(unix, test))]
fn swap_script_header(pid: u32, stage: &Path, log: &Path) -> Result<String> {
    ensure!(
        stage
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("nodus-update-")),
        "Unexpected update staging folder"
    );
    let log = shell_quote(path_str(log)?);
    let mut script = String::from("#!/bin/sh\n");
    script.push_str(&format!(
        "mkdir -p \"$(dirname {})\" 2>/dev/null || true\n",
        log
    ));
    script.push_str(&format!("exec >> {} 2>&1\n", log));
    script.push_str(&format!(
        "echo \"nodus update: waiting for pid {} $(date)\"\n",
        pid
    ));
    script.push_str(&format!("STAGE={}\n", shell_quote(path_str(stage)?)));
    script.push_str("cleanup() { rm -rf -- \"$STAGE\" 2>/dev/null || true; }\n");
    script.push_str("trap cleanup EXIT\n");
    script.push_str("WAITED=0\n");
    script.push_str(&format!("while kill -0 {} 2>/dev/null; do\n", pid));
    script.push_str("  WAITED=$((WAITED+1))\n");
    script.push_str(
        "  if [ \"$WAITED\" -gt 180 ]; then echo \"timed out waiting for the app to exit\"; exit 1; fi\n",
    );
    script.push_str("  sleep 1\ndone\n");
    Ok(script)
}

#[cfg(any(unix, test))]
fn build_linux_swap_script(
    payload: &Path,
    dest: &Path,
    pid: u32,
    stage: &Path,
    log: &Path,
) -> Result<String> {
    let staged_pkg = payload
        .parent()
        .context("Staged update binary has no folder")?;
    let dest_dir = dest
        .parent()
        .context("Application has no install directory")?;
    let mut script = swap_script_header(pid, stage, log)?;
    script.push_str(&format!("DEST_BIN={}\n", shell_quote(path_str(dest)?)));
    script.push_str(&format!("STAGED_BIN={}\n", shell_quote(path_str(payload)?)));
    script.push_str(&format!("DEST_DIR={}\n", shell_quote(path_str(dest_dir)?)));
    script.push_str(&format!(
        "STAGED_PKG={}\n",
        shell_quote(path_str(staged_pkg)?)
    ));
    script.push_str(
        r#"BACKUP="${DEST_BIN}.update-backup"
rm -f -- "$BACKUP"
mv -- "$DEST_BIN" "$BACKUP" || exit 1
if ! cp -- "$STAGED_BIN" "$DEST_BIN.new"; then
  mv -- "$BACKUP" "$DEST_BIN" || true
  exit 1
fi
chmod 755 "$DEST_BIN.new" || { rm -f -- "$DEST_BIN.new"; mv -- "$BACKUP" "$DEST_BIN" || true; exit 1; }
mv -- "$DEST_BIN.new" "$DEST_BIN" || { mv -- "$BACKUP" "$DEST_BIN" || true; exit 1; }
if [ -d "$STAGED_PKG/licenses" ]; then
  rm -rf -- "$DEST_DIR/licenses.update-new" 2>/dev/null || true
  if cp -R -- "$STAGED_PKG/licenses" "$DEST_DIR/licenses.update-new" 2>/dev/null; then
    if rm -rf -- "$DEST_DIR/licenses" && mv -- "$DEST_DIR/licenses.update-new" "$DEST_DIR/licenses"; then
      echo "licenses updated"
    fi
  fi
fi
for f in README.txt runtime-requirements.txt; do
  if [ -f "$STAGED_PKG/$f" ]; then cp -- "$STAGED_PKG/$f" "$DEST_DIR/$f" 2>/dev/null || true; fi
done
nohup "$DEST_BIN" >/dev/null 2>&1 &
NEW_PID=$!
sleep 3
if kill -0 "$NEW_PID" 2>/dev/null; then
  rm -f -- "$BACKUP"
  echo "nodus update applied; new binary is running"
  exit 0
fi
echo "new binary exited immediately; restoring the previous binary"
rm -f -- "$DEST_BIN"
if mv -- "$BACKUP" "$DEST_BIN"; then
  nohup "$DEST_BIN" >/dev/null 2>&1 &
fi
exit 1
"#,
    );
    Ok(script)
}

#[cfg(any(unix, test))]
fn build_macos_swap_script(
    payload: &Path,
    dest: &Path,
    pid: u32,
    stage: &Path,
    log: &Path,
) -> Result<String> {
    let mut script = swap_script_header(pid, stage, log)?;
    script.push_str(&format!("DEST_APP={}\n", shell_quote(path_str(dest)?)));
    script.push_str(&format!("STAGED_APP={}\n", shell_quote(path_str(payload)?)));
    script.push_str(
        r#"BACKUP_APP="${DEST_APP}.update-backup"
rm -rf -- "$BACKUP_APP" 2>/dev/null || true
mv -- "$DEST_APP" "$BACKUP_APP" || exit 1
if ! ditto "$STAGED_APP" "$DEST_APP"; then
  echo "copying the new app failed; restoring the previous app"
  rm -rf -- "$DEST_APP" 2>/dev/null || true
  mv -- "$BACKUP_APP" "$DEST_APP" || true
  exit 1
fi
if ! open "$DEST_APP"; then
  echo "launching the new app failed; restoring the previous app"
  rm -rf -- "$DEST_APP" 2>/dev/null || true
  mv -- "$BACKUP_APP" "$DEST_APP" || true
  open "$DEST_APP" || true
  exit 1
fi
rm -rf -- "$BACKUP_APP" 2>/dev/null || true
echo "nodus update applied"
exit 0
"#,
    );
    Ok(script)
}

#[cfg(unix)]
fn run_command(program: &str, args: &[&str]) -> Result<std::process::Output> {
    std::process::Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("Could not run {program}"))
}

#[cfg(unix)]
fn run_checked(program: &str, args: &[&str]) -> Result<()> {
    let output = run_command(program, args)?;
    ensure!(
        output.status.success(),
        "{program} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

#[cfg(unix)]
#[allow(dead_code)]
fn run_output_text(program: &str, args: &[&str]) -> Result<String> {
    let output = run_command(program, args)?;
    ensure!(
        output.status.success(),
        "{program} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    String::from_utf8(output.stdout).with_context(|| format!("{program} output was not UTF-8"))
}

#[cfg(unix)]
#[allow(dead_code)]
fn regular_file_no_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
}

#[cfg(any(target_os = "macos", test))]
#[allow(dead_code)]
fn bundle_has_executable(app: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(app.join("Contents").join("MacOS")) else {
        return false;
    };
    entries.filter_map(|entry| entry.ok()).any(|entry| {
        entry
            .file_type()
            .is_ok_and(|kind| kind.is_file() && !kind.is_symlink())
    })
}

#[cfg(unix)]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".nodus-update-probe-{}", std::process::id()));
    let created = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe);
    match created {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "linux")]
fn update_dest() -> Result<PathBuf> {
    Ok(std::fs::canonicalize(std::env::current_exe()?)?)
}

#[cfg(target_os = "macos")]
fn update_dest() -> Result<PathBuf> {
    let executable = std::fs::canonicalize(std::env::current_exe()?)?;
    app_bundle_from_exe(&executable).context(
        "In-app update requires an installed Nodus.app bundle. Download the update manually from the release page.",
    )
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn update_dest() -> Result<PathBuf> {
    anyhow::bail!(
        "In-app installation is not supported on this platform. Download this release from its release page."
    )
}

#[cfg(target_os = "linux")]
fn extract_payload(stage: &Path, archive: &Path) -> Result<PathBuf> {
    let archive = path_str(archive)?;
    let names = run_output_text("tar", &["-tzf", archive])?;
    let name_list: Vec<&str> = names.lines().collect();
    validate_tar_names(&name_list)?;
    let verbose = run_output_text("tar", &["-tvzf", archive])?;
    validate_tar_types(&verbose)?;
    let extract_dir = stage.join("extract");
    std::fs::create_dir_all(&extract_dir)?;
    run_checked("tar", &["-xzf", archive, "-C", path_str(&extract_dir)?])?;
    let binary = extract_dir.join("Nodus").join("nodus");
    ensure!(
        regular_file_no_symlink(&binary),
        "Update package does not contain the Nodus binary"
    );
    let root = std::fs::canonicalize(&extract_dir)?;
    let canonical = std::fs::canonicalize(&binary)?;
    ensure!(
        canonical.starts_with(&root),
        "Update package binary escapes the staging folder"
    );
    ensure!(
        canonical.metadata()?.len() <= handoff::MAX_INSTALLER_BYTES,
        "Update package binary is too large"
    );
    Ok(binary)
}

#[cfg(target_os = "macos")]
fn extract_payload(stage: &Path, archive: &Path) -> Result<PathBuf> {
    let mount = stage.join("dmg-mount");
    std::fs::create_dir_all(&mount)?;
    let mounted = run_checked(
        "hdiutil",
        &[
            "attach",
            "-nobrowse",
            "-readonly",
            "-mountpoint",
            path_str(&mount)?,
            path_str(archive)?,
        ],
    );
    let result = mounted.and_then(|()| extract_macos_app(&mount, stage));
    let _ = run_command("hdiutil", &["detach", path_str(&mount).unwrap_or("")]);
    let _ = std::fs::remove_dir_all(&mount);
    result
}

#[cfg(target_os = "macos")]
fn extract_macos_app(mount: &Path, stage: &Path) -> Result<PathBuf> {
    let mut source = None;
    for entry in std::fs::read_dir(mount)? {
        let entry = entry?;
        if entry.file_name().to_str() == Some("Nodus.app")
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            source = Some(entry.path());
            break;
        }
    }
    let source = source.context("Update package does not contain Nodus.app")?;
    ensure!(
        bundle_has_executable(&source),
        "Nodus.app in the update package has no executable"
    );
    let payload = stage.join("Nodus.app");
    run_checked("ditto", &[path_str(&source)?, path_str(&payload)?])?;
    ensure!(
        bundle_has_executable(&payload),
        "Staged Nodus.app is incomplete"
    );
    Ok(payload)
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn extract_payload(_stage: &Path, _archive: &Path) -> Result<PathBuf> {
    anyhow::bail!(
        "In-app installation is not supported on this platform. Download this release from its release page."
    )
}

#[cfg(unix)]
fn download_unix(info: &UpdateInfo, on_progress: impl Fn(u8)) -> Result<StagedUpdate> {
    Version::parse(&info.version).context("Invalid update version")?;
    let filename = asset_filename(&info.version, std::env::consts::OS)
        .context("This release has no package for this platform")?;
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
    let dest = update_dest()?;
    let dest_parent = dest
        .parent()
        .context("Application has no install directory")?
        .to_path_buf();
    ensure!(
        dir_is_writable(&dest_parent),
        "Nodus cannot write to its install folder ({}), so it cannot update itself. Download the update manually from {}",
        dest_parent.display(),
        info.release_url
    );
    let agent = update_agent();
    let sha256 = fetch_checksum(&agent, checksum_url, &filename)?;
    let directory = tempfile::Builder::new().prefix("nodus-update-").tempdir()?;
    let archive = directory.path().join(&filename);
    let partial = directory.path().join("download.partial");
    download_verified(&agent, url, &partial, &on_progress)?;
    handoff::verify_file(&partial, &sha256)?;
    std::fs::rename(&partial, &archive)?;
    let payload = extract_payload(directory.path(), &archive)?;
    let _ = std::fs::remove_file(&archive);
    on_progress(100);
    Ok(StagedUpdate {
        version: info.version.clone(),
        payload,
        dest,
        directory: Mutex::new(Some(directory)),
        helper_process: Mutex::new(None),
    })
}

#[cfg(unix)]
fn validate_staged_payload(payload: &Path) -> Result<()> {
    let metadata =
        std::fs::symlink_metadata(payload).context("Staged update payload is missing")?;
    ensure!(
        !metadata.file_type().is_symlink(),
        "Staged update payload is a symlink"
    );
    #[cfg(target_os = "linux")]
    ensure!(
        metadata.is_file() && metadata.len() > 0,
        "Staged Nodus binary is incomplete"
    );
    #[cfg(target_os = "macos")]
    ensure!(
        metadata.is_dir() && bundle_has_executable(payload),
        "Staged Nodus.app is incomplete"
    );
    Ok(())
}

#[cfg(unix)]
fn update_log_path(stage: &Path) -> PathBuf {
    if let Some(dir) = dirs::data_local_dir() {
        let candidate = dir.join("Nodus").join("update-error.log");
        if candidate
            .parent()
            .is_some_and(|parent| std::fs::create_dir_all(parent).is_ok())
        {
            return candidate;
        }
    }
    stage.join("update-error.log")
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

#[cfg(unix)]
pub fn launch_install(staged: &StagedUpdate) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    let mut process = staged
        .helper_process
        .lock()
        .map_err(|_| anyhow::anyhow!("Update helper lock poisoned"))?;
    ensure!(
        process.is_none(),
        "Update helper is already waiting for Nodus to close"
    );
    validate_staged_payload(&staged.payload)?;
    let stage = {
        let owner = staged
            .directory
            .lock()
            .map_err(|_| anyhow::anyhow!("Update staging lock poisoned"))?;
        owner
            .as_ref()
            .context("Update was already handed to the installer")?
            .path()
            .to_path_buf()
    };
    let log = update_log_path(&stage);
    let script_text = match std::env::consts::OS {
        "linux" => build_linux_swap_script(
            &staged.payload,
            &staged.dest,
            std::process::id(),
            &stage,
            &log,
        )?,
        "macos" => build_macos_swap_script(
            &staged.payload,
            &staged.dest,
            std::process::id(),
            &stage,
            &log,
        )?,
        _ => anyhow::bail!(
            "In-app installation is not supported on this platform. Install the package from the release page for your platform."
        ),
    };
    let script_path = stage.join("update.sh");
    std::fs::write(&script_path, script_text)?;
    std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755))?;
    let directory = {
        let mut owner = staged
            .directory
            .lock()
            .map_err(|_| anyhow::anyhow!("Update staging lock poisoned"))?;
        owner
            .take()
            .context("Update was already handed to the installer")?
    };
    std::mem::forget(directory);
    let mut child = std::process::Command::new("/bin/sh")
        .arg(&script_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .context("Could not start update helper")?;
    *process = Some(child);
    Ok(())
}

#[cfg(not(any(windows, unix)))]
pub fn launch_install(_: &StagedUpdate) -> Result<()> {
    anyhow::bail!(
        "In-app installation is not supported on this platform. Install the package from the release page for your platform."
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
    fn shell_quoting_escapes_spaces_and_quotes() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("/A B/Nodus.app"), "'/A B/Nodus.app'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn app_bundle_resolution_from_executable() {
        assert_eq!(
            app_bundle_from_exe(Path::new("/Applications/Nodus.app/Contents/MacOS/Nodus")),
            Some(PathBuf::from("/Applications/Nodus.app"))
        );
        assert!(app_bundle_from_exe(Path::new("/usr/bin/nodus")).is_none());
    }

    #[test]
    fn tar_package_validation_rejects_traversal_and_links() {
        validate_tar_names(&["Nodus/", "Nodus/nodus"]).unwrap();
        assert!(validate_tar_names(&["../evil"]).is_err());
        assert!(validate_tar_names(&["Nodus/../../evil"]).is_err());
        assert!(validate_tar_names(&["/etc/passwd"]).is_err());
        assert!(validate_tar_names(&[]).is_err());
        validate_tar_types("-rw-r--r-- 0 Nodus/nodus\ndrwxr-xr-x 0 Nodus/\n").unwrap();
        assert!(validate_tar_types("lrwxrwxrwx 0 Nodus/link -> /etc\n").is_err());
        assert!(validate_tar_types("hrw-r--r-- 0 Nodus/hard\n").is_err());
    }

    #[test]
    fn unix_swap_scripts_wait_swap_and_relaunch() {
        let stage = Path::new("/tmp/nodus-update-AbC123");
        let log = Path::new("/home/user/.local/share/Nodus/update-error.log");
        let linux = build_linux_swap_script(
            Path::new("/tmp/nodus-update-AbC123/extract/Nodus/nodus"),
            Path::new("/home/A B/Nodus/nodus"),
            4242,
            stage,
            log,
        )
        .unwrap();
        assert!(linux.contains("kill -0 4242"), "{linux}");
        assert!(
            linux.contains("DEST_BIN='/home/A B/Nodus/nodus'"),
            "{linux}"
        );
        assert!(linux.contains("trap cleanup EXIT"), "{linux}");
        assert!(linux.contains("nohup \"$DEST_BIN\""), "{linux}");
        let macos = build_macos_swap_script(
            Path::new("/tmp/nodus-update-AbC123/Nodus.app"),
            Path::new("/Applications/Nodus.app"),
            4242,
            stage,
            log,
        )
        .unwrap();
        assert!(
            macos.contains("DEST_APP='/Applications/Nodus.app'"),
            "{macos}"
        );
        assert!(
            macos.contains("ditto \"$STAGED_APP\" \"$DEST_APP\""),
            "{macos}"
        );
        assert!(macos.contains("open \"$DEST_APP\""), "{macos}");
        assert!(
            build_linux_swap_script(
                Path::new("/tmp/nodus-update-AbC123/extract/Nodus/nodus"),
                Path::new("/home/user/Nodus/nodus"),
                4242,
                Path::new("/tmp/somewhere-else"),
                log,
            )
            .is_err()
        );
    }
    #[test]
    #[ignore = "requires GitHub network access"]
    fn live_update_server() {
        check().expect("real update request must succeed");
    }
}
