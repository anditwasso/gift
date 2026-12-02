> **语言**: [English](../../../../../../.agents/skills/gift-polyglot-migration/SKILL.md) | **简体中文**

---
name: gift-polyglot-migration
description: 规划或验证从现有外部仓库到 Gift 的分阶段迁移，包括边界契约、受支持的绑定生成与差分验收。
---

# gift-polyglot-migration

1. 盘点现有接口、副作用与失效契约。在选择机制或声明语义等价之前，先阅读 [Clean Spec](../../../spec/README.md)、[POLYGLOT_MIGRATION.md](../../../docs/guides/POLYGLOT_MIGRATION.md) 与 [OPEN_GAPS.md](../../../OPEN_GAPS.md)。
2. 查阅 [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md) 与 [TOOLCHAIN.md](../../../docs/reference/TOOLCHAIN.md) 以了解实时 `giftc bindgen`（`rust|ts|python|wit`）、`giftc eject`、`giftc compat-check` 与 `--verify-diff` 支持，并查阅 [contracts/](../../../contracts/README.md) 中的已检入交互工件。
3. 将不可证明的动态外部代码隔离在显式的 `port` + `Untrusted<T>` Zone C 边界之后，而非伪造 Zone A 验证，并在 [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md) 中核对实时 CLI 参数标志。

新建独立 Gift 程序使用 [gift-author](../gift-author/SKILL.md)，编译器变更使用 [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md)。
