> **语言**: [English](../../../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 09 · 11-Crate 无环核心工作区拓扑、性能预算与分阶段工程落地蓝图

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-09` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **前置依赖** | `00`–`08` 号规范（21 词文法、$\mathbf{JPI}_5$、MVS-2A、16B `GPQ-SSA`、0-`rustc` 6 后端、四层微核 Wall 2、`GFI2-GUA`/`GFC3-v1 Raw`/`GFABI1`） |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 架构硬不变量

1. **零 `rustc` 主编译路径**：`giftc` `MUST NOT` 将源码转译为 Rust 再调用 `rustc`；本地机器码生成 `MUST` 经由 0-`rustc` Direct-IR 路径完成。
2. **TCB 零出度与物理隔离**：`gift-tcb-core` 的依赖出度 `MUST` 为零。`tcb/` 的 12 个微内核和裁决汇聚器只能单向依赖该核心。Wall 2 不得引入第三方 crate，Wall 2 库须声明 `#![no_std]` 和 `#![forbid(unsafe_code)]`。
3. **Wall 1 与 Wall 2 测试-代码物理分离**：Wall 2 全部 15 个 crate 的 `src/` 生产源码树内 `MUST NOT` 包含任何内联 `#[cfg(test)]` 块或测试辅助代码（0 测试行，测试一律置于独立 `tests/` 目录）；Wall 1 crate 中零私有符号依赖的黑盒/公开 API 测试亦 `MUST` 置于 `<crate>/tests/`，禁止滞留 `src/*_tests.rs`。
4. **证明层级诚实性**：明确区分 `L1`、`L2`、`L2.5`（Aeneas/Lean 4 机械源码提取）与 `L3`（目标码翻译验证），严禁越级宣称。

## 2. 11-Crate 无环核心工作区拓扑与 3-Binary 切分

### 2.1 11 个 Core Crate 与 TCB 孤岛边界

Core 编译器与运维工作区严格划分为 **11 个无环 Crate（`crates/*`）**，其中 `gift-tcb-core` 为物理零出度孤岛（`tcb/gift-mk-*` 的 12 个独立领域微核与 `gift-verdict-mux` 仅单向依赖 `gift-tcb-core`，且仅由独立二进制 `gift-verifier` 链接）；核心工作区之外的 L0 受审计 `unsafe` 隔离原语（`gift-secret-mem`、`gift-ffi-bridge`）仅可由运行时 L1/L4 适配器单向调用，严禁反向依赖编译器或 Wall 2：

| 编号 | Crate 名称 | 层级 | 核心职责 | 允许内部依赖 | 严禁依赖（CI 硬拦截） |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 01 | `gift-tcb-core` | Layer 0 | Tier 0 独立验真核（`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖、`GFC3-v1 Raw`、3 原语、内联 SHA-256） | **无（出度 = 0）** | **其余 10 个 `gift-*` Crate 及全部外部 Crate** |
| 02 | `gift-ir` | Layer 0 | 16B `UpqNode` / `GPQ-SSA`、`GFTSPAN1`/`GFTDEC01`/`GFI2-GUA`/`GFI2-PRIV`/`GFC3-v1 Raw` 线结构、静态因果四元组与诊断模型 | **无（出度 = 0）** | `gift-tcb-core` 及 Layer 1–4 |
| 03 | `gift-syntax` | Layer 1 | 21 词 SWAR 词法、ASI Mealy、LL(1)+Pratt、`UpqSink`/`RowanSink`、`fmt`/`doc`/`lint` | `gift-ir` | `gift-tcb-core`、`gift-typeck`、Layer 2–4 |
| 04 | `gift-typeck` | Layer 1 | $\mathbf{JPI}_5$ 主推断、7 子图、`GFI2-GUA`/`GFI2-PRIV` 接口切分、相干性、5 轴负能力格与 6 门禁 | `gift-ir`, `gift-syntax` | `gift-tcb-core`、Layer 2–4 |
| 05 | `gift-mem` | Layer 2 | MVS-2A、三态 `rc_word`、Place Trie × 64-Loan NLL、Perceus-2、Octagon Fork-Join | `gift-ir` | `gift-tcb-core`、Layer 1、`gift-effect`/`gift-verify`、Layer 3–4 |
| 06 | `gift-effect` | Layer 2 | 持久续体 CPS、`CausalFrame-M64`、`GFCBOR1`/`GFTREC01`/`GSP2`、`BufLease`、`EpochLens` 兼容性 | `gift-ir` | `gift-tcb-core`、Layer 1、`gift-mem`/`gift-verify`、Layer 3–4 |
| 07 | `gift-verify` | Layer 2 | Wall 1 Tier 1 求解器、Z3/cvc5+`carcara` 池、MARCO MUS 与 `GFC3-v1 Raw` 导出 | `gift-ir` | `gift-tcb-core`、Layer 1、`gift-mem`/`gift-effect`、Layer 3–4 |
| 08 | `gift-codegen` | Layer 3 | 0-`rustc` 6 后端 Direct-IR、`cranelift-object`、`gimli`、`GpqCovPass`、链接驱动（调用目标端 `sysroot/gift-libm`） | `gift-ir`, `gift-mem`, `gift-effect` | `gift-tcb-core`、`gift-syntax`/`typeck`/`verify`/`runtime`/`lsp`/`ops-core` |
| 09 | `gift-runtime` | Layer 3 | 6 层无环运行时栈（L1 资源核 + L2 统一 13-bit 能力与 OS 沙箱 + L3 `std.*` 服务桥 + L4 `UpqVm`/`NativeHostRuntime` + L5 DST/Jepsen/差分预言机） | `gift-ir` | `gift-tcb-core`、Layer 1–2、`gift-codegen`/`lsp`/`ops-core` |
| 10 | `gift-lsp` | Layer 3 | Salsa 2022 增量库、`fst` + 64B `IdentBloom`、LSP 3.17 重构、8 工具 MCP 2.0 桥与不动点 `giftc fix` | `gift-ir`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify` | `gift-tcb-core`、`gift-codegen`/`runtime`/`ops-core` |
| 11 | `gift-ops-core` | Layer 4 | 6 模块正交运维核：`mvs_pkg`（MVS/`MajorCompat`/`GFCAS2-Pkg`）、`ddc_audit`（6 路 DDC）、`pitr_gdpr`（GDPR PITR 粉碎）、`sbom_supply_chain`（SPDX 2.3/CycloneDX）、`health_probes`（无非法状态 FSM）、`flight_recorder`（统一 `GFTREC01` `0x0001..0x000C`） | `gift-ir`, `gift-syntax`, `gift-typeck` | `gift-tcb-core`、Layer 2–3（`gift-mem`/`effect`/`verify`/`codegen`/`runtime`/`lsp`） |

- **机械门禁与物理目录边界**：上述 11 个核心 crate 对应 `crates/` 中的核心工作区拓扑。当前依赖边以 [Cargo 清单](../../../../Cargo.toml) 及各成员清单为准。[工作区 DAG 门禁脚本](../../../../scripts/check_star11_dag.py) 读取 `cargo metadata --no-deps` 的结果，验证无环、核心零出度、层间隔离与 Wall 2 零第三方依赖。上表保留规范依赖边界。

### 2.2 3-Binary 独立发布切分（严格互斥职责）

1. **`giftc`**（`bin/giftc`，Wall 1）：独占开发、检查、构建、本地运行、测试、格式化、不动点修复、文档、因果四元组导出、跨语言绑定、LSP 3.17、MCP 2.0、编译器子系统 `doctor` 与本地 `pkg`（委托 `gift-ops-core::mvs_pkg`）；统一遵循 3 路退出码（`0`/`1`/`2`）与 `--format <human|json|sarif|llm-compact>`。当前核验入口与执行范围见 [信任边界](../TRUST_BOUNDARY.md)。
2. **`gift-verifier`**（`bin/gift-verifier`，Wall 2）：独立离线/CI 4-Gate 终审器，`#![forbid(unsafe_code)]`、字面 0 外部第三方依赖、零任意 SLOC 上限，静态链接 `gift-tcb-core` + `tcb/gift-mk-*`（12 微核）+ `gift-verdict-mux`（传递 `&[MkEntry; 12]` 与 `S3 &[ExtCheckerFn]`），按 16-bit Profile 掩码运行期派发，并向外部真实产物开放全部 4 层门禁入口（`verify-gfc3`、`verify-gate2`、`verify-gate3`、`verify-gate4`、`gates`、`self-test`）。
3. **`gift-ops`**（`bin/gift-ops`，Wall 1 运维控制面）：独占密封 Sysroot、6 路跨架构 DDC、SPDX 2.3/CycloneDX SBOM、发布签收、GDPR PITR 粉碎审计、混沌/标定、Kubernetes 探针与指标（`probe` 独占 `/startupz`/`/livez`/`/readyz`/`/metrics`）、OTLP 遥测导出（`telemetry` 仅 OTLP 推送）、生产 `GFTREC01` 回放（`replay`）与运维控制面自检（`doctor`，使用 `ops_hardening_posture` 与 Wall 2 TCB 严格区分）；链接 `gift-ops-core` 与 `gift-ir`/`gift-syntax`/`gift-typeck`（共享单一前端消除解析器差异）。

## 3. 1K / 100K / 1M LOC 性能与内存预算模型（0-`rustc` 路径）

| 工作负载模式 | 1K LOC | 100K LOC | 1M LOC 基线 | 性质与 CI 策略 |
| :--- | :--- | :--- | :--- | :--- |
| **Dev 冷启构建**（`giftc build`） | `~18–35 ms` / `~38 MiB` | `~0.42–0.55 s` / `~210 MiB` | **`~3.8–4.8 s` / `~1.20 GiB` RSS** | 工程预算（P2-1 实测标定） |
| **LSP 热编辑**（单函数体 P50） | `~0.8–1.2 ms` / `~42 MiB` | `~2.0–2.5 ms` / `~95 MiB` | **`~3–5 ms` / `~200–250 MiB` RSS** | 工程预算（P99 目标 `<= 15 ms`） |
| **`--strict` 全量严格构建** | `~120–200 ms` / `~65 MiB` | `~4.0–5.2 s` / `~520 MiB` | **`~38–48 s` / `~2.85 GiB` RSS** | 工程预算（P2-3 实测标定） |
| **4-Gate TCB 独立验证**（`gift-verifier`） | `< 5 ms` / `< 8 MiB` | `< 110 ms` / `< 32 MiB` | **`< 1.0 s`（参考机 CI SLO） / `< 128 MiB` RSS** | **语义 Fail-Closed 仅依 `16 * bytes` 步数与内存配额（禁墙钟裁决）；`< 1.0 s` 仅作参考硬件 CI 性能回归门禁** |

> **诚实性声明**：4-Gate TCB `< 1.0 s` 属于参考硬件 CI 性能回归 SLO（非语义墙钟截止）；100K/1M LOC 指标为解析工程预算，须经第 6 节 P2 实测标定回填后方可宣称为实测基准。

## 4. 两阶段商用免费落地路线

1. **阶段一（v0.1–v0.5，`< 3,000 LOC` 胶水硬预算）**：
   - `cranelift-object`（`<= 1,400 LOC`）+ `compiler-builtins` 与自 v0.1 统一的 [`CORE-MATH`](https://gitlab.inria.fr/core-math/core-math)（`<= 450 LOC`）+ `lld`/宿主链接器（`<= 550 LOC`）+ `gimli` `.debug_line`（`<= 550 LOC`）；总计 `< 3,000 LOC`（硬上限 `2,950 LOC`）。
2. **阶段二（v1.0）**：
   - 全密封 Hermetic `lld` + `musl` / `libSystem.tbd` / Win32 `.def` 零宿主 SDK Sysroot，配合确定性 SPDX 2.3（含 `SOURCE_DATE_EPOCH` `created` 与完整许可字段）及 CycloneDX 1.5 SBOM 签发与 GDPR PITR 粉碎验证；
   - `gift-tcb-core` 经 Charon/Aeneas 机械提取为无 `sorry` Lean 4 模型完成 `L2.5` 认证并推进 `L3` 翻译验证；
   - **6 路交叉验证 DDC CI 门禁**：同时覆盖（a）6 条独立代码生成/执行通道（`DirectX86_64`、`DirectAArch64`、`DirectRiscv64`、`CraneliftX86_64`、`WasmDet`、`ReferenceVm`）语义等价核验，与（b）2 条异构引导路径（`Path A` 锁死版本 `rustc`+LLVM+`lld` vs `Path B` `rustc_codegen_cranelift` / GNU Guix 异构自举链，哈希钉死于 `bootstrap.lock`）× 3 个异构构建宿主（`x86_64-linux-musl` / `aarch64-linux-musl` / `darwin`）交叉编译同一目标三元组（覆盖 `gift-verifier`/`giftc`/`gift-ops`/`sysroot/gift-libm`），强制 `SOURCE_DATE_EPOCH=0`、`LC_ALL=C`、`TZ=UTC`、`--remap-path-prefix=/gift-src` 及平台剥离参数（ELF `--build-id=none` / Mach-O `-no_uuid` / PE `/Brepro`），要求 6 份产物 SHA-256 逐 bit 全等（差异即报 `E-DDC-HASH-MISMATCH`）。

## 5. 可机械验收的 64 向量红队一致性测试矩阵概要

64 项对抗向量（`RT-01`–`RT-64`，8 域 × 8 向量）位于 `tests/redteam/`，v1.0 发布要求 **`64/64 PASS`**：
- **D1（`RT-01..08`）**：11-Crate 核心工作区拓扑环路拦截（`E-STAR11-COUPLING`）、`gift-tcb-core` 零出度与 `unsafe` 拦截、`GFC3-v1 Raw` 篡改/OOM/域标签攻击。 <!-- lint-ignore: PROF-JARGON -->
- **D2（`RT-09..16`）**：21 词 LL(1) 边界、深度嵌套抗栈溢出、`GFTSPAN1`/`GFTDEC01` 越界、`giftc fmt` 三重门禁与可观测投影校验。
- **D3（`RT-17..24`）**：3-Zone 越权、证据洗白、5 轴负能力格与 6 门禁（含 `.expose_scoped` `!CPS`、`pc_secret`）、`GFI2-GUA` 槽不兼容。
- **D4（`RT-25..32`）**：静态栈界、`never: CowClone`、`PureFrozen`/`FrozenView` 碰撞、`ZstLinear` 晚期擦除、Place Trie 部分移动与 `perceus_free_shell`。
- **D5（`RT-33..40`）**：`BufLease` 早取消 `OrphanDmaTable`、Octagon 不相交、Zone A 禁裸原子、`IdempotencyKey` 禁 `code_epoch`、`SIGTERM` 双环保护。
- **D6（`RT-41..48`）**：`AntiTautologyWitness` 防空真、`rlimit` 禁墙钟超时、`GFC3-v1 Raw` 缓存防重放、并发求解顺序确定性。
- **D7（`RT-49..56`）**：`R-01..04` 6 端语义等价（`INT_MIN/-1`、128-bit `k==0`、`CORE-MATH`、`Outcome4` 24B、`ChaCha12`）、剥离前后 `.text` 全等、`<3,000 LOC` 胶水门禁。
- **D8（`RT-57..64`）**：6 路跨架构 DDC 1-bit 差异拦截、`GFCAS2-Pkg` 投毒与零执行 `EffectManifest`、4-Gate `<1.0 s`、Lean 4 零 `sorry`、SPDX 商用白名单门禁。

## 6. 4 项 P2 实测标定清单

| 标定项 | 实测目标与方法 | 触发修正动作 |
| :--- | :--- | :--- |
| **P2-1 · 100K+ LOC 缓存拐点** | 在 100K / 500K / 1M LOC 合成与真实语料上实测 `UpqSpine` L1d 命中率、`RevDepCSR` 内存与 Dev 冷启 RSS | 若 1M LOC RSS 偏离 `1.20 GiB` 超 `+15%`，调整 `PackedSlab` 分片粒度 |
| **P2-2 · 静态分析误报率** | 统计 Zone A `never: CowClone`、打包 Octagon ($W_{\max}=16$) 与 64-Loan NLL 在真实算法语料上的误报率 | 误报率 `> 5%` 时补充局部改写建议或调优打包启发式 |
| **P2-3 · 求解器 P99 尾延迟** | 在 100K+ LOC `--strict` 下统计 Tier 1 `Op-Count` 升级率与 Tier 2 `carcara` P99 耗时 | P99 超预算时拆分大 VC 或收紧 `Op-Count` 分层阈值 |
| **P2-4 · 真实 MDL 摩擦** | 在端到端系统项目（存储/协议/金融账本）上实测开发者在 21 词、零 `@`、零 `usize` 下的编写摩擦与首遍通过率 | 仅允许以 Tier 1 标准库 API 或诊断修复建议优化，严禁突破 21 词预算 |

## 7. 外科手术式代码落地序列（S1–S6 / Commit 1–5）

结合 `appendices/C_REPO_REALITY_DELTA_94D27B90.md` 锚定的现役代码仓 8 项 P0 实盘差距，按严格最小变更面分 6 个外科阶段（对应 5 个原子可验证 Commit 簇）推进（阶段一 `<3,000 LOC` 仅统计 Core 后端/链接胶水，阶段二 Hermetic Sysroot 配置归属 `gift-ops-core`）：
- **S1（Commit 1 · 骨架、TCB 孤岛与测试分离）**：确立 11-Crate 无环核心工作区 DAG 与 CI 门禁；剥离 `gift-tcb-core` 全部外部依赖并清空 Wall 2 `src/` 内联测试，内联 FIPS 180-4 SHA-256 并强制执行 Wall-2 硬安全不变量；通过 `RT-01..08`。
- **S2（Commit 2 · 21 词前端与类型确定性）**：冻结 21 词（`within` 升格全局）+ `UpqSink`/`RowanSink`；废除 `usize`/`isize`，统一 `ArithFault 0x0010..0x0015`、5 轴负能力格与三层 `GFI2-GUA`/`GFI2-PRIV`/`GFI2-SRC`；通过 `RT-09..24`。
- **S3（Commit 3 · MVS-2A、线性展开与 Wall 1/2 闭环）**：落地 16B `UpqNode`、三态 `rc_word`/`FrozenView`、Place Trie × 64-Loan NLL、`BufLease` + `OrphanDmaTable`、Wall 1 确定性 `Op-Count` 与 `GFC3-v1 Raw` 端到端闭环；通过 `RT-25..48`。
- **S4（Commit 4 · 0-`rustc` 后端与 6 层运行时闭环）**：切断 `rustc` 主路径（`Rust-0` 降级 `--rust-ffi`），落地 `cranelift-object` + `CORE-MATH` + `gimli` + `R-01..04` + 剥离前后 `.text` 全等门禁（`<3,000 LOC` 胶水）及 6 层无环运行时栈；通过 `RT-49..56`。
- **S5（Commit 5 · 1M LOC LSP/MCP、包安全与 6 路 DDC）**：落地 Salsa 2022 + `fst` + 64B `IdentBloom` + 8 工具 MCP 2.0、`GFCAS2-Pkg` 零执行 `EffectManifest`、Hermetic Sysroot、`gift-tcb-core` Aeneas/Lean 4 `L2.5` 提取、GDPR PITR 与 6 路 DDC；通过 `RT-57..64`。
- **S6（P2 实测标定与 v1.0 冻结发布）**：完成 P2-1..P2-4 真实语料标定回填，签发 `Gift Core v1.0` 正式版本与 3-Binary 校验清单。

> **自举坩埚与现实缺口锚点**：原仓 9 份自举源码 `compiler/zone_*/*.gift`、`self_host_crucible_manifest.json` 及 `GAP-P0-1`（`subprocess.rs`）/`GAP-P0-2`（`det_collections.rs`）精确哈希锚点见 `machine/repo_fused/repo_extra_anchors.json` 与 `appendices/C_REPO_REALITY_DELTA_94D27B90.md`。
