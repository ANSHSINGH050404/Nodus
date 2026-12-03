//! Lightweight update checks against the project's GitHub Releases.
//!
//! Nodus is local-first, so updates are never forced. This module only
//! discovers whether a newer release exists and hands the caller enough
//! information to open the release page or download the installer.

use anyhow::{Context, Result};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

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

    let installer_url = release
        .assets
        .iter()
        .find(|asset| asset.name.starts_with("Nodus-Setup-") && asset.name.ends_with(".exe"))
        .map(|asset| asset.browser_download_url.clone());

    Ok(Some(UpdateInfo {
        version: latest.to_string(),
        release_url: format!(
            "https://github.com/{}/releases/tag/{}",
            REPO, release.tag_name
        ),
        installer_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newer_release_is_detected_and_errors_are_not_up_to_date() {
        let body = r#"{"tag_name":"v0.2.1","assets":[{"name":"Nodus-Setup-0.2.1.exe","browser_download_url":"https://github.com/installer.exe"}]}"#;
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
