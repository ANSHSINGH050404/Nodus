//! Platform preference reads run on a worker; only resolved booleans reach UI.
use super::*;

fn effective_motion(user_override: Option<bool>, reduced: Option<bool>) -> bool {
    user_override.unwrap_or(!reduced.unwrap_or(false))
}

#[cfg(windows)]
fn reduced_motion() -> Option<bool> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            parameter: u32,
            value: *mut std::ffi::c_void,
            flags: u32,
        ) -> i32;
    }
    let mut enabled = 0i32;
    // SPI_GETCLIENTAREAANIMATION: Windows' "Animation effects" preference.
    let success = unsafe { SystemParametersInfoW(0x1042, 0, (&mut enabled as *mut i32).cast(), 0) };
    (success != 0).then_some(enabled == 0)
}

#[cfg(target_os = "macos")]
fn reduced_motion() -> Option<bool> {
    let result = crate::process::background_command("/usr/bin/defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    match String::from_utf8_lossy(&result.stdout).trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn reduced_motion() -> Option<bool> {
    let result = crate::process::background_command("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    match String::from_utf8_lossy(&result.stdout).trim() {
        "false" => Some(true),
        "true" => Some(false),
        _ => None,
    }
}

impl NodusRoot {
    pub(super) fn watch_motion_preference(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            loop {
                let reduced = cx
                    .background_executor()
                    .spawn(async { reduced_motion() })
                    .await;
                if weak
                    .update(cx, |this, cx| {
                        this.system_reduced_motion = reduced;
                        let motion = effective_motion(this.graph_motion_override, reduced);
                        if motion != this.graph_motion {
                            this.graph_motion = motion;
                            this.graph_simulation.set_motion(motion);
                            this.graph_last_tick = Instant::now();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                gpui::Timer::after(Duration::from_secs(2)).await;
            }
        })
        .detach();
    }

    pub(super) fn follow_system_motion(&mut self, cx: &mut Context<Self>) {
        self.graph_motion_override = None;
        self.graph_motion = effective_motion(None, self.system_reduced_motion);
        self.graph_simulation.set_motion(self.graph_motion);
        self.persist_graph_preferences(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_choice_overrides_system_and_missing_platform_has_a_fallback() {
        assert!(!effective_motion(None, Some(true)));
        assert!(effective_motion(None, Some(false)));
        assert!(effective_motion(None, None));
        assert!(effective_motion(Some(true), Some(true)));
        assert!(!effective_motion(Some(false), Some(false)));
        let old: crate::persistence::AppState =
            serde_json::from_str(r#"{"graph_motion":false}"#).unwrap();
        assert_eq!(old.graph_motion, Some(false));
        assert_eq!(crate::persistence::AppState::default().graph_motion, None);
    }
}
