# 总体架构说明（Unified Gift Monorepo v2.9）

本文档为面向读者的总览投影；唯一设计规范权威位于 [`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)（11 份冻结规范：`SPEC-CONST-00`、`SPEC-M1`–`SPEC-M8`、`SPEC-INFO-01`、`SPEC-INFO-02`）与 [`docs/adr/`](docs/adr/README.md)（`ADR-001`–`ADR-069`），只读全景矩阵投影见 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)。

## 单向主从链路

```text
层 1: docs/spec/*.md + docs/adr/*.md  (SSOT 宪法 + M1..M8 + SPEC-INFO-01/02)
          │
          ▼
层 2: proofs/lean4/Gift*.lean         (Lean 4.36.0 形式化证明 · 57 模块 · 1,393+ 定理)
          │
          ▼
层 3: crates/*                        (12 个纯 Rust 2024 Crate · giftc / gift-verifier / gift-ops / gift-client-wasm)
          │  giftc docs-sync (blake3)
          ▼
层 0: llms.txt + docs/MASTER_STATUS_TABLE.md + docs/engineering/ (24 张 ISO 42010 SVG)
```

## 关键复用与隔离策略

- **词法/Unicode/Bidi**：`unicode-normalization`（NFC / Stream-Safe）、`unicode-bidi`（UAX #9 双向控制拦截）、`unicode-ident`（UAX #31 标识符）。
- **句法 CST/格式化**：`rowan`（无损红绿树）、`pretty`（Wadler-Lindig 最优排版）。
- **密码摘要/同步/Wall 2 TCB**：`blake3`、`sha2`、`serde_yaml_ng`、`serde_json`、`lsp-types`、`syn`（`gift-verifier` 严格限 `{syn, sha2, blake3}` 三依赖）。
- **遗留隔离与知识提炼**：遗留 TS 控制面已退役并剪枝（Git `2157b750`，仅保留最小 Python 测试夹具），核心工程不变量已提炼至 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)，冲突裁决见 [`ADR-066`](docs/adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md)，边界见 [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json) 与 [`docs/archive/00_ARCHIVE_INDEX.md`](docs/archive/00_ARCHIVE_INDEX.md)。
