//! deed.page adapter.
//!
//! Protocol (Phase 3):
//!   PUT https://deed.page/v1/sites?slug=<slug>
//!   Headers:
//!     X-Client: folderr-cli/0.1.0
//!     Content-Type: application/gzip
//!     Authorization: Bearer <owner-token>   (only when updating an existing site)
//!   Body: tar.gz of the site folder
//!
//! Response JSON (parsed defensively; field names may vary):
//!   { "url": "...", "owner_token": "...", ... }
//!
//! Owner token semantics:
//!   - Returned ONCE on first publish.
//!   - It is the only key that can update/delete the site later.
//!   - On subsequent updates, the provider usually does not return a new token.

use crate::{build_tar_gz, default_slug, sanitize_slug, AdapterError, DeployResult, HostingAdapter};
use folderr_core::Manifest;
use serde_json::Value;
use std::path::Path;

/// Zero-sized unit struct: adapters are stateless.
/// `DeedPageAdapter` occupies 0 bytes and is trivial to construct.
pub struct DeedPageAdapter;

impl HostingAdapter for DeedPageAdapter {
    fn id(&self) -> &'static str {
        "deed.page"
    }

    fn name(&self) -> &'static str {
        "deed.page"
    }

    fn deploy(
        &self,
        folder: &Path,
        manifest: &Manifest,
        slug: Option<&str>,
        existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError> {
        // ── 1. Resolve the slug ─────────────────────────────────────────
        // If user passed --slug, sanitize it. If sanitization produces an
        // empty string (e.g. user passed "!!!"), fall back to the hash-based
        // slug. If no slug was provided, use the deterministic default.
        let chosen_slug = match slug {
            Some(s) if !s.trim().is_empty() => {
                let cleaned = sanitize_slug(s);
                if cleaned.is_empty() {
                    default_slug(&manifest.folder_hash)
                } else {
                    cleaned
                }
            }
            _ => default_slug(&manifest.folder_hash),
        };

        // ── 2. Build the archive from the validated manifest ────────────
        // See build_tar_gz in lib.rs for why we use manifest entries, not
        // a fresh directory walk.
        let archive = build_tar_gz(folder, &manifest.entries)?;

        // ── 3. Prepare the HTTP request ─────────────────────────────────
        // ureq v2 is fully synchronous. No async runtime, no `.await`.
        let endpoint = format!("https://deed.page/v1/sites?slug={}", chosen_slug);

        let mut req = ureq::put(&endpoint)
            .set("X-Client", "folderr-cli/0.1.0")
            .set("Content-Type", "application/gzip");

        // If we have a stored token for this slug, attach it.
        // This is the ONLY difference between CREATE (first deploy) and
        // UPDATE (redeploy) from the client's perspective.
        if let Some(tok) = existing_token {
            // `.set` consumes and returns Request, so we reassign `req`.
            // `&format!(...)` creates a temporary String borrowed for this call.
            req = req.set("Authorization", &format!("Bearer {}", tok));
        }

        // ── 4. Send the request ─────────────────────────────────────────
        // ureq distinguishes:
        //   - Ok(response)                = 2xx
        //   - Err(Error::Status(code, r)) = non-2xx HTTP response with body
        //   - Err(Error::Transport(e))    = DNS, TLS, connection failure
        let response = req.send_bytes(&archive);

        let resp = match response {
            Ok(r) => r,
            Err(ureq::Error::Status(status, r)) => {
                // Consume response into text; empty string if read fails.
                let body = r.into_string().unwrap_or_default();
                return Err(AdapterError::ProviderHttp { status, body });
            }
            Err(ureq::Error::Transport(t)) => {
                return Err(AdapterError::Network(t.to_string()));
            }
        };

        // Defensive status check (in case a non-2xx wasn't surfaced as Status).
        let status = resp.status();
        if !(200..300).contains(&status) {
            let body = resp.into_string().unwrap_or_default();
            return Err(AdapterError::ProviderHttp { status, body });
        }

        // ── 5. Parse response JSON defensively ──────────────────────────
        // We use `serde_json::Value` instead of a strict struct because:
        //   - Provider APIs evolve and may add/rename fields.
        //   - Missing optional fields shouldn't crash the deployer.
        let body = resp
            .into_string()
            .map_err(|e| AdapterError::Parse(e.to_string()))?;

        let parsed: Value =
            serde_json::from_str(&body).map_err(|e| AdapterError::Parse(e.to_string()))?;

        // Alias lists tolerate minor naming differences across API versions.
        // On UPDATE, owner_token is typically absent -> None -> CLI keeps
        // the previously stored keychain entry.
        let owner_token = extract_string(&parsed, &["owner_token", "token", "ownerToken"]);

        // Fall back to the predictable subdomain URL if the API omits `url`.
        let url = extract_string(&parsed, &["url", "site_url", "siteUrl"])
            .unwrap_or_else(|| format!("https://{}.deed.page/", chosen_slug));

        let claim_url = extract_string(&parsed, &["claim_url", "claimUrl", "manage_url"]);
        let claim_code = extract_string(&parsed, &["claim_code", "claimCode"]);

        Ok(DeployResult {
            provider_id: self.id().to_string(),
            // Return the actual slug used so CLI can store token under this key.
            slug: Some(chosen_slug),
            url,
            claim_url,
            claim_code,
            owner_token,
            // deed.page sites are permanent.
            expires_at: None,
        })
    }
}

/// Return the first string value found under any of `keys` in a JSON object.
///
/// Why use `Value` here?
///   - `v.get(*k)` returns `Option<&Value>` (borrows the JSON tree).
///   - `.and_then(|x| x.as_str())` returns `Option<&str>` only if the value is
///     actually a JSON string (not null/number/object).
///   - `.to_string()` allocates an owned String because the parsed `Value`
///     will be dropped at the end of deploy().
fn extract_string(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            return Some(s.to_string());
        }
    }
    None
}