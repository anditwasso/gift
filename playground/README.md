# Gift `v0.2.0` Browser Playground

`playground/index.html` is a self-contained, zero-CDN HTML+CSS+JS browser playground for **Gift `v0.2.0`** (aligned with the **21-word Clean Spec v1.0** — `17` global + `2` contextual (`in`, `by`) + `2` loop-only (`break`, `continue`) — and the 27-crate **Star-11** workspace). It requires no build step, no network access, and no local compiler installation.

## Honest Scope Boundary

`playground/index.html` performs **client-side lexical/syntax pre-checking, Zone A/B/C structural outlining, and lightweight Rust-0 structural preview** directly in JavaScript so it works offline via `file://`.

Authoritative `v0.2.0` Star-11 compilation (`gift-syntax -> UpqModule (gift-ir) -> gift-typeck / gift-mem / gift-effect -> gift-verify (GFC3-CERT-v1) -> gift-codegen`), native & Wasm32 emission (`cranelift`, `wasm`, `elf64`, `pe64`, `aarch64-macho64`, `rust0`), `GFABI1` polyglot bindgen, and independent air-gapped Wall 2 verification (`bin/gift-verifier` + `crates/gift-tcb-core` + 12 `#![no_std]` `tcb/gift-mk-*` microkernels) are **not** executed in the browser — run `giftc` (`bin/giftc`) and `gift-verifier` (`bin/gift-verifier`) locally for authoritative compilation and proof verification.

## Features

1. **Live Synchronized-Scroll Syntax Highlighting Overlay**:
   - Real-time character-aligned syntax overlay synchronized on both vertical and horizontal scroll with the editor `<textarea>` and line-number gutter.
   - Distinct highlighting for all 21 Clean Spec v1.0 keywords (`17` global, `2` contextual, `2` loop-only), `always`/`keep`/`never` contracts, types, wire tags (`#1`, `#2`, ...), function calls, strings, numeric/unit literals, and `//`/`///`/`//!` comments.
   - Red highlight + wavy underline for forbidden lexemes (`;`, `/* ... */`, `@`, `?.`, Unicode Bidi Trojan controls, and retired keywords).
2. **URL Hash Share & Copy Link**:
   - Click **Share Link** to UTF-8 Base64url-encode the current `.gift` buffer and active preset into the URL hash (`#preset=<key>&code=<base64url>`) and copy the shareable link to the clipboard.
   - Opening or navigating to a shared `#code=...` URL automatically restores the buffer in the editor.
3. **5 Live Compiler-Verified Gift v1.0 Presets** (verbatim from `examples/v1_showcase/`):
   - **Crypto Vault Ledger E2E** (`examples/v1_showcase/06_crypto_ledger_e2e.gift`) — structs, `match`, bounded `for` loops, `always`/`keep`/`never` contracts, and constant-time 256-bit tag verification
   - **Double-Entry Payment Ledger** (`examples/v1_showcase/01_payment_ledger.gift`) — Zone A wire-tagged records and conservation-of-value contracts
   - **Deterministic Fibonacci Compute** (`examples/v1_showcase/02_fib_compute.gift`) — Zone B pure recurrence and `print_i64` output
   - **Outcome4 & Async BufLease Port** (`examples/v1_showcase/03_outcome4_async.gift`) — four-way `Outcome4` algebra and capability-gated `port` workflow
   - **Constant-Time 256-bit MAC** (`examples/v1_showcase/04_ct_mac.gift`) — branchless XOR-OR accumulation with zero secret-dependent control flow
   - Includes a one-click **Test Diagnostics** injector to exercise forbidden syntax rules.
4. **Client-Side Lexer & Diagnostic Pre-Checker**:
   - Mirrors core diagnostic rules from the authoritative `v0.2.0` Clean Spec v1.0 ([`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) and [`spec/machine/diagnostics_v1.json`](../spec/machine/diagnostics_v1.json)).
   - Reports exact `E-*` diagnostic codes with 1-based `line:col` caret markers and click-to-jump navigation:
     - `E-SYN-NO-SEMICOLON` (`;`)
     - `E-LEX-NO-BLOCK-COMMENT` (`/* ... */`)
     - `E-SYN-NO-AT-ATTR` (`@`)
     - `E-SYN-FORBIDDEN-OPT-CHAIN` (`?.`)
     - `E-LEX-BIDI-TROJAN` (Unicode Bidi controls `U+202A`–`U+202E`, `U+2066`–`U+2069`)
     - `E-SYN-CHAINED-COMPARISON` (e.g., `a < b < c`, `0 <= x < 100`)
     - `E-SYN-RETIRED-KEYWORD`, `E-SYN-LOOP-CTRL-OUTSIDE-LOOP`, `E-SYN-UNBALANCED-DELIM`, `E-LEX-UNTERMINATED-STRING`
5. **Zone A / B / C Classification & Structural Outline**:
   - Separates pure `core_m0` items (Zone A), effect/deadline orchestration (Zone B), and `port` capability boundaries (Zone C).
   - Extracts `unit`, `type`, `port`, `fn`, `always`, `keep`, and `never` declarations with jump-to-line links.
6. **Lightweight Structural Rust-0 Preview**:
   - Displays a quick client-side structural Rust-0 preview in the browser; use local `giftc` + `gift-verifier` for authoritative `UpqModule` lowering, `GFABI1` layout enforcement, and Wall 2 `GFC3-CERT-v1` verification.

## Running Locally

### Option 1: Open directly via `file://`

Open `playground/index.html` directly in any modern browser (Chrome, Firefox, Safari, Edge). Because there are zero external CDN links or ES module imports, it works completely offline.

### Option 2: Serve with Python (recommended when pairing with Wasm32)

```bash
python3 -m http.server 8080 --directory playground
# Open http://localhost:8080/
```

## Deploying to GitHub Pages

1. In your repository settings, open **Settings -> Pages**.
2. Set **Source** to **GitHub Actions** (or **Deploy from a branch** targeting `/playground` if mirrored to `docs/`).
3. For a minimal GitHub Actions workflow, upload the `playground/` directory via `actions/upload-pages-artifact` with `path: playground` and deploy via `actions/deploy-pages`.

No bundler, Node.js toolchain, or external asset pipeline is required.

## Pairing with Local `giftc` (`v0.2.0` Star-11)

For authoritative compilation, deterministic WebAssembly (`Wasm32`) execution, `GFABI1` polyglot bindings, and independent air-gapped Wall 2 verification, run the Star-11 binaries (`bin/giftc` and `bin/gift-verifier`) locally:

```bash
# Type/mem/effect check and deterministic UpqVm execution
giftc check examples/v1_showcase/06_crypto_ledger_e2e.gift
giftc run   examples/v1_showcase/06_crypto_ledger_e2e.gift

# Multi-target builds (Wasm32, Linux ELF64, Cranelift, Windows PE64, macOS ARM64 Mach-O64, Rust-0)
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target wasm            -o playground/crypto_ledger.wasm
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target elf64           -o target/crypto_ledger.elf
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target cranelift       -o target/crypto_ledger.o
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target pe64            -o target/crypto_ledger.exe
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target aarch64-macho64 -o target/crypto_ledger.macho
giftc build examples/v1_showcase/06_crypto_ledger_e2e.gift --target rust0           -o target/crypto_ledger.rs

# Generate polyglot FFI bindings (rust | ts | python | wit)
giftc bindgen --lang rust examples/v1_showcase/01_payment_ledger.gift

# Emit GFC3-CERT-v1 proof certificate and verify via air-gapped Wall 2 TCB
giftc verify examples/v1_showcase/06_crypto_ledger_e2e.gift
gift-verifier --self-test

# Start stdio LSP 3.17 or AI-Native MCP servers (crates/gift-lsp)
giftc lsp --stdio
giftc mcp --stdio
```

When serving `playground/` over HTTP, compiled `Wasm32` modules emitted by `giftc build --target wasm` can be loaded directly with `WebAssembly.instantiateStreaming` in the browser (or executed in Node.js for headless parity testing).
