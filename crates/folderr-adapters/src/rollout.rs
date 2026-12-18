//! Rollout adapter (subprocess-based, open beta).
//!
//! Rollout is a CLI-first static host powered by Cloudflare (R2 + Workers).
//! It is similar to Surge in workflow:
//!   rollout deploy <folder>
//!
//! Authentication:
//!   - `rollout login` or `rollout register` stores the session locally in
//!     ~/.rollout/config.json.
//!   - Rollout's beta CLI does not document an explicit --token flag, so we
//!     rely on the CLI's stored local session (or login interactively via
//!     `folderr auth --to rollout`).
//!
//! Warning:
//!   - Rollout is in open beta; free-tier behavior and CLI flags may change.

use crate::cli::{build_command, extract_urls, run_cli};
use crate::{sanitize_slug, AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use std::path::Path;
use std::process::Stdio;

pub struct RolloutAdapter;

impl HostingAdapter for RolloutAdapter {
    fn id(&self) -> &'static str {
        "rollout"
    }

    fn name(&self) -> &'static str {
        "Rollout (Beta)"
    }

    fn token_key(&self, _slug: &str) -> String {
        // Rollout uses the CLI's own local config (~/.rollout/config.json),
        // not our OS keychain entry.
        "cli-session".to_string()
    }

    fn deploy(
        &self,
        folder: &Path,
        _manifest: &Manifest,
        slug: Option<&str>,
        _existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError> {
        let folder_str = folder
            .to_str()
            .ok_or_else(|| AdapterError::Archive("folder path is not valid UTF-8".into()))?;

        // `rollout deploy <folder>` uploads and returns the live URL in output.
        // If the user passed --slug, sanitize it. Rollout beta auto-generates
        // project names if not specified; we parse the resulting URL from output.
        let _clean_slug = slug.map(|s| sanitize_slug(s));

        let out = run_cli("rollout", &["deploy", folder_str], &[])?;
        let combined = format!("{}\n{}", out.stdout, out.stderr);

        let urls = extract_urls(&combined);
        let site_url = urls
            .iter()
            .find(|u| u.to_lowercase().contains("rollout.run"))
            .or_else(|| urls.first())
            .cloned()
            .ok_or_else(|| {
                AdapterError::Parse(format!(
                    "could not find a rollout.run URL in output:\n{}",
                    combined.trim()
                ))
            })?;

        Ok(DeployResult {
            provider_id: self.id().to_string(),
            slug: None,
            url: site_url,
            claim_url: None,
            claim_code: None,
            owner_token: None,
            expires_at: None,
        })
    }
}

/// Interactive login for Rollout.
///
/// Runs `rollout login` with inherited stdio so the user enters email/password
/// directly into Rollout's CLI. The CLI saves its session locally in
/// ~/.rollout/config.json.
pub fn interactive_login() -> Result<(), AdapterError> {
    let mut cmd = build_command("rollout");
    cmd.arg("login");
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let status = cmd
        .status()
        .map_err(|e| AdapterError::CommandFailed(format!("failed to spawn rollout login: {}", e)))?;

    if !status.success() {
        return Err(AdapterError::CommandFailed(
            "rollout login failed or was cancelled".to_string(),
        ));
    }

    Ok(())
}