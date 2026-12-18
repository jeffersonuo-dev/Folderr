//! # folderr-adapters
//!
//! Provider adapters for Folderr.
//! Current 6 Git-free providers:
//!   - deed.page   (HTTP PUT, per-site owner token)
//!   - surge       (CLI, account token)
//!   - shipstatic  (CLI, anonymous claim URL)
//!   - ephemo      (CLI, anonymous claim code)
//!   - rollout     (CLI, beta, local session)
//!   - wasmer      (CLI, account session or WASMER_TOKEN)

pub(crate) mod cli;
pub mod deedpage;
pub mod ephemo;
pub mod rollout;
pub mod shipstatic;
pub mod surge;
pub mod wasmer;

use folderr_core::{Manifest, ManifestEntry};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployResult {
    pub provider_id: String,
    pub slug: Option<String>,
    pub url: String,
    pub claim_url: Option<String>,
    pub claim_code: Option<String>,
    pub owner_token: Option<String>,
    pub expires_at: Option<String>,
}

pub trait HostingAdapter {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;

    fn token_key(&self, slug: &str) -> String {
        slug.to_string()
    }

    fn deploy(
        &self,
        folder: &Path,
        manifest: &Manifest,
        slug: Option<&str>,
        existing_token: Option<&str>,
    ) -> Result<DeployResult, AdapterError>;
}

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("unsupported provider: {0}")]
    UnsupportedProvider(String),

    #[error("failed to build archive: {0}")]
    Archive(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("provider returned HTTP {status}: {body}")]
    ProviderHttp { status: u16, body: String },

    #[error("failed to parse provider response: {0}")]
    Parse(String),

    #[error("provider command failed: {0}")]
    CommandFailed(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn adapter_for(provider: &str) -> Result<Box<dyn HostingAdapter>, AdapterError> {
    match provider {
        "deed.page" | "deedpage" => Ok(Box::new(deedpage::DeedPageAdapter)),
        "surge" => Ok(Box::new(surge::SurgeAdapter)),
        "shipstatic" | "ship-static" => Ok(Box::new(shipstatic::ShipStaticAdapter)),
        "ephemo" => Ok(Box::new(ephemo::EphemoAdapter)),
        "rollout" => Ok(Box::new(rollout::RolloutAdapter)),
        "wasmer" => Ok(Box::new(wasmer::WasmerAdapter)),
        other => Err(AdapterError::UnsupportedProvider(other.to_string())),
    }
}

pub(crate) fn build_tar_gz(
    folder: &Path,
    entries: &[ManifestEntry],
) -> Result<Vec<u8>, AdapterError> {
    use flate2::write::GzEncoder;
    use flate2::Compression;

    let mut out = Vec::new();
    {
        let enc = GzEncoder::new(&mut out, Compression::default());
        let mut tar = tar::Builder::new(enc);

        for entry in entries {
            let full_path = folder.join(&entry.path);
            tar.append_path_with_name(&full_path, &entry.path)
                .map_err(|e| AdapterError::Archive(e.to_string()))?;
        }

        let enc = tar
            .into_inner()
            .map_err(|e| AdapterError::Archive(e.to_string()))?;

        enc.finish()
            .map_err(|e| AdapterError::Archive(e.to_string()))?;
    }

    Ok(out)
}

pub fn default_slug(folder_hash: &str) -> String {
    format!("folderr-{}", &folder_hash[..6])
}

pub fn sanitize_slug(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}