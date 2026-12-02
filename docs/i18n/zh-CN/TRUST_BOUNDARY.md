> **语言**: [English](../../../TRUST_BOUNDARY.md) | **简体中文**

# Gift 信任边界与安全审计手册

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`TRUST_BOUNDARY.md`](../../../TRUST_BOUNDARY.md)。如存在表述差异，以规范性英文原件为准。

Gift 将**不可信的编译器与运行时便利层（Wall 1）**与**独立的密码学及语义验证层（Wall-2 独立可信计算基（TCB））**彻底分离。Wall 1（`12` 个工作区 crate；外部传递包锁定于 [Cargo.lock](../../../Cargo.lock)）可在 feature gate 后使用经过审计的第三方依赖。Wall 2（`15` 个工作区 crate）必须（MUST）与 Wall 1 气隙隔离、零外部依赖（`0` 个外部 crate）、库 crate 全量 `#![no_std]`、全量 `#![forbid(unsafe_code)]`、无 panic，且 `src/` 中不含内联 `#[cfg(test)]` 块（[Clean Spec §6](../../../spec/06_VERIFICATION_AND_WALL2_TCB.md)）。完整的六层运行时纵深防御栈、STRIDE 威胁矩阵与后量子密码学态势参见[安全与威胁模型参考](../../reference/SECURITY_AND_THREAT_MODEL.md)及 [RFC-005：MECE 概念边界宪法](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)。

## 1. Wall 1 vs. Wall 2 独立可信计算基（TCB）边界

两道机械 CI 闸门在每次变更时强制执行双墙拓扑（实测精确 SLOC 与依赖闭包见 [SYSTEM_SNAPSHOT.md](../../generated/SYSTEM_SNAPSHOT.md#workspace-topology)）：

- **`just dag`**：检查 `cargo metadata --no-deps`，强制零工作区循环依赖、零从 Wall 1（含 `giftc` 与 `gift-ops`）指向 Wall 2 的依赖路径、`gift-tcb-core` 出度为零（`E-TCB-OUT-DEGREE`）、**Wall 2 零第三方 crate 依赖**、每个 Wall 2 crate 声明 `#![forbid(unsafe_code)]`，以及每个 Wall 2 库 crate 声明 `#![no_std]`。
- **`just sloc`（`scripts/check_tcb_sloc.py`）**：强制硬性安全不变量（`0` 外部依赖、库 crate `#![no_std]`、`#![forbid(unsafe_code)]`、`src/` 中 `0` 内联测试），并在 [SYSTEM_SNAPSHOT.md](../../generated/SYSTEM_SNAPSHOT.md) 中记录全部 `15` 个 Wall 2 crate 的实时非空非注释 Rust 行数，不设武断行数上限：

| Wall 2 组件 | Crate 路径 | 最小验证范围 | 硬性安全与可靠性属性 |
| :--- | :--- | :--- | :--- |
| TCB 根与 `GFC3-v1` 核心 | [`crates/gift-tcb-core`](../../../crates/gift-tcb-core/) | `GFC3-v1` 证明检查器、`I256`、`Sha256` | `#![no_std]`、`#![forbid(unsafe_code)]`、出度 `0` |
| 四门故障关闭裁决多路复用器 | [`tcb/gift-verdict-mux`](../../../tcb/gift-verdict-mux/) | 四门位掩码与回执聚合 | `#![no_std]`、`#![forbid(unsafe_code)]`、统一 `artifact_sha256` |
| 独立验证器 CLI | [`bin/gift-verifier`](../../../bin/gift-verifier/) | 离线 CLI 运行器与篡改闸门 | 仅限 `std` CLI、`#![forbid(unsafe_code)]` |
| 12 个领域微内核 | `tcb/gift-mk-*` | 互不相交的 `mk_mask` 位 `1..=12` | `#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖 |

### 四门验证流水线、位掩码与 `GFC3-v1` 证书绑定

`gift-verifier`（[bin/gift-verifier/src/main.rs](../../../bin/gift-verifier/src/main.rs)）通过 `gift-verdict-mux` 聚合四个互不相交的验证门：

- **Gate 1（`gift-tcb-core`）**：以故障关闭方式解析 `GFC3-v1 Raw` 证书，拒绝信任空洞操作码（`GfcRule::TrustHole`），验证双见证 `OP_ANTI_TAUT`（`w_sat` + `w_viol`，`E-GFC3-MISSING-ANTI-TAUT`）与独热 `OP_RES_CONS`，强制有界步数配额 `16 * (48 + payload_len)`，并核验 SHA-256 产物承诺。
- **Gate 2（`src-za`、`memir`）**：验证 Zone A（硬实时/零分配核区）全终止性、线性/MVS-2a 可变值语义内存模型所有权不变量，以及 16 KiB Zone A 静态栈上限（`E-MEM-STACK-BOUND`）。
- **Gate 3（`mach-{x86,a64,rv64,wasm}`、`mpk-x86`、`crypto-ct`、`gpu-spirv`）**：验证生成的机器码、Wasm 内存边界、MPK 跳板、`.text.gift_ct` 常量时间无干扰性以及 SPIR-V 计算安全性。
- **Gate 4（`epoch-lens`、`mmio-svd`、`rtic-srp`）**：验证热升级模式透镜、SVD 寄存器边界以及嵌入式 RTIC/SRP 优先级天花板。
- **位掩码与回执封装**：13 个有效 TCB 位（1 个核心 + 12 个微内核）绑定 `mk_mask = 0x1fff`，且保留位 `0xE000` 必须为零；扩展槽绑定 `ext_mask` 的 `0..3` 位，且 `0xFFF0` 必须为零（`E-MUX-EXT-MASK`）。`VerdictMux::finalize` 要求互异的 `GateId`、封装回执（`SealedGateReport`，防止 `E-TCB-SELF-CERT`）以及四个门完全一致的 `artifact_sha256`，方才发出 `OverallVerdict::Accepted`。

## 2. 双重污点格、`S1–S4` 证据棘轮与 Zone C 子域边界

### 2.1 双重污点格（`CryptoSecret`、`PrivacyPhi`、`Untrusted`、`Clean`）

Gift 将密码学机密、受监管隐私与入口完整性分离为正交的信息流控制（IFC）类别（[安全与威胁模型 §3](../../reference/SECURITY_AND_THREAT_MODEL.md)）：

| 安全类别 | 载体与机制 | 核心边界强制规则 |
| :--- | :--- | :--- |
| **`CryptoSecret`** | `Secret<T>`（`std.secret`）、`.text.gift_ct`、`SecretArena` | 拒绝依赖机密的分支/索引/除法（`gift-mk-crypto-ct`），阻断持久化与日志输出（`E-SEC-EXPOSE-CPS`、`E-SEC-PC-PERSIST`、`E-OBS-SECRET-LEAK`），禁止经由 `GFABI1` 导出（`E-ABI-SECRET-EXPORT`），并强制 `ACTIVE_CT_LEASES == 0` 静默与防死存储消除（anti-DSE）清零。 |
| **`PrivacyPhi`** | `Phi<T, Purpose>`（`private(_)` 载荷、省略原始 `Codec`、脱敏 `Debug`） | 允许常规临床/企业分支判断与加密持久化，同时阻断原始字段访问（`E-VIS-PRIVATE-FIELD`）与未脱敏的线协议/日志外泄（`E-CAP-NO-CODEC`），除非经由显式 `ConsentPort`/`AuditPort` 组合子介导。 |
| **`Untrusted`** | `Untrusted<T>`（Zone C 入口包装器） | 将所有外部载荷与 Zone A 隔离（`E-ZONE-BOUNDARY`），直至经由有界单遍识别器（`MAX_DEPTH = 64`、`MAX_ALLOC_BYTES = 16 MiB`）校验通过。 |
| **`Clean`** | 经校验的 Zone A/B 领域值（`Decimal<S>`、SI `unit`、有界类型） | 具备参与 Zone A 不变量检查（`always`/`keep`/`never`）与 `GFC3-v1` 证明导出的资格。 |

### 2.2 `S1–S4` 跨区接缝与单调证据棘轮

执行域遵循单向调用法则 `ZoneA <: ZoneB <: ZoneC`（`PolyZone` 在单态化阶段擦除；残留 `PolyZone` 以 `E-ZONE-BOUNDARY` 故障关闭）。证据遵循严格格 **`Trust ⊑ Dst ⊑ Proven`**，具备单调复合法则 `ev(A ∘ B) = min(ev(A), ev(B))` —— 在无独立 Wall-2 回执的情况下将 `Trust` 或 `Dst` 提升为 `Proven` 将被拒绝（`E-VER-LAUNDER`、`E-VER-EVIDENCE-LAUNDERING`、`E-TCB-SELF-CERT`）：

| 接缝 | 方向 | 强制机械契约与棘轮规则 |
| :--- | :--- | :--- |
| **`S1` 入口接缝** | `ZoneC -> ZoneB` | 将全部外部返回值包装为 `Untrusted<T>`，强制有界解码，并通过 Panic 防火墙将任何外部展开/panic 转换为 `Outcome4::HALT`。 |
| **`S2` 校验接缝** | `ZoneB -> ZoneA` | 仅通过全函数校验剥离 `Untrusted<T>`，向 Zone A 内核传递纯有界值，并强制证据棘轮（`ev = min`），杜绝证明洗白。 |
| **`S3` 效应派发接缝** | `ZoneB -> ZoneC-Safe` | 仅通过类型化 `port` 接口派发，受正交 `OsRuntime` 能力位（`CapabilityPolicy`）、`within` 预算与单调围栏令牌把关。 |
| **`S4` 外部隔离接缝** | `ZoneC-Safe -> ZoneC-UnsafeFFI` | 遵循 `ZERO-PAD-INVARIANT` 跨越 `GFABI1`/`GFPORT1`，禁止 `ZstLinear`/`ZstErased`（`E-ABI-LINEAR-ZST-FORBIDDEN`）与 `Secret<T>` 导出（`E-ABI-SECRET-EXPORT`），并限制 `PtrInt` 作用域（`E-ZONE-PTRINT-FORBIDDEN`）。 |

### 2.3 `ZoneC-Safe` vs. `ZoneC-UnsafeFFI` 信任边界

Zone C 物理划分为两个互不相交的子域，禁止权限提升：

- **`ZoneC-Safe`（`host_runtime`）**：强制 `#![forbid(unsafe_code)]`；承载安全的 Rust 适配器、能力受控的操作系统/网络/存储 `port` 桥接，以及结构化协议解析器（`std.http`、`std.sql`、`std.events`）。
- **`ZoneC-UnsafeFFI`（`host_ffi_quarantine` 与 L0 适配器）**：隔离 `extern "C"`、汇编、`PtrInt`、操作系统内存保护系统调用（`gift-secret-mem`）以及原始 C-ABI 入口（`gift-ffi-bridge`）。强制 `#![deny(unsafe_op_in_unsafe_fn)]`、逐块 `// SAFETY:` 证明、带粘滞 `poisoned` 锁存器的 `catch_unwind`，以及沙箱隔离（`Wasm-Det`/`RLBox` 或硬件 `MPK+Seccomp`/`CHERI`）。

## 3. 诚实保证矩阵：当前已验证 vs 已测试 vs 仍开放（T0–T3）

Gift 强制执行严格的五层保证格 —— **`T0`**（线协议/常量一致性）`<` **`L1`**（抽象 Lean 4 模型，三公理上限：`propext`、`Classical.choice`、`Quot.sound`）`<` **`L2`**（实时 SMT 求解组合与独立 Wall-2 证书检查）`<` **`L2.5`**（Charon/Aeneas Rust 到 Lean TCB 提取）`<` **`L3`**（认证后端精化与实时 `lake build` CI） —— 确保抽象模型绝不与二进制精化相混淆（参见[验证与证明矩阵](../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)、[THEOREM_INDEX.md](../../../proofs/THEOREM_INDEX.md) 与 [OPEN_GAPS.md](OPEN_GAPS.md)）：

| 层级 | 状态 | 范围与具体机械证据 |
| :---: | :---: | :--- |
| **Tier T0** | **LIVE / PASS** | **线协议与常量一致性（`scripts/verify_l25_tcb_equivalence.py`）**：Rust Wall-2 TCB crate 与 Lean 4 之间跨线协议常量、操作码、位掩码与域分离标签的自动化位精确一致性检查。<br>**三级全信息分形 MECE 与 TCB 隔离**：[`scripts/check_semantic_mece.py`](../../../scripts/check_semantic_mece.py) 验证 `S1`–`S6` 最小正交商集与 101/101 `OpCode` 完备覆盖；`just dag` 与 `just sloc` 强制零 Wall 1 -> Wall 2 依赖边、`0` 外部 Wall 2 依赖、`#![no_std]`/`#![forbid(unsafe_code)]` 以及 Wall 2 `src/` 中 `0` 内联测试。 |
| **Tier L1** | **静态基线 / 外部 CI** | **抽象 Lean 4 证明套件**：`96` 个 `.lean` 文件，包含 `1,775` 条公共定理，`0 sorry` 且 `0` 自定义公理（[AxiomCheck.lean](../../../proofs/lean4/Audit/AxiomCheck.lean)、[THEOREM_INDEX.md](../../../proofs/THEOREM_INDEX.md)）。实时 `lake build` 在外部 GitHub Actions CI（[`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml)）中执行；离线本地检查将 `L1` 视为静态基线。 |
| **Tier L2** | **LIVE / PASS** | **实时 SMT 求解组合与 Wall-2 `GFC3-v1` 检查**：实时 `z3 4.8.12 + cvc5 1.0.3` `SolverPortfolio` 搭配独立 `gift-verifier --verify-gfc3`，强制执行双见证 `OP_ANTI_TAUT`、独热 `OP_RES_CONS`、`GfcRule::TrustHole` 拒绝与 SHA-256 产物绑定，覆盖 `7` 个 `v1_showcase` 应用、`10` 个 `examples/product_showcase/` 应用（`136` 条已证明义务）、`58/58` `std/` 模块、`10/10` 纯意图 `compiler/` 自举（四目标一致性 `108`）、6 子模块 Rust-0 发射器（[`crates/gift-codegen/src/rust0/`](../../../crates/gift-codegen/src/rust0/)）以及实时 333 KB Wasm32 Playground（`playground/gift_wasm_client_bg.wasm`）。<br>**四门微内核套件与差分预言机**：`gift-verifier --gates` / `--self-test`（`mk_mask = 0x1fff`）、`giftc build --verify-diff` 以及 64 向量红队套件（`just spec-check`）。 |
| **Tier L2.5** | **开放（`GAP-V3-01`）** | **Charon/Aeneas Rust 到 Lean TCB 提取**：将可执行 Rust Wall-2 TCB crate 与 Lean 语义机械连通的提取工作目前处于**开放**状态，当前不做宣称。 |
| **Tier L3** | **开放（`GAP-V3-01`）** | **认证后端与实时 `lake build` CI**：端到端认证编译器后端双模拟、实时 `lake build` CI 强制执行、原生 macOS/Windows CI 运行器（`GAP-V1-01`）与真实持久化 `gift-ops` 后端（`GAP-V3-04`）均处于**开放**状态，追踪于 [OPEN_GAPS.md](OPEN_GAPS.md)。 |

### 明确的范围外非目标

与[安全与威胁模型 §7](../../reference/SECURITY_AND_THREAT_MODEL.md)一致，Gift 中的软件验证**不**防御物理功耗/电磁侧信道（SPA/DPA）、微架构瞬态执行攻击（Spectre/Meltdown/MDS）、Rowhammer/DRAM 位翻转、已被攻陷的宿主操作系统内核/虚拟机监视器/芯片信任根，或未沙箱化的 Zone C 外部 C/C++ 库内部未经检查的内存破坏。如发现疑似漏洞，请依据 [SECURITY.md](../../../SECURITY.md) 私下报告。
