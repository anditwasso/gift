# Gift Language Support for Visual Studio Code

Installable VS Code language extension for the **Gift** programming language, aligned with the canonical P-1 22-keyword specification (`docs/spec/ref/tokens.json`).

## Features

- **Complete P-1 Syntax Highlighting** (`syntaxes/gift.tmLanguage.json`):
  - All 22 keywords across global constructs (`type`, `fn`, `port`, `unit`, `bind`), verification invariants (`always`, `keep`, `never`, `decide`), control flow (`when`, `else`, `check`, `match`, `for`, `break`, `continue`), contextual clauses (`in`, `by`, `within`, `round`), and booleans (`true`, `false`).
  - All 7 extended literal classes: hexadecimal (`0x...`), binary (`0b...`), octal (`0o...`), scientific (`SciLit`), exact decimals (`DecLit`), durations (`ns|us|ms|s|min|h`), unit-suffixed quantities (`100USD`, `5m`), and raw (`r#"..."#`), byte (`b"..."`), triple (`"""..."""`), and interpolated (`"{expr}"`) strings.
  - First-class highlighting for `check ... else .Variant` dot-shorthand variants, pull pipelines (`|>`), state-transition operators (`<-`, `+=`, `-=`), and line/doc comments (`//`, `///`).
  - Immediate `invalid.illegal` highlighting for forbidden P-1 lexemes (`;`, `?.`, `@`, `/*`).
- **Bracket & Indentation Configuration** (`language-configuration.json`):
  - Single-brace `{}` indentation rules, auto-closing pairs, and `//` line-comment toggling (without C-style block comments).
- **LSP Stdio Configuration** (`package.json`):
  - Configured to launch `giftc lsp` over `stdio` by default.

## Installation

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
| `gift.lsp.enabled` | `true` | Enable the Gift Language Server over stdio. |
| `gift.lsp.serverPath` | `"giftc"` | Path to the `giftc` executable. |
| `gift.lsp.serverArgs` | `["lsp"]` | Arguments passed to `giftc` to start the LSP server. |
| `gift.lsp.transport` | `"stdio"` | JSON-RPC transport protocol. |
| `gift.lsp.trace.server` | `"off"` | Trace level (`off`, `messages`, `verbose`). |
