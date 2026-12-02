> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/WASM_PLAYGROUND_G1_SPEC.md)

# Zero-Install Browser WASM Playground — Architecture Specification

- **Document ID**: `GIFT-ARCH-WASM-PLAYGROUND-V1`
- **Status**: Normative Architecture Specification
- **Target Deployment**: Static HTTPS site (GitHub Pages / Cloudflare Pages), zero backend servers, zero telemetry.
- **Normative Language**: `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, and `MAY` are interpreted per RFC 2119.
- **Related Specifications**: [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md) · [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) · [`docs/domains/README.md`](../domains/README.md)

## 1. Design Mandate and Zero-Simulation Principle

The Browser WASM Playground eliminates the adoption cliff where first-time technical visitors refuse to install a local toolchain before seeing falsifiable proof. The Playground MUST deliver a **<= 15-second Time-to-First-Proof** experience directly in any modern browser.

**Non-Negotiable Anti-Simulation Rule**:
The Playground MUST execute the **real Gift compiler pipeline (Wall 1) and the real Wall 2 TCB verifier** compiled to `wasm32-unknown-unknown`. Client-side JavaScript regex pre-checks, canned diagnostic responses, or mock verification badges are strictly forbidden. Any arbitrary user edit to source code or contracts MUST flow through the real WASM compiler, real VC generator/checker, and real Wall 2 certificate verifier (`T2` independent check).

## 2. System & Crate Topology

The Gift core compiler and Wall 2 verifier exhibit zero external OS dependencies when heavy native backends are disabled via Cargo features (Tier 0 / Tier 1 air-gapped profile). The Playground reuses this topology directly without forking compiler logic:

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ Browser Main Thread (Static HTML + CSS + CodeMirror 6 + 3-Button UI)       │
│   - Zero backend API calls; strict CSP (`connect-src 'none'`)              │
│   - 2,000 ms hard watchdog (`worker.terminate()` + instant respawn)        │
│   - LZ-string URL hash serializer (`#v1=<base64url>`)                      │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ Typed postMessage RPC (request_id, cmd)
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ Dedicated Web Worker (`playground_worker.js`)                              │
│   - Holds compiled `WebAssembly.Module` (reused across respawns)           │
│   - Enforces deterministic `UpqVm` fuel cap (default: 100,000 steps)       │
│   - Thin `wasm-bindgen` JSON/UTF-8 boundary                                │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ wasm32-unknown-unknown
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ `crates/gift-playground-wasm` (opt-level="z", lto="fat", panic="abort")    │
│                                                                            │
│  [Wall 1 — Frontend, Verification, VM, Rust-0 (--no-default-features)]     │
│    gift-ir        (0 external deps)                                        │
│    gift-syntax    (0 external deps)                                        │
│    gift-typeck    (0 external deps)                                        │
│    gift-effect    (0 external deps)                                        │
│    gift-mem       (0 external deps)                                        │
│    gift-verify    (0 external deps; real VC lowering & counterexamples)    │
│    gift-runtime   (feature = "no-os-io"; L1/L4 deterministic `UpqVm`)      │
│    gift-codegen   (feature = "rust0-only"; strips cranelift, object,       │
│                    target-lexicon, wasm-encoder, wasmparser, ELF/PE/MachO) │
│                                                                            │
│  [Wall 2 — Air-Gapped Verifier (#![no_std], #![forbid(unsafe_code)])]      │
│    gift-tcb-core  (0 external deps; independent GFC3-v1 & SHA-256 check)   │
│    gift-verdict-mux                                                        │
└────────────────────────────────────────────────────────────────────────────┘
```

### 2.1 Required Workspace Feature Hygiene

1. **`crates/gift-codegen/Cargo.toml`**: Provide an explicit `rust0-only` feature (or rely on `--no-default-features`) that excludes `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object`, `target-lexicon`, `object`, `wasm-encoder`, and `wasmparser`.
2. **`crates/gift-runtime/Cargo.toml`**: Provide a `no-os-io` feature gating L2 `OsKernelHost` filesystem/socket bindings so L1/L4 `UpqVm` compiles cleanly on `wasm32-unknown-unknown` with deterministic virtual I/O buffers.
3. **`crates/gift-playground-wasm/Cargo.toml`**:
   - `crate-type = ["cdylib"]`
   - Profile `[profile.wasm-release]`: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`.
   - Post-build pass: `wasm-opt -Oz --strip-debug --enable-bulk-memory` followed by `brotli -q 11`.
4. **Honest Prerequisite Lock**: The Playground SHALL NOT be marked launch-ready until `GAP-V3-01` (real VC lowering for `always`/`keep`/`never` with counterexample witnesses) and `U8`/`BytesView` frontend lowering are active in `gift-verify` and `gift-syntax` so the default HTTP/1.1 framing target runs end-to-end without stubbing.

## 3. Hard Bundle Size and Latency Budgets (CI-Enforced)

Every pull request touching `crates/gift-playground-wasm/` or `web/playground/` MUST pass the automated size and Playwright latency checks below. Exceeding any **CI Blocking Ceiling** fails the build.

| Budget Item | Target | CI Blocking Ceiling | Measurement Method |
| :--- | ---: | ---: | :--- |
| Uncompressed `gift_playground_bg.wasm` | `<= 1.2 MB` | `<= 2.0 MB` | `stat -c%s` after `wasm-opt -Oz --strip-debug` |
| Brotli-compressed `.wasm.br` (wire transfer) | **`<= 380 KB`** | **`<= 500 KB`** | `brotli -q 11` |
| Frontend static bundle (HTML + CSS + CodeMirror 6 + Gift grammar) | `<= 150 KB` (Br) | `<= 200 KB` (Br) | Monaco Editor (`3+ MB`) is strictly forbidden |
| Total cold-start network transfer | **`<= 530 KB`** (Br) | **`<= 700 KB`** (Br) | Lighthouse / Playwright network trace |
| Cold WASM instantiation time | `<= 250 ms` | `<= 500 ms` | Playwright Chromium headless |
| Check + Wall 2 Verify + Rust-0 Emit (p95, ~300 LOC HTTP/1.1 target) | **`<= 50 ms`** | **`<= 150 ms`** | 100 runs post-warmup in dedicated worker |

## 4. Web Worker Sandbox & Resource Isolation Protocol

### 4.1 Security & Content-Security-Policy (CSP)

The static host MUST serve the Playground with strict isolation headers:

```http
Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

- `connect-src 'none'` guarantees at the browser security layer that **zero user code or telemetry can ever leave the browser**.
- The WASM linear memory ceiling MUST be bounded to `64 MiB` (`-C link-arg=--max-memory=67108864`).

### 4.2 Dual Termination Defense (Anti-Infinite-Loop Watchdog)

User-editable code can contain non-terminating loops or pathological expressions. Execution is guarded by two independent layers:

1. **Deterministic VM Fuel Cap (Inner Guard)**: `UpqVm` decrements a step counter on every instruction and halts cleanly with `Outcome4::Halt(FuelExhausted)` at `100,000` steps (user-adjustable up to `500,000` max).
2. **Main-Thread Hard Watchdog (Outer Guard)**: Every RPC dispatched to the Web Worker arms a `2,000 ms` timer. If the worker does not reply before expiry:
   - Main thread immediately invokes `worker.terminate()`.
   - UI renders a structured `TIMEOUT (2000ms watchdog)` diagnostic banner without freezing the page.
   - Main thread spawns a fresh Web Worker and re-instantiates from the cached `WebAssembly.Module` (`< 25 ms` recovery).

### 4.3 Typed `postMessage` Worker RPC Schema

```typescript
// Main Thread -> Web Worker
type WorkerRequest =
  | { id: number; cmd: "init"; wasmUrl: string }
  | { id: number; cmd: "check"; source: string }
  | { id: number; cmd: "verify_run"; source: string; vectors: TestVector[]; fuelCap?: number }
  | { id: number; cmd: "emit_rust0"; source: string }
  | { id: number; cmd: "verify_gfc3_raw"; certBytesHex: string };

// Web Worker -> Main Thread
type WorkerResponse = {
  id: number;
  ok: boolean;
  elapsedMs: number;
  diagnostics: Diagnostic[];        // exact code, severity, span (line/col), message, witness?
  wall2Verdict?: {
    status: "VERIFIED" | "REJECTED";
    certSha256: string;
    contracts: { name: string; kind: "always" | "keep" | "never"; passed: boolean; witness?: string }[];
  };
  vectorResults?: { name: string; expected: string; actual: string; passed: boolean; fuelUsed: number }[];
  rust0Output?: {
    source: string;
    sha256: string;
    sourceMap: { giftLine: number; rustStartLine: number; rustEndLine: number }[];
  };
};
```

## 5. Three-Button Instant Falsification Funnel

The Playground opens with the **HTTP/1.1 Framer Reference Target** (`examples/langsec_http1_framer/http1_framer_spec.gift`) preloaded, plus a clean preset selector for `01_payment_ledger.gift`, `04_ct_mac.gift`, and `tar_header.gift`. No modal popups, no login wall, and no introductory prose block obscure the editor.

### Button 1 — `[Verify & Run Valid]`

- **Pipeline Executed**: `gift-syntax` $\to$ `gift-typeck` $\to$ `gift-effect` $\to$ `gift-mem` $\to$ `gift-verify` (real VC discharge) $\to$ emit `GFC3-v1` certificate $\to$ **in-browser Wall 2 `gift-tcb-core` independent verification** $\to$ `UpqVm` execution across 12 bundled test vectors (valid RFC 9112 requests + all 9 CVE smuggling payloads).
- **UI Output**:
  - Green `WALL 2 GFC3 VERIFIED` badge with deterministic certificate SHA-256 prefix (hover/click to copy full 64-hex digest).
  - Per-contract status list (`always`, `keep`, `never`) showing each verified obligation.
  - Adversarial vector table confirming valid requests succeed and all smuggling payloads return `Outcome4::Fail(SmuggleError::*)`.
  - Exact wall-clock duration in milliseconds (`< 50 ms` target).

### Button 2 — `[Inject Smuggling Bug]`

- **Pipeline Executed**: Applies a highlighted 1-line CVE mutation diff directly into the live CodeMirror 6 buffer (defaults to **Variant N1 / CVE-2022-32213** CL.TE coexistence; dropdown lets the user cycle through all 5 negative variants N1–N5) and immediately runs the real compiler + Wall 2 verifier.
- **UI Output**:
  - Red `VERIFICATION FAILED` badge + Wall 2 `REJECTED` verdict.
  - Exact structured diagnostic code, inline red squiggle on the exact offending source span, and a **concrete Counterexample Witness** (e.g., `st.has_cl = true, st.has_te = false -> next.has_cl = true, next.has_te = true violates never te_cl_smuggling`).
  - One-click `[Revert Diff]` button, while keeping the buffer 100% freely editable so skeptics can invent their own bypass attempts.

### Button 3 — `[Inspect Deterministic Rust-0]`

- **Pipeline Executed**: Invokes `gift-codegen` (`rust0-only`) on the current editor buffer to emit `#![forbid(unsafe_code)]`, zero-heap, checked-arithmetic Rust-0 source code.
- **UI Output**:
  - Side-by-side split pane linking each Gift intent contract on the left to the corresponding Rust-0 lines on the right via deterministic `GFTSPAN1` line mappings.
  - Emitted Rust-0 SHA-256 fingerprint (proving bit-exact determinism across repeated runs and native `giftc` CLI builds).
  - Utility controls: `[Copy Rust-0]`, `[Download .rs + .gfc3]`, and `[Share Permalink]` (encodes editor state into `#v1=<base64url(lz-string)>` with zero server storage).

## 6. Offline Determinism & Cross-Target Parity Verification

### 6.1 Native-vs-WASM Bit-Exact Parity Gate

A critical trust requirement is that the browser WASM build produces **bit-for-bit identical** outputs to the native `giftc` CLI. CI MUST execute `scripts/test_playground_e2e.py` against all preset examples and verify:

1. **Certificate Parity**: `SHA256(wasm.gfc3) == SHA256(native_giftc.gfc3)` on every valid preset.
2. **Rust-0 Codegen Parity**: `SHA256(wasm.rust0_source) == SHA256(native_giftc.rust0_source)` on every valid preset.
3. **Diagnostic Code Parity**: On all 5 CVE negative variants (N1–N5), the WASM build emits the exact same diagnostic code and rejection status as native `giftc verify`.
4. **Wall 2 Tamper Rejection**: Calling `verify_gfc3_raw` with a single bit flipped in a valid `GFC3-v1` certificate MUST return `wall2Verdict.status === "REJECTED"`.

### 6.2 Offline & E2E Acceptance Suite (`scripts/test_playground_e2e.py`)

Automated Playwright Chromium headless tests MUST assert all 6 release conditions:

1. **Offline Operation**: After initial page load, Playwright switches context to `offline = true`; all 3 buttons, preset switches, and free-form edits MUST continue working with 0 failed network requests.
2. **Button 1 Pass**: Clicking `[Verify & Run Valid]` yields `WALL 2 GFC3 VERIFIED` and 12/12 vector passes within `<= 150 ms`.
3. **Button 2 Real Rejection**: Clicking `[Inject Smuggling Bug]` yields `VERIFICATION FAILED`, Wall 2 `REJECTED`, and a non-empty counterexample witness.
4. **Free-Edit Anti-Mock Proof**: Programmatically modifying an unrelated arithmetic expression in `01_payment_ledger.gift` (`to_bal + amount` $\to$ `to_bal + amount + 1`) triggers real `conservation_of_money` rejection (proving zero hardcoded button logic).
5. **Button 3 Determinism**: Clicking `[Inspect Deterministic Rust-0]` twice yields identical SHA-256 digests matching native `giftc build --target rust0` and zero `unsafe` tokens.
6. **Watchdog Recovery**: Submitting a deliberate non-terminating expression triggers fuel exhaustion or `2,000 ms` watchdog termination, followed by clean recovery on the next valid compile.
