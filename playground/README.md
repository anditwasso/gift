# Gift 0.1.0 Browser Playground

`playground/index.html` is a self-contained, zero-CDN HTML+CSS+JS browser playground for Gift `v0.1.0` (`P-1` 22-keyword LL(1) surface). It requires no build step, no network access, and no local compiler installation.

## Features

1. **P-1 `.gift` Editor & 4 Non-Financial Systems Presets**:
   - **Raft Consensus Core** (`examples/systems/raft_consensus_core.gift`)
   - **Drone PID Flight Watchdog** (`examples/systems/drone_pid_flight_controller.gift`)
   - **HTTP/1.1 Frame Parser** (`examples/systems/http_frame_parser.gift`)
   - **LSM Page Allocator** (`examples/systems/lsm_page_allocator.gift`)
   - Includes a one-click **Test Diagnostics** injector to exercise each forbidden syntax rule.
2. **Client-Side P-1 22-Keyword Lexer & Validator**:
   - Enforces the authoritative 16 global + 4 contextual + 2 loop-domain keywords (`docs/spec/ref/tokens.json`).
   - Reports exact `E-*` diagnostic codes with 1-based `line:col` caret markers and click-to-jump navigation:
     - `E-SYN-NO-SEMICOLON` (`;`)
     - `E-LEX-NO-BLOCK-COMMENT` (`/* ... */`)
     - `E-SYN-NO-AT-ATTR` (`@`)
     - `E-SYN-FORBIDDEN-OPT-CHAIN` (`?.`)
     - `E-LEX-BIDI-TROJAN` (Unicode Bidi controls `U+202A`–`U+202E`, `U+2066`–`U+2069`)
     - `E-SYN-CHAINED-COMPARISON` (e.g., `a < b < c`, `0 <= x < 100`)
     - `E-SYN-RETIRED-KEYWORD` (`let`, `mut`, `return`, `struct`, `design`, `pub`, `var`, `if`, `while`, `decreases`, `with_lease`)
     - `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` (`break`/`continue` outside `for`), `E-SYN-UNBALANCED-DELIM`, `E-LEX-UNTERMINATED-STRING`
3. **Zone A / B / C Classification & Structural Outline**:
   - Separates pure `core_m0` items (Zone A), effect/deadline orchestration (Zone B), and `port` capability boundaries (Zone C).
   - Extracts `unit`, `type`, `port`, `fn`, `always`, `keep`, and `never` declarations with jump-to-line links.
4. **Deterministic Rust-0 Preview & Wall 2 Check Summary**:
   - Lowers declarations live into `#![forbid(unsafe_code)]` / `#![no_std]` Rust-0 preview output.
   - Evaluates Wall 2 checks mirroring `crates/gift-verifier/src/rust0_ast_verifier.rs` (zero `unsafe`, zero `.unwrap()`/`.expect()`, zero non-deterministic hash collections, zero ABI-bypass attributes, zero implicit heap in `core_m0`, and `<= 16 KiB` static stack-frame ceiling).

## Running Locally

### Option 1: Open directly via `file://`

Open `playground/index.html` directly in any modern browser (Chrome, Firefox, Safari, Edge). Because there are zero external CDN links or ES module imports, it works completely offline.

### Option 2: Serve with Python (recommended when pairing with Wasm)

```bash
python3 -m http.server 8080 --directory playground
# Open http://localhost:8080/
```

## Deploying to GitHub Pages

1. In your repository settings, open **Settings -> Pages**.
2. Set **Source** to **GitHub Actions** (or **Deploy from a branch** targeting `/playground` if mirrored to `docs/`).
3. For a minimal GitHub Actions workflow, upload the `playground/` directory via `actions/upload-pages-artifact` with `path: playground` and deploy via `actions/deploy-pages`.

No bundler, Node.js toolchain, or external asset pipeline is required.

## Pairing with `crates/gift-client-wasm` for Full Wasm Execution

`playground/index.html` runs lightweight client-side lexical/structural validation and Rust-0 preview lowering directly in JavaScript so it works offline via `file://`. For full deterministic runtime validation, `StaleView<E>` 4-state lifecycle management, and idempotency token derivation in the browser, pair it with the `< 16 KiB` `#![no_std]` WebAssembly kernel in [`crates/gift-client-wasm`](../crates/gift-client-wasm):

1. Build the `wasm32-unknown-unknown` binary:

```bash
rustup target add wasm32-unknown-unknown
cargo build -p gift-client-wasm --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/gift_client_wasm.wasm playground/
```

2. Serve `playground/` over HTTP (required by `WebAssembly.instantiateStreaming`) and load `gift_client_wasm.wasm` using the zero-dependency TypeScript/JavaScript host wrapper in [`crates/gift-client-wasm/ts/index.ts`](../crates/gift-client-wasm/ts/index.ts) or directly against the C-ABI exports in [`crates/gift-client-wasm/src/wasm_abi.rs`](../crates/gift-client-wasm/src/wasm_abi.rs):
   - `gift_wasm_input_ptr()` / `gift_wasm_output_ptr()` / `gift_wasm_buf_cap()` (2,048-byte static linear-memory I/O buffers)
   - `gift_wasm_validate_i64_range(field_tag, val, min, max) -> u16`
   - `gift_wasm_validate_str_len(field_tag, len, min, max) -> u16`
   - `gift_wasm_validate_le(rhs_field_tag, lhs, rhs) -> u16`
   - `gift_wasm_derive_idem_token(schema_fp, entity_id, base_version, command_fp, client_nonce) -> usize`

For full 6-stage compilation (`P-1 -> CST -> HIR -> MIR -> Rust-0`) and independent Wall 2 verification (`gift-verifier`), run `giftc check --json` or `giftc build` locally via `crates/gift-cli`.
