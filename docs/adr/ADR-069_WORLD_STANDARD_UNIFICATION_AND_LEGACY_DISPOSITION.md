---
id: ADR-069
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Standard-Unification
axis: Full-Convergence-And-Disposal
---

# ADR-069：全仓统一标准归一、编译器架构总收敛与遗留资产处置清单

- **状态**：`已采纳（统一单仓唯一处置基准；最终物理退役由 ADR-070 完成，v1.0 表层收敛由 ADR-072 / ADR-074 承接）`
- **日期**：2026-11-27
- **裁决范围**：全仓目录卫生、编译器单一主干与前端表层收敛、6 维 ISO/IEC/IEEE 42010 文档架构、以及全部历史遗留与冗余文件的最终处置

---

## 1. 统一编译器最终架构（唯一真相）

Gift 编译器与工具链在全仓收束为单一四层权威链与单一编译主干，消除一切双轨口径：

1. **顶层表层语法（唯一表面，`SPEC-M1`/`M2` + `ADR-063`/`064`/`067` + `ADR-072`/`ADR-074`）**：
   - 3 不可约原语（`Entity+Law`、`Causal Rule`、`World Boundary`）+ 6 正交意图槽位；
   - `14` 全局关键字（`always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false`）+ `3` 上下文关键字（`by`, `within`, `round`）+ `2` 循环域关键字（`break`, `continue`）；
   - 单一 `{ ... }` 块定界、严格 0 冲突 LL(1) 闭环文法（权威实现文法见 [`docs/spec/ref/grammar.ebnf`](../archive/README.md#v01-corpus-disposition)，`150` 条产生式）、`Vault(k: v)` 圆括号具名构造、`[:]` 空 Map、`=` 纯绑定 vs `<-`/`+=`/`-=` 唯一状态跃迁、`check c else { : Never }` 扁平早退、0 可变方法 + Perceus `refcount == 1` 原地复用；统一 v1.0 极简正交表层（`16+4+2=22` 词）与 16 格封闭证明收敛由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式锁定。
2. **单一编译主干与独立可信基（`SPEC-M4`/`M7`/`M8`）**：
   - 前端：`unified_lexer` → `unified_cst`（`rowan` 无损 0-panic）→ `unified_direct_lower` → 6 阶段 Single Spine（HIR → THIR → MIR + Perceus → Wall 2 Verify → Rust-0 / `gift-vm`）；
   - 目标与边界：Zone A/B 编译为 `#![forbid(unsafe_code)]` 确定性 `Rust-0` 子集，经独立 2 依赖 Wall 2 验证器 `crates/gift-verifier/`（`{syn, sha2}`）核验 `GFC1 v2` 纯 SHA-256 证书；硬件极限与外部生态隔离于 Zone C 防火墙（`catch_unwind` + `Untrusted<T>` + `within`）；
   - UI/客户端边界（`SPEC-M6`）：`crates/gift-client-wasm/`（`< 16 KiB` `no_std` Wasm 同源校验 + `StaleView<E>` 4 态机 + `DbspZSet` Pass-5 增量投影）；
   - 控制面（`crates/gift-ops/`）：纯 Rust 原子发布、Git Worktree CAS 结算、优雅排空与 GDPR PITR 防复活墓碑。
3. **诚实演进边界（严禁虚报）**：
   - 单一表层去遗留分三期推进（见 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) P1–P3）；
   - 三项已登记实现贯通缺口按 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5 透明追踪：`GAP-01`（表层量纲数值）、`GAP-02`（原生 HIR 范式类型检查器接线）、`GAP-03`（原生多文件模块装配）；三项缺口已在规范层由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 承接闭合，实现层待按 P2–P3 贯通验收。

---

## 2. 规范化资产处置总表（删除 / 归档 / 退役 / 现役）

| 处置类别 | 具体资产路径 | 处置结论 | 理由与消费者核验 |
| :--- | :--- | :--- | :--- |
| **永久删除（冗余/残留）** | `target/`、`.workbuddy/`、`.codex/`、`.agents/`、`INTEGRATION_MANIFEST.json`、`docs/adr/ADR_LINEAGE.md` | **已物理删除** | 构建缓存、本地 IDE 临时审计日志、v2.7 过渡清单与旧版至 `ADR-064` 重复谱系表；0 现役构建/测试消费者 |
| **规范归档（历史治理与过渡台账）** | 原中文治理目录与过渡期台账（`COMPILER_CONVERGENCE_LEDGER.md`、`CROSS_TRACK_WIRING_CHECKLIST.md`、`LEGACY_SEC_ABSORPTION_LEDGER.md` 等） | **已只读归档** | 有效工程治理规则已全部无损提炼为纯 ASCII [`docs/GOVERNANCE.md`](../../GOVERNANCE.md)，消除活跃目录非 ASCII 路径与过渡期台账漂移 |
| **已物理退役（原隔离兼容核与旧控制面）** | `legacy/`、`crates/gift-author-kernel/`、`examples/第一层作者/`、`schema/` | **已按 `ADR-070` 物理退役** | 过渡期先经只读隔离，在全部有效不变量 100% 吸收至现役 Crate 与规范后，已依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 从活跃工作树彻底移除（完整历史保留于 Git 提交），并由 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 与 `scripts/check_ssot.py` 持续守门 |
| **现役唯一权威（SSOT）** | `docs/spec/`（11 规范 + `ref/`）、`docs/adr/`（`ADR-056..074`、[`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md) 与 [`README.md`](README.md)）、`docs/GOVERNANCE.md`、`proofs/lean4/`（57 模块 0 `sorry`）、`crates/`（**11 个现役纯 Rust 2024 Crate**，与 `Cargo.toml` 及 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 完全对齐） | **现役受控** | 100% 现役生产 Rust `@spec(...)` 追溯覆盖、0 活跃断链、BLAKE3 `giftc docs-sync --verify-ssot .` 与 `scripts/check_ssot.py` 强门禁 |
