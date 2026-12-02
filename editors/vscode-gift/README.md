> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/editors/vscode-gift/README.md)

# Gift Language Support for Visual Studio Code (`editors/vscode-gift/`)

Provides [TextMate syntax highlighting](syntaxes/gift.tmLanguage.json) for Gift Core v1.0's frozen 21-keyword grammar, [bracket/comment editing rules](language-configuration.json), snippets, problem matchers, and a stdio LSP client implemented in [`extension.js`](extension.js).

Build `giftc` using the [5-Minute Quickstart](../../docs/tutorials/01_five_minute_quickstart.md) or the [Extended Quickstart Tutorial](../../docs/tutorials/QUICKSTART.md), then ensure `giftc` is on `PATH` or set `gift.lsp.path`.

## Language Server (`giftc lsp`) & AI-Native Contract

[`crates/gift-lsp`](../../crates/gift-lsp/) serves JSON-RPC over stdio with `Content-Length` framing (`giftc lsp`, or `giftc lsp --stdio`), supplying text sync, lexer/parser diagnostics, hover, definition lookup, and formatting. Restart the server via **Gift: Restart Language Server**.

For the full 21-keyword grammar, `--llm-compact` diagnostic format, and the 8 MCP 2.0 JSON-RPC tools exposed by `gift-lsp`, see [`llms-spec.txt`](../../llms-spec.txt) and [CLI Reference](../../docs/reference/CLI_REFERENCE.md).

VS Code tasks can select the `giftc` or `giftc-multiline` problem matchers declared in [`package.json`](package.json).

The debugger configuration requires a compatible external adapter. Set `gift.dap.path` and `gift.dap.args` for that adapter ([Debugger integration status](../../OPEN_GAPS.md#3-verification-and-environment-boundaries)).

Editor-performance claims require a pinned corpus, machine, and cold/warm measurement. Acceptance for incremental work covers keeping permitted last-known-good results, dropping stale results after a superseding edit, and bounding worker and cache usage through repeated edits and close/reopen ([Editor acceptance obligations](../../OPEN_GAPS.md#historical-obligation-routing)).

## Installation

For Linux/macOS local checkout linking:

```sh
ln -s "$(pwd)/editors/vscode-gift" "$HOME/.vscode/extensions/gift-lang-local"
```

Or package as a `.vsix` extension:

```sh
cd editors/vscode-gift
npx @vscode/vsce package --no-dependencies --out gift-lang-local.vsix
code --install-extension gift-lang-local.vsix
```

## Extension Settings

| Setting | Default | Purpose |
| :--- | :--- | :--- |
| `gift.lsp.path` | `"giftc"` | Compiler/LSP binary path (relative paths with separators resolve from workspace root) |
| `gift.lsp.enabled` | `true` | Enable the built-in stdio LSP client |
| `gift.lsp.serverArgs` | `["lsp", "--stdio"]` | Arguments passed to `giftc` for LSP |
| `gift.lsp.trace.server` | `"off"` | LSP output tracing (`off`, `messages`, `verbose`) |
| `gift.dap.path` | `""` | Custom DAP executable (empty falls back to LSP binary) |
| `gift.dap.args` | `["debug", "--dap"]` | Override arguments matching configured DAP executable |

See [CLI Reference](../../docs/reference/CLI_REFERENCE.md), [TOOLCHAIN.md](../../docs/reference/TOOLCHAIN.md), and [`llms-spec.txt`](../../llms-spec.txt) for CLI flags, toolchain pins, and LSP/MCP protocol details.
