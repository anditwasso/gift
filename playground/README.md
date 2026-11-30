# Gift `v0.2.0` Browser Playground

`playground/index.html` is a self-contained, zero-CDN HTML+CSS+JS browser playground for **Gift `v0.2.0`** (aligned with the **21-word Clean Spec v1.0** and the 27-crate **Star-11** workspace). It requires no build step, no network access, and no local compiler installation.

## Honest Scope Boundary

`playground/index.html` performs **client-side lexical/syntax pre-checking, Zone A/B/C structural outlining, and lightweight preview lowering** directly in JavaScript so it works offline via `file://`.

Authoritative `v0.2.0` Star-11 compilation (`gift-syntax -> UpqModule (gift-ir) -> gift-typeck / gift-mem / gift-effect -> gift-verify (GFC3-v1) -> gift-codegen`), 0-`rustc` machine-code emission (`wasm`, `elf64`, `pe64`), `GFABI1` bindgen, and independent Wall 2 verification (`bin/gift-verifier` + `crates/gift-tcb-core` + 12 `#![no_std]` `tcb/gift-mk-*` microkernels) are **not** executed in the browser — run `giftc` (`bin/giftc`) and `gift-verifier` (`bin/gift-verifier`) locally for authoritative compilation and proof verification.

## Features

1. **Live Synchronized-Scroll Syntax Highlighting Overlay**:
   - Real-time character-aligned syntax overlay synchronized on both vertical and horizontal scroll with the editor `<textarea>` and line-number gutter.
   - Distinct highlighting for language keywords, `always`/`keep`/`never` invariants, types, `.Variant` tags, function calls, strings, numeric/unit literals, and `//`/`///` comments.
   - Red highlight + wavy underline for forbidden lexemes (`;`, `/* ... */`, `@`, `?.`, Unicode Bidi Trojan controls, and retired keywords).
2. **URL Hash Share & Copy Link**:
   - Click **Share Link** to UTF-8 Base64url-encode the current `.gift` buffer and active preset into the URL hash (`#preset=<key>&code=<base64url>`) and copy the shareable link to the clipboard.
   - Opening or navigating to a shared `#code=...` URL automatically restores the buffer in the editor.
3. **4 Cross-Domain Systems Presets**:
   - **Raft Consensus Core** (`examples/systems/raft_consensus_core.gift`)
   - **Drone PID Flight Watchdog** (`examples/systems/drone_pid_flight_controller.gift`)
   - **HTTP/1.1 Frame Parser** (`examples/systems/http_frame_parser.gift`)
   - **LSM Page Allocator** (`examples/systems/lsm_page_allocator.gift`)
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
6. **Lightweight Structural Preview**:
   - Displays a quick client-side structural preview in the browser; use local `giftc` + `gift-verifier` for real `UpqModule` lowering, `GFABI1` layout enforcement, and Wall 2 verification.

## Running Locally

### Option 1: Open directly via `file://`

Open `playground/index.html` directly in any modern browser (Chrome, Firefox, Safari, Edge). Because there are zero external CDN links or ES module imports, it works completely offline.

### Option 2: Serve with Python (recommended when pairing with Wasm-Det)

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

For authoritative 0-`rustc` compilation, deterministic WebAssembly (`Wasm-Det`) execution, `GFABI1` Rust bindings, and independent Wall 2 verification, run the Star-11 binaries (`bin/giftc` and `bin/gift-verifier`) locally:

```bash
# 0-rustc native & deterministic Wasm-Det builds (crates/gift-codegen)
giftc build examples/basics/01_ledger_transfer.gift --target wasm  -o playground/ledger.wasm
giftc build examples/basics/01_ledger_transfer.gift --target elf64 -o target/ledger.elf
giftc build examples/basics/01_ledger_transfer.gift --target pe64  -o target/ledger.exe

# Generate GFABI1-compliant Rust bindings (declaration-order layout, ZERO-PAD-INVARIANT)
giftc bindgen --lang rust examples/basics/01_ledger_transfer.gift

# Type/mem/effect check, emit GFC3-v1 proof certificate, and verify via Wall 2 TCB
giftc check examples/basics/01_ledger_transfer.gift --verify --emit-gfc3 target/ledger.gfc3
gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact-sha256 <64-hex-sha256>

# Start stdio LSP 3.17 or AI-Native MCP servers (crates/gift-lsp)
giftc lsp --stdio
giftc mcp --stdio
```

When serving `playground/` over HTTP, compiled `Wasm-Det` modules emitted by `giftc build --target wasm` can be loaded directly with `WebAssembly.instantiateStreaming` in the browser.
