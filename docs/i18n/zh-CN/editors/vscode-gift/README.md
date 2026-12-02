> **语言**: [English](../../../../../editors/vscode-gift/README.md) | **简体中文**

# Visual Studio Code 的 Gift 语言支持（`editors/vscode-gift/`）

为 Gift Core v1.0 冻结的 21 关键字语法提供 [TextMate 语法高亮](../../../../../editors/vscode-gift/syntaxes/gift.tmLanguage.json)、[括号/注释编辑规则](../../../../../editors/vscode-gift/language-configuration.json)、代码片段、问题匹配器，以及在 [`extension.js`](../../../../../editors/vscode-gift/extension.js) 中实现的 stdio LSP 客户端。

请按照[五分钟快速入门](../../docs/tutorials/01_five_minute_quickstart.md)或[扩展快速入门教程](../../docs/tutorials/QUICKSTART.md)构建 `giftc`，然后确保 `giftc` 位于 `PATH` 中或设置 `gift.lsp.path`。

## 语言服务器（`giftc lsp`）与 AI 原生契约

[`crates/gift-lsp`](../../../../../crates/gift-lsp/) 通过 stdio 提供带 `Content-Length` 帧头的 JSON-RPC 服务（`giftc lsp` 或 `giftc lsp --stdio`），提供文本同步、词法/解析诊断、悬停提示、定义跳转与格式化功能。可通过 **Gift: Restart Language Server** 重启服务器。

完整的 21 关键字语法、`--llm-compact` 诊断格式以及 `gift-lsp` 暴露的 8 个 MCP 2.0 JSON-RPC 工具，请参见 [`llms-spec.txt`](../../../../../llms-spec.txt) 与 [CLI 参考](../../docs/reference/CLI_REFERENCE.md)。

VS Code 任务可以选择 [`package.json`](../../../../../editors/vscode-gift/package.json) 中声明的 `giftc` 或 `giftc-multiline` 问题匹配器。

调试器配置需要兼容的外部适配器。请为该适配器设置 `gift.dap.path` 与 `gift.dap.args`（[调试器集成状态](../../OPEN_GAPS.md#3-验证与环境边界)）。

编辑器性能声明需要固定的语料库、机器环境以及冷/热启动测量数据。增量工作的验收涵盖：保留允许的最近一次已知良好结果、在后继编辑后丢弃过期结果，以及在反复编辑和关闭/重新打开过程中限制工作线程与缓存占用（[编辑器验收义务](../../OPEN_GAPS.md#historical-obligation-routing)）。

## 安装

在 Linux/macOS 上进行本地检出链接：

```sh
ln -s "$(pwd)/editors/vscode-gift" "$HOME/.vscode/extensions/gift-lang-local"
```

或打包为 `.vsix` 扩展：

```sh
cd editors/vscode-gift
npx @vscode/vsce package --no-dependencies --out gift-lang-local.vsix
code --install-extension gift-lang-local.vsix
```

## 扩展设置

| 设置 | 默认值 | 用途 |
| :--- | :--- | :--- |
| `gift.lsp.path` | `"giftc"` | 编译器/LSP 二进制路径（带分隔符的相对路径相对于工作区根目录解析） |
| `gift.lsp.enabled` | `true` | 启用内置 stdio LSP 客户端 |
| `gift.lsp.serverArgs` | `["lsp", "--stdio"]` | 启动 LSP 时传递给 `giftc` 的参数 |
| `gift.lsp.trace.server` | `"off"` | LSP 输出追踪（`off`、`messages`、`verbose`） |
| `gift.dap.path` | `""` | 自定义 DAP 可执行文件（为空时回退至 LSP 二进制） |
| `gift.dap.args` | `["debug", "--dap"]` | 与所配置 DAP 可执行文件匹配的覆盖参数 |

CLI 参数标志、工具链固定版本及 LSP/MCP 协议详情请参见 [CLI 参考](../../docs/reference/CLI_REFERENCE.md)、[TOOLCHAIN.md](../../docs/reference/TOOLCHAIN.md) 与 [`llms-spec.txt`](../../../../../llms-spec.txt)。
