//! # folderr-secrets
//!
//! Thin, testable wrapper around the operating system's native credential store.
//!
//! Architectural boundaries:
//!   - `folderr-core`  = pure domain (folders, hashes, validation). No OS calls.
//!   - `folderr-adapters` = HTTP/providers. Receives tokens as `&str` params.
//!   - `folderr-secrets`  = owns OS credential storage. Nothing else.
//!
//! Security rules (from the PRD):
//!   1. Tokens NEVER go into plaintext files (JSON, logs, tarballs, snapshots).
//!   2. Tokens are keyed by `folderr/{provider}/{slug}`.
//!   3. No homegrown crypto for tokens. The OS encrypts and gates access behind
//!      the user's login session (Touch ID / Windows Hello / login password).

use keyring::Entry;
use thiserror::Error;

/// Domain-specific error for secret operations.
/// We wrap `keyring`'s error into a String here so callers don't need to
/// depend on `keyring`'s internal error type (reduces coupling).
#[derive(Debug, Error)]
pub enum SecretsError {
    #[error("keychain error: {0}")]
    Keychain(String),
}

/// Construct the canonical keychain identifier for a provider + site slug.
///
/// Why combine them into a single string?
///   - Windows Credential Manager stores entries by a "target name" (service)
///     and a "user name". Many cross-platform wrappers map `Entry::new(service, user)`.
///   - Encoding both provider and slug in the service string guarantees:
///       * Two providers with the same slug do not collide.
///       * Two slugs for the same provider do not collide.
///       * `forget --to X --slug Y` maps deterministically to one entry.
///   - Format `folderr/{provider}/{slug}` is human-readable when inspected via
///     `cmdkey /list` or Keychain Access.app.
fn entry_key(provider: &str, slug: &str) -> String {
    format!("folderr/{}/{}", provider, slug)
}

/// Small helper that constructs a `keyring::Entry` with our namespace.
/// `Entry::new` can fail on some platforms (e.g., unavailable Secret Service),
/// so it returns Result<Entry, SecretsError>.
fn entry(provider: &str, slug: &str) -> Result<Entry, SecretsError> {
    // Second argument is the "username" field in the OS credential store.
    // "folderr" keeps the UI tidy in Windows Credential Manager.
    Entry::new(&entry_key(provider, slug), "folderr")
        .map_err(|e| SecretsError::Keychain(e.to_string()))
}

/// Store or overwrite a token for `(provider, slug)`.
///
/// On Windows: writes to Credential Manager under DPAPI.
/// Overwrites any previous value for the same key — which is what we want on
/// first publish (new token) or token rotation.
pub fn save_token(provider: &str, slug: &str, token: &str) -> Result<(), SecretsError> {
    let e = entry(provider, slug)?;
    e.set_password(token)
        .map_err(|e| SecretsError::Keychain(e.to_string()))
}

/// Retrieve a stored token.
///
/// Returns `Ok(None)` when no entry exists. This is NOT an error:
///   - First deploy for a slug: no token yet -> normal flow (CREATE).
///   - User ran `forget`: no token -> normal flow (next deploy CREATEs again).
///
/// Pattern matching on `keyring::Error::NoEntry` is important:
/// if we used `.ok()`, we would silently swallow real keychain failures
/// (permissions, locked keyring) and treat them as "no token".
pub fn load_token(provider: &str, slug: &str) -> Result<Option<String>, SecretsError> {
    let e = entry(provider, slug)?;
    match e.get_password() {
        Ok(tok) => Ok(Some(tok)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(other) => Err(SecretsError::Keychain(other.to_string())),
    }
}

/// Delete a stored token.
///
/// Returns `Ok(true)` if something was deleted, `Ok(false)` if the entry did
/// not exist. Making deletion idempotent means `folderr forget` can be run
/// twice safely without producing a scary error.
pub fn delete_token(provider: &str, slug: &str) -> Result<bool, SecretsError> {
    let e = entry(provider, slug)?;
    match e.delete_password() {
        Ok(()) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(other) => Err(SecretsError::Keychain(other.to_string())),
    }
}