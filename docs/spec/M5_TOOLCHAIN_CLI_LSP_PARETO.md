---
id: SPEC-M5
status: frozen
cell: I2,I5->O1,O2,O4/Pareto+Liveness
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
---

# M5 · 统一工具链、透视 LSP、`--llm-compact` 与零漂移投影规约

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，覆盖 `G-19`、`G-20`。

## 1. `FE-06` 统一 `giftc` CLI 与 `--llm-compact` 极简诊断
- 全部主命令（`check`, `build`, `run`, `fmt`, `lsp`, `test`, `docs-sync`, `migrate`, `pareto`）默认运行统一 Gift 主链；旧 30 关键字仅限 `--legacy-ir` 兼容门禁。
- `giftc check --llm-compact` 输出 `< 40 Token` 单行因果诊断（`code | file:line:col | counterexample | patch`），在 `crates/gift-cli/src/llm_compact_diag.rs` 实现，支撑 1 轮快速自愈。

## 2. `FE-07` 透视增量 LSP 与 0 外部运行时 `docs-sync`
- Salsa 增量引擎 + `GFI1` 四哈希早停，原生提供 `textDocument/inlayHint`（透视合成位宽 `: u8 [0..=255]` 与 `✓ Wall2`）及反例悬停；
- 纯 Rust `#![forbid(unsafe_code)]` `giftc docs-sync --verify-ssot` 同时执行：
  1. Spec / Lean / Rust 三方 `blake3` 哈希失步检测（`docs/.sync_lock.json`）；
  2. 活跃 Markdown 文档零断链体检（`verify_active_markdown_links`，零 Python/Node 依赖）；
  3. 现役生产 Rust 模块 `@spec(...)` 覆盖率审计与 `docs/spec/ref/` 四件套完备检查；
  4. 自动投影 `< 800` Token `llms.txt` 与只读 `docs/MASTER_STATUS_TABLE.md`（20 格外部矩阵 + 6 学科 7 轴 + 实测计数）。

## 3. 冯·诺依曼不动点自举试金石
- `examples/self_host_crucible/` 收录 3 个以终极冻结语法编写的自举验真模块（Wall 2 `GFC1` 核验器、`WorkspaceGovernance` 写租约与 BFS 影响图、多方托管清算），构成前端表达力与简洁性的不动点基准。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[proves]` $\to$ `proofs/lean4/Gift55_Grand16CellCompositionalFusion.lean`
- `[refines]` $\to$ `crates/gift-cli/src/ssot_sync.rs`
- `[refines]` $\to$ `crates/gift-cli/src/llm_compact_diag.rs`
- `[refines]` $\to$ `crates/gift-cli/src/lsp_v1_server.rs`
