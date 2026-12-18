//! ShipStatic adapter (anonymous, claim-URL based).
//!
//! Deploy protocol:
//!   npx --yes @shipstatic/ship <folder>
//!
//! Free-tier behavior:
//!   - No account required.
//!   - Site goes live immediately.
//!   - A one-time claim URL is printed; opening it (and signing in) keeps the
//!     site permanently. Unclaimed sites expire after 3 days.
//!
//! Security:
//!   - Claim URL is a bearer secret. Folderr shows it once and does NOT store
//!     it in the OS keychain.

use crate::cli::{extract_urls, run_cli};
use crate::{AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use std::path::Path;

pub struct ShipStaticAdapter;

impl HostingAdapter for ShipStaticAdapter {
    fn id(&self) -> &'static str {
        "shipstatic"
    }

    fn name(&self) -> &'static str {
        "ShipStatic"
    }

    fn token_key(&self, _slug: &str) -> String {
        // Anonymous by default. If user later supplies an account API key,
        // that would live under a different key (e.g., "account").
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

        // `--yes` is required because run_cli uses output() (stdin is null).
        // Without --yes, npx cannot confirm downloading the package.
        let out = run_cli("npx", &["--yes", "@shipstatic/ship", folder_str], &[])?;

        let combined = format!("{}\n{}", out.stdout, out.stderr);
        let urls = extract_urls(&combined);

        // Heuristic: claim link contains "claim"; any other URL is the live site.
        let claim_url = urls
            .iter()
            .find(|u| u.to_lowercase().contains("claim"))
            .cloned();

        let site_url = urls
            .iter()
            .find(|u| !u.to_lowercase().contains("claim"))
            .cloned()
            .or_else(|| claim_url.clone())
            .ok_or_else(|| {
                AdapterError::Parse(format!(
                    "could not find a URL in ShipStatic output:\n{}",
                    combined.trim()
                ))
            })?;

        Ok(DeployResult {
            provider_id: self.id().to_string(),
            slug: None,
            url: site_url,
            claim_url,
            claim_code: None,
            // Anonymous deploy: no owner token to persist.
            owner_token: None,
            expires_at: Some("3 days from deploy (unless claimed)".to_string()),
        })
    }
}