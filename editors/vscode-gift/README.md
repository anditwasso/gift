# Gift Language Support for Visual Studio Code (`v0.2.0`)

Installable VS Code language extension for the **Gift `v0.2.0`** programming language, aligned with the **21-word Clean Spec v1.0** ([`spec/machine/grammar_21word.ebnf`](../../spec/machine/grammar_21word.ebnf), [`spec/machine/diagnostics_v1.json`](../../spec/machine/diagnostics_v1.json)) and the 27-crate **Star-11** workspace (`bin/giftc`, `crates/gift-lsp`), licensed under **MPL-2.0**.

## Features

- **Zero-Dependency Stdio LSP 3.17 Client (`giftc lsp --stdio`)** (`extension.js`):
  - Pure CommonJS implementation using only built-in `vscode`, `child_process`, and `path` — **no `npm install` or external runtime dependencies required**.
  - Spawns `giftc lsp --stdio` (backed by `crates/gift-lsp`) over stdio using JSON-RPC 2.0 `Content-Length` framing with a bounded receive buffer.
  - Performs the full LSP lifecycle (`initialize` / `initialized`, `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didClose`, and clean `shutdown` / `exit` in `deactivate()`).
  - Streams `textDocument/publishDiagnostics` directly into VS Code's Problems panel via a dedicated `gift` diagnostic collection.
  - Provides native VS Code editor integrations backed by `giftc lsp --stdio`:
    - Hover (`textDocument/hover`)
    - Go to Definition (`textDocument/definition`)
    - Completions (`textDocument/completion`, triggered on `.`)
    - Document Formatting (`textDocument/formatting`)
    - Signature Help (`textDocument/signatureHelp`, triggered on `(` and `,`)
    - Code Actions (`textDocument/codeAction`)
  - Includes the **Gift: Restart Language Server** (`gift.lsp.restart`) command and automatic restart on `gift.lsp.*` configuration changes.
- **AI-Native MCP Stdio Server (`giftc mcp --stdio`)**:
  - `bin/giftc` ships a built-in newline-delimited JSON-RPC 2.0 Model Context Protocol server (`crates/gift-lsp`) exposing `WorkspaceIndex` tools (`tools/list`, `tools/call`) for AI coding assistants and MCP-compatible VS Code clients:
    ```bash
    giftc mcp --stdio
    ```
- **DAP 1.68 + `GFTREC01` Time-Travel Debugger** (`giftc debug --dap`):
  - Registered under debug type `gift` (`Gift Debug (DAP 1.68 + GFTREC01 Time-Travel)`) with zero external npm dependencies.
  - Supports deterministic Live VM debugging (`program`) and bit-exact `GFTREC01` trace time-travel replay (`replayTrace`) with `stepBack`, `reverseContinue`, `gotoTargets`, and automatic `Secret<T>` redaction.
  - Provides built-in `initialConfigurations` and `launch.json` `configurationSnippets`, plus gutter breakpoints for `.gift` files.
- **TextMate Syntax Highlighting** (`syntaxes/gift.tmLanguage.json`):
  - Highlights Clean Spec keywords, verification invariants (`always`, `keep`, `never`, `decide`), control flow, contextual clauses, booleans, extended literals (hex, binary, octal, scientific, exact decimals, durations, unit-suffixed quantities, raw/byte/triple/interpolated strings), `.Variant` tags, pull pipelines (`|>`), state-transition operators (`<-`, `+=`, `-=`), and `//`/`///` comments.
  - Immediate `invalid.illegal` highlighting for forbidden lexemes (`;`, `?.`, `@`, `/*`).
- **Bracket, Indentation & Comment Editing Configuration** (`language-configuration.json`):
  - Single-brace `{}` indentation rules, auto-closing pairs, and `//` line-comment toggling (without C-style block comments).

## Companion `v0.2.0` Star-11 CLI Workflows

From the VS Code integrated terminal or tasks (`problemMatchers`: `giftc`, `giftc-multiline`):

```bash
# 0-rustc native & deterministic Wasm-Det builds (crates/gift-codegen)
giftc build <file.gift> --target wasm  -o target/app.wasm
giftc build <file.gift> --target elf64 -o target/app.elf
giftc build <file.gift> --target pe64  -o target/app.exe

# Generate GFABI1-compliant Rust FFI bindings (declaration-order, ZERO-PAD-INVARIANT)
giftc bindgen --lang rust <file.gift>

# Verify & audit with independent Wall 2 TCB (bin/gift-verifier)
giftc check <file.gift> --verify --emit-gfc3 target/app.gfc3
gift-verifier --verify-gfc3 target/app.gfc3 --artifact-sha256 <64-hex-sha256>
```

## Installation

Because `extension.js` has zero external npm dependencies, the extension works immediately out of the box once `giftc` (`bin/giftc`) is on your `PATH` (or configured via `gift.lsp.path`).

### Local Development Install (Symlink)

Link this directory into your VS Code extensions folder and reload VS Code:

```bash
ln -s "$(pwd)/editors/vscode-gift" "$HOME/.vscode/extensions/gift-lang-0.2.0"
```

### Package as `.vsix`

```bash
cd editors/vscode-gift
npx @vscode/vsce package --no-dependencies
code --install-extension gift-lang-0.2.0.vsix
```

## Configuration

| Setting | Default / Recommended | Description |
| :--- | :--- | :--- |
| `gift.lsp.path` | `"giftc"` | Path to the `giftc` (`bin/giftc`) executable used to launch `giftc lsp --stdio`. Relative paths containing a directory separator (e.g. `./target/release/giftc`) are resolved relative to the workspace root. |
| `gift.lsp.enabled` | `true` | Enable or disable the built-in zero-dependency stdio LSP client. |
| `gift.lsp.serverArgs` | `["lsp", "--stdio"]` | Command-line arguments passed to `giftc` to start the `v0.2.0` LSP 3.17 server over stdio. |
| `gift.lsp.trace.server` | `"off"` | Trace level for JSON-RPC traffic in the **Gift Language Server** output channel (`off`, `messages`, `verbose`). |
| `gift.dap.path` | `""` | Path to the `giftc` executable used to launch `giftc debug --dap` (falls back to `gift.lsp.path` or `"giftc"`). |
| `gift.dap.args` | `["debug", "--dap"]` | Command-line arguments passed to `giftc` to start the DAP 1.68 debug adapter over stdio. |
