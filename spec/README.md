# Clean Spec v1.0

本目录定义 Gift v0.2.0 的语言和工具链规范。[项目状态](../PROJECT_STATUS.md)记录当前实现，[开放缺口](../OPEN_GAPS.md)记录建设目标与现有证据之间的差距。

| 领域 | 规范 |
| --- | --- |
| 宪法、语法和格式化 | [00 宪法与边界](00_CONSTITUTION_AND_BOUNDARIES.md)、[01 词法、语法与格式化](01_LEXER_GRAMMAR_21WORD_AND_FMT.md) |
| 类型、效应和内存 | [02 类型系统和语义](02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)、[03 所有权与并发](03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| 中间表示和后端 | [04 IR 和核心算法](04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md)、[05 直接发射与 ABI](05_DIRECT_IR_BACKENDS_AND_ABI.md) |
| 独立验证和线协议 | [06 验证与 Wall 2](06_VERIFICATION_AND_WALL2_TCB.md)、[07 线协议与 ABI 接缝](07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |
| 工具链和工作区 | [08 工具链、LSP 与包管理](08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)、[09 工作区与执行计划](09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) |
| 附录 | [A 红队向量与基准](appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md)、[B 扩展算法与 decide](appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md)、[C 导入时实现差距](appendices/C_REPO_REALITY_DELTA_94D27B90.md) |

当前机读清单包括[文法](machine/grammar_21word.ebnf)、[诊断](machine/diagnostics_v1.json)、[IR](machine/upq_spine_v1.json)、[线协议](machine/wire_protocols_v1.json)、[证明注册表](machine/proof_registry_v1.json)与[红队向量](machine/redteam_64_manifest.json)。[静态检查器](machine/check_clean_spec.py)验证这些清单及其交叉约束。[Lean 构建和公理审计](../proofs/lean4/README.md)由独立步骤执行。

[导入清单](SSOT_LOCK.json)记录原始规范包的哈希及来源。[融合快照](machine/repo_fused/)保存导入时收录的前代仓库材料。当前文件的后续修订可从 Git 历史核对。
