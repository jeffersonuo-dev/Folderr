//! Wasmer Edge adapter (subprocess-based).
//!
//! Deploy protocol:
//!   wasmer deploy
//!   (run with current_dir set to the target folder)
//!
//! Authentication:
//!   - `wasmer login` runs a browser/CLI login flow and stores a local session.
//!   - Alternatively, the `WASMER_TOKEN` environment variable can supply a token.
//!   - When we have a stored token in the OS keychain, we pass it via
//!     `WASMER_TOKEN` so deploys can run non-interactively.
//!
//! Static site detection:
//!   - Wasmer auto-detects a static site when `index.html` is at the root
//!     (already enforced by Folderr's validator).

use crate::cli::{build_command, extract_urls};
use crate::{AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use std::path::Path;
use std::process::Stdio;

pub struct WasmerAdapter;

impl HostingAdapter for WasmerAdapter {
    fn id(&self) -> &'static str {
        "wasmer"
    }

    fn name(&self) -> &'static str {
        "Wasmer"
    }

    fn token_key(&self, _slug: &str) -> String {
        // Wasmer tokens are account-level.
        "account".to_string()
    }

    fn deploy(
        &self,
        folder: &Path,
        _manifest: &Manifest,
        _slug: Option<&str>,
        existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError> {
        let mut cmd = build_command("wasmer");
        cmd.arg("deploy");

        // Run from inside the folder so wasmer detects index.html / app.yaml.
        cmd.current_dir(folder);

        // Pass stored keychain token if present; otherwise Wasmer falls back
        // to its own local login session.
        if let Some(tok) = existing_token {
            cmd.env("WASMER_TOKEN", tok);
        }

        // Capture stdout/stderr for URL parsing and error reporting.
        let output = cmd
            .output()
            .map_err(|e| AdapterError::CommandFailed(format!("failed to spawn wasmer: {}", e)))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            let msg = format!(
                "wasmer deploy failed (code {:?})\n--- stdout ---\n{}\n--- stderr ---\n{}",
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            );
            return Err(AdapterError::CommandFailed(msg));
        }

        let combined = format!("{}\n{}", stdout, stderr);
        let urls = extract_urls(&combined);

        let site_url = urls
            .iter()
            .find(|u| u.to_lowercase().contains("wasmer.app") || u.to_lowercase().contains("wasmer.io"))
            .or_else(|| urls.first())
            .cloned()
            .ok_or_else(|| {
                AdapterError::Parse(format!(
                    "could not find a live URL in wasmer output:\n{}",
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

/// Interactive login for Wasmer.
///
/// Runs `wasmer login` with inherited stdio (it typically opens a browser
/// or prints a token prompt). Wasmer stores its session locally.
pub fn interactive_login() -> Result<(), AdapterError> {
    let mut cmd = build_command("wasmer");
    cmd.arg("login");
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let status = cmd
        .status()
        .map_err(|e| AdapterError::CommandFailed(format!("failed to spawn wasmer login: {}", e)))?;

    if !status.success() {
        return Err(AdapterError::CommandFailed(
            "wasmer login failed or was cancelled".to_string(),
        ));
    }

    Ok(())
}