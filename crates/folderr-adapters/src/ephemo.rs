//! Ephemo adapter (anonymous, claim-code based).
//!
//! Deploy protocol:
//!   npx --yes ephemo -y <folder>
//!
//! Free-tier behavior:
//!   - No account required.
//!   - `-y` makes ephemo non-interactive.
//!   - Site expires in 24 hours unless claimed.
//!   - An 8-character claim code is returned. It can be entered at
//!     https://ephemo.online/claim.html to keep the site permanently.
//!
//! Security:
//!   - Claim code is a one-time bearer secret; shown once, not stored.

use crate::cli::{extract_urls, run_cli};
use crate::{AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use std::path::Path;

pub struct EphemoAdapter;

impl HostingAdapter for EphemoAdapter {
    fn id(&self) -> &'static str {
        "ephemo"
    }

    fn name(&self) -> &'static str {
        "Ephemo"
    }

    fn token_key(&self, _slug: &str) -> String {
        "anonymous".to_string()
    }

    fn deploy(
        &self,
        folder: &Path,
        _manifest: &Manifest,
        _slug: Option<&str>,
        _existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError> {
        let folder_str = folder
            .to_str()
            .ok_or_else(|| AdapterError::Archive("folder path is not valid UTF-8".into()))?;

        // Both `--yes` (for npx) and `-y` (for ephemo itself) are required
        // because stdin is null in run_cli.
        let out = run_cli("npx", &["--yes", "ephemo", "-y", folder_str], &[])?;

        let combined = format!("{}\n{}", out.stdout, out.stderr);
        let urls = extract_urls(&combined);

        let site_url = urls
            .iter()
            .find(|u| !u.to_lowercase().contains("claim"))
            .cloned()
            .or_else(|| urls.first().cloned())
            .ok_or_else(|| {
                AdapterError::Parse(format!(
                    "could not find a URL in Ephemo output:\n{}",
                    combined.trim()
                ))
            })?;

        let claim_code = extract_claim_code(&combined);
        let claim_url = Some("https://ephemo.online/claim.html".to_string());

        Ok(DeployResult {
            provider_id: self.id().to_string(),
            slug: None,
            url: site_url,
            claim_url,
            claim_code,
            owner_token: None,
            expires_at: Some("24 hours from deploy (unless claimed)".to_string()),
        })
    }
}

/// Extract an 8-character claim code from Ephemo output.
///
/// Fallback chain:
///   1. Line containing "claim": pick the first 8-char alphanumeric token.
///   2. Any line: pick a standalone 8-char uppercase/digit token (A1B2C3D4).
fn extract_claim_code(text: &str) -> Option<String> {
    for line in text.lines() {
        if line.to_lowercase().contains("claim") {
            for tok in line.split(|c: char| !c.is_ascii_alphanumeric()) {
                if tok.len() == 8 && tok.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Some(tok.to_string());
                }
            }
        }
    }

    for line in text.lines() {
        for raw in line.split_whitespace() {
            let tok = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if tok.len() == 8
                && tok
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            {
                return Some(tok.to_string());
            }
        }
    }

    None
}