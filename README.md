# Folderr

**Point at a folder, get it online.**

A local-first, serverless, Git-free static site deployer written in Rust for Windows, macOS, and Linux.

Folderr takes any existing folder of static files — including click-through interstitial pages — and deploys it to multiple hosting providers from one CLI or desktop app. No Git repository, no backend server of your own, and no plaintext credential files.

---

## ⚠️ Security & Safety Notes (Read First)

- **Never commit real tokens or `.env` files.** Folderr stores long-lived credentials in the OS keychain, not in the repository.
- **Rotate any token that was ever pasted into screenshots, chat, logs, or public issues.** Treat it as compromised immediately.
- **Claim links and claim codes are bearer credentials.** Whoever opens or enters them first owns the site. Save them privately and never share them.
- **`folderr show-token` prints a live credential to your terminal.** Use it only for local debugging and clear your terminal history afterwards.
- **Surge has no `_headers` support.** If a page must not be cached, put `<meta http-equiv="Cache-Control" content="no-store">` in the HTML itself.
- **You are responsible for what you deploy and for complying with each provider's Terms of Service.**
- Folderr does **not** host, proxy, or store your websites. It only uploads a local folder to the provider you choose.

---

## Why Folderr?

Most static hosts expect a specific workflow: Git push, dashboard YAML, or an account wall before you see a URL. Folderr takes a different approach:

- **No Git required** — deploy directly from a local folder.
- **No server of our own** — the app talks directly to provider APIs or CLIs.
- **Trust the folder (Option A)** — uploads files byte-for-byte (minus a safe ignore list). No HTML rewriting, no injected headers, no hidden config files.
- **One interface, six providers** — unified validation, dry-run, and normalized deploy results.
- **OS-native secrets** — long-lived tokens live in Windows Credential Manager / macOS Keychain / Linux Secret Service. Claim secrets are shown once and never persisted.
- **Synchronous Rust core** — no async runtime; uses blocking `ureq`, `std::process::Command`, and pure-Rust TLS/compression.
- **CLI + Desktop GUI** — a headless CLI and a Tauri v2 desktop app sharing the exact same crates.

---

## Supported Providers (Git-Free Core)

| Provider | Auth Model | Permanence | Deploy Mechanism | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **deed.page** | None → owner token on first publish | Permanent | HTTP `PUT` tarball (`ureq`) | Per-site owner token saved in OS keychain. **Works with zero external installs.** |
| **Surge** | Account (`surge login` → token) | Permanent | `surge` CLI subprocess | Account token passed via `SURGE_TOKEN`. Needs Node.js + `surge`. |
| **ShipStatic** | None (anonymous) | 3 days → claim URL | `npx --yes @shipstatic/ship` | Claim URL shown once, never stored. Needs Node.js/npx. |
| **Ephemo** | None (anonymous) | 24 hours → claim code | `npx --yes ephemo -y` | 8-char claim code shown once, never stored. Needs Node.js/npx. |
| **Rollout** *(Beta)* | CLI session (`rollout login`) | Permanent | `rollout deploy` | Uses CLI local config (`~/.rollout/config.json`). Beta: behavior may change. |
| **Wasmer** | CLI login or `WASMER_TOKEN` | Permanent | `wasmer deploy` | Supports keychain token via `WASMER_TOKEN`. Needs Wasmer CLI. |

> **Out of scope in v1:** Render, Railway, GitHub Pages, Netlify, Vercel, Cloudflare Pages. Those are mainstream or Git-centric; Folderr v1 targets **Git-free, direct-upload** providers.

---

## Installation

### Option A — Download the Desktop Installer (Recommended for non-developers)

1. Open the **[Releases](../../releases)** page.
2. Download the installer for your OS:
   - **Windows:** `Folderr_0.1.0_x64-setup.exe` or `Folderr_0.1.0_x64_en-US.msi`
   - **macOS:** `Folderr_0.1.0_aarch64.dmg` or `Folderr_0.1.0_x64.dmg`
   - **Linux:** `folderr_0.1.0_amd64.deb` or `folderr_0.1.0_amd64.AppImage`
3. Run the installer and open **Folderr**.

> **Windows note:** Tauri uses **WebView2**, which is built into Windows 11 and most updated Windows 10 machines. If missing, the installer bootstraps it.

### Option B — Build from Source

#### Prerequisites

| Tool | Windows | macOS | Linux |
| :--- | :--- | :--- | :--- |
| **Rust** (stable) | [rust-lang.org/tools/install](https://www.rust-lang.org/tools/install) | same | same |
| **C++ linker** | Visual Studio Build Tools → *Desktop development with C++* | `xcode-select --install` | `build-essential` |
| **Node.js LTS** *(optional)* | `winget install OpenJS.NodeJS.LTS` | `brew install node` | `sudo apt install nodejs npm` |
| **Tauri CLI** *(GUI only)* | `npm install -g @tauri-apps/cli@latest` | same | same |

#### Build CLI only

```bash
git clone https://github.com/<your-username>/folderr.git
cd folderr
cargo build --release
```
Build Desktop GUI
cargo tauri dev      # run in development
cargo tauri build    # produce installers in target/release/bundle/

Provider	What the user must install
deed.page	Nothing — pure HTTP built into Folderr
ShipStatic / Ephemo	Node.js (npx available)
Surge	Node.js + npm install -g surge
Rollout	Node.js + npm install -g @rollout-run/cli
Wasmer	Wasmer CLI: iwr https://get.wasmer.io -useb | iex (PowerShell) ####for more information or installation guides https://github.com/wasmerio/wasmer-install

:: Dry-run (no network, no account)
folderr deploy C:\dev\test-site --to deed.page --dry-run

:: Zero-account pure HTTP deploy
folderr deploy C:\dev\test-site --to deed.page --slug my-test-site-7f3k

:: Anonymous ephemeral deploy (claim link)
folderr deploy C:\dev\test-site --to shipstatic

:: Anonymous ephemeral deploy (claim code)
folderr deploy C:\dev\test-site --to ephemo

:: Account-based deploy
folderr auth --to surge
folderr deploy C:\dev\test-site --to surge --slug my-site-7f3k

:: Inspect or remove stored tokens
folderr show-token --to deed.page --slug my-test-site-7f3k
folderr forget --to deed.page --slug my-test-site-7f3k

folderr deploy <FOLDER> [--to <PROVIDER>] [--slug <SLUG>] [--dry-run]
folderr auth   [--to <PROVIDER>]
folderr forget [--to <PROVIDER>] --slug <KEY>
folderr show-token [--to <PROVIDER>] --slug <KEY>
Command	What it does
deploy	Walk folder, apply ignore list, hash files, validate limits, upload
auth	Run interactive provider login (surge, rollout, wasmer)
forget	Delete a stored credential from the OS keychain
show-token	Debug only — prints a stored token (do not share)
Default provider: deed.page.

Security Model
Secret	Stored where	Shown to user?
deed.page owner token	OS keychain (folderr/deed.page/<slug>)	No (saved silently)
Surge account token	OS keychain (folderr/surge/account)	No
Wasmer token	OS keychain or CLI session	No
ShipStatic claim URL / Ephemo claim code	Nowhere	Shown once with warning
Snapshots/logs	Plain files (protected by full-disk encryption)	Contain no tokens

Tokens are encrypted by the OS: Windows DPAPI via Credential Manager, macOS Keychain, Linux Secret Service.

Folderr never implements custom token encryption and never stores tokens in JSON, logs, or tarballs.

surge login, rollout login, and wasmer login run interactively with inherited stdio; Folderr never collects passwords.

Anonymous claim links/codes are bearer credentials and are intentionally not stored.

Verify stored entries on Windows:
cmdkey /list | findstr folderr

Architecture
folderr/
├── Cargo.toml                  # Workspace root + folderr-cli
├── src/main.rs                 # CLI (clap)
├── crates/
│   ├── folderr-core/           # Domain: walk, ignore list, SHA-256 manifest, validate
│   ├── folderr-adapters/       # Ports & adapters (HTTP + subprocess)
│   └── folderr-secrets/        # OS keychain wrapper (`keyring`)
├── src-tauri/                  # Tauri v2 desktop shell + Rust commands
└── ui/                         # Plain HTML/CSS/JS frontend (no bundler)

## Software Engineering Techniques Used

| Technique | Where in Folderr | Why it was used |
| :--- | :--- | :--- |
| **Hexagonal architecture / Ports & Adapters** | `folderr-core` (domain) vs `folderr-adapters` (providers) | Isolates pure domain logic from external APIs/CLIs, so providers can be swapped or added without touching the core |
| **Cargo workspace monorepo** | Root `Cargo.toml` with `core`, `adapters`, `secrets`, `cli`, `src-tauri` | Shared dependency versions, one lockfile, clean crate boundaries, one release profile |
| **Separation of concerns** | Core (walk/hash/validate), adapters (upload), secrets (keychain), CLI/GUI (presentation) | Each layer owns one job and can be tested independently |
| **Trait objects & dynamic dispatch** | `Box<dyn HostingAdapter>` in `adapter_for()` | Runtime provider selection from CLI flag/GUI card without giant match statements in UI code |
| **Trait default methods** | `HostingAdapter::token_key()` returns slug by default; Surge overrides to `"account"` | Supports per-site, account-level, and anonymous credential scopes with minimal boilerplate |
| **Typed errors in libraries, `anyhow` at boundary** | `FolderrError`, `AdapterError`, `SecretsError` (`thiserror`) + `anyhow` in `main.rs` | Library callers can match on known errors; CLI prints readable error chains |
| **Anti-corruption layer** | Normalized `DeployResult` across 6 providers | Hides differing provider JSON/CLI output from the UI; provider API drift affects one adapter only |
| **TOCTOU mitigation** | `build_tar_gz()` iterates the already-validated `manifest.entries` | Guarantees uploaded bytes equal validated bytes (no second directory walk during upload) |
| **Deterministic manifests** | Entries sorted by path, SHA-256 content hashes, `folder_hash` over `path + NUL + hash + \n` | Same folder produces the same hash on Windows and Linux; enables change detection and comparison |
| **Content-addressable change detection** | SHA-256 of file bytes, not timestamps | Copying a file changes mtime but not content; mirrors Git/Docker behavior |
| **Boundary input normalization** | `sanitize_slug`, `default_slug`, `\` → `/` path normalization | Untrusted CLI/UI input and OS-specific paths are cleaned once at the edge |
| **Secure defaults** | Hardcoded ignore list (`.git`, `node_modules`, `.env*`, etc.) | Users can point at real folders without accidentally uploading secrets |
| **OS-native secret storage** | `keyring` v2 → Windows Credential Manager (DPAPI), macOS Keychain, Linux Secret Service | No custom crypto for tokens; credentials are tied to the user's login |
| **Secret classification** | Long-lived tokens → keychain; claim links/codes → shown once, never persisted | Matches threat model: one-time ownership secrets shouldn't sit in app state |
| **Credential lifecycle orchestration** | CLI loads token before deploy, saves only when provider issues a new owner token | Adapters stay stateless and testable; updates don't overwrite existing tokens with `None` |
| **Fail-fast validation** | `validate()` runs before any network call or keychain lookup; `--dry-run` | Prevents failed uploads and confusing provider errors |
| **Compile-time platform selection** | `#[cfg(windows)]` in `cli::build_command`, `src-tauri` console spawn | Zero runtime overhead for OS-specific `.cmd` shim handling |
| **Subprocess abstraction** | `folderr-adapters::cli::run_cli` | One place handles Windows `cmd /C`, output capture, exit codes, and error formatting for all CLI providers |
| **Defensive external parsing** | `serde_json::Value` + alias key lists; byte-level URL scanner; claim-code heuristics | Survives minor provider API/CLI output changes and non-UTF-8 banners |
| **Sync-first design (YAGNI)** | `ureq`, `std::process::Command`; no `tokio`/async | Removes async complexity for an I/O-bound local tool; faster compile and simpler error handling |
| **Zero native dependency choice** | `ureq` (rustls), `flate2` (miniz_oxide), no OpenSSL/zlib C build | Reliable Windows builds without external C toolchains |
| **Single-binary dual interface** | CLI (`clap`) + Tauri GUI share the same core/adapters/secrets crates | One implementation of the deploy pipeline, two presentation layers |
| **Idempotent operations** | `delete_token` returns `Ok(false)` when no keychain entry exists | `forget` can be run safely multiple times |
| **Release engineering** | `[profile.release]` with `strip`, `lto`, `opt-level = "z"`, `panic = "abort"` | Small distributable executable; dev profile stays fast to compile |
| **Cross-platform CI mindset** | GitHub Actions matrix for Windows/macOS/Linux builds | Avoids cross-compilation issues; each OS builds natively |
