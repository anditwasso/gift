# Gift Language Support for Visual Studio Code

The extension provides [TextMate highlighting](syntaxes/gift.tmLanguage.json), [language editing rules](language-configuration.json), and a stdio LSP client implemented in [extension.js](extension.js). Build `giftc` according to the [quickstart](../../docs/guides/QUICKSTART_HUMAN_5MIN.md), then add it to `PATH` or configure `gift.lsp.path`.

## Language server

The bundled [LSP endpoint](../../crates/gift-lsp/src/stdio_servers.rs) provides full-text synchronization, lexer and parser diagnostics, hover, definition lookup, and formatting. **Gift: Restart Language Server** restarts the server. The extension registers completion, signature help, and code actions for a server that provides those methods.

The debugger entries in [package.json](package.json) require a compatible DAP executable. The current `giftc` command table does not include the default `debug --dap` invocation. Configure the executable and its arguments before using the debugger entries.

## Installation

For a development checkout on Linux or macOS, link the directory into VS Code and then reload the editor:

```sh
ln -s "$(pwd)/editors/vscode-gift" "$HOME/.vscode/extensions/gift-lang-0.2.0"
```

To build and install a VSIX package:

```sh
cd editors/vscode-gift
npx @vscode/vsce package --no-dependencies
code --install-extension gift-lang-0.2.0.vsix
```

## Configuration

| Setting | Default | Purpose |
| --- | --- | --- |
| `gift.lsp.path` | `"giftc"` | Language-server executable. A relative path with a directory separator is resolved from the workspace root. |
| `gift.lsp.enabled` | `true` | Enable the built-in LSP client. |
| `gift.lsp.serverArgs` | `["lsp", "--stdio"]` | Language-server arguments. |
| `gift.lsp.trace.server` | `"off"` | Select `off`, `messages`, or `verbose` in the Gift Language Server output channel. |
| `gift.dap.path` | `""` | DAP executable. An empty value falls back to the LSP executable. |
| `gift.dap.args` | `["debug", "--dap"]` | Override to match the configured DAP executable. |

See the [toolchain reference](../../docs/reference/TOOLCHAIN.md) for available build and verification commands.
