# 总体架构说明（Unified Gift Monorepo）

本文档为面向读者的总览投影；唯一设计规范权威位于 [`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/`](docs/adr/README.md)，只读全景矩阵投影见 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)。

## 单向主从链路

```text
层 1: docs/spec/*.md + docs/adr/*.md  (SSOT 宪法与 5 态射规约)
          │
          ▼
层 2: proofs/lean4/Gift*.lean         (Lean 4.36.0 形式化证明)
          │
          ▼
层 3: crates/*                        (Rust 2024 零 unsafe 编译与 LSP/CLI)
          │  giftc docs-sync (blake3)
          ▼
层 0: llms.txt + docs/MASTER_STATUS_TABLE.md + docs/engineering/
```

## 关键复用策略（全量采用世界级成熟生态轮子）

- **词法/Unicode/Bidi**：`unicode-normalization`（NFC / Stream-Safe）、`unicode-bidi`（UAX #9 双向控制拦截）、`unicode-ident`（UAX #31 标识符）。
- **句法 CST/格式化**：`rowan`（无损红绿树）、`pretty`（Wadler-Lindig 最优排版）。
- **密码摘要/同步/协议**：`blake3`、`sha2`、`serde_yaml_ng`、`serde_json`、`lsp-types`。

## 原 `sec` 早期架构快照

原 `sec` 十职责装配设计完整保留于只读归档：[`docs/archive/sec_original_design/root_snapshots/ARCHITECTURE.md`](docs/archive/sec_original_design/root_snapshots/ARCHITECTURE.md) 与 [`docs/archive/sec_original_design/架构/总体设计.md`](docs/archive/sec_original_design/架构/总体设计.md)。
