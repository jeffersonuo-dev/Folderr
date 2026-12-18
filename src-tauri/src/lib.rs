use folderr_adapters::{adapter_for, default_slug, sanitize_slug};
use folderr_core::{build_manifest, validate};
use folderr_secrets::{delete_token, load_token, save_token};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

#[derive(Serialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub auth_mode: String,
    pub notes: String,
}

#[derive(Serialize)]
pub struct ToolStatus {
    pub tool: String,
    pub installed: bool,
}

#[derive(Serialize)]
pub struct PreviewResponse {
    pub folder: String,
    pub provider: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub largest_path: Option<String>,
    pub largest_bytes: Option<u64>,
    pub folder_hash: String,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
pub struct DeployResponse {
    pub provider_id: String,
    pub url: String,
    pub claim_url: Option<String>,
    pub claim_code: Option<String>,
    pub expires_at: Option<String>,
    pub owner_token_saved: bool,
    pub token_key: String,
}

/// Open native folder picker. Returns selected path or None if cancelled.
#[tauri::command]
fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

/// Return the 6 Git-free providers.
#[tauri::command]
fn list_providers() -> Vec<ProviderInfo> {
    vec![
        ProviderInfo {
            id: "deed.page".into(),
            name: "deed.page".into(),
            auth_mode: "No account (owner token saved)".into(),
            notes: "Permanent. Pure HTTP. Works with zero installs.".into(),
        },
        ProviderInfo {
            id: "shipstatic".into(),
            name: "ShipStatic".into(),
            auth_mode: "Anonymous (claim URL)".into(),
            notes: "Expires in 3 days unless claimed. Needs Node.js/npx.".into(),
        },
        ProviderInfo {
            id: "ephemo".into(),
            name: "Ephemo".into(),
            auth_mode: "Anonymous (claim code)".into(),
            notes: "Expires in 24 hours unless claimed. Needs Node.js/npx.".into(),
        },
        ProviderInfo {
            id: "surge".into(),
            name: "Surge".into(),
            auth_mode: "Account login (saved in keychain)".into(),
            notes: "Permanent. Needs Node.js + surge CLI.".into(),
        },
        ProviderInfo {
            id: "rollout".into(),
            name: "Rollout (Beta)".into(),
            auth_mode: "CLI local session".into(),
            notes: "Cloudflare-backed beta host. Needs rollout CLI.".into(),
        },
        ProviderInfo {
            id: "wasmer".into(),
            name: "Wasmer".into(),
            auth_mode: "CLI login / WASMER_TOKEN".into(),
            notes: "Edge platform. Needs wasmer CLI.".into(),
        },
    ]
}

/// Check which external CLIs are on PATH.
#[tauri::command]
fn check_tools() -> Vec<ToolStatus> {
    let tools = ["node", "npx", "surge", "rollout", "wasmer"];
    tools
        .iter()
        .map(|&t| ToolStatus {
            tool: t.to_string(),
            installed: is_tool_installed(t),
        })
        .collect()
}

fn is_tool_installed(tool: &str) -> bool {
    #[cfg(windows)]
    let output = Command::new("where").arg(tool).output();
    #[cfg(not(windows))]
    let output = Command::new("which").arg(tool).output();

    matches!(output, Ok(o) if o.status.success())
}

/// Preview (dry-run): scan, validate, return summary without uploading.
#[tauri::command]
fn preview_deploy(folder: String, provider: String) -> Result<PreviewResponse, String> {
    let path = PathBuf::from(&folder);
    let manifest = build_manifest(&path).map_err(|e| e.to_string())?;
    let validation = validate(&path, &manifest, &provider);

    Ok(PreviewResponse {
        folder,
        provider,
        file_count: manifest.file_count,
        total_bytes: manifest.total_bytes,
        largest_path: manifest.largest.as_ref().map(|l| l.path.clone()),
        largest_bytes: manifest.largest.as_ref().map(|l| l.bytes),
        folder_hash: manifest.folder_hash[..16].to_string(),
        warnings: validation.warnings,
        errors: validation.errors,
    })
}

/// Run the full deploy pipeline from the GUI.
#[tauri::command]
fn deploy_site(
    folder: String,
    provider: String,
    slug: Option<String>,
) -> Result<DeployResponse, String> {
    let path = PathBuf::from(&folder);
    let manifest = build_manifest(&path).map_err(|e| e.to_string())?;
    let validation = validate(&path, &manifest, &provider);

    if !validation.ok() {
        return Err(format!(
            "Validation failed: {}",
            validation.errors.join("; ")
        ));
    }

    let slug_ref = slug.as_deref().filter(|s| !s.trim().is_empty());

    let effective_slug = match slug_ref {
        Some(s) => {
            let cleaned = sanitize_slug(s);
            if cleaned.is_empty() {
                default_slug(&manifest.folder_hash)
            } else {
                cleaned
            }
        }
        None => default_slug(&manifest.folder_hash),
    };

    let adapter = adapter_for(&provider).map_err(|e| e.to_string())?;
    let token_key = adapter.token_key(&effective_slug);
    let existing_token = load_token(&provider, &token_key).map_err(|e| e.to_string())?;

    let result = adapter
        .deploy(&path, &manifest, slug_ref, existing_token.as_deref())
        .map_err(|e| e.to_string())?;

    let mut owner_token_saved = false;
    if let Some(tok) = &result.owner_token {
        let save_key = adapter.token_key(&effective_slug);
        save_token(&provider, &save_key, tok).map_err(|e| e.to_string())?;
        owner_token_saved = true;
    }

    Ok(DeployResponse {
        provider_id: result.provider_id,
        url: result.url,
        claim_url: result.claim_url,
        claim_code: result.claim_code,
        expires_at: result.expires_at,
        owner_token_saved,
        token_key,
    })
}

/// Launch provider interactive login in a visible console window (Windows-friendly).
/// For Surge, also captures `surge token` and saves it in keychain.
#[tauri::command]
fn auth_provider(provider: String) -> Result<String, String> {
    match provider.as_str() {
        "surge" => {
            // Run `surge login` in a new console window so user sees prompts.
            run_in_new_console("surge", &["login"])?;
            // Capture token via existing adapter helper.
            let token = folderr_adapters::surge::interactive_login_token_only()
                .map_err(|e| e.to_string())?;
            save_token("surge", "account", &token).map_err(|e| e.to_string())?;
            Ok("Surge logged in and token saved to OS keychain.".into())
        }
        "rollout" => {
            run_in_new_console("rollout", &["login"])?;
            Ok("Rollout CLI session saved locally.".into())
        }
        "wasmer" => {
            run_in_new_console("wasmer", &["login"])?;
            Ok("Wasmer CLI session saved locally.".into())
        }
        other => Err(format!("Interactive auth not supported for: {}", other)),
    }
}

/// Spawn a CLI in a new console window and wait for it to finish.
fn run_in_new_console(program: &str, args: &[&str]) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x00000010;

        // Route through cmd /C so npm .cmd shims (surge, rollout, wasmer) resolve.
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg(program).args(args);
        cmd.creation_flags(CREATE_NEW_CONSOLE);

        let status = cmd.status().map_err(|e| format!("spawn failed: {}", e))?;
        if !status.success() {
            return Err(format!("{} login failed or was cancelled", program));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(program);
        cmd.args(args);
        let status = cmd.status().map_err(|e| format!("spawn failed: {}", e))?;
        if !status.success() {
            return Err(format!("{} login failed", program));
        }
        Ok(())
    }
}

#[tauri::command]
fn get_token(provider: String, slug: String) -> Result<Option<String>, String> {
    load_token(&provider, &slug).map_err(|e| e.to_string())
}

#[tauri::command]
fn forget_token(provider: String, slug: String) -> Result<bool, String> {
    delete_token(&provider, &slug).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            list_providers,
            check_tools,
            preview_deploy,
            deploy_site,
            auth_provider,
            get_token,
            forget_token
        ])
        .run(tauri::generate_context!())
        .expect("error while running Folderr GUI");
}