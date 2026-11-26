# Gift Workspace 模块化拆解与低内存链接蓝图

## 现状诊断
`crates/gift-v1-frontend/src/` 当前混编了 104+ 个源码文件（约 16.2 万行），把**生产编译核**、**24 张 ISO 42010 SVG 绘图引擎（2 万行）** 与 **15+ 个重型 fuzzer/verifier（6 万行）** 揉在单一 crate 内，导致生产二进制 `giftc` 符号表膨胀并增大受限环境链接器压力。

## 目标无环 Crate 拓扑（零破坏分阶段演进）
1. **生产编译主链（极简符号表）**：
   - `gift-v1-frontend`（仅保留词法、`rowan` CST、单主干 6 阶段编译器、`final_paradigm_checker`、双后端）
   - `gift-kernel-checker`（独立极小 Wall 2 `GFC1 v2` + `rust0_ast_verifier` + `core_closure_lock`）
   - `gift-vm`、`gift-numerics`、`gift-codec`、`gift-security`（含 `merkle_slsa`）、`gift-runtime-ledger`（含 `workspace_governance`、`dbsp_zset`、`escrow_crdt`、`epoch_migration_4d`、`pass5_causal_ui`、`bitemporal_chisholm`）
   - `gift-cli`（主 CLI、LSP、`--llm-compact`、纯 Rust `docs-sync`）
2. **可选剥离层（Cargo Feature 门控 → 独立 Crate）**：
   - `gift-diagrams`（承载 `diagrams_*.rs`、`svg_layout_engine.rs`、`atlas_composer.rs`）
   - `gift-conformance`（承载全部 `*_fuzzer.rs`、`*_verifier.rs`、`*_suite.rs`，仅在测试期编译，绝不进入 `giftc` 生产二进制）
3. **历史退役壳**：
   - `gift-author-kernel`：9 个独特领域模块已 100% 吸收到上述规范 crate，仅作为 `FROZEN_COMPAT_ARCHIVE` 保留历史回归，后续从 `default-members` 移出。
