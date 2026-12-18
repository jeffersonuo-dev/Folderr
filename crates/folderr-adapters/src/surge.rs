//! Surge.sh adapter (subprocess-based, account-authenticated).
//!
//! Deploy protocol:
//!   surge <folder> <domain>
//!
//! Authentication:
//!   - Account-based, NOT per-site.
//!   - `folderr auth --to surge` runs `surge login` interactively so the user
//!     types credentials directly into Surge's CLI. Folderr never sees passwords.
//!   - Then `surge token` prints an API token, which we store in the OS
//!     keychain under `folderr/surge/account`.
//!   - During deploy we pass the token via the `SURGE_TOKEN` environment
//!     variable for non-interactive execution.

use crate::cli::{build_command, run_cli};
use crate::{default_slug, sanitize_slug, AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use std::path::Path;
use std::process::Stdio;

/// Zero-sized stateless adapter.
pub struct SurgeAdapter;

impl HostingAdapter for SurgeAdapter {
    fn id(&self) -> &'static str {
        "surge"
    }

    fn name(&self) -> &'static str {
        "Surge"
    }

    /// Surge uses ONE token for the entire account.
    /// Returning "account" makes the keychain key `folderr/surge/account`
    /// instead of per-slug.
    fn token_key(&self, _slug: &str) -> String {
        "account".to_string()
    }

    fn deploy(
        &self,
        folder: &Path,
        manifest: &Manifest,
        slug: Option<&str>,
        existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError> {
        // 1. Resolve the target domain:
        //    "my-site"          -> "my-site.surge.sh"
        //    "my-site.surge.sh" -> "my-site.surge.sh"
        //    "example.com"      -> "example.com" (custom domain)
        let domain = resolve_domain(slug, &manifest.folder_hash);

        let folder_str = folder
            .to_str()
            .ok_or_else(|| AdapterError::Archive("folder path is not valid UTF-8".into()))?;

        // 2. Build env pairs for the subprocess.
        let mut env_storage: Vec<(String, String)> = Vec::new();
        if let Some(tok) = existing_token {
            env_storage.push(("SURGE_TOKEN".to_string(), tok.to_string()));
        }

        let env_refs: Vec<(&str, &str)> = env_storage
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();

        // 3. Run `surge <folder> <domain>`.
        let out = run_cli("surge", &[folder_str, &domain], &env_refs)?;

        // 4. Construct the canonical URL.
        let url = if domain.contains("://") {
            domain.clone()
        } else {
            format!("https://{}", domain)
        };

        let _ = (out.stdout, out.stderr);

        Ok(DeployResult {
            provider_id: self.id().to_string(),
            slug: Some(domain),
            url,
            claim_url: None,
            claim_code: None,
            owner_token: None,
            expires_at: None,
        })
    }
}

/// Interactive login flow invoked by `folderr auth --to surge` (CLI).
///
/// Steps:
///   1. Run `surge login` with inherited stdio so the user interacts directly
///      with Surge's prompt (email/password).
///   2. Run `surge token` and capture stdout.
///   3. Return the token string to `main.rs`, which stores it in keychain.
pub fn interactive_login() -> Result<String, AdapterError> {
    // Step 1: Interactive login.
    let mut login_cmd = build_command("surge");
    login_cmd.arg("login");
    login_cmd
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let login_status = login_cmd
        .status()
        .map_err(|e| AdapterError::CommandFailed(format!("failed to spawn surge login: {}", e)))?;

    if !login_status.success() {
        return Err(AdapterError::CommandFailed(
            "surge login failed or was cancelled".to_string(),
        ));
    }

    // Step 2: Capture token via `surge token`.
    interactive_login_token_only()
}

/// Used by the GUI after `surge login` has already run in a popup console.
/// Only runs `surge token` and returns the captured token string.
pub fn interactive_login_token_only() -> Result<String, AdapterError> {
    let out = run_cli("surge", &["token"], &[])?;
    let token = out.stdout.trim().to_string();

    if token.is_empty() {
        return Err(AdapterError::CommandFailed(
            "surge token returned an empty token".to_string(),
        ));
    }

    Ok(token)
}

/// Resolve Surge domain from optional slug.
fn resolve_domain(slug: Option<&str>, folder_hash: &str) -> String {
    match slug {
        Some(s) if !s.trim().is_empty() => {
            let trimmed = s.trim().to_lowercase();
            if trimmed.contains('.') {
                // Already looks like a full domain (surge.sh or custom domain).
                trimmed
            } else {
                let cleaned = sanitize_slug(&trimmed);
                if cleaned.is_empty() {
                    format!("{}.surge.sh", default_slug(folder_hash))
                } else {
                    format!("{}.surge.sh", cleaned)
                }
            }
        }
        _ => format!("{}.surge.sh", default_slug(folder_hash)),
    }
}