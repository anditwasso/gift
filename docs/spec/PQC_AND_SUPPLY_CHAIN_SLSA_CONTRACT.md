---
id: SPEC-PQC-01
spec_id: SPEC-PQC-01
title: Gift v1.0 供应链安全、SLSA 溯源与后量子密码敏捷性规范
status: active
version: 0.1.0
canonical_owner: docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md
cell: I2,I4,I5->O1,O3/Supply-Chain+PQC
discipline: Security/Supply-Chain-Crypto
axis: SLSA-PQC-Agility
owns_goals: []
covers_goals: []
---

# Gift v1.0 供应链安全、SLSA 溯源与后量子密码敏捷性规范

- **规范标识**：`@spec(SUPPLY-CHAIN-PQC-50DIM)`
- **覆盖维度**：正交维度 #31–#34（零新增语言关键字，`+0 keywords`）
- **参考实现**：`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs`
- **相关标准库契约**：`std/crypto.gift`

---

## 1. 概述与设计原则

本规范定义 Gift v1.0 编译器前端与构建管线在软件供应链安全、编译期隔离、构建产物可验证溯源以及后量子密码（PQC）迁移四个正交维度上的最小帕累托最优（Pareto-Optimal）契约。所有机制均在清单配置（`gift.toml`）、构建策略检查器、元数据信封与二进制线协议层实现，不引入任何新的核心语言关键字，不扩大 Zone A/B 形式化验证内核（TCB）。

实现严格遵循确定性要求：所有集合与映射均采用有序结构（`BTreeMap`/`BTreeSet`），禁止依赖非确定性哈希迭代顺序；所有线协议均采用显式魔数、版本号、小端序长度前缀与域分离 SHA-256 完整性标签，拒绝静默降级。

---

## 2. 维度 #31：逐依赖静态效应预算沙箱（Per-Dependency Static Effect-Budget Sandbox）

### 2.1 问题模型与最小正交设计

现代软件包管理器普遍授予第三方依赖与主程序同等的隐式环境权限（ambient authority）。Gift 语言已在类型与接口层显式追踪效应端口（effect ports，如 `net.http`、`fs.read`、`clock.mono`）。维度 #31 将权限边界下沉至 `gift.toml` 清单，在编译链接阶段对每个依赖节点执行静态集合包含判定，无需运行时系统调用拦截开销。

### 2.2 清单契约与传递闭包判定

每个第三方依赖在 `gift.toml` 中通过 `[dependencies.<pkg>.effects]` 声明其 `DepEffectAllowlist`：

- `allowed_ports: BTreeSet<String>`：允许使用的规范效应端口集合。
- `deny_ambient_authority: bool`：默认 `true`，禁止通配符（`*`、`net.*`）或 `ambient` 权限声明。
- `transitive_policy: TransitiveEffectPolicy`：
  - `StrictTransitiveCap`（默认）：某依赖的直接效应与全部传递依赖效应之并集（通过有序不动点迭代计算，对依赖环免疫）必须为其 `allowed_ports` 的子集。
  - `DirectPerNodeOnly`：仅校验节点自身直接效应，但要求图中每一传递节点均具备独立显式许可表。

### 2.3 确定性诊断码

`verify_dependency_effect_budget` 在默认 fail-closed 模式下执行检验，并按字典序输出诊断：

| 诊断码 | 触发条件 |
| :--- | :--- |
| `E-SEC-DEP-EFFECT-EXCEEDED` | 依赖的直接或传递效应集合超出 `gift.toml` 中声明的 `allowed_ports` |
| `E-SEC-DEP-UNDECLARED` | 依赖图中存在未在 `gift.toml` 中声明效应许可表的包（fail-closed 模式） |
| `E-SEC-DEP-AMBIENT-AUTHORITY` | 依赖清单或接口请求了通配符端口或隐式环境权限 |

---

## 3. 维度 #32：零编译期 RCE 构建隔离策略（Zero-RCE Build Isolation Policy）

### 3.1 威胁模型

在 Zone C（Rust 宿主与 FFI 互操作边界）中，未经受控的 `build.rs` 构建脚本与过程宏（proc-macro）会在编译阶段以开发者或 CI 身份执行任意代码，构成编译期远程代码执行（RCE）面。

### 3.2 三层纵深策略（`ZoneCBuildPolicy`）

`audit_zero_rce_build_policy` 在进入 Zone C 构建前对构建环境快照（`BuildEnvironmentSnapshot`）与依赖图画像（`CrateBuildProfile`）执行静态合规审计：

1. **供应链门禁（`deny.toml` + `cargo-vet`）**：要求工作区存在有效的 `deny.toml` 且 `cargo-deny` 零漏洞/零禁用包通过；同时要求依赖图中所有第三方 crate 均持有 `cargo-vet` 审计认证。
2. **离线隔离沙箱**：强制启用 `--offline --frozen --locked` 模式、网络命名空间隔离（无出站网络）及源码树只读挂载（`readonly_source_mount`）。
3. **脚本与过程宏白名单固定**：
   - 任何包含 `build.rs` 的 crate 必须在 `approved_build_scripts` 中显式登记其 `build.rs` 的精确 SHA-256 摘要，否则阻断。
   - 任何过程宏 crate 必须在 `approved_proc_macros` 中登记摘要并声明最小能力边界（默认禁止网络访问、文件系统写入及环境变量读取）。

### 3.3 诊断码与策略摘要

审计结果以 `BuildIsolationAudit` 返回，附带策略对象的规范 JSON SHA-256 摘要（`policy_digest_sha256`），用于向维度 #33 的 SLSA 溯源证明传递不可抵赖的策略绑定。违规诊断码包括：`E-SEC-BUILD-UNAPPROVED-BUILD-RS`、`E-SEC-BUILD-PROCMACRO-ESCAPE`、`E-SEC-BUILD-NETWORK-ENABLED`、`E-SEC-BUILD-DENY-VIOLATION`、`E-SEC-BUILD-UNVETTED-CRATE`、`E-SEC-BUILD-WRITABLE-SOURCE`。

---

## 4. 维度 #33：SLSA L3/L4 DSSE 溯源信封与 CycloneDX SBOM

### 4.1 标准对齐

维度 #33 严格对齐工业标准格式，供 Sigstore Cosign（OIDC 无密钥或 KMS/HSM）直接签名与校验：

- **声明封装**：in-toto Statement v1（`https://in-toto.io/Statement/v1`）
- **溯源谓词**：SLSA Provenance v1.0（`https://slsa.dev/provenance/v1`）
- **签名信封**：DSSE v1.0（`payloadType = "application/vnd.in-toto+json"`），预认证编码遵循规范 `DSSEv1 <len(type)> <type> <len(body)> <body>`（PAE）。
- **软件物料清单**：CycloneDX 1.5 JSON（组件按 `(purl, name, version)` 确定性排序）。

### 4.2 确定性源码 Merkle 摘要与三元绑定

`compute_merkle_source_digest` 按 `BTreeMap` 路径字典序对所有源文件构造域分离二叉树 Merkle 根：

- 叶节点哈希：`SHA256("GIFT-MERKLE-LEAF-V1\0" || len_u64_le(path) || path || len_u64_le(content) || content)`
- 内部节点哈希：`SHA256("GIFT-MERKLE-NODE-V1\0" || left || right)`（奇数节点复制右子）

`emit_slsa_dsse_provenance` 将**产物摘要（`artifact_sha256`）**、**源码 Merkle 根（`merkle_source_sha256`）**、**CycloneDX SBOM 摘要（`sbom_sha256`）**以及**Zone C 构建隔离策略摘要（`build_isolation_policy_sha256`）**同时写入 `SlsaProvenanceV1.predicate.buildDefinition`，生成 `ProvenanceBundle`。当且仅当构建通过跨排列位级可复现校验（`bit_exact_reproducible == true`）时标记为 `SlsaBuildLevel::L4`，否则为 `SlsaBuildLevel::L3`。`verify_dsse_envelope_binding` 提供完整的 Base64、JSON、PAE 摘要与 SBOM 摘要一致性校验。

---

## 5. 维度 #34：密码敏捷性 `AlgId` 线协议信封与混合后量子密码（Hybrid PQC）

### 5.1 不可变 `AlgId` 线协议枚举

为防止算法硬编码与降级攻击，`AlgId` 为每种密码套件分配永久不可复用的 `u16` 线协议判别值：

| 枚举变体 | `u16` 标识 | 规范名称 | 类别与标准对齐 |
| :--- | :--- | :--- | :--- |
| `MlKem768X25519` | `0x0101` | `ML-KEM-768+X25519` | 混合后量子 KEM（NIST FIPS 203 + X25519） |
| `MlDsa65Ed25519` | `0x0201` | `ML-DSA-65+Ed25519` | 混合后量子数字签名（NIST FIPS 204 + Ed25519） |
| `Aes256GcmHkdfSha384` | `0x0301` | `AES-256-GCM+HKDF-SHA384` | 对称 AEAD 与密钥派生（NIST SP 800-38D + RFC 5869） |
| `Blake3Keyed` | `0x0401` | `BLAKE3-KEYED-256` | 密钥化消息认证码 / PRF |

解码器遇到未定义 `u16` 判别值时直接返回 `CryptoAgilityError::UnknownAlgId`，禁止任何回退猜测。

### 5.2 `GFTAGL01` 版本化二进制线格式

`CryptoAgileEnvelope` 采用确定性小端序二进制帧结构：

1. **帧头**：8 字节魔数 `GFTAGL01` + `wire_version: u16`（当前为 `1`）+ `alg_id: u16` + `flags: u16` + `created_epoch_secs: u64`。
2. **变长字段**：`key_id`（`u16` 长度前缀 UTF-8）、`domain_separator`（`u16` 长度前缀非空 UTF-8）、`nonce`（`u16` 长度前缀；当 `alg_id == Aes256GcmHkdfSha384` 时强制 12 字节，与 `std/crypto.gift` 的 `SealedEnvelope` 契约一致）、`aad`（`u32` 长度前缀）、`payload`（`u32` 长度前缀）。
3. **帧尾完整性标签**：32 字节域分离摘要 `SHA256("GFTAGL01-INTEGRITY-TAG-V1\0" || header_and_body)`，解码时采用恒定时间比较（`constant_time_eq_32`）验证，任何单比特篡改或尾部多余字节均被拒绝。

### 5.3 算法生命周期与弃用校验（`AlgPolicyRegistry`）

`validate_algorithm_policy` 根据当前时间戳（`now_epoch_secs`）与 `AlgPolicyRegistry` 中的有序状态表判定算法可用性：

- `Active`：允许使用，无告警（`Allowed`）。
- `Deprecated { sunset_epoch_secs, replacement }`：在日落时间之前返回 `AllowedWithDeprecationWarning` 并指示迁移目标；达到或超过 `sunset_epoch_secs` 后强制拒绝（`AlgorithmSunsetExpired`）。
- `Revoked { reason }`：立即拒绝（`AlgorithmRevoked`），不再接受新旧消息。

---

## 6. 集成与验证边界说明

- **当前实现状态边界（`0.1.0` vs `0.2.0+`）**：`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs` 当前提供线协议数据模型（`GFTAGL01`、in-toto/SLSA DSSE、CycloneDX 1.5 SBOM 与策略配置结构）以及单元测试覆盖的契约核验逻辑；面向 CLI 与 CI 管线的实机密码学原语执行（`ml-kem`、`ml-dsa`）及外部供应链工具实机接入（`cargo-vet`、Cosign/Fulcio/KMS）规划于 `0.2.0+` 版本落地。
- 本模块纯使用 `std`、`serde`、`serde_json` 与 `sha2`，满足 `#![forbid(unsafe_code)]` 与 Rust 2024 规范。
- 本模块负责策略判定、确定性摘要计算、DSSE/SBOM 结构生成与 `GFTAGL01` 线协议编解码；实际的密码学原语运算（ML-KEM-768、ML-DSA-65、AES-256-GCM、BLAKE3）与外部 Cosign/Fulcio/KMS 签名调用由运行时适配器与 CI 签名管线承接，不在前端编译器 TCB 内重复实现密码学底层算术。

## 知识图谱关联边

- **上位宪法**：[`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- **语义与证明规范**：[`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md)
- **工具链与可复现构建**：[`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](./M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- **50 维完备性全景矩阵**：[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](../architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
- **工程实现模块**：[`p1_supply_chain_pqc.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs)
