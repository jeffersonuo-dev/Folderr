// Prevent the whole script from dying if Tauri global isn't ready yet.
let invoke = null;
let dialogOpen = null;

function waitForTauri() {
  return new Promise((resolve, reject) => {
    let tries = 0;
    const timer = setInterval(() => {
      tries++;
      const t = window.__TAURI__;
      if (t && t.core && t.core.invoke) {
        invoke = t.core.invoke;
        dialogOpen = t.dialog && t.dialog.open ? t.dialog.open.bind(t.dialog) : null;
        clearInterval(timer);
        resolve();
      } else if (tries > 50) {
        clearInterval(timer);
        reject(new Error("Tauri global not available. Did you launch the Tauri app (not a normal browser)?"));
      }
    }, 100);
  });
}

let providers = [];
let selectedProvider = "deed.page";

const folderEl = document.getElementById("folder");
const slugEl = document.getElementById("slug");
const outputEl = document.getElementById("output");
const claimBox = document.getElementById("claimBox");
const providersEl = document.getElementById("providers");
const toolsEl = document.getElementById("tools");
const tokenOut = document.getElementById("tokenOut");

function log(msg) {
  const line = `[${new Date().toLocaleTimeString()}] ${msg}`;
  outputEl.textContent += (outputEl.textContent ? "\n" : "") + line;
  outputEl.scrollTop = outputEl.scrollHeight;
}

async function refreshProviders() {
  try {
    providers = await invoke("list_providers");
    providersEl.innerHTML = "";
    providers.forEach((p) => {
      const div = document.createElement("div");
      div.className = "provider" + (p.id === selectedProvider ? " selected" : "");
      div.innerHTML = `<strong>${p.name}</strong><small>${p.auth_mode}</small>`;
      div.addEventListener("click", () => {
        selectedProvider = p.id;
        refreshProviders();
      });
      providersEl.appendChild(div);
    });
  } catch (e) {
    log("Failed to load providers: " + e);
  }
}

async function refreshTools() {
  try {
    const tools = await invoke("check_tools");
    toolsEl.textContent =
      "Detected tools: " +
      tools.map((t) => `${t.tool}: ${t.installed ? "✅" : "❌"}`).join("  |  ");
  } catch (e) {
    toolsEl.textContent = "Tool check failed: " + e;
  }
}

async function wireButtons() {
  // Browse folder
  document.getElementById("pickBtn").addEventListener("click", async () => {
    try {
      if (dialogOpen) {
        const selected = await dialogOpen({
          directory: true,
          multiple: false,
          title: "Choose a folder to deploy",
        });
        if (selected) folderEl.value = selected;
      } else {
        // Fallback: ask Tauri command
        const selected = await invoke("pick_folder");
        if (selected) folderEl.value = selected;
      }
    } catch (e) {
      log("Dialog error: " + e);
    }
  });

  // Dry-run preview
  document.getElementById("previewBtn").addEventListener("click", async () => {
    outputEl.textContent = "";
    log("Scanning folder: " + folderEl.value);
    try {
      const res = await invoke("preview_deploy", {
        folder: folderEl.value,
        provider: selectedProvider,
      });
      log("Preview result:\n" + JSON.stringify(res, null, 2));
    } catch (e) {
      log("Preview error: " + e);
    }
  });

  // Deploy
  document.getElementById("deployBtn").addEventListener("click", async () => {
    outputEl.textContent = "";
    claimBox.classList.add("hidden");
    log(`Starting deploy to ${selectedProvider}...`);
    log(`Command: folderr deploy "${folderEl.value}" --to ${selectedProvider} --slug ${slugEl.value || "(auto)"}`);
    try {
      const res = await invoke("deploy_site", {
        folder: folderEl.value,
        provider: selectedProvider,
        slug: slugEl.value.trim() ? slugEl.value.trim() : null,
      });
      log("Deploy completed:\n" + JSON.stringify(res, null, 2));
      if (res.claim_url || res.claim_code || res.expires_at) {
        claimBox.classList.remove("hidden");
        claimBox.innerHTML = `
          <strong>⚠️ Temporary site — claim it to keep it</strong><br/>
          ${res.expires_at ? `Expires: ${res.expires_at}<br/>` : ""}
          ${res.claim_url ? `Claim URL: <code>${res.claim_url}</code><br/>` : ""}
          ${res.claim_code ? `Claim Code: <code>${res.claim_code}</code><br/>` : ""}
          <small>Shown once. Do not share. Not stored in the keychain.</small>
        `;
      }
    } catch (e) {
      log("Deploy error: " + e);
    }
  });

  // Interactive auth
  document.getElementById("authBtn").addEventListener("click", async () => {
    const prov = document.getElementById("tokProvider").value;
    outputEl.textContent = "";
    log(`Launching interactive login for ${prov}...`);
    try {
      const msg = await invoke("auth_provider", { provider: prov });
      log("Auth result: " + msg);
    } catch (e) {
      log("Auth error: " + e);
    }
  });

  // Show token
  document.getElementById("showTokBtn").addEventListener("click", async () => {
    const prov = document.getElementById("tokProvider").value;
    const slug = document.getElementById("tokSlug").value;
    try {
      const tok = await invoke("get_token", { provider: prov, slug });
      tokenOut.textContent = tok
        ? `Token (${prov}/${slug}):\n${tok}`
        : `No token found for ${prov}/${slug}`;
    } catch (e) {
      tokenOut.textContent = "Error: " + e;
    }
  });

  // Forget token
  document.getElementById("forgetTokBtn").addEventListener("click", async () => {
    const prov = document.getElementById("tokProvider").value;
    const slug = document.getElementById("tokSlug").value;
    try {
      const removed = await invoke("forget_token", { provider: prov, slug });
      tokenOut.textContent = removed
        ? `Removed token for ${prov}/${slug}`
        : `No token found for ${prov}/${slug}`;
    } catch (e) {
      tokenOut.textContent = "Error: " + e;
    }
  });
}

(async () => {
  try {
    await waitForTauri();
    await wireButtons();
    await refreshProviders();
    await refreshTools();
    log("Folderr ready.");
  } catch (e) {
    outputEl.textContent = "Startup error: " + e;
  }
})();