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

pub(crate) fn sync_git_workspace(root: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    let git = |args: &[&str]| {
        background_command("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .context("Could not start Git")
    };
    let status = git(&["status", "--porcelain", "--untracked-files=normal"])?;
    ensure!(
        status.status.success(),
        "This workspace is not a readable Git worktree"
    );
    ensure!(
        status.stdout.is_empty(),
        "Commit or stash local changes, including untracked files, before syncing"
    );
    for (step, args) in [("pull", vec!["pull", "--rebase"]), ("push", vec!["push"])] {
        let output = git(&args)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
            let reason = if stderr.contains("conflict") || stderr.contains("rebase") {
                "Resolve or abort the rebase in your Git client before syncing again"
            } else if stderr.contains("authentication") || stderr.contains("permission denied") {
                "Check the remote credentials in your Git client"
            } else if stderr.contains("no tracking")
                || stderr.contains("no configured push")
                || stderr.contains("no upstream")
            {
                "Configure an upstream branch and remote in your Git client"
            } else if stderr.contains("resolve host") || stderr.contains("connect") {
                "Check the network connection and remote address"
            } else {
                "Inspect the remote and branch status in your Git client"
            };
            anyhow::bail!("Git {step} failed. {reason}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    #[test]
    fn sync_rejects_untracked_notes_before_attempting_a_pull() {
        let root = tempfile::tempdir().unwrap();
        assert!(
            background_command("git")
                .arg("init")
                .arg(root.path())
                .output()
                .unwrap()
                .status
                .success()
        );
        std::fs::write(root.path().join("note.md"), "local text").unwrap();
        let error = sync_git_workspace(root.path()).unwrap_err().to_string();
        assert!(error.contains("Commit or stash"), "{error}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("note.md")).unwrap(),
            "local text"
        );
    }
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
