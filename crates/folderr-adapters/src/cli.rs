//! Shared subprocess helpers for CLI-based providers
//! (Surge, ShipStatic, Ephemo, and later Rollout / Wasmer).
//!
//! Why a shared module?
//!   - Windows-specific `.cmd` shim handling lives in one place.
//!   - Output capture and error formatting are identical across providers.
//!   - Keeps individual adapter files focused on provider-specific logic.

use crate::AdapterError;
use std::process::{Command, Output};

/// Captured output from a successful subprocess run (exit status 0).
pub(crate) struct CliOutput {
    pub stdout: String,
    pub stderr: String,
}

/// Build a cross-platform `Command` for a CLI tool.
///
/// Windows detail:
///   npm installs global CLIs as `.cmd` batch shims (e.g., `npx.cmd`,
///   `surge.cmd`). `Command::new("npx")` cannot execute a `.cmd` file
///   directly on Windows, so we invoke it through `cmd /C npx`.
///
/// `#[cfg(windows)]` is compile-time conditional compilation:
///   - Only the Windows branch is compiled into the binary on Windows.
///   - Zero runtime overhead / branching for the platform check.
#[cfg(windows)]
pub(crate) fn build_command(program: &str) -> Command {
    let mut c = Command::new("cmd");
    c.arg("/C").arg(program);
    c
}

#[cfg(not(windows))]
pub(crate) fn build_command(program: &str) -> Command {
    Command::new(program)
}

/// Spawn a CLI command, capture stdout/stderr, and fail on a nonzero exit.
///
/// Why `Command::output()` instead of `Command::status()`?
///   - `output()` creates pipes for stdout/stderr and reads them into memory,
///     which is required when we need to parse the result (URLs, claim codes).
///   - `status()` inherits the parent's terminal and only returns an ExitStatus
///     (used for interactive flows like `surge login`).
///
/// Important: `output()` sets stdin to null (no TTY).
/// That is why callers using `npx` MUST pass `--yes`, otherwise npx prompts
/// "Ok to proceed? (y)" and fails/hangs without an interactive terminal.
pub(crate) fn run_cli(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Result<CliOutput, AdapterError> {
    let mut cmd = build_command(program);

    for a in args {
        cmd.arg(a);
    }

    // Environment variables are safer than command-line flags for secrets
    // (avoids leaking tokens into process listings / shell history).
    for (k, v) in envs {
        cmd.env(k, v);
    }

    let output: Output = cmd
        .output()
        .map_err(|e| AdapterError::CommandFailed(format!("failed to spawn {}: {}", program, e)))?;

    // Subprocess output is not guaranteed valid UTF-8.
    // `from_utf8_lossy` replaces invalid sequences with U+FFFD instead of
    // failing the entire deploy over a stray byte in a CLI banner.
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() {
        // Include both streams so the user sees the provider's diagnostic.
        let msg = format!(
            "{} exited with code {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            program,
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        );
        return Err(AdapterError::CommandFailed(msg));
    }

    Ok(CliOutput { stdout, stderr })
}

/// Extract `http://` and `https://` URLs from free-form CLI output.
///
/// Why a manual byte scanner instead of a `regex` crate?
///   - Avoids adding a dependency just for a small scan.
///   - Scanning bytes (`&[u8]`) avoids UTF-8 char-boundary panics if the
///     output contains non-ASCII characters.
///
/// Algorithm:
///   - Find `https://` or `http://` via byte slice prefix checks.
///   - Consume printable ASCII until whitespace or closing delimiters.
///   - Trim trailing punctuation (`.,;:`) that often follows URLs in prose.
///   - Deduplicate while preserving first-seen order.
pub(crate) fn extract_urls(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut urls: Vec<String> = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let scheme_len = if bytes[i..].starts_with(b"https://") {
            Some(8)
        } else if bytes[i..].starts_with(b"http://") {
            Some(7)
        } else {
            None
        };

        if let Some(len) = scheme_len {
            let start = i;
            i += len;

            while i < bytes.len() {
                let b = bytes[i];

                // Non-printable or whitespace ends the URL.
                if b <= 0x20 || b >= 0x7F {
                    break;
                }

                let ch = b as char;
                // Common delimiters in human-readable CLI output.
                if matches!(ch, '"' | '\'' | ')' | ']' | '>' | '<' | ',') {
                    break;
                }
                i += 1;
            }

            // Safe to slice: every byte between start..i is ASCII (checked above),
            // so start and i are valid UTF-8 char boundaries.
            let mut url = text[start..i].to_string();

            while url.ends_with('.') || url.ends_with(';') || url.ends_with(':') {
                url.pop();
            }

            // `url.len() > 8` filters out bare "https://".
            if url.len() > 8 && !urls.contains(&url) {
                urls.push(url);
            }
        } else {
            i += 1;
        }
    }

    urls
}