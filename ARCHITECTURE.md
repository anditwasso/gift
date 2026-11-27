# 架构概览（Gift v0.1.0）

本文档为 Gift `v0.1.0` 编译器与形式化验证仓库的根目录单页架构索引。架构文档总览、统一架构规范、单主干编译器设计、运行手册、全仓文档导航及机读边界定义分别位于 [docs/architecture/README.md](docs/architecture/README.md)、[docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md)、[docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md](docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md)、[docs/guides/ARCHITECTURE_RUNBOOK.md](docs/guides/ARCHITECTURE_RUNBOOK.md)、[docs/README.md](docs/README.md)、[Cargo.toml](Cargo.toml) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。

## 1. 语言表层与核心决策（`ADR-074`）

- **P-1 零重载 22 关键字表层**：采用 `16` 全局 + `4` 上下文 + `2` 循环域关键字与零 `@` 属性的 100% LL(1) 无歧义文法，冻结数值与宪法不变量定义于 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)。
- **全域语法精炼与人机帕雷托锁定**：现行语言表层与生态迁移硬边界遵循 [ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)（承接 [ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [ADR-073](docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)），完整决策谱系见 [docs/adr/README.md](docs/adr/README.md)。

## 2. 6 阶段单主干编译器与三区隔离（Zone A / B / C）

- **6 阶段单主干管线**：词法与 LL(1) 解析、作用域与类型核验、不变量与效应检查、IR 降级与代码生成、Wall 2 独立证明核验（`GFC1`）及确定性执行沿唯一 `SemanticProjectIR` 主干推进，详见 [docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md](docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md) 与 [docs/reference/CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md)。
- **三区物理隔离（`EB-2` 混合自举切分）**：
  - **Zone A（`core_m0`）**：词法/LL(1) 解析、静态核验与 Wall 2 `GFC1` 验证器，零堆分配、零 FFI、零 `unsafe`，栈预算 `<= 16 KiB`。
  - **Zone B（`dist_m2`）**：CST/AST/HIR/MIR 内存区域、Salsa 增量查询、错误恢复与单步 JSON 修复，无 OS/FFI 依赖。
  - **Zone C（`app_host`）**：CLI、LSP、外部 SMT 求解器（`z3`/`cvc5`）与宿主后端，强制经由 `port` 与 `Untrusted<T>` 防火墙隔离。
- **v0.1 纵向验收清单**：各阶段落地与门禁映射见 [docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md](docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)。

## 3. Rust 2024 工作区（11 个活跃 Crate）

工作区全部成员以 [Cargo.toml](Cargo.toml) 为唯一真源，全仓统一遵循 Rust 2024 Edition、`#![forbid(unsafe_code)]` 与确定性集合约束（完整职责边界与实时指标见 [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 与 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md)）：

- **核心语义与执行**：`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`
- **前端与独立核验**：`gift-v1-frontend`（P-1 统一表层前端）、`gift-verifier`（独立 Wall 2 验证器，严格限定 3 项依赖）
- **工具链与交付端**：`gift-ops`、`gift-client-wasm`（`no_std` Wasm 客户端，产物体积预算 `< 16 KiB`）、`gift-cli`（`giftc` 命令行入口）

## 4. 七域无环形式化证明层（Lean 4.36.0）

- **七大无环验证域**：`proofs/lean4/Gift/` 按 `Core`、`Frontend`、`Semantics`、`Distributed`、`Security`、`Wall2`、`Integration` 七大无环依赖域组织，顶层入口为 [proofs/lean4/Gift.lean](proofs/lean4/Gift.lean)。
- **公理纪律与实时索引**：全套件严格维持 `0 sorry`、`0 admit`、`0 custom axiom`，由 [proofs/lean4/Audit/AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) 执行传递公理白名单审计。完整验证范围、模块分布与实时定理计数见 [proofs/README.md](proofs/README.md) 与 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)。

## 5. 静态校验与边界门禁

依赖拓扑、三区边界预算、SSOT 指标投影与文档链接一致性由 `python3 scripts/check_ssot.py`、`python3 scripts/check_pareto_16cell.py` 与 `bash scripts/verify_all.sh` 统一校验。
