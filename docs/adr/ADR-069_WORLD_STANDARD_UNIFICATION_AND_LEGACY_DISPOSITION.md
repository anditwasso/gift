---
id: ADR-069
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/World-Standard-Unification
axis: Full-Convergence-And-Disposal
---

# ADR-069：全仓世界标准归一、编译器架构总收敛与老设计/垃圾处置清单

- **状态**：`已采纳（v2.9+ 统一单仓唯一处置基准）`
- **日期**：2026-11-27
- **裁决范围**：全仓目录卫生、编译器单一主干与前端表层收敛、6 维 ISO/IEC/IEEE 42010 文档架构、以及全部历史遗留与垃圾文件的最终处置

---

## 1. 统一编译器最终架构（唯一真相）

Gift 编译器与工具链在全仓收束为单一四层权威链与单一编译主干，消除一切双轨口径：

1. **顶层表层语法（唯一表面，`SPEC-M1`/`M2` + `ADR-063`/`064`/`067`/`068`）**：
   - 3 不可约原语（`Entity+Law`、`Causal Rule`、`World Boundary`）+ 6 正交意图槽位；
   - `14` 全局关键字（`always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false`）+ `3` 上下文关键字（`by`, `within`, `round`）+ `2` 循环域关键字（`break`, `continue`）；
   - 单一 `{ ... }` 块定界、$\le 44$ 条严格 LL(1) 产生式（权威实现文法见 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf)）、`Vault(k: v)` 圆括号具名构造、`[:]` 空 Map、`=` 纯绑定 vs `<-`/`+=`/`-=` 唯一状态跃迁、`check c else { : Never }` 扁平早退、0 可变方法 + Perceus `refcount == 1` 原地复用。
2. **单一编译主干与独立可信基（`SPEC-M4`/`M7`/`M8`）**：
   - 前端：`unified_lexer` → `unified_cst`（`rowan` 无损 0-panic）→ `unified_direct_lower` → 6 阶段 Single Spine（HIR → THIR → MIR + Perceus → Wall 2 Verify → Rust-0 / `gift-vm`）；
   - 目标与边界：Zone A/B 编译为 `#![forbid(unsafe_code)]` 确定性 `Rust-0` 子集，经独立 3 依赖 Wall 2 验证器 `crates/gift-verifier/`（`{syn, sha2, blake3}`）核验 `GFC1 v2` 双哈希证书；硬件极限与外部生态隔离于 Zone C 防火墙（`catch_unwind` + `Untrusted<T>` + `within`）；
   - UI/客户端边界（`SPEC-M6`）：`crates/gift-client-wasm/`（`< 16 KiB` `no_std` Wasm 同源校验 + `StaleView<E>` 4 态机 + `DbspZSet` Pass-5 增量投影）；
   - 控制面（`crates/gift-ops/`）：纯 Rust 原子发布、Git Worktree CAS 结算、优雅排空与 GDPR PITR 防复活墓碑。
3. **诚实演进边界（严禁虚报）**：
   - 单一表层去遗留分三期推进（见 [`ADR-068`](ADR-068_SINGLE_SURFACE_NO_LEGACY.md) P1–P3）；
   - 三项已登记未贯通缺口按 `ADR-068 §6` 透明追踪：`GAP-01`（表层量纲数值）、`GAP-02`（v2.4 HIR 范式类型检查器接线）、`GAP-03`（v2.4 多文件模块装配）。

---

## 2. 世界标准处置总表（删除 / 归档 / 隔离 / 现役）

| 处置类别 | 具体资产路径 | 处置结论 | 理由与消费者核验 |
| :--- | :--- | :--- | :--- |
| **永久删除（纯垃圾/残留）** | `target/`、`.workbuddy/`、`.codex/`、`.agents/`、`INTEGRATION_MANIFEST.json`、`docs/adr/ADR_LINEAGE.md` | **已物理删除** | 构建缓存、本地 AI IDE 临时审计日志、v2.7 过渡清单与旧版至 `ADR-064` 重复谱系表；0 现役构建/测试消费者 |
| **规范归档（中文治理与过渡台账）** | `docs/开发/`、`docs/维护/`、`.documentation/` → `docs/archive/sec_legacy_governance/`；`COMPILER_CONVERGENCE_LEDGER.md`、`CROSS_TRACK_WIRING_CHECKLIST.md`、`LEGACY_SEC_ABSORPTION_LEDGER.md` → `docs/archive/engineering_ledgers/` | **已只读归档** | 有效工程治理规则已全部无损提炼为纯 ASCII [`docs/GOVERNANCE.md`](../GOVERNANCE.md)，消除活跃目录非 ASCII 路径与过渡期台账漂移 |
| **只读隔离（历史控制面与兼容核）** | `legacy/sec-ts-control-plane/`、`crates/gift-author-kernel/`、`examples/第一层作者/`、`schema/` | **冻结隔离** | 严禁被活跃编译器链依赖；保留只读目录以维持历史目录隔离断言（已由 `ADR-070` 物理退役并由 `scripts/check_ssot.py` 接管）、`gift-author-kernel/tests/reader.rs` 历史兼容测试与 `gift-ops` 后续迁移参考（见 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)） |
| **现役唯一权威（SSOT）** | `docs/spec/`（11 规范 + `ref/`）、`docs/adr/`（`ADR-056..069` + 总谱系）、`docs/GOVERNANCE.md`、`proofs/lean4/`（57 模块 0 `sorry`）、`crates/`（12 crates） | **现役受控** | 100% 现役生产 Rust `@spec(...)` 覆写、0 活跃断链、BLAKE3 `giftc docs-sync --verify-ssot .` 强门禁 |
