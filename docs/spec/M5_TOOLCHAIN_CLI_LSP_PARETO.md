---
id: SPEC-M5
status: frozen
cell: I2,I5->O1,O2,O4/Pareto+Liveness
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
---

# M5 · 统一工具链、透视增量 LSP 与帕累托投影规约（$\Delta_{\text{edit}} \to \text{CLI/LSP/Docs}$）

> **覆盖单元**：完整前端设计第 17–20 单元（隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)），定型 `FE-06` 单一语言 `giftc` CLI、`FE-07` 原生 `textDocument/inlayHint` 透视 LSP、纯 Rust BLAKE3 `docs-sync` 及 6 维帕累托可复现证明。

---

## 单元 17 · `FE-06` 统一单一语言 CLI（`giftc`）

用户空间**仅存在唯一种统一 Gift 语言**，历史性的 `giftc omega` 分裂子品牌已彻底废止：
- 全部标准主命令——`giftc check`、`giftc build`、`giftc run`、`giftc fmt`、`giftc lsp`、`giftc test`、`giftc docs-sync`——默认直接运行统一 Gift 全链路（`unified_lexer` $\to$ `unified_cst` $\to$ `unified_direct_lower` $\to$ 6 阶段单主干 + 最优位宽与 Wall 2 引擎）。
- 旧 30 关键字语法彻底降级为内部兼容 IR，仅在显式传递 `--legacy-ir` 标志或历史回归兼容门禁下激活。

---

## 单元 18 · `FE-07` 透视型增量 LSP（`textDocument/inlayHint` 与悬停反例）

1. **亚 50ms Salsa 增量重算**：依托 `GFI1` 四哈希（`ast_hash`, `sig_hash`, `effect_hash`, `proof_hash`）早停，函数体改动零重编下游。
2. **原生 `textDocument/inlayHint` 透视能力（`lsp_v1_server.rs`）**：
   - `initialize` 能力宣告启用 `"inlayHintProvider": true` 并原生处理 `"textDocument/inlayHint"` 请求。
   - 在未手写位宽和类型的实体字段与私有因果规则处，以编辑器内联灰字实时透视展示编译器推断结果，如 `: u8 [0..=255]`、`: i64` 与已证明徽标 `✓ Wall2`，兼得“源代码零噪音”与“人类可读可审计性”。
3. **悬停反例见证与一键修复**：悬停定律/报错节点时展示具体反例见证（如 `buyer=200, seller=0 => 违反 keep`）并提供 `MachineApplicable` 修复补丁。

---

## 单元 19 · `///` 文档 Trivia、纯 Rust BLAKE3 `docs-sync` 与 24 张 SVG 图谱

1. **零外部重型运行时与纯 Rust 世界轮子**：`giftc docs-sync` 完全在纯 `#![forbid(unsafe_code)]` Rust 进程内完成（`docs_publisher.rs` 与 `ssot_sync.rs`），严禁依赖 Python / Node / Go / .NET 等外部运行时；所有基础组件全面复用纯 Rust 世界级生态轮子（`blake3`、`sha2`、`serde_yaml_ng`、`serde_json`、`lsp-types`）。
2. **三方 BLAKE3 内容哈希失步守卫（`docs/.sync_lock.json`）**：
   - 使用 `serde_yaml_ng` 解析 `docs/spec/*.md` 顶部 3–5 行 YAML Frontmatter（`id`, `status`, `cell`, `discipline`, `axis`），并扫描 `proofs/lean4/*.lean` 与 `crates/**/*.rs` 注释头部标注的 `@spec(ID)` / `@discipline(...)` / `@axis(...)`。
   - 直接调用纯 Rust `blake3` 算法计算并锁定每一 `@spec(ID)` 关联的 `Spec` / `Lean` / `Rust` 三方归一化哈希。
   - 任一方发生改动而关联方及同步锁未重跑对齐，立即标黄判定 **`OUT_OF_SYNC`**，使 `giftc docs-sync --verify-ssot` 返回非零失败退出码。
3. **自动投影 Layer 0 文档与 24 SVG 图谱**：
   - 自动生成 `< 800` Token 的中文/双语同义词导航图 `llms.txt`（1 行严格隔离 `docs/archive/`）。
   - 自动生成只读总表 `docs/MASTER_STATUS_TABLE.md`（同步投影 20 格 $I_5 \times O_4 \times 4$ 矩阵 + 6 学科 7 轴 2 现实维 + 自动实测统计 `.lean` 文件数、定理数、9-Crate 状态、Gate 通过情况与 RAM 压缩 bps）。
   - 保持同步产出 6 轴 24 张工程 SVG、`engineering_graphs.html` 及 `GFTSPAN1 <-> GFC1` 双向追溯表。

---

## 单元 20 · 6 维帕累托可复现证明

`giftc pareto` 与真机门禁同时在 6 个正交维度对统一 Gift 与旧版语法/手写 Rust 实施支配验证：
1. **关键词与产生式极简度**：12+3 关键词、48 条 LL(1) 产生式、零 `@`/`;`/`let`/`+?`。
2. **RAM 内存压缩**：活体 `rustc --edition 2024 -C opt-level=3 -D warnings` 实测结构体紧凑度节约 $7500$–$9375\text{ bps}$。
3. **Token 与认知经济性**：AI 源码 Token 数下降与 `< 800` Token 导航索引。
4. **表层零噪音**：彻底免除内部位宽、`fn`/`let`/`return`/`with` 样板。
5. **变更 Diff 与错误局部性**：内部逻辑修改零签名泛化波及、错误半径 $\le 1$ 局部作用域（`FE-04`）。
6. **多端逐比特一致性**：`gift-vm` == `rustc -O3 -D warnings`、双模式 `{ ... }` $\leftrightarrow$ `:` 等价、格式化严格幂等。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[depends_on]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [ADR-061 FE-06 与 FE-07 统一 CLI 及透视 LSP](../adr/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md)
- `[refines]` $\to$ [ADR-062 知识图谱与纯 Rust BLAKE3 SSOT 投影](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[refines]` $\to$ `crates/gift-cli/src/lsp_v1_server.rs` (`@spec(SPEC-M5)`)
- `[refines]` $\to$ `crates/gift-cli/src/docs_publisher.rs` (`@spec(SPEC-M5)`)
- `[refines]` $\to$ `crates/gift-cli/src/main.rs` (`@spec(SPEC-M5)`)
