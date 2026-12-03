#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
#[path = "../update_handoff.rs"]
mod handoff;

#[cfg(windows)]
fn main() {
    let command = std::env::args().nth(1);
    if command.as_deref() == Some("--self-test-child") {
        std::thread::sleep(std::time::Duration::from_millis(500));
        return;
    }
    let result = if command.as_deref() == Some("--self-test") {
        self_test()
    } else {
        run()
    };
    if let Err(error) = result {
        let directory = dirs::data_local_dir().map(|path| path.join("Nodus"));
        if let Some(directory) = directory {
            if std::fs::create_dir_all(&directory).is_ok() {
                let _ = std::fs::write(directory.join("update-error.log"), format!("{error:#}\n"));
            }
        }
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Nodus's update helper is only used on Windows.");
}

#[cfg(windows)]
fn run() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use std::{os::windows::process::CommandExt, path::PathBuf};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            QueryFullProcessImageNameW,
        },
    };

    struct ProcessHandle(HANDLE);
    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    let manifest_path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("Missing update handoff path")?,
    );
    let manifest_path = std::fs::canonicalize(manifest_path)?;
    let staging = manifest_path
        .parent()
        .context("Missing staging directory")?;
    ensure!(
        std::fs::metadata(&manifest_path)?.len() <= 16 * 1024,
        "Update handoff is too large"
    );
    let manifest: handoff::Handoff = serde_json::from_slice(&std::fs::read(&manifest_path)?)?;
    let executable = std::fs::canonicalize(&manifest.executable)?;
    ensure!(
        executable
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("nodus.exe")),
        "Unexpected application filename"
    );
    let install_directory = executable
        .parent()
        .context("Application has no install directory")?;
    ensure!(
        install_directory.join("unins000.exe").is_file()
            && install_directory.join("unins000.dat").is_file(),
        "In-app installation requires an installed Nodus application"
    );
    let installer = std::fs::canonicalize(&manifest.installer)?;
    ensure!(
        installer.parent() == Some(staging)
            && installer.extension() == Some(std::ffi::OsStr::new("exe")),
        "Installer must be inside update staging"
    );
    handoff::verify_file(&installer, &manifest.sha256)?;
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            manifest.parent_pid,
        )
    };
    ensure!(
        !process.is_null(),
        "Could not open Nodus process: {}",
        std::io::Error::last_os_error()
    );
    let process = ProcessHandle(process);
    let mut image = vec![0u16; 32768];
    let mut image_length = image.len() as u32;
    ensure!(
        unsafe { QueryFullProcessImageNameW(process.0, 0, image.as_mut_ptr(), &mut image_length) }
            != 0,
        "Could not verify Nodus process image"
    );
    use std::os::windows::ffi::OsStringExt;
    let parent_image = std::fs::canonicalize(PathBuf::from(std::ffi::OsString::from_wide(
        &image[..image_length as usize],
    )))?;
    ensure!(
        parent_image == executable,
        "Handoff target does not match the running application"
    );
    std::fs::write(staging.join("ready"), b"ready")?;
    wait_for_exit(process.0, 120_000)?;
    handoff::verify_file(&installer, &manifest.sha256)?;
    let directory = executable
        .parent()
        .context("Nodus has no installation directory")?;
    let install = std::process::Command::new(&installer)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/SP-",
            "/NORESTARTAPPLICATIONS",
            "/NOCLOSEAPPLICATIONS",
        ])
        .arg(installer_path_argument("/DIR=", directory))
        .arg(installer_path_argument(
            "/LOG=",
            &staging.join("installer.log"),
        ))
        .creation_flags(0x08000000)
        .status();
    let install = install.context("Could not start Nodus installer");
    let launch = || {
        std::process::Command::new(&executable)
            .current_dir(directory)
            .creation_flags(0x08000000)
            .spawn()
    };
    match install {
        Ok(status) if status.success() => {
            launch().context("Updated Nodus could not restart")?;
        }
        result => {
            let _ = launch();
            anyhow::bail!(
                "Installer failed ({result:?}); attempted to reopen the existing Nodus. Installer log: {}",
                staging.join("installer.log").display()
            );
        }
    }
    for name in ["ready", "handoff.json"] {
        std::fs::remove_file(staging.join(name)).ok();
    }
    // The helper executable stays in staging until Windows releases its image.
    std::fs::remove_file(&installer).ok();
    Ok(())
}

#[cfg(windows)]
fn installer_path_argument(prefix: &str, path: &std::path::Path) -> std::ffi::OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let mut path: Vec<u16> = path.as_os_str().encode_wide().collect();
    let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
    let verbatim_unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    if path.starts_with(&verbatim_unc) {
        path.splice(..verbatim_unc.len(), [b'\\' as u16, b'\\' as u16]);
    } else if path.starts_with(&verbatim) {
        path.drain(..verbatim.len());
    }
    let mut argument: Vec<u16> = prefix.encode_utf16().collect();
    argument.extend(path);
    std::ffi::OsString::from_wide(&argument)
}

#[cfg(windows)]
fn wait_for_exit(
    process: windows_sys::Win32::Foundation::HANDLE,
    timeout_ms: u32,
) -> anyhow::Result<()> {
    use windows_sys::Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::WaitForSingleObject,
    };
    match unsafe { WaitForSingleObject(process, timeout_ms) } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => {
            anyhow::bail!("Nodus did not exit before the deadline; update was not applied")
        }
        _ => anyhow::bail!("Could not wait for Nodus to exit"),
    }
}

#[cfg(windows)]
fn self_test() -> anyhow::Result<()> {
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg("--self-test-child")
        .creation_flags(0x08000000)
        .spawn()?;
    anyhow::ensure!(
        wait_for_exit(child.as_raw_handle(), 1).is_err(),
        "Live process must not look exited"
    );
    wait_for_exit(child.as_raw_handle(), 5_000)?;
    anyhow::ensure!(child.wait()?.success(), "Probe child failed");
    println!(
        "PASS: helper waits for the exact process handle and observes its exit; no installer executed"
    );
    Ok(())
}

#[cfg(all(windows, test))]
mod tests {
    use super::installer_path_argument;
    use std::path::Path;

    #[test]
    fn installer_arguments_preserve_spaces_and_normalize_windows_prefixes() {
        assert_eq!(
            installer_path_argument("/DIR=", Path::new(r"\\?\C:\Program Files\Nodus")),
            r"/DIR=C:\Program Files\Nodus"
        );
        assert_eq!(
            installer_path_argument("/DIR=", Path::new(r"\\?\UNC\server\share\Nodus")),
            r"/DIR=\\server\share\Nodus"
        );
        assert_eq!(
            installer_path_argument("/LOG=", Path::new(r"C:\Users\Test User\update.log")),
            r"/LOG=C:\Users\Test User\update.log"
        );
    }
}
