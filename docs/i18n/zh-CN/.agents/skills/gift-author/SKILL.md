> **语言**: [English](../../../../../../.agents/skills/gift-author/SKILL.md) | **简体中文**

---
name: gift-author
description: 依据当前 Clean Spec 与工作区检出状态，编写、重构并验证 Gift 源码、标准库模块、示例程序与诊断夹具。
---

# gift-author

1. 阅读[语法与格式化规范](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)、[类型与效应语义](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)、[诊断注册表](../../../../../../spec/machine/diagnostics_v1.json)与[编写指南](../../../docs/guides/AUTHORING_IDIOMATIC_GIFT.md)。
2. 从[已检入的示例程序](../../../examples/README.md)或通过[标准库清单](../../../../../../std/MANIFEST.json)定位的模块入手。将负向夹具保留在其所属测试套件中，并断言预期的诊断码。
3. 当编译器可用时，使用 `giftc check <file>` 及相关测试。在纯静态环境中，使用 `python -B spec/machine/check_clean_spec.py` 进行规范一致性检查，并将实时源码检查标记为待执行。证书语义参见 [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md)。

编译器或 Rust 变更归属 [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md)；Lean 证明变更使用 [gift-formal-proofs](../gift-formal-proofs/SKILL.md)。权威模板与夹具位于 [examples/v1_showcase/](../../../examples/README.md) 与 [spec/](../../../spec/README.md)。
