use std::{ffi::OsStr, process::Command};

pub(crate) fn background_command(program: impl AsRef<OsStr>) -> Command {
    let command = Command::new(program);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x08000000);
        command
    };
    command
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn background_process_has_no_console() {
        if std::env::var_os("NODUS_CONSOLE_PROBE").is_some() {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetConsoleWindow() -> *mut std::ffi::c_void;
            }
            assert!(unsafe { GetConsoleWindow() }.is_null());
            return;
        }
        let output = background_command(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "process::tests::background_process_has_no_console",
                "--nocapture",
            ])
            .env("NODUS_CONSOLE_PROBE", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
