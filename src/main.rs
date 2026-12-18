use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use folderr_adapters::{adapter_for, default_slug, sanitize_slug};
use folderr_core::{build_manifest, validate};
use folderr_secrets::{delete_token, load_token, save_token};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "folderr", version, about = "Point at a folder, get it online.")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Validate a folder and deploy (or dry-run) to a provider.
    Deploy {
        folder: PathBuf,
        #[arg(long, default_value = "deed.page")]
        to: String,
        #[arg(long)]
        slug: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },

    /// Interactive authentication for account-based providers.
    Auth {
        #[arg(long, default_value = "surge")]
        to: String,
    },

    /// Delete a stored token for provider + key slug.
    Forget {
        #[arg(long, default_value = "deed.page")]
        to: String,
        #[arg(long)]
        slug: String,
    },

    /// Print a stored token (debug/verification only).
    ShowToken {
        #[arg(long, default_value = "deed.page")]
        to: String,
        #[arg(long)]
        slug: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Deploy {
            folder,
            to,
            slug,
            dry_run,
        } => run_deploy(&folder, &to, slug.as_deref(), dry_run),

        Commands::Auth { to } => run_auth(&to),

        Commands::Forget { to, slug } => {
            let removed = delete_token(&to, &slug)?;
            if removed {
                println!("Removed token for {} / {}", to, slug);
            } else {
                println!("No token found for {} / {}", to, slug);
            }
            Ok(())
        }

        Commands::ShowToken { to, slug } => run_show_token(&to, &slug),
    }
}

fn run_auth(provider: &str) -> Result<()> {
    match provider {
        "surge" => {
            println!("Starting Surge login. Follow the prompts below...");
            let token = folderr_adapters::surge::interactive_login()?;
            save_token("surge", "account", &token)?;
            println!("Surge account token saved securely in OS keychain.");
            Ok(())
        }
        "rollout" => {
            println!("Starting Rollout login (Beta)...");
            folderr_adapters::rollout::interactive_login()?;
            println!("Rollout CLI session saved locally (~/.rollout/config.json).");
            Ok(())
        }
        "wasmer" => {
            println!("Starting Wasmer login...");
            folderr_adapters::wasmer::interactive_login()?;
            println!("Wasmer CLI session saved locally.");
            Ok(())
        }
        other => bail!("auth is not implemented for provider: {}", other),
    }
}

fn run_show_token(provider: &str, slug: &str) -> Result<()> {
    match load_token(provider, slug)? {
        Some(token) => {
            println!("Provider: {}", provider);
            println!("Key:      {}", slug);
            println!("Token:    {}", token);
            println!();
            println!("WARNING: Do not share this value.");
            Ok(())
        }
        None => {
            println!("No token found for {} / {}", provider, slug);
            Ok(())
        }
    }
}

fn run_deploy(
    folder: &Path,
    provider: &str,
    slug: Option<&str>,
    dry_run: bool,
) -> Result<()> {
    println!("Scanning {}...", folder.display());

    let manifest = build_manifest(folder)?;
    let validation = validate(folder, &manifest, provider);

    println!();
    println!("  Folder:    {}", folder.display());
    println!("  Provider:  {}", provider);
    println!("  Files:     {}", manifest.file_count);
    println!("  Size:      {} bytes", manifest.total_bytes);
    if let Some(largest) = &manifest.largest {
        println!("  Largest:   {} ({} bytes)", largest.path, largest.bytes);
    }
    println!("  Hash:      {}", &manifest.folder_hash[..16]);
    println!();

    if !validation.warnings.is_empty() {
        println!("  Warnings:");
        for w in &validation.warnings {
            println!("    ! {}", w);
        }
        println!();
    }

    if !validation.ok() {
        println!("  Errors:");
        for e in &validation.errors {
            println!("    x {}", e);
        }
        println!();
        bail!("validation failed — {} error(s)", validation.errors.len());
    }

    if dry_run {
        println!("  Dry run — nothing uploaded.");
        return Ok(());
    }

    let effective_slug = match slug {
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

    let adapter = adapter_for(provider)?;

    let key_suffix = adapter.token_key(&effective_slug);
    let existing_token = load_token(provider, &key_suffix)?;

    if existing_token.is_some() {
        println!("  Found stored token ({}) — will use it.", key_suffix);
    }

    println!("  Deploying to {}...", adapter.name());

    let result = adapter.deploy(folder, &manifest, slug, existing_token.as_deref())?;

    if let Some(tok) = &result.owner_token {
        let save_key = adapter.token_key(&effective_slug);
        save_token(provider, &save_key, tok)?;
        println!("  Owner token stored securely in OS keychain ({}).", save_key);
    }

    println!();
    println!("  Deployed!");
    println!("  URL:         {}", result.url);

    let has_claim = result.claim_url.is_some() || result.claim_code.is_some();
    if result.expires_at.is_some() {
        println!();
        println!("  ⚠️  TEMPORARY SITE — CLAIM IT TO KEEP IT");
        println!("  Expiry: {}", result.expires_at.as_deref().unwrap_or("unknown"));
    }

    if let Some(claim) = &result.claim_url {
        println!("  Claim URL:   {}", claim);
    }
    if let Some(code) = &result.claim_code {
        println!("  Claim Code:  {}", code);
    }

    if has_claim {
        println!();
        println!("  IMPORTANT: Save the claim link/code above. It is shown once.");
        println!("  Anyone with it can claim this site. Do not share it.");
        println!("  (Claim secrets are intentionally NOT stored in the OS keychain.)");
    }

    if result.owner_token.is_some() {
        println!("  (Owner token was saved to the OS keychain)");
    }

    Ok(())
}