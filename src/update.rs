//! Lightweight update checks against the project's GitHub Releases.
//!
//! Nodus is local-first, so updates are never forced. This module only
//! discovers whether a newer release exists and hands the caller enough
//! information to open the release page or download the installer.

use gpui::http_client::HttpClient;
use gpui_http_client::github::latest_github_release;
use semver::Version;
use std::sync::Arc;

pub const REPO: &str = "ANSHSINGH050404/Nodus";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    pub installer_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub async fn check(http: Arc<dyn HttpClient>) -> Option<UpdateInfo> {
    let release = latest_github_release(REPO, true, false, http).await.ok()?;

    let latest = Version::parse(release.tag_name.trim_start_matches('v')).ok()?;
    let current = Version::parse(current_version()).ok()?;
    if latest <= current {
        return None;
    }

    let installer_url = release
        .assets
        .iter()
        .find(|asset| asset.name.starts_with("Nodus-Setup-") && asset.name.ends_with(".exe"))
        .map(|asset| asset.browser_download_url.clone());

    Some(UpdateInfo {
        version: latest.to_string(),
        release_url: format!(
            "https://github.com/{}/releases/tag/{}",
            REPO, release.tag_name
        ),
        installer_url,
    })
}
