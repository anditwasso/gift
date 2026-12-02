> **语言**: [English](../../../../../../.agents/skills/gift-formal-proofs/SKILL.md) | **简体中文**

---
name: gift-formal-proofs
description: Author, refactor, compress, or audit mechanized Lean 4 proofs in the Gift repository using GRH-grade proof engineering (statement immutability, flatten-simplify-refold, zero-cheat axiom discipline, and zero-contention multi-track verification).
---
> **语言**: [English](../../../../../../.agents/skills/gift-formal-proofs/SKILL.md) | **简体中文**（非规范性参考译本，以英文原件为准）

# gift-formal-proofs

## 1. 权威入口与范围
1. 阅读 [Lean 工程](../../../../../../proofs/lean4/README.md)、[定理索引](../../../../../../proofs/THEOREM_INDEX.md)、[验证与 16 格证明矩阵](../../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)、[模块入口](../../../../../../proofs/lean4/Gift.lean)以及[公理审计](../../../../../../proofs/lean4/Audit/AxiomCheck.lean)。
2. 严格遵守证明层级诚实原则：清晰区分 **L1 抽象模型**、**L2 线格式/IR 精化**（`Gift/Refinement/*`）与 **L3 机械 Rust 提取**（开放研究项）。

## 2. 宪法级零作弊底线（不可谈判）
- **零 `sorry`、零 `admit`、零 `unsafe`、零 `partial`、零 `native_decide`** 与 **零自定义 `axiom`**。
- `#print axioms` 与 `lake exe axiom-check` 必须（MUST）严格收敛于 `[propext, Classical.choice, Quot.sound]` 之内。
- 保持 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`。
- **切勿通过调高 `maxHeartbeats`** 掩盖低效证明，而应简化或重构证明本身。
- 始终在 `LEAN_ABORT_ON_PANIC=1` 环境下运行内核验证。
- **零压行 / 可读 `<=100` 字符多行标准（硬规则）**：严禁为刷低行数而将多分支 `cases`/`match` 分支或 Rust 结构体/`if-else` 代码块压成单行。所有 Rust 代码必须（MUST）通过 `cargo fmt --all -- --check`，所有 Lean 4 证明必须（MUST）保持可读的 `<=100` 字符缩进多行格式（对标 30 万行可读 GRH 标准，而非 7.6 万行压缩导出）。

## 3. GRH 风格证明优化与压缩原则
源自现代大规模 Lean 4 证明压缩实践（`lsernau/grh-lean` 99.56% 压缩与 `alpoge-rh-replay` 优化纪律）：
1. **声明不可变性**：压缩或重构时绝不弱化、重命名或删除任何公开 `theorem` 或 `lemma` 签名。每条公开声明都必须与冻结规范定义等价。
2. **剖析 → 展平 → 化简 → 折叠**（严格在 `<=100` 字符多行可读规范内执行——通过更强策略与共享引理压缩，而非把多分支 `cases`/`match` 压成密排单行）：
   - 优先处理体积最大/求值最慢的 `.lean` 模块。
   - 将冗长多行 `have` / `rw` / `cases` 链展平为简洁的 `simp`、`simpa`、`omega`、`decide`、`rfl`、`grind` 与 `<;>` 策略组合子。
   - 使用 `all_goals` 或 `<;>` 合并共享相同闭合策略的重复 `cases` / `split` 分支。
   - 将重复子论证折叠为局部 `private` 或共享辅助引理。
3. **死私有引理与冗余导入裁剪**：删除未使用的 `private` 辅助引理，并将 `import` 列表收窄至各模块所需的最小依赖集。
4. **关注内核证明项大小与内存**：优先使用紧凑策略项（`rfl`、`omega`、`simp only [...]`），避免失控的 `simp [*]` 爆炸（虽缩短源码却导致求值后证明项急剧膨胀）。
5. **保持注册表与公理对齐**：公开定理总数须与 `spec/machine/proof_registry_v1.json` 保持一致（绝不丢弃已注册的公开定理；如新增模块或定理，须同步更新 `Gift.lean`、`Audit/AxiomCheck.lean`、`spec/machine/proof_registry_v1.json`，并运行 `python3 scripts/extract_constitution_and_standards.py --write`）。

## 4. 零争用并行重构协议（低核宿主）
在低核容器上运行 N 条并发重构轨道（例如 10 路并行波次）时：
- **子代理仅编辑严格互斥的 `.lean` 文件**，且**不得并发调用 `lake build`**（避免 CPU 抖动与 `.lake` 锁争用）。
- **单协调者统一验证**：全部轨道完成后，由协调者一次性执行完整验证：
  ```
  LEAN_ABORT_ON_PANIC=1 lake build
  LEAN_ABORT_ON_PANIC=1 lake exe axiom-check
  python3 -B spec/machine/check_clean_spec.py
  python3 scripts/extract_constitution_and_standards.py --check
  ```
- 分别报告静态注册表检查结果与实时 Lean 内核验证结果。

## 5. 工程文档与注释规则
- **Google “解释原因而非复述代码”（跨越时间与架构视角）**：阐明不变量、设计权衡与非显而易见的边界条件，而非复述语法或显而易见的代码。注释须具持久性——绝不在源码注释或文档字符串中嵌入历史波次日志、里程碑编号或变更日志叙述。
- **Rust（RFC 1574）**：crate/模块头使用 `//!`，公开项使用 `///`；可失败或可 panic 的 API 须标注 `# Errors` / `# Panics`；每个 `unsafe` 块须附 `// SAFETY:` 论证；并通过 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet` 强制零警告。
- **Lean 4（Mathlib 规范）**：模块概览与章节头使用 `/-! ... -/`，公开 `def`、`structure`、`inductive`、`theorem` 与 `lemma` 声明使用 `/-- ... -/` 阐明语义、假设与不变量；行内 `--` 注释仅用于解释非显而易见的证明状态原因。

涉及 Rust 或运行时声明请参阅 [gift-compiler-tcb](../../../../../../.agents/skills/gift-compiler-tcb/SKILL.md)；模块布局与公理规范遵循 [proofs/lean4/README.md](../../../../../../proofs/lean4/README.md)。
