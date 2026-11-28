# 信任边界与安全审计复核手册（`<10` 分钟计时指南）

> **适用基线**：Gift `v0.1.0`（**10-Pillar World-Optimal Standard** · `29/29` SSOT 机械化门禁 · `11/11` 零 Panic Crate · `WS-39` `0/0` 棘轮 · `100%` 特性门控 · **Check 29** 27 项最新稳定依赖 100% 工作区继承）  
> **目标读者**：独立安全审计师、形式化方法评审员、供应链安全工程师  
> **复核模式**：全部命令均为只读静态核验与离线校验脚本，可在不触发全量编译与网络访问的前提下完成核心信任边界复核。权威架构边界与实时指标另见 [`ARCHITECTURE.md`](ARCHITECTURE.md)、[`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json) 与 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)。

---

## 0. 信任边界总览（Wall 1 vs. Wall 2 最小 TCB）

Gift 采用双墙隔离架构，将复杂且易错的编译/求解前端与极小、可独立审计的可信计算基（TCB）物理切分：

| 层级 | 信任角色 | 包含组件 | 信任假设与隔离边界 |
| :--- | :--- | :--- | :--- |
| **Wall 1（非可信生产侧）** | **Untrusted**（任何缺陷不得破坏安全性） | `crates/gift-v1-frontend/`（词法、LL(1) 解析、类型/效应分析、Rust-0 降级，`fuzzers`/`diagrams`/`experimental-passes` `100%` 特性门控）、`crates/gift-cli/`（`giftc` CLI 与 LSP）、`crates/gift-ops/`、代码提升器（Lifter）、外部 SMT 求解器（`z3`/`cvc5`） | 仅负责生成候选 Rust-0 产物与 `GFC1 v2` 证明证书；所有输出均视为非可信输入，不得自行签发信任凭据，也不得通过 `DevHole` 在 `--strict` 模式下伪升证明。 |
| **Wall 2（最小可信验证侧）** | **Trusted TCB**（最小化独立审计面） | 1. **`crates/gift-verifier/`**：独立 Rust 2024 验证器，严格仅依赖 `{syn, sha2}`（纯 SHA-256），零 `unsafe`、零 `blake3`、零 `serde`、零任意 LOC 上限。<br>2. **`proofs/lean4/`**：固定工具链 `leanprover/lean4:v4.36.0`，零外部网络依赖，由 [`Audit/AxiomCheck.lean`](proofs/lean4/Audit/AxiomCheck.lean) 强制公理白名单 `[propext, Classical.choice, Quot.sound]`。 | 独立校验 Rust-0 AST 安全子集、目标派生栈界与 `GFC1 v2` 证书，仅在全部校验通过后签发不可伪造的 `Wall2VerifiedReceipt`；元理论与核心语义不变式由 Lean 4.36.0 内核机械化检验。 |

**诚实边界声明**：Rust 编译器（`rustc`/LLVM）、操作系统内核、硬件 CPU 与外部发布流水线不属于本仓库内生代码所能消除的物理 TCB；仓库通过确定性只读审计、双墙切分与可复现构建原语降低风险，但不宣称消除底层硬件或宿主工具链风险。

---

## Step 1（0–2 min）：全仓 `unsafe`、`11/11` 零 Panic 门禁与 `wasm32` 例外复核

### 审计目标

核实活跃工作区全部 11 个 crate 的 `unsafe_code` 与无 panic/无越界静态 lint 策略：
- **10 / 11 个 crate** 在入口（`src/lib.rs` 及存在的 `src/main.rs`）无条件声明 `#![forbid(unsafe_code)]`：`gift-cli`、`gift-codec`、`gift-kernel-checker`、`gift-numerics`、`gift-ops`、`gift-runtime-ledger`、`gift-security`、`gift-v1-frontend`、`gift-verifier`、`gift-vm`。
- **唯一条件例外（1 / 11）**：`crates/gift-client-wasm/`。
  - [`crates/gift-client-wasm/src/lib.rs`](crates/gift-client-wasm/src/lib.rs) 在所有非 `wasm32` 目标上强制 `#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]`，在 `wasm32` 目标上默认 `#![cfg_attr(target_arch = "wasm32", deny(unsafe_code))]`。
  - 仅 [`crates/gift-client-wasm/src/wasm_abi.rs`](crates/gift-client-wasm/src/wasm_abi.rs) 在单线程 `wasm32`（`all(target_arch = "wasm32", not(target_feature = "atomics"))`）的线性内存 `extern "C"` ABI 边界上使用窄范围条目级 `#[allow(unsafe_code)]`，且每个线性 I/O 缓冲区（`IO_BUF_LEN = 2048`）均由原子状态机 `LinearChannelGate`（`Empty -> Writing -> Ready -> Consuming -> Consumed`）保护。在所有非 `wasm32` 目标及启用 `atomics` 的 `wasm32` 构建中，该路径被完全编译剔除，由零 `unsafe` 的 `SafeAbiSession` 替代。
- **`11/11` 全工作区非测试零 Panic 门禁**：全部 11 个活跃工作区 Crate（`gift-cli`、`gift-client-wasm`、`gift-codec`、`gift-kernel-checker`、`gift-numerics`、`gift-ops`、`gift-runtime-ledger`、`gift-security`、`gift-v1-frontend`、`gift-verifier`、`gift-vm`）均在非测试构建中强制 `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]`（其中 10/11 Crate 同步叠加 `clippy::indexing_slicing` 拒绝），配合根 [`Cargo.toml`](Cargo.toml) 的 `[workspace.lints.clippy]` 基线（`undocumented_unsafe_blocks`、`todo`、`unimplemented`、`dbg_macro`、`mem_forget` 全量 `deny`），由 [`scripts/check_ssot.py`](scripts/check_ssot.py) Check 25 持续审计。

### 只读复核命令

```bash
# 1. 核验全部 11 个 crate 入口的 unsafe_code 策略
grep -rnE "forbid\(unsafe_code\)|deny\(unsafe_code\)" \
  crates/*/src/lib.rs crates/*/src/main.rs

# 2. 核验全部 11/11 工作区 crate 的非测试零 unwrap/expect/panic 策略与根 workspace.lints
grep -rnE "clippy::(unwrap_used|expect_used|panic|indexing_slicing)" \
  crates/*/src/lib.rs crates/*/src/main.rs
grep -n -A 15 "\[workspace\.lints\.clippy\]" Cargo.toml

# 3. 核验全仓所有 #[allow(unsafe_code)] 出现位置（必须仅限于 gift-client-wasm/src/wasm_abi.rs；
#    rust0_workspace_emitter 中的字符串字面量仅为代码生成拒绝列表）
grep -rn "allow(unsafe_code)" crates/ --include="*.rs"

# 4. 核验 wasm_abi.rs 的目标架构门控注释与条件编译守卫
sed -n '1,25p' crates/gift-client-wasm/src/wasm_abi.rs
grep -n 'target_arch = "wasm32"' crates/gift-client-wasm/src/lib.rs crates/gift-client-wasm/src/wasm_abi.rs
```

### 通过判据

1. 10 个非 Wasm crate 的 `src/lib.rs`（以及 `gift-cli`、`gift-verifier` 的 `src/main.rs`）顶部均存在无条件 `#![forbid(unsafe_code)]`。
2. 全部 **11/11** 工作区 crate 非测试构建均强制 `clippy::unwrap_used`、`clippy::expect_used` 与 `clippy::panic` 拒绝（其中 10/11 同步强制 `clippy::indexing_slicing` 拒绝），根 `Cargo.toml` 存在 `[workspace.lints.clippy]` 拒绝基线。
3. 全仓真实属性 `#[allow(unsafe_code)]` 仅出现在 `crates/gift-client-wasm/src/wasm_abi.rs` 且受 `wasm32` 单线程目标守卫约束，Wall 2 验证器与其他 10 个 crate 保持零 `unsafe`。

---

## Step 2（2–5 min）：Wall 2 独立验证器 TCB（`crates/gift-verifier/`）复核

### 审计目标

核实独立验证器 [`crates/gift-verifier/`](crates/gift-verifier/Cargo.toml) 满足最小 TCB 契约：
1. **严格 2 依赖清单**：`crates/gift-verifier/Cargo.toml` 仅声明 `syn`（关闭默认特性，仅启用 `["full", "parsing", "visit", "clone-impls", "extra-traits"]`）与 `sha2`（纯 SHA-256）；零 `blake3`、零 `serde`、零 `toml`、零 `num-bigint`、零 `tokio`、零 `clap`、零 `unsafe`、零任意 LOC 上限。
2. **完整 22 操作码 $O(|P|)$ 校验核（[`crates/gift-verifier/src/gfc1_cert.rs`](crates/gift-verifier/src/gfc1_cert.rs)）**：
   - 覆盖 `0x01..=0x09`（核心推理规则）、`0x0A..=0x0B`（非线性与区间证书）、`0x10..=0x19`（基元集合公理）与 `0xFF`（`DevHole`）共 22 个规范操作码（`Gfc1Opcode::ALL_22`）。
   - `0x00`（`OPCODE_EMPTY_CLAUSE`）及所有未定义字节值由 `Gfc1Opcode::from_u8` 无条件 fail-closed 拒绝（返回 `CertError::InvalidOpcode`）。
   - `0xFF`（`Gfc1Opcode::DevHole`）在 `--strict` 模式或证书头部置位 `FLAG_STRICT_NO_ASSUMED`（`0x0001`）时无条件硬拒。
   - `verify_gfc1_v2_steps` 单遍 $O(|P|)$ 检验严格单调步号（`0..N-1`）与无环前提引用（`premise_id < step_id`）。
3. **目标派生栈界（[`crates/gift-verifier/src/rust0_ast_verifier.rs`](crates/gift-verifier/src/rust0_ast_verifier.rs)）**：`TargetStackPolicy::effective_max_stack_bytes` 强制校验 `max_step_stack_bytes <= target.thread_stack_bytes / 4`（超界返回 `E-LIMIT-STACK-LAW`；`embedded_core_m0` 默认 64 KiB 线程栈对应 16 KiB 单步栈上限）。
4. **不可伪造校验凭据（[`crates/gift-verifier/src/lib.rs`](crates/gift-verifier/src/lib.rs)）**：`Wall2VerifiedReceipt` 私有字段封装源哈希、证书哈希、`TargetStackPolicy`、`effective_max_stack_bytes` 与 `max_estimated_stack_bytes`，并以纯 SHA-256 计算凭据摘要。

### 只读复核命令

```bash
# 1. 核验依赖清单：严格仅有 {syn, sha2}，零 blake3 / serde / 其他第三方依赖
cat crates/gift-verifier/Cargo.toml

# 2. 核验 gift-verifier 全目录无 unsafe 与禁止依赖引用
grep -rnE "forbid\(unsafe_code\)|unsafe |blake3|serde" crates/gift-verifier/src/

# 3. 核验 GFC1 v2 完整 22 操作码、0x00 fail-closed 与 0xFF --strict 硬拒逻辑
sed -n '18,80p' crates/gift-verifier/src/gfc1_cert.rs
grep -nE "0x00|0xFF|DevHole|FLAG_STRICT_NO_ASSUMED|InvalidOpcode|enforce_strict" \
  crates/gift-verifier/src/gfc1_cert.rs | head -n 30

# 4. 核验 TargetStackPolicy 目标派生栈界（<= target.thread_stack_bytes / 4）
sed -n '72,125p' crates/gift-verifier/src/rust0_ast_verifier.rs

# 5. 核验 Wall2VerifiedReceipt 结构体与签发入口
sed -n '43,105p' crates/gift-verifier/src/lib.rs
```

### 通过判据

1. `crates/gift-verifier/Cargo.toml` 的 `[dependencies]` 段落严格只有 `syn` 与 `sha2` 两项。
2. `gfc1_cert.rs` 中 `Gfc1Opcode::ALL_22` 含全部 22 个操作码，`from_u8` 对 `0x00` 及未知字节一律返回 `Err(CertError::InvalidOpcode(_))`，`strict` 模式下对 `DevHole`（`0xFF`）硬拒。
3. `rust0_ast_verifier.rs` 中 `effective_max_stack_bytes` 按 `self.target_thread_stack_bytes / 4` 计算上界，未硬编码脱离目标参数的任意 LOC 上限。
4. `Wall2VerifiedReceipt` 字段均为模块私有，只能由 `crates/gift-verifier/src/lib.rs` 内的验证入口在通过 AST、栈界与证书校验后构造。

---

## Step 3（5–8 min）：Lean 4.36.0 机械化证明与公理白名单复核

### 审计目标

核实形式化证明层的工具链锁定、零网络依赖、公理白名单与跨语言对齐：
- **固定工具链**：[`proofs/lean4/lean-toolchain`](proofs/lean4/lean-toolchain) 锁定为 `leanprover/lean4:v4.36.0`。
- **零外部网络依赖**：[`proofs/lean4/lakefile.toml`](proofs/lean4/lakefile.toml) 启用 `autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`，默认构建目标 `["Gift", "Audit"]` 与可执行目标 `axiom-check` 无任何活跃 `[[require]]` 外部包拉取。
- **公理白名单**：[`proofs/lean4/Audit/AxiomCheck.lean`](proofs/lean4/Audit/AxiomCheck.lean) 强制全部 69 个叶模块中的每个声明仅传递依赖 `[propext, Classical.choice, Quot.sound]`，禁止自定义 `axiom` 与 `unsafe`，并设置声明数下限与模块数下限防止静默丢弃导入。
- **规模与零占位**：当前索引覆盖 **69 个叶模块**（含 `proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean` — `Target-Language-Derived Quotient & Zero-Conditional-Entropy Syntax Optimality`）/ **`0 sorry` / `0 custom axiom`**（分布在 `Core`、`Frontend`、`Semantics`、`Distributed`、`Security`、`Wall2`、`Integration` 七大无环域，详见 [`proofs/THEOREM_INDEX.md`](proofs/THEOREM_INDEX.md) 与 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md)）。

### 只读复核命令

```bash
# 1. 核验 Lean 工具链版本锁定与 lakefile 零活跃外部网络依赖
cat proofs/lean4/lean-toolchain
grep -nE "^(name|defaultTargets|autoImplicit|relaxedAutoImplicit|warningAsError|\[\[require\]\])" \
  proofs/lean4/lakefile.toml

# 2. 核验 Audit/AxiomCheck.lean 公理白名单与模块/声明下限
sed -n '1,45p' proofs/lean4/Audit/AxiomCheck.lean

# 3. 核验 69 个叶模块 / 0 sorry / 0 custom axiom 索引统计
head -n 22 proofs/THEOREM_INDEX.md

# 4. 运行静态零 sorry / admit / native_decide / unsafe / 自定义 axiom 扫描
#    （若宿主安装了 Lean 4.36.0 与 lake，可追加 --require-lean --strict-version 执行内核构建与 axiom-check）
bash scripts/verify_lean_zero_sorry.sh

# 5. 运行 Lean 4 <-> Rust 一致性校验（22 操作码、TargetStackPolicy 栈律、单一诊断真源）
python3 scripts/check_lean_rust_parity.py
```

### 通过判据

1. `lean-toolchain` 输出 `leanprover/lean4:v4.36.0`，`lakefile.toml` 无任何未注释的 `[[require]]` 段。
2. `Audit/AxiomCheck.lean` 中 `allowedAxioms` 严格等于 ``[``propext, ``Classical.choice, ``Quot.sound]``。
3. `bash scripts/verify_lean_zero_sorry.sh` 输出 `[PASS] Static audit passed: 0 sorry, 0 admit, 0 native_decide, 0 unsafe, 0 custom axiom`（宿主无 `lake` 时诚实跳过内核重编；具备 `v4.36.0` 环境时加 `--require-lean --strict-version` 完成全量内核验证）。
4. `python3 scripts/check_lean_rust_parity.py` 输出 `[PASS]` 并以退出码 `0` 结束。

---

## Step 4（8–10 min）：供应链 SLSA L4 溯源、PQC 密码敏捷性与 `29/29` SSOT 门禁复核

### 审计目标

核实供应链完整性、构建隔离门禁、SLSA L4 溯源原语、后量子密码（PQC）敏捷信封及全仓 **`29/29`** SSOT 机械化棘轮的实现与诚实边界：
1. **域分离 SHA-256 Merkle 与 SLSA L4 溯源原语（[`crates/gift-security/src/merkle_slsa.rs`](crates/gift-security/src/merkle_slsa.rs)）**：
   - 叶节点域分离 `SHA256(0x00 || data)`（`LEAF_DOMAIN_TAG = 0x00`），内部节点域分离 `SHA256(0x01 || left || right)`（`NODE_DOMAIN_TAG = 0x01`），与 Lean 4 模块 `Gift44_MerkleTreeBlake3AndSlsaBinding.lean` 对齐。
   - 提供确定性包含证明校验（`MerkleProof`、`verify_inclusion_proof`）、`SlsaProvenance` 三树绑定（`source_tree`、`recipe_tree`、`artifact_tree`）及基于 `BTreeMap` 的内容寻址存储 `ContentAddressedStore`（`GFCAS2`）。
2. **依赖效应预算沙箱、Zero-RCE 构建策略、DSSE/CycloneDX 与 PQC 敏捷信封（[`crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs`](crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs)）**：
   - 依赖效应白名单闭包静态核验（`DepEffectAllowlist`、`verify_dependency_effect_budget`），拒绝未授权或通配符环境权限（`E-SEC-DEP-EFFECT-EXCEEDED` / `E-SEC-DEP-AMBIENT-AUTHORITY`）。
   - Zone C Zero-RCE 构建隔离策略（`ZoneCBuildPolicy`、`audit_zero_rce_build_policy`），拦截未经 SHA-256 钉扎的 `build.rs` 与越权过程宏。
   - in-toto Statement v1 / SLSA Provenance v1.0（`SlsaProvenanceV1`）、DSSE v1.0 信封（`DsseEnvelope`）与 CycloneDX 1.5 SBOM（`CycloneDxSbom`）的确定性构造。
   - 密码敏捷二进制信封 `CryptoAgileEnvelope`（魔数 `GFTAGL01`），以不可变 `u16` `AlgId` 标识支持混合 PQC 与对称算法切换（`MlKem768X25519`、`MlDsa65Ed25519`、`Aes256GcmHkdfSha384`、`Blake3Keyed`）。
3. **依赖来源硬门禁与 `29/29` SSOT 棘轮（[`deny.toml`](deny.toml)、[`scripts/check_ssot.py`](scripts/check_ssot.py)）**：
   - `cargo-deny` v2 配置禁止已撤回版本（`yanked = "deny"`）、禁止通配符依赖（`wildcards = "deny"`）、禁止未知注册表与任意 Git 依赖（`unknown-registry = "deny"`、`unknown-git = "deny"`、`allow-git = []`），并限制许可证白名单。
   - `scripts/check_ssot.py` 执行全量 **29/29** 项机械化静态门禁：Check 16 将 `WS-39` 历史代号棘轮锁定在 **`0/0`**；Check 25 强制 **`11/11`** 工作区零 Panic Crate、根 `deny.toml` 与 `[workspace.lints.clippy]` 基线；Check 26 强制 [`docs/spec/ref/diagnostics.json`](docs/spec/ref/diagnostics.json) 保持 `216 implemented / 0 pending / 4 deprecated` 零待实现覆盖率；**Check 27** 强制代码布局、落位、无时效命名及 **`100%` 特性门控**（`fuzzers`/`diagrams`/`experimental-passes`）；**Check 28** 强制 `WS-43` 零垃圾测试与全链路一致性门禁；**Check 29** 强制依赖治理与 27 项最新稳定依赖 `100%` 工作区继承（Dependency Governance & 100% Workspace Inheritance across 27 latest stable deps）。

### 诚实边界披露

> **已实现确定性验证原语与静态门禁，未托管外部硬件 HSM/Sigstore 线上签发。**  
> 本仓库在代码层实现了域分离 Merkle 证明、SLSA L4 / DSSE / CycloneDX 规范化结构与校验原语、PQC `AlgId` 敏捷信封格式以及 `deny.toml` 静态门禁；但**不托管**外部硬件安全模块（HSM/KMS）、在线 Sigstore/Cosign 密钥签发服务或 Rekor 透明日志托管节点（归属 [`ROADMAP.md`](ROADMAP.md) To-Be 演进项）。生产发布场景下的私钥托管与在线签发必须由部署方自身的安全发布基础设施接入完成。

### 只读复核命令

```bash
# 1. 核验 merkle_slsa.rs 的 #![forbid(unsafe_code)]、域分离标签与 SLSA/CAS 导出符号
sed -n '1,45p' crates/gift-security/src/merkle_slsa.rs
grep -nE "^pub (const|enum|struct|fn) " crates/gift-security/src/merkle_slsa.rs

# 2. 核验 supply_chain_pqc.rs 的依赖效应沙箱、Zone C 构建策略、SLSA/DSSE 与 PQC AlgId 定义
sed -n '1,55p' crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs
grep -nE "^pub (enum|struct|fn) .*(DepEffect|ZoneCBuild|Slsa|Dsse|CycloneDx|AlgId|CryptoAgile)" \
  crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs

# 3. 核验 deny.toml 的依赖来源、通配符、撤回版本与许可证门禁
cat deny.toml

# 4. 运行 29/29 SSOT 机械化门禁（含 Check 16 WS-39 0/0、Check 25 11/11 零 panic、
#    Check 26 诊断零 pending、Check 27 布局/命名/100% 特性门控、Check 28 WS-43 零垃圾测试与全链路一致性、Check 29 依赖治理与 27 项最新稳定依赖 100% 工作区继承）
python3 scripts/check_ssot.py
```

### 通过判据

1. `merkle_slsa.rs` 顶部声明 `#![forbid(unsafe_code)]`，明确分离 `0x00` 叶节点与 `0x01` 内部节点哈希域，使用 `BTreeMap` 保证确定性序列化。
2. `supply_chain_pqc.rs` 完整定义依赖效应预算校验、Zero-RCE 构建策略、`SlsaProvenanceV1`/`DsseEnvelope`/`CycloneDxSbom` 与 `AlgId`/`CryptoAgileEnvelope`。
3. `deny.toml` 强制 `yanked = "deny"`、`wildcards = "deny"`、`unknown-registry = "deny"`、`unknown-git = "deny"` 与 `allow-git = []`。
4. `python3 scripts/check_ssot.py` 输出 `29/29` 全部 `[PASS]` 并以退出码 `0` 结束。

---

## 复核记录汇总表

| 步骤 | 时间窗 | 复核对象 | 关键判据 | 实态说明 |
| :--- | :--- | :--- | :--- | :--- |
| **Step 1** | 0–2 min | 全仓 `unsafe`、`11/11` 零 Panic Crate 与 `wasm32` 例外 | 10/11 crate 无条件 `#![forbid(unsafe_code)]`；`11/11` crate 非测试 `deny(unwrap_used/expect_used/panic)`（10/11 含 `indexing_slicing`）；`[workspace.lints.clippy]`；`wasm_abi.rs` 仅限单线程 `wasm32` | 唯一 `unsafe` 例外已显式隔离并由 `LinearChannelGate` 保护 |
| **Step 2** | 2–5 min | `crates/gift-verifier/`（Wall 2） | 严格 `{syn, sha2}`、22 操作码（`0x00` fail-closed、`0xFF` `--strict` 硬拒）、`<= thread_stack_bytes / 4`、`Wall2VerifiedReceipt` | 零 `blake3`、零 `serde`、零 `unsafe`、零任意 LOC 上限 |
| **Step 3** | 5–8 min | `proofs/lean4/`（Lean 4.36.0） | `v4.36.0`、零外部网络依赖、公理白名单 `[propext, Classical.choice, Quot.sound]`、69 叶模块（含 `proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean`）/ `0 sorry` / `0 custom axiom` | `verify_lean_zero_sorry.sh` 与 `check_lean_rust_parity.py` 可离线复核 |
| **Step 4** | 8–10 min | 供应链 SLSA L4、PQC 敏捷性与 `29/29` SSOT 门禁 | `merkle_slsa.rs`、`supply_chain_pqc.rs`、`deny.toml`、`scripts/check_ssot.py`（Check 16 `WS-39` `0/0`、Check 25 `11/11` 零 Panic、Check 26 `216/0/4`、Check 27 布局/命名/`100%` 特性门控 `fuzzers`/`diagrams`/`experimental-passes`、Check 28 `WS-43` 零垃圾测试与全链路一致性、**Check 29** 依赖治理与 27 项最新稳定依赖 100% 工作区继承） | 已实现确定性验证原语、静态门禁与 `216/0/4` 诊断覆盖；未托管外部硬件 HSM/Sigstore 线上签发（To-Be） |
