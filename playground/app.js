(() => {
  "use strict";

  const WATCHDOG_MS = 2000;
  const WASM_URL = "./gift_wasm_client_bg.wasm";

  const elEditor = document.getElementById("editor");
  const elFileLabel = document.getElementById("active-file-label");
  const elWasmStatus = document.getElementById("wasm-status-pill");
  const elProofTier = document.getElementById("proof-tier-pill");
  const elBanner = document.getElementById("verdict-banner");
  const elMetaRow = document.getElementById("meta-row");
  const elOutputCode = document.getElementById("output-code");
  const elElapsed = document.getElementById("elapsed-label");
  const elThemeBtn = document.getElementById("btn-theme-toggle");

  let presetsById = new Map();
  let activePreset = null;
  let worker = null;
  let nextRpcId = 1;
  let wasmLinked = false;

  // Dedicated Web Worker source (in-memory Blob, zero external network/CDN calls)
  const workerScript = `
    let wasmExports = null;
    self.onmessage = async (ev) => {
      const msg = ev.data;
      const t0 = performance.now();
      if (msg.cmd === "init") {
        try {
          const resp = await fetch(msg.wasmUrl);
          if (!resp.ok) {
            self.postMessage({ id: msg.id, ok: false, wasmReady: false, reason: "HTTP " + resp.status });
            return;
          }
          const bytes = await resp.arrayBuffer();
          const mod = await WebAssembly.compile(bytes);
          const inst = await WebAssembly.instantiate(mod, {});
          wasmExports = inst.exports;
          self.postMessage({ id: msg.id, ok: true, wasmReady: true });
        } catch (err) {
          self.postMessage({ id: msg.id, ok: false, wasmReady: false, reason: String(err) });
        }
        return;
      }
      if (!wasmExports || typeof wasmExports.check_and_compile_json !== "function") {
        self.postMessage({
          id: msg.id,
          ok: false,
          wasmReady: false,
          elapsedMs: Math.round(performance.now() - t0),
          error: "WASM_NOT_LOADED"
        });
        return;
      }
      try {
        const raw = wasmExports.check_and_compile_json(JSON.stringify({
          cmd: msg.cmd,
          source: msg.source,
          fuelCap: 100000
        }));
        self.postMessage({
          id: msg.id,
          ok: true,
          wasmReady: true,
          elapsedMs: Math.round(performance.now() - t0),
          payload: JSON.parse(raw)
        });
      } catch (err) {
        self.postMessage({
          id: msg.id,
          ok: false,
          wasmReady: true,
          elapsedMs: Math.round(performance.now() - t0),
          error: String(err)
        });
      }
    };
  `;

  function spawnWorker() {
    if (worker) {
      worker.terminate();
    }
    const blob = new Blob([workerScript], { type: "application/javascript" });
    const url = URL.createObjectURL(blob);
    worker = new Worker(url);
    URL.revokeObjectURL(url);
  }

  function callWorkerWithWatchdog(payload) {
    return new Promise((resolve) => {
      const id = nextRpcId++;
      const timer = setTimeout(() => {
        spawnWorker();
        resolve({ ok: false, timeout: true, elapsedMs: WATCHDOG_MS });
      }, WATCHDOG_MS);

      const onMsg = (ev) => {
        if (!ev.data || ev.data.id !== id) return;
        clearTimeout(timer);
        worker.removeEventListener("message", onMsg);
        resolve(ev.data);
      };
      worker.addEventListener("message", onMsg);
      worker.postMessage({ id, ...payload });
    });
  }

  function setBanner(kind, text) {
    elBanner.className = "banner " + kind;
    elBanner.textContent = text;
  }

  function renderMeta(items) {
    elMetaRow.replaceChildren();
    for (const label of items) {
      const span = document.createElement("span");
      span.className = "pill";
      span.textContent = label;
      elMetaRow.appendChild(span);
    }
  }

  function renderOfflinePreview(preset, source) {
    // Anti-Simulation Rule: never fabricate a green Wall 2 VERIFIED badge without live WASM.
    if (preset && preset.expected_diagnostic) {
      const d = preset.expected_diagnostic;
      setBanner(
        "err",
        `[PREVIEW · WASM NOT BUILT] ${d.code} (${d.severity}) L${d.line}:${d.col} — ${d.message}`
      );
      renderMeta([preset.badge, `File: ${preset.file}`, "Mode: Static Fixture Preview"]);
      elOutputCode.textContent =
        `Counterexample Witness:\n  ${d.witness}\n\nInjected Diff:\n${preset.diff_note || ""}`;
      return;
    }
    if (preset && preset.rust0_reference) {
      setBanner(
        "warn",
        "[PREVIEW · WASM NOT BUILT] Showing deterministic Rust-0 reference output. Build `crates/gift-wasm-client` for live browser compilation."
      );
      renderMeta([preset.badge, `File: ${preset.file}`, `Source Bytes: ${source.length}`]);
      elOutputCode.textContent = preset.rust0_reference;
      return;
    }
    setBanner(
      "warn",
      "[WASM NOT BUILT] Build `crates/gift-wasm-client` (`wasm32-unknown-unknown`) and place `gift_wasm_client_bg.wasm` in `playground/` for live Wall 2 GFC3 verification."
    );
    renderMeta([
      preset ? preset.badge : "CUSTOM BUFFER",
      `Source Bytes: ${source.length}`,
      "Proof Tier: L2-VC-GFC3 (Awaiting WASM)"
    ]);
    elOutputCode.textContent = preset ? preset.summary : "Ready for live WASM compilation.";
  }

  async function runCurrentBuffer(cmdOverride) {
    const source = elEditor.value;
    const cmd = cmdOverride || (activePreset ? activePreset.cmd : "verify_run");
    const res = await callWorkerWithWatchdog({ cmd, source });

    elElapsed.textContent = `${res.elapsedMs ?? 0} ms`;

    if (res.timeout) {
      setBanner("err", `TIMEOUT (${WATCHDOG_MS}ms watchdog) — Web Worker terminated and respawned.`);
      renderMeta(["Watchdog Triggered", "Fuel Cap: 100,000"]);
      return;
    }

    if (res.wasmReady && res.payload) {
      const p = res.payload;
      if (p.proofTier) {
        elProofTier.textContent = `Proof Tier: ${p.proofTier}`;
      }
      if (p.ok) {
        setBanner("ok", `WALL 2 GFC3 VERIFIED (${p.proofTier || "L2-VC-GFC3"})`);
      } else {
        const first = (p.diagnostics && p.diagnostics[0]) || { code: "E-VERIFY", message: "Rejected" };
        setBanner("err", `${first.code}: ${first.message}`);
      }
      renderMeta([`cmd=${cmd}`, `bytes=${source.length}`, `elapsed=${p.elapsedMs ?? res.elapsedMs}ms`]);
      elOutputCode.textContent = p.rust0Output
        ? p.rust0Output.source
        : JSON.stringify(p, null, 2);
      return;
    }

    renderOfflinePreview(activePreset, source);
  }

  function selectPreset(id) {
    const preset = presetsById.get(id);
    if (!preset) return;
    activePreset = preset;
    elEditor.value = preset.source;
    elFileLabel.textContent = preset.file;
    runCurrentBuffer(preset.cmd);
  }

  function toggleTheme() {
    const html = document.documentElement;
    const next = html.getAttribute("data-theme") === "dark" ? "light" : "dark";
    html.setAttribute("data-theme", next);
    elThemeBtn.textContent = next === "dark" ? "Theme: Dark" : "Theme: Light";
  }

  async function init() {
    spawnWorker();
    elThemeBtn.addEventListener("click", toggleTheme);
    document.getElementById("btn-run-current").addEventListener("click", () => runCurrentBuffer());

    try {
      const resp = await fetch("./presets.json");
      const data = await resp.json();
      for (const p of data.presets || []) {
        presetsById.set(p.id, p);
      }
    } catch (err) {
      setBanner("err", `Failed to load presets.json: ${String(err)}`);
    }

    const initRes = await callWorkerWithWatchdog({ cmd: "init", wasmUrl: WASM_URL });
    wasmLinked = Boolean(initRes.wasmReady);
    elWasmStatus.textContent = wasmLinked ? "WASM: Ready (64 MiB)" : "WASM: Offline Preview";

    document.getElementById("btn-preset-valid").addEventListener("click", () => {
      selectPreset("valid_http1_framer");
    });
    document.getElementById("btn-preset-bug").addEventListener("click", () => {
      selectPreset("injected_clte_smuggling");
    });
    document.getElementById("btn-preset-rust0").addEventListener("click", () => {
      selectPreset("inspect_rust0_ledger");
    });

    selectPreset("valid_http1_framer");
  }

  window.addEventListener("DOMContentLoaded", init);
})();
