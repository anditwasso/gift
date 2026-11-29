# Gift Language Support for Visual Studio Code

Installable VS Code language extension for the **Gift** programming language, aligned with the canonical P-1 22-keyword specification (`docs/spec/ref/tokens.json`) and licensed under **MPL-2.0**.

## Features

- **Zero-Dependency Stdio LSP Client** (`extension.js`):
  - Pure CommonJS implementation using only built-in `vscode`, `child_process`, and `path` — **no `npm install` or external runtime dependencies required**.
  - Spawns `giftc lsp` over stdio using JSON-RPC 2.0 `Content-Length` framing with a bounded receive buffer.
  - Performs the full LSP lifecycle (`initialize` / `initialized`, `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didClose`, and clean `shutdown` / `exit` in `deactivate()`).
  - Streams `textDocument/publishDiagnostics` directly into VS Code's Problems panel via a dedicated `gift` diagnostic collection.
  - Provides native VS Code editor integrations backed by `giftc lsp`:
    - Hover (`textDocument/hover`)
    - Go to Definition (`textDocument/definition`)
    - Completions (`textDocument/completion`, triggered on `.`)
    - Document Formatting (`textDocument/formatting`)
    - Signature Help (`textDocument/signatureHelp`, triggered on `(` and `,`)
    - Code Actions (`textDocument/codeAction`)
  - Includes the **Gift: Restart Language Server** (`gift.lsp.restart`) command and automatic restart on `gift.lsp.*` configuration changes.
- **DAP 1.68 + GFTREC01 Time-Travel Debugger** (`giftc debug --dap`):
  - Registered under debug type `gift` (`Gift Debug (DAP 1.68 + GFTREC01 Time-Travel)`) with zero external npm dependencies.
  - Supports deterministic Live VM debugging (`program`) and bit-exact `GFTREC01` trace time-travel replay (`replayTrace`) with `stepBack`, `reverseContinue`, `gotoTargets`, and automatic `Secret<T>` redaction.
  - Provides built-in `initialConfigurations` and `launch.json` `configurationSnippets`, plus gutter breakpoints for `.gift` files.
- **Complete P-1 TextMate Syntax Highlighting** (`syntaxes/gift.tmLanguage.json`):
  - All 22 keywords across global constructs (`type`, `fn`, `port`, `unit`, `bind`), verification invariants (`always`, `keep`, `never`, `decide`), control flow (`when`, `else`, `check`, `match`, `for`, `break`, `continue`), contextual clauses (`in`, `by`, `within`, `round`), and booleans (`true`, `false`).
  - All 7 extended literal classes: hexadecimal (`0x...`), binary (`0b...`), octal (`0o...`), scientific (`SciLit`), exact decimals (`DecLit`), durations (`ns|us|ms|s|min|h`), unit-suffixed quantities (`100USD`, `5m`), and raw (`r#"..."#`), byte (`b"..."`), triple (`"""..."""`), and interpolated (`"{expr}"`) strings.
  - First-class highlighting for `check ... else .Variant` dot-shorthand variants, pull pipelines (`|>`), state-transition operators (`<-`, `+=`, `-=`), and line/doc comments (`//`, `///`).
  - Immediate `invalid.illegal` highlighting for forbidden P-1 lexemes (`;`, `?.`, `@`, `/*`).
- **Bracket, Indentation & Comment Editing Configuration** (`language-configuration.json`):
  - Single-brace `{}` indentation rules, auto-closing pairs, and `//` line-comment toggling (without C-style block comments).

## Installation

Because `extension.js` has zero external npm dependencies, the extension works immediately out of the box once `giftc` is on your `PATH` (or configured via `gift.lsp.path`).

### Local Development Install (Symlink)

Link this directory into your VS Code extensions folder and reload VS Code:

```bash
ln -s "$(pwd)/editors/vscode-gift" "$HOME/.vscode/extensions/gift-lang-0.1.0"
```

### Package as `.vsix`

```bash
cd editors/vscode-gift
npx @vscode/vsce package
code --install-extension gift-lang-0.1.0.vsix
```

## Configuration

| Setting | Default | Description |
| :--- | :--- | :--- |
| `gift.lsp.path` | `"giftc"` | Path to the `giftc` executable used to launch `giftc lsp`. Relative paths containing a directory separator (e.g. `./target/release/giftc`) are resolved relative to the workspace root. |
| `gift.lsp.enabled` | `true` | Enable or disable the built-in zero-dependency stdio LSP client. |
| `gift.lsp.serverArgs` | `["lsp"]` | Command-line arguments passed to `giftc` to start the LSP server over stdio. |
| `gift.lsp.trace.server` | `"off"` | Trace level for JSON-RPC traffic in the **Gift Language Server** output channel (`off`, `messages`, `verbose`). |
| `gift.dap.path` | `""` | Path to the `giftc` executable used to launch `giftc debug --dap` (falls back to `gift.lsp.path` or `"giftc"`). |
| `gift.dap.args` | `["debug", "--dap"]` | Command-line arguments passed to `giftc` to start the DAP 1.68 debug adapter over stdio. |
