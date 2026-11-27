# Gift Language Support for Visual Studio Code

Installable VS Code language extension for the **Gift** programming language, aligned with the canonical P-1 22-keyword specification (`docs/spec/ref/tokens.json`) and licensed under **MPL-2.0**.

## Scope of `0.1.0`

Version **`0.1.0`** is a declarative grammar and editor-configuration extension. It ships:

- **Complete P-1 TextMate Syntax Highlighting** (`syntaxes/gift.tmLanguage.json`):
  - All 22 keywords across global constructs (`type`, `fn`, `port`, `unit`, `bind`), verification invariants (`always`, `keep`, `never`, `decide`), control flow (`when`, `else`, `check`, `match`, `for`, `break`, `continue`), contextual clauses (`in`, `by`, `within`, `round`), and booleans (`true`, `false`).
  - All 7 extended literal classes: hexadecimal (`0x...`), binary (`0b...`), octal (`0o...`), scientific (`SciLit`), exact decimals (`DecLit`), durations (`ns|us|ms|s|min|h`), unit-suffixed quantities (`100USD`, `5m`), and raw (`r#"..."#`), byte (`b"..."`), triple (`"""..."""`), and interpolated (`"{expr}"`) strings.
  - First-class highlighting for `check ... else .Variant` dot-shorthand variants, pull pipelines (`|>`), state-transition operators (`<-`, `+=`, `-=`), and line/doc comments (`//`, `///`).
  - Immediate `invalid.illegal` highlighting for forbidden P-1 lexemes (`;`, `?.`, `@`, `/*`).
- **Bracket, Indentation & Comment Editing Configuration** (`language-configuration.json`):
  - Single-brace `{}` indentation rules, auto-closing pairs, and `//` line-comment toggling (without C-style block comments).

### LSP Status (`0.2.0` Roadmap)

- **`0.1.0` does NOT automatically spawn `giftc lsp`.** This release has no runtime extension entrypoint and does not bundle `vscode-languageclient`.
- Native `vscode-languageclient` integration for launching `giftc lsp` over `stdio` is scheduled for **`0.2.0`**.
- The `gift.lsp.*` settings defined in `package.json` are reserved configuration placeholders for the `0.2.0` client release. In `0.1.0`, you can still run `giftc lsp` directly from the CLI or wire it into a generic external LSP client.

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

## Reserved Configuration (`0.2.0`)

These settings are declared in `package.json` for forward compatibility and will take effect once native `vscode-languageclient` integration ships in `0.2.0`:

| Setting | Default | Description |
| :--- | :--- | :--- |
| `gift.lsp.enabled` | `false` | Reserved for `0.2.0`: enable native `vscode-languageclient` integration for `giftc lsp` over stdio. |
| `gift.lsp.serverPath` | `"giftc"` | Reserved for `0.2.0`: path to the `giftc` executable. |
| `gift.lsp.serverArgs` | `["lsp"]` | Reserved for `0.2.0`: arguments passed to `giftc` to start the LSP server. |
| `gift.lsp.transport` | `"stdio"` | Reserved for `0.2.0`: JSON-RPC transport protocol. |
| `gift.lsp.trace.server` | `"off"` | Reserved for `0.2.0`: trace level (`off`, `messages`, `verbose`). |
