# Gift v2.9+ 统一编译器主架构总览（ISO/IEC/IEEE 42010）

> **文档标识**：`docs/engineering/COMPILER_UNIFIED_ARCHITECTURE.md`
> **遵循标准**：ISO/IEC/IEEE 42010:2022 · RFC 2119 · MADR v3.0
> **上游权威**：[`SPEC-CONST-00`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`grammar_44.ebnf`](../spec/ref/grammar_44.ebnf) · [`ADR-068`](../adr/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) · [`ADR-069`](../adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md)

## 1. 四层单向单一真相源（SSOT）主从架构

```text
Layer 1 · Normative SSOT:   docs/spec/*.md (11 Specs + ref/) + docs/adr/ADR-056..069
            │  -- @spec(ID) / // @spec(ID)
            ▼
Layer 2 · Formal Proofs:    proofs/lean4/Gift01..Gift57.lean (57 Lean 4.36.0 modules, 0 sorry)
            │
            ▼
Layer 3 · Pure Rust 2024:   crates/ (12 crates, #![forbid(unsafe_code)], 170/170 active src @spec)
            │  giftc docs-sync (BLAKE3 deterministic projection)
            ▼
Layer 0 · Read-Only Views:  llms.txt + docs/MASTER_STATUS_TABLE.md + docs/.sync_lock.json + 24 SVGs
```

## 2. 单一统一表层与 6 阶段单一主干流水线

- **冻结表层**：3 原语 + 6 意图槽位 + `14` 全局 / `3` 上下文 / `2` 循环关键字 + 单一 `{ ... }` 块 + $\le 44$ 条严格 LL(1)（[`grammar_44.ebnf`](../spec/ref/grammar_44.ebnf)）+ `=` 纯绑定 vs `<-`/`+=`/`-=` 唯一状态跃迁 + 零可变方法/Perceus `rc == 1` + `check c else { : Never }`。
- **端到端 6 阶段主干**：
  1. **Stage 1（词法与无损 CST）**：`unified_lexer`（NFC / Stream-Safe / 12 类 Bidi / 零词法反馈）→ `unified_cst`（`rowan` 0-panic 无损树）。
  2. **Stage 2（直接语义降级）**：`unified_direct_lower` → HIR（去语法糖、名称解析、显式绑定与状态跃迁）。
  3. **Stage 3（Phase 1 静态检查，零 SMT）**：THIR 双向 Rank-1 HM + 效应行 + `final_paradigm_checker`（防重入、闭包非逃逸、`StaleView<E>`、插值污点、零可变方法、`check : Never`）。
  4. **Stage 4（内存与范围优化）**：MIR Perceus `rc == 1` 原地复用降级 + 依赖范围下标擦除。
  5. **Stage 5（Phase 2 证明与证书）**：Galois 区间/Octagon 抽象解释 + Wall 2 VCGen → 签发 `GFC1 v2` 双哈希证书。
  6. **Stage 6（双后端发射）**：`Rust-0` 确定性零 `unsafe` 子集 + `gift-vm` 确定性寄存器虚拟机。

## 3. 独立 3 依赖 Wall 2 TCB、Zone A/B/C 与端侧/运维闭环

- **独立 Wall 2 TCB（`crates/gift-verifier/`）**：仅依赖 `{syn, sha2, blake3}`，零工作区内部依赖，直接解析最终生成的 `.rs` AST 并核验 `GFC1 v2` 证书，把前端编译器与 SMT 求解器彻底移出可信计算基。
- **Zone A / B / C 三层分工**（详见 [`COMPILATION_STACK_DROPS_AND_ZONEC_BOUNDARY.md`](COMPILATION_STACK_DROPS_AND_ZONEC_BOUNDARY.md)）：~90% 核心业务与状态机（Gift / `Rust-0`） / ~9% 生态驱动与 OS 系统调用（Zone C Safe Rust） / ~1% 极端硅片算子（Zone C C/Zig/ASM/CUDA）。
- **端侧与纯 Rust 控制面**：`crates/gift-client-wasm/`（`SPEC-M6`，实测 `6,149 B < 16 KiB` `no_std` Wasm 同源校验 + `StaleView<E>` 4 态机）与 `crates/gift-ops/`（原子发布、Git Worktree CAS、优雅排空、GDPR PITR 防复活墓碑）。

## 4. 现役 12-Crate 真实工作区拓扑（对齐根 `Cargo.toml`）

| 层次 | 真实 Crate 路径 | 职责与边界状态 |
| :--- | :--- | :--- |
| **独立 TCB（1）** | `crates/gift-verifier` | 独立 3 依赖 Wall 2 验证器（`{syn, sha2, blake3}`），零内部 crate 依赖 |
| **数值与编解码（2）** | `crates/gift-numerics`, `crates/gift-codec` | `Decimal`/`I256`、`Z^k` 量纲、`GFCBOR1`/`GFTSPAN1`/`GFI1`/`GFC1` 线协议 |
| **安全与内核核验（2）** | `crates/gift-security`, `crates/gift-kernel-checker` | Zone C 防火墙、TINI/污点、`core_closure_lock`、22 域密码标签与内嵌核验 |
| **运行时与虚拟机（2）** | `crates/gift-vm`, `crates/gift-runtime-ledger` | `GFPLG1` 确定性 VM、`DetIndexMap`/`SliceRef`/`PersistedCps`/双时态/Lens/CALM/治理原语 |
| **主编译器前端（1）** | `crates/gift-v1-frontend` | 统一前端、6 阶段主干、Perceus、MARCO MUS、24 张 ISO 42010 SVG（拆仓规划见 [`WORKSPACE_MODULARIZATION_BLUEPRINT.md`](WORKSPACE_MODULARIZATION_BLUEPRINT.md)） |
| **端侧、运维与入口（3）** | `crates/gift-client-wasm`, `crates/gift-ops`, `crates/gift-cli` | `< 16 KiB` Wasm 客户端、纯 Rust Day-2 控制面、统一 `giftc` CLI/LSP/`docs-sync` |
| **冻结兼容核（1）** | `crates/gift-author-kernel` | `FROZEN_COMPAT_ARCHIVE`（仅保历史 M0/reader 回归，严禁活跃 CLI 依赖） |

## 5. 诚实收敛边界（严禁以设计态冒充交付态）

- **单表层去遗留三期推进（[`ADR-068`](../adr/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)）**：P1 主链换向已完成，P2 剩余旧测试迁移与 P3 物理删除旧解析器及 `v27_*` 对照命名按门禁全绿顺序推进。
- **三项已登记语言级缺口（`ADR-068 §6`）**：`GAP-01`（表层量纲数值接入）、`GAP-02`（v2.4 HIR 范式类型检查器贯通）、`GAP-03`（v2.4 多文件模块装配）。
- **45 项深度工程收口路线**：见 [`ENGINEERING_ROADMAP_45_CLOSURE.md`](ENGINEERING_ROADMAP_45_CLOSURE.md) 与 [`ARCHITECTURE_RUNBOOK_V29.md`](ARCHITECTURE_RUNBOOK_V29.md)。
