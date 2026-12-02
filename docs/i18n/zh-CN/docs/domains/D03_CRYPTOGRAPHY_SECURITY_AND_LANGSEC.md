> **语言**: [English](../../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | **简体中文**

# 领域 D03：密码学、安全、语言安全（LangSec）、后量子密码与隐私合规

> **规范性领域架构规范** — 以 Gift `v0.2.0`（`Clean Spec v1.0`）为设计基线，并与冻结的 **21 关键字** LL(1) 表层文法（`crates/gift-syntax`）、**Gift 工作区双墙（Dual-Wall）** 拓扑（`ARCHITECTURE.md`、`TRUST_BOUNDARY.md`）、隔离的 **Wall 2 独立可信计算基（TCB）** 微内核（`tcb/gift-mk-crypto-ct`、`tcb/gift-mk-mpk-x86`、`tcb/gift-mk-memir`、`tcb/gift-mk-src-za`、`tcb/gift-verdict-mux`）、运行时（`crates/gift-runtime`）以及运维核心（`crates/gift-ops-core`）对齐。本规范引入 **零个新全局关键字**，且引入 **零个新 Wall 2 crate 或外部依赖**。

## 1. 领域作用域与 MECE 子域划分

领域 D03 统辖 Gift 系统中的每一条安全关键边界：防止通过时序或内存持久化泄露机密；借助 NIST 标准化的后量子密码抵御具备量子计算能力的对手；通过语言安全（LangSec）消除解析器差异漏洞；强制实施基于能力的身份认证与硬件支撑的密钥生命周期；保证可复现、防篡改的软件供应链；隔离零知识证明见证；以及在隐私法规下强制执行不可复活的密码学擦除。

上述职责划分为七个**互斥且穷尽（MECE）**的子域：

| 子域 | 解决的核心问题 | 主要 Gift 边界 | 权威标准与轮子 |
| :--- | :--- | :--- | :--- |
| **D03.1 常量时间密码学原语** | 消除依赖机密的控制流、内存索引泄漏、可变延迟指令以及被死存储消除（DSE）保留的机密残留。 | Zone A（`std.crypto`、`std.secret`）+ Wall 2（`gift-mk-crypto-ct`）+ Zone B（`SecretArena`） | `.text.gift_ct`（`G-CT-1..4`）、`subtle`、`BINSEC/Rel`（`cargo-checkct`）、`dudect-bencher` |
| **D03.2 后量子密码与密码敏捷性** | 通过失效封闭的算法演进，保护机密性与真实性以抵御“先窃取后解密”及具有密码分析能力的量子计算机。 | Zone A 策略/组合器（`GFTAGL01`）+ Zone C 经审计密码学端口 | NIST FIPS 203（ML-KEM）、NIST FIPS 204（ML-DSA）、混合 TLS 1.3（`X25519MLKEM768`）、`aws-lc-rs`、`rustls` |
| **D03.3 LangSec 已验证协议解析器** | 在业务逻辑执行前消除散弹枪式解析（shotgun parsing）、解析器差异、无限解压循环与歧义线协议编码。 | Zone A 全函数识别器（`std.cbor`、有界游标）+ Zone C `Untrusted<T>` 入口 | RFC 9112（HTTP/1.1）、RFC 8446（TLS 1.3）、RFC 1035（DNS）、ITU-T X.690（ASN.1 DER）、RFC 5280（X.509）、RFC 7519（JWT）、RFC 9052（COSE）、RFC 8949 CDE（`GFCBOR1`） |
| **D03.4 IAM、KMS 与 HSM 密钥生命周期** | 消除环境权限、跨租户 IDOR/BOLA、进程 RAM 中的裸密钥暴露以及密钥轮换间的随机数（nonce）重用。 | Zone A RBAC/ABAC + Zone B（`std.auth`、`OsIoHost`）+ Zone C `SecretSink` / ReBAC 端口 | PKCS#11 HSM、云 KMS、AWS Nitro Enclaves / Intel TDX / AMD SEV-SNP、SPIFFE/mTLS、OIDC/WebAuthn（`jsonwebtoken`、`openidconnect`、`webauthn-rs`） |
| **D03.5 软件供应链安全** | 挫败恶意构建脚本、依赖混淆、锁文件篡改以及被污染的编译器工具链（*Trusting Trust*）。 | Wall 1 构建/运维（`giftc pkg`、`gift-ops`）+ Wall 2 独立验证器（`gift-verifier`） | SLSA Provenance v1.0、`DSSEv1`、CycloneDX 1.5、SPDX 2.3、`GFCAS2-Pkg`、`cargo-deny`、`cargo-vet`、6 路 DDC（`verify_six_way_ddc`） |
| **D03.6 零知识见证接口** | 将不可信的 Zone C ZK 证明器连接到经验证的 Zone A 公开输入承诺，既不泄露私有见证，也不接受欠约束证明。 | Zone A 域范围与承诺内核 + Zone B `SecretArena` 移交 + Zone C 证明器端口 | 位于 `Untrusted<ZkProof>` 验证门控后的 Groth16 / PLONK / Halo2 / STARK 宿主适配器 |
| **D03.7 隐私合规与密码粉碎 PITR** | 在不可变备份与时间点恢复（PITR）中强制执行 GDPR 第 17 条（“被遗忘权”），同时不破坏财务或审计守恒链。 | Zone A 墓碑状态机 + Zone B 恢复锁 + `gift-ops pitr` | 按数据主体隔离 DEK、4 阶段失效封闭恢复锁、`verify_pitr_shred_tombstones` |

### 1.1 D03.1 常量时间密码学原语

1. **`Secret<T>` 无干扰性**：机密值被严格隔离在可观测通道之外。它们不能序列化到持久化存储（`!Persist`）、不能格式化进日志或追踪记录（`!Observe`）、不能跨越 `GFABI1` 边界导出（`E-ABI-SECRET-EXPORT`），也不能复制到 Wasm 线性内存中。
2. **`G_CT` 向下闭包（`G-CT-1..4`）**：任何操作机密值的函数均在隔离的 `.text.gift_ct` 段中执行，并由 `gift-mk-crypto-ct`（`MK_ID = 12`）审计：
   - **G-CT-1（段隔离与 ABI 绑定）**：每个受审函数必须位于 `.text.gift_ct`（`NotInGiftCtSection`），且唯一函数 ID 通过密码学方式锚定到 Gate 0 的 `ct_abi_taint_sha256` 承诺。
   - **G-CT-2（控制流与内存访问无干扰性）**：追踪 64 寄存器污点位掩码（`MAX_REGS = 64`）以及保守的粘性 `mem_tainted` 格位（一旦任何机密寄存器通过 `MemStore` 溢出，后续所有 `MemLoad` 结果均继承机密污点，防止通过栈别名洗白污点）。带有密级污点的寄存器在 `Branch` 条件（`SecretTaintedBranch`）、`MemLoad`/`MemStore` 基址或变址寄存器（`SecretTaintedMemAddr`）以及可变延迟指令 `Div`/`Rem`/`Fdiv`（`SecretVarLatencyOp`）中一律被拒绝。
   - **G-CT-3（严格出栈前尾声清零）**：在从 `.text.gift_ct` 返回前强制执行确定性的 7 步 `EpiloguePhase` 状态机：`Active` -> `ZeroSimdAndFlags` -> `ZeroCallerSaved` -> `ZeroLocalSlots` -> `RestoreCalleeSaved` -> `ZeroCalleeSaveSlots` -> `PopStackFrame` -> `RetInstr`。任何乱序擦洗或出栈后写栈操作均失效封闭拒绝（`InvalidEpilogueOrder`）。
   - **G-CT-4（向下闭包）**：`DirectCall` 只能以另一个 `.text.gift_ct` 函数（`NonCtCallee`）为目标，且其 `secret_param_mask` 必须覆盖每一个带密级污点的实参寄存器（`SecretArgMismatch`）。`IndirectCall` 与 `PortDispatch` 在 `.text.gift_ct` 内部被无条件禁止（`IndirectOrPortDispatch`）。
3. **`SecretArena` 防 DSE 清零（`crates/gift-runtime/src/secret_arena.rs`）**：运行时机密池化堆存储在 `#![forbid(unsafe_code)]` 下强制执行两条不变量：
   - **活跃 CT 读取器静默屏障**：常量时间循环在竞技场互斥锁同步下获取 RAII `CtReadGuard`（`SecretArena::enter_ct_read`），递增 `active_ct_readers`。槽位擦除（`zeroize_slot`）与停机清理（`quiesce_and_zeroize_all`）在锁内检查 `active_ct_readers == 0`，以防止在 CT 循环读取期间发生检查时到使用时（TOCTOU）清零。在最终 `Drop` 时会恢复中毒互斥锁，确保其他线程的 panic 绝不会阻断机密擦除。
   - **防 DSE 屏障**：`zeroize_slice` 标记为 `#[inline(never)]`，逐字节写入 `std::hint::black_box(0u8)`，将 `&mut slice` 传入 `std::hint::black_box`，并发出 `compiler_fence(Ordering::SeqCst)`，从而在不使用 `unsafe` 的情况下挫败编译器的死存储消除优化。

### 1.2 D03.2 后量子密码与密码敏捷性

1. **标准化 PQC 原语**：Gift 仅通过经审计的 Zone C 轮子采用 NIST 标准化的格密码方案，而非自研格密码实现：
   - **密钥封装（NIST FIPS 203）**：`ML-KEM-768`（默认 CNSA/均衡安全）与 `ML-KEM-1024`（高保证 CNSA 2.0）用于密钥建立。
   - **数字签名（NIST FIPS 204）**：`ML-DSA-65` 与 `ML-DSA-87` 用于代码签名、溯源证明与身份断言。
   - **混合传输安全**：TLS 1.3（`std.tls`）通过由 `aws-lc-rs`（或 FIPS 认证的 `aws-lc-fips-sys`）支撑的 `rustls` 协商混合 `X25519MLKEM768` 密钥交换，只要经典 ECDH 或模块 LWE 之一成立即可保证机密性。
2. **失效封闭的密码敏捷性（`GFTAGL01`）**：每份持久化密文、MAC 或签名信封均携带不可变数值 `alg_id`、密钥纪元（`key_epoch`）与日落时间戳，并在 Zone A 中校验。未知算法 ID、过期/弃用套件、不匹配的密钥位宽或未解析的尾随字节在密码学验证开始前即失效封闭拒绝。

### 1.3 D03.3 LangSec 已验证协议解析器

Gift 强制贯彻 LangSec 原则：**输入识别必须是全函数的、可终止的，并与语义处理严格分离**：

1. **HTTP/1.1（`RFC 9112`）**：在入口处拒绝同时出现 `Content-Length` + `Transfer-Encoding` 请求头、重复且冲突的 `Content-Length` 值、过时折行（`obs-fold`）以及裸 CR/LF 分帧异常，彻底消除请求走私。
2. **TLS 1.3（`RFC 8446`）**：强制严格记录长度上限（明文 `<= 16,384` 字节 / 密文 `<= 16,640` 字节）、单调握手状态转移以及扩展字段零尾随字节。
3. **DNS（`RFC 1035`）**：强制严格仅向后跳转的压缩指针（`target_offset < current_offset`）与有界指针跳转深度（`<= 16`），从数学上消除循环指针 DoS。
4. **ASN.1 DER / X.509（`ITU-T X.690`、`RFC 5280`）**：在签名验证前拒绝不定长 BER 编码、非最小长度八位字节、非规范整数填充以及深层嵌套构造标签（`depth > max_depth`）。
5. **JWT / COSE / `GFCBOR1`**：强制显式非对称算法白名单（对 `alg: none` 及对称/非对称密钥混淆降级实施失效封闭拒绝）、规范 RFC 8949 核心确定性编码（`std.cbor`），以及基于单调/逻辑时钟的严格 `iss`/`aud`/`exp`/`nbf` 校验。

### 1.4 D03.4 IAM、KMS 与 HSM 密钥生命周期及轮换

1. **零环境权限格（`std.auth`）**：禁止全局或线程局部认证状态。`Principal<C>` 仅由 Zone C AuthN 适配器（`JwtVerifier`、`OidcVerifier`、`WebAuthnVerifier`、`MtlsVerifier`、`ApiKeyVerifier`）签发并封装。`TenantCap<T>` 仅能从 `Principal` 派生（绝不能从 `Untrusted<Req>` 派生），且每笔租户作用域数据库事务都将 `TenantCap<T>` 与数据库级 `FORCE ROW LEVEL SECURITY` 纵深防御绑定。
2. **硬件信任根（`SecretSink`）**：长期根密钥与签名密钥永不进入进程 RAM。Zone C 适配器将签名与解封委派给 PKCS#11 HSM、云 KMS 端点或机密计算飞地（通过 `vsock` + `PCR0` KMS 证明策略的 AWS Nitro Enclaves、Intel TDX `TDREPORT`、AMD SEV-SNP 启动度量）。
3. **信封加密与双活轮换**：数据加密密钥（DEK）由驻留于硬件中的密钥加密密钥（KEK）封装。轮换遵循单调纪元状态机（`Active` -> `VerifyOnly` -> `Retired` -> `Destroyed`），具备有界双活解密窗口与严格单调的 `Nonce96` 计数器（`std.crypto::next_nonce`），静态禁止 nonce 回绕。

### 1.5 D03.5 软件供应链安全（SLSA、SBOM 与 6 路 DDC）

1. **零 RCE 包模型**：`.gift` 包在编译期间禁止执行任意构建脚本（`build.rs`）或过程宏。依赖图通过最小版本选择（MVS）确定性解析，并由按排序 `BTreeMap` 路径计算的 `GFCAS2-Pkg` SHA-256/BLAKE3 内容摘要锁定（`gift-ops-core::mvs_pkg`）。
2. **Wall 1 依赖隔离与 SBOM**：Wall 1 Rust 依赖通过 `Cargo.lock`（`--locked`）锁定，经 `cargo-deny` 与 `cargo-vet` 审计，并投影为确定性的 CycloneDX 1.5 与 SPDX 2.3 SBOM（`gift-ops-core::sre_ops`）。Wall 2 严格保持 **0 外部依赖**。
3. **6 路多样化双重编译（DDC）**：`gift-ops-core::ddc_audit::verify_six_way_ddc` 在六条独立编译与执行通道（`DdcPath`：`CraneliftDev`、`LlvmRelease`、`WasmDet`、`Rv64Native`、`A64Native`、`ReferenceVm`）间强制要求逐比特一致的 SHA-256 摘要。任何单通道分歧或缺失通道均失效封闭返回 `DdcVerdict::Divergence` 或 `DdcVerdict::InsufficientPaths`，从而中和单后端编译器木马。

### 1.6 D03.6 零知识电路见证提取接缝

零知识证明系统（SNARKs/STARKs）需要繁重的椭圆曲线或有限域多项式算术，不适合 Zone A 的 16 KiB 栈上限，但其公开输入与见证隐私仍需形式化治理。Gift 定义了严格的**见证提取接缝**：

1. **Zone A**：校验领域前置条件，将公开输入规范化为域分离的 `Word256` 摘要，使用受检整数契约（`always`/`keep`/`never`）强制执行有限域范围边界（`0 <= x < field_modulus`），并签发引用 `SecretSlot` 的线性见证描述符。
2. **Zone B**：在 `within` 截止期限预算内协调 `SecretArena::enter_ct_read` 向证明器的移交，保证零见证持久化与零遥测泄漏。
3. **Zone C**：在隔离 FFI 层中执行外部证明器轮子（Groth16/PLONK/Halo2/STARK）并返回 `Untrusted<ZkProof>`；该证明必须对照固定验证密钥哈希（`vk_hash`）与精确公开输入承诺通过验证后，下游状态转移方可接受。

### 1.7 D03.7 隐私合规与 GDPR 密码粉碎 PITR

从只追加预写日志（WAL）与历史快照中删除个人数据会与不可变财务/审计账本发生冲突。Gift 通过**密码学擦除结合失效封闭的 PITR 回放**解决这一矛盾：

1. **按数据主体隔离 DEK**：每位数据主体的 PII 字段均由受 KMS/HSM KEK 封装的专属主体 DEK 加密，而非 PII 的账本金额与关联 ID 仍保持可验证性。
2. **墓碑门控的四阶段恢复锁**：执行擦除时，主体 DEK 在 KMS/HSM 中销毁，并向防篡改恢复日志（`GFTREC01` / `GSP2`）追加不可变的 `ShredTombstone` 记录。从较早快照恢复时，恢复流程进入 `PENDING_SHRED_REPLAY`：
   - 第 1 阶段：认证快照（解码前校验 `GSP2` 摘要）。
   - 第 2 阶段：回放全部 `ShredTombstone` 记录并运行 `verify_pitr_shred_tombstones(restored_subject_ids, shred_tombstones)`（`gift-ops-core::ddc_audit`）；任何复活的主体 ID 均令恢复失效封闭中止。
   - 第 3 阶段：在清洗后的状态上校验账本守恒不变量与审计链锚点。
   - 第 4 阶段：向流量开放 `RecoveryGate` 就绪探针（`/readyz`）。

## 2. 到 Gift 核心原语的精确映射

Gift 仅凭现有的**三区制（Zone A / B / C）架构**（`Zone A <: Zone B <: Zone C`）、**冻结的 21 关键字文法**（`17` 全局 + `2` 上下文 + `2` 循环）与**现有的 15-crate Wall 2 TCB**，即可满足全部七个 D03 子域。

| 层级 / 区域 | Gift 原语与模块 | 强制执行的安全不变量 | 零关键字 / 零膨胀证明 |
| :--- | :--- | :--- | :--- |
| **Zone A（`core_m0`）** | `std.crypto`、`std.secret`、`std.hash`、`std.cbor`、`std.bounded`；带 `#N` 线协议标签的 `type`、`always`/`keep`/`never`、`check ... else`、无分支 `^`/`|`/`>>` 位折叠 | 纯全函数执行、零堆分配、`<= 16,384 B` 静态栈帧、严格 `G_CT` 无干扰性、规范线协议识别、单调 nonce、域范围检查 | 仅使用既有 `type`、`fn`、`bind`、`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`；零新关键字 |
| **Wall 2 TCB（隔离，0 外部依赖）** | `gift-tcb-core`（Gate 1 `GFC3-v1`）、`gift-mk-src-za`（Bit 1，Gate 0）、`gift-mk-memir`（Bit 2，Gate 2）、`gift-mk-mpk-x86`（Bit 11，Gate 3）、`gift-mk-crypto-ct`（Bit 12，Gate 3）、`gift-verdict-mux` | 独立原始源码纯度与 `ct_abi_taint_sha256` 承诺、线性 `Box1` 精确一次使用与 16 KiB 栈重算、禁用 `WRPKRU`/`XRSTOR`/`SYSCALL` 小工具、`G-CT-1..4` 寄存器/内存污点与 7 步尾声校验、防洗白下确界（`Trust < Dst < Proven`） | 零新微内核；零新 Wall 2 外部 crate；保持 `#![no_std]` 与 `#![forbid(unsafe_code)]` |
| **Zone B（`dist_m2`）** | `OsIoHost`（`OsCapabilities`、`CapabilityGate`、`NetHostPolicy`）、`SecretArena`（`CtReadGuard`、`zeroize_slice`）、`std.auth`、`std.observe`、`std.outbox`、`Outcome4`、`within` | 默认拒绝的 5 比特 OS 能力门控、SSRF 阻断（`127.0.0.0/8`、`169.254.0.0/16`、`fe80::/10`、`0.0.0.0`）、规范符号链接/路径穿越沙箱、无 TOCTOU 的 CT 读取器静默清零、有界 `within` 截止期限 | 使用既有 `port`、`within`、`by` 与运行时库；零新语法 |
| **Zone C（`app_host`）** | 经审计密码学轮子（`aws-lc-rs`、`aws-lc-fips-sys`、`rustls`、`subtle`、`jsonwebtoken`、`openidconnect`、`webauthn-rs`）、`std.tls`、`SecretSink`（HSM/KMS/TEE）、FFI 隔离阶梯（`Wasm-Det` -> `MPK+Seccomp` -> `CHERI` -> `IsolatedPool`/`trusted_native.lock`）、`InProcessUnwindFirewall` | 将繁重的 PQC/TLS/ZK/HSM 执行隔离在 Zone A 之外；`Untrusted<T>` 入口污点隔离；通过 Wasm SFI 或 MPK/CHERI 遏制 C/C++ 内存破坏（严格禁止将 ARM MTE 用作隔离边界）；宿主发布版使用 `panic = "unwind"` 防火墙，而 `release-sandbox` 使用 `panic = "abort"` | 严格通过 `gift.toml`、`port` 契约与 `trusted_native.lock` 配置；零新关键字 |

## 3. 压力测试与零关键字缺口闭环

针对 Gift 宪法约束对领域 D03 进行对抗性红队推演，暴露出四项高严重度张力。每项张力均在不新增语言关键字、不膨胀 Wall 2 的前提下通过结构化设计闭环。

### 3.1 压力测试 1：PQC 密钥尺寸/栈预算张力 vs. 16 KiB Zone A 上限

**张力所在**：`tcb/gift-mk-memir/src/lib.rs` 在整个 Zone A 调用图上强制实施硬性宪法栈上限 `MAX_STACK_FRAME_BYTES = 16_384` 字节（16 KiB）（`MemIrRejectReason::StackFrameExceedsBound`）。相比之下，NIST FIPS 203 与 FIPS 204 产物及中间格结构体积庞大：

| 方案 | 公钥 | 私钥 | 密文 / 签名 | 朴素矩阵 / 工作状态 | 是否适配 16 KiB Zone A 栈？ |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **ML-KEM-768**（FIPS 203） | 1,184 B | 2,400 B | 1,088 B (ct) | ~8–12 KiB（NTT 多项式 + `3x3` 矩阵） | 勉强；仅余 < 4 KiB 供调用图使用 |
| **ML-KEM-1024**（FIPS 203） | 1,568 B | 3,168 B | 1,568 B (ct) | ~14–18 KiB（`4x4` 矩阵） | **超出 16 KiB** |
| **ML-DSA-65**（FIPS 204） | 1,952 B | 4,032 B | 3,309 B (sig) | ~35–48 KiB（`6x5` `i32` 多项式） | **超出 16 KiB（3 倍）** |
| **ML-DSA-87**（FIPS 204） | 2,592 B | 4,896 B | 4,627 B (sig) | ~56–72 KiB（`8x7` `i32` 多项式） | **超出 16 KiB（4.5 倍）** |

按值将 ML-KEM 或 ML-DSA 密钥传入 Zone A 函数或在栈上展开 `k x l` 多项式矩阵，会立即触发 `gift-mk-memir` 拒绝，并在受限目标上带来栈溢出故障风险。

**零关键字闭环**：
1. **句柄传递与竞技场间接引用**：Zone A 绝不按值持有原始 PQC 密钥、密文或签名。相反，Zone B/C 将原始密钥材料存放在 `SecretArena`（私钥）与线性 `BufLease` 缓冲区（公钥、密文与签名）中。Zone A 仅接收固定大小的 32 字节描述符（`SecretSlot`、`PqcEnvelopeMeta`、`Word256` 摘要），将 Zone A 峰值栈占用控制在 **2 KiB** 以下（在 `MAX_STACK_FRAME_BYTES = 16_384` 下保留 > 14 KiB 余量）。
2. **Zone C 轮子优先格运算**：完整的 FIPS 203/204 NTT、多项式采样与拒绝采样循环均在经审计的 Zone C 轮子（`aws-lc-rs`）中位于类型化 `port` 声明（`PqcKemPort`、`PqcSigPort`）后执行，使繁重格数学远离 Zone A 与 Wall 2。
3. **Zone A 常量时间混合组合器**：Zone C 产出 32 字节经典共享密钥（`X25519`）与 32 字节 PQC 共享密钥（`ML-KEM-768/1024`）后，Zone A 在 `.text.gift_ct` 内对 `Word256` 寄存器执行常量时间域分离组合器与策略检查，零堆分配、零栈压力。

### 3.2 压力测试 2：微架构侧信道诚实边界 vs. `G_CT`

**张力所在**：静态常量时间验证（`gift-mk-crypto-ct`、`G-CT-1..4`）作用于**程序计数器（PC）与内存地址泄漏模型**下的抽象寄存器-内存指令流（`CtInstr`）。然而，现代超标量 CPU 与优化编译器后端可能通过以下途径打破朴素的源码级常量时间假设：
- **后端降级风险**：LLVM 或 Cranelift 优化遍可能将无分支位掩码重新转换为条件分支（`cmov` -> `jcc`）或消除清零存储。
- **瞬态执行**：Spectre（v1/v2/v4）、Meltdown、Retbleed 与寄存器文件采样（Downfall/Zenbleed）即使在架构控制流无分支的情况下，仍可能跨推测执行路径泄露机密寄存器。
- **硬件微架构**：数据依赖内存预取器（DMP）、未开启硬件数据无关时序（`ARM PSTATE.DIT` / `x86 DOITM`）时的可变延迟乘法器/SIMD 路径、SMT 同核线程缓存争用、DVFS 降频（Hertzbleed）以及物理功耗/电磁辐射（DPA/SPA）。

**零关键字闭环**：
1. **链接后二进制 CT 审计（纵深防御）**：LLVM 或 Cranelift 发射的每个 `.text.gift_ct` 发布版 ELF 二进制均在 CI 中使用 `BINSEC/Rel`（`cargo-checkct`）审计，在真实机器指令层验证不存在依赖机密的分支/加载与被消除的清零，并配合夜间裸机 `dudect-bencher` Welch's t 检验（`|t| > 4.5` 即判 CI 失败）。
2. **CPU DIT/DOITM 运行时强制**：从 Zone B/C 宿主入口进入 `.text.gift_ct` 时，在 ISA 支持的情况下断言开启硬件数据无关时序模式（ARMv8.4+ 上的 `PSTATE.DIT`，x86-64 上的 `DOITM`）。
3. **高价值密钥的硬件信任根逃逸**：由于软件无法在共享核心宿主上消除瞬态执行或物理侧信道，根签名密钥与 KEK 置于 `SecretSink`（HSM、云 KMS 或经认证的 Nitro/TDX/SEV-SNP 飞地）之后，使原始密钥字节永不触及应用 CPU 寄存器。

### 3.3 压力测试 3：零知识电路见证提取接缝

**张力所在**：ZK 证明需要将私有见证值（`Secret<T>`）传递给 Zone C 算术电路证明器，同时保持公开输入规范化并防止欠约束电路可靠性失败（例如静默 `I64` 与素数域模数 `p` 回绕或未经校验的见证注入）。引入临时 ZK 关键字会膨胀 21 关键字文法；将 SNARK 验证器放入 Wall 2 则会击穿其 SLOC 与零依赖上限。

**零关键字闭环**：
1. **Zone A 见证绑定与域范围门控**：纯 Zone A 内核校验精确领域界限（通过 `always` 不等式确保每个见证 limb 严格落入目标素数域模数之内而无回绕），计算规范 `Word256` 公开输入承诺，并发射引用实时 `SecretSlot` 的不可变 `ZkWitnessDescriptor`。
2. **Zone B 静默 `SecretArena` 移交**：宿主证明器严格在 `SecretArena::enter_ct_read` 作用域内读取私有见证，确保见证在证明期间不会被记录（`!Observe`）、持久化（`!Persist`）或提前清零。
3. **Zone C 不可信证明隔离**：Zone C 证明器轮子返回的证明类型为 `Untrusted<ZkProof>`。仅当验证器端口对照固定验证密钥摘要（`vk_hash: Word256`）与精确 Zone A 公开输入承诺（`pub_hash: Word256`）确认该证明有效后，下游 Zone A 状态转移方可接受状态更新。

### 3.4 压力测试 4：形式化 LangSec 全函数解析器终止性与反散弹枪式解析保证

**张力所在**：现实安全协议（ASN.1 DER、DNS、HTTP/1.1、CBOR）包含嵌套结构、长度前缀与压缩指针；若跨多层惰性解析（“散弹枪式解析”），极易触发栈溢出、死循环或解析器差异。

**零关键字闭环**：
1. **业务逻辑前的单遍全函数识别器**：原始网络字节在 Zone C 以 `Untrusted<Bytes>` 包装到达。业务逻辑无法访问原始缓冲区，仅接受由单一 Zone A 全函数识别器产出的类型化记录。
2. **良基递减度量（`gift-mk-src-za` 与 `gift-mk-memir`）**：每个解析循环均维护显式的 `remaining = limit - pos` 度量与 `depth_left` 计数器。Gate 0（`gift-mk-src-za`）检查严格递减的 `TerminationStep` 度量（`measure_after < measure_before`），而 Gate 2（`gift-mk-memir`）拒绝循环调用图（`RecursiveCallCycle`），无需递归即可证明有限步终止。
3. **协议专属规范性规则**：
   - **DNS**：压缩指针强制 `always backward_only: target_offset < current_offset` 与 `always hop_budget: hops_left > 0`，证明最多 16 跳内无环终止。
   - **ASN.1 DER**：多字节长度强制最小规范编码（长形式下 `length >= 128`、禁止前导 `0x00` 长度字节、零不定长编码）。
   - **HTTP/1.1**：分帧识别器将 `Content-Length` 与 `Transfer-Encoding` 编码为互斥状态；同时收到两者立即转移至 `ParseErr::AmbiguousFraming`。

## 4. 规范地道 Gift v1.0 代码蓝图

以下纯 Gift v1.0 蓝图**仅使用冻结的 21 关键字 LL(1) 文法**（零 `@` 属性、零 `;` 分号、零 `/* */` 块注释、零 `unsafe`），展示 Zone A 常量时间内核、LangSec 全函数识别器、PQC 混合敏捷门控、ZK 见证承诺与 GDPR 密码粉碎墓碑如何与 Zone C 端口干净组合。

```gift
//! Domain D03 Blueprint — PQC-Hybrid Agility, LangSec Recognizer, ZK Seam & GDPR PITR
//! Pure Clean Spec v1.0 (21-keyword LL(1) grammar, Zone A core + Zone C port contracts)

/// 256-bit cryptographic digest, commitment, or authentication tag (4 x 64-bit words).
type Word256 {
  #1 w0: I64
  #2 w1: I64
  #3 w2: I64
  #4 w3: I64
}

/// Handle to a live secret inside SecretArena (32 B on stack; raw PQC key stays in arena).
type SecretSlot {
  #1 arena_id: I64
  #2 slot_offset: I64
  #3 byte_len: I64
  #4 zeroized: I64
}

/// Fail-closed GFTAGL01 crypto-agility envelope header (alg_id: 10=X25519MLKEM768, 11=MLDSA65).
type PqcEnvelopeMeta {
  #1 alg_id: I64
  #2 key_epoch: I64
  #3 sunset_epoch: I64
  #4 payload_len: I64
  #5 trailing_bytes: I64
}

/// Bounded LangSec cursor for zero-recursion total wire recognition.
type ParseCursor {
  #1 pos: I64
  #2 limit: I64
  #3 depth_left: I64
}

/// Validated TLV frame header produced strictly by the Zone A total recognizer.
type TlvFrame {
  #1 tag: I64
  #2 value_offset: I64
  #3 value_len: I64
  #4 next_pos: I64
}

/// Canonical ZK witness-extraction commitment binding a SecretSlot to public inputs.
type ZkWitnessCommit {
  #1 slot: SecretSlot
  #2 vk_hash: Word256
  #3 pub_inputs_hash: Word256
  #4 limb_count: I64
}

/// GDPR crypto-shredding PITR subject state (0=Active, 1=Shredded).
type SubjectKeyState {
  #1 subject_id: I64
  #2 key_epoch: I64
  #3 shredded: I64
}

type SecurityErr = | UnknownAlg | ExpiredSuite | TrailingBytes | InvalidBounds | DepthExceeded | ResurrectedSubject

/// Zone C port delegating heavy FIPS 203/204 lattice math to audited wheels (aws-lc-rs).
port PqcKemPort {
  fn decap_hybrid(dk_slot: SecretSlot, ct_handle: I64) -> Word256
}

/// Zone C port delegating root KEK unwrapping and signing to HSM/KMS/Nitro Enclave.
port SecretSinkPort {
  fn unwrap_dek(kek_epoch: I64, wrapped_handle: I64) -> SecretSlot
  fn destroy_subject_dek(subject_id: I64, key_epoch: I64) -> I64
}

/// Zone C port executing isolated ZK proof generation and verification over Untrusted bytes.
port ZkProverPort {
  fn verify_proof(vk_hash: Word256, pub_inputs_hash: Word256, proof_handle: I64) -> I64
}

/// Zone A (.text.gift_ct): Branchless 256-bit digest equality (returns 1 iff equal, 0 else).
fn ct_word256_eq(a: Word256, b: Word256) -> I64 {
  bind d0 = a.w0 ^ b.w0
  bind d1 = a.w1 ^ b.w1
  bind d2 = a.w2 ^ b.w2
  bind d3 = a.w3 ^ b.w3
  bind diff = d0 | d1 | d2 | d3
  bind r32 = diff | (diff >> 32)
  bind r16 = r32 | (r32 >> 16)
  bind r8 = r16 | (r16 >> 8)
  bind r4 = r8 | (r8 >> 4)
  bind r2 = r4 | (r4 >> 2)
  bind r1 = (r2 | (r2 >> 1)) & 1
  bind eq = 1 - r1
  keep binary_lo: eq >= 0
  keep binary_hi: eq <= 1
  eq
}

/// Zone A: Fail-closed GFTAGL01 PQC algorithm-agility gate (rejects unknown, expired, trailing).
fn verify_pqc_envelope(meta: PqcEnvelopeMeta, current_epoch: I64) -> I64 {
  always valid_current: current_epoch >= 0
  check meta.alg_id == 10 || meta.alg_id == 11 else 0
  check meta.key_epoch <= current_epoch else 0
  check current_epoch < meta.sunset_epoch else 0
  check meta.payload_len > 0 && meta.payload_len <= 16384 else 0
  check meta.trailing_bytes == 0 else 0
  1
}

/// Zone A: LangSec total bounded TLV recognizer step with strictly decreasing remaining bytes.
fn recognize_tlv_step(cur: ParseCursor, tag: I64, declared_len: I64) -> TlvFrame {
  always valid_cursor: cur.pos >= 0 && cur.pos <= cur.limit
  always bounded_depth: cur.depth_left > 0
  always valid_header: cur.limit - cur.pos >= 4
  always valid_len: declared_len >= 0 && declared_len <= cur.limit - cur.pos - 4
  never cursor_stall: cur.pos + 4 + declared_len <= cur.pos
  bind val_off = cur.pos + 4
  bind next_pos = val_off + declared_len
  keep strictly_advances: next_pos > cur.pos
  keep within_limit: next_pos <= cur.limit
  TlvFrame {
    tag: tag,
    value_offset: val_off,
    value_len: declared_len,
    next_pos: next_pos
  }
}

/// Zone A: Validates ZK witness field-range preconditions before Zone B SecretArena handoff.
fn bind_zk_witness(slot: SecretSlot, vk_hash: Word256, pub_hash: Word256, limb_count: I64) -> ZkWitnessCommit {
  always live_secret: slot.arena_id > 0 && slot.byte_len > 0 && slot.zeroized == 0
  always bounded_limbs: limb_count >= 1 && limb_count <= 4
  never leaked_zeroized: slot.zeroized != 0
  ZkWitnessCommit {
    slot: slot,
    vk_hash: vk_hash,
    pub_inputs_hash: pub_hash,
    limb_count: limb_count
  }
}

/// Zone A: Monotonic GDPR crypto-shredding transition preventing PITR subject resurrection.
fn apply_shred_tombstone(state: SubjectKeyState) -> SubjectKeyState {
  always valid_subject: state.subject_id > 0
  always valid_flag: state.shredded == 0 || state.shredded == 1
  bind next = SubjectKeyState {
    subject_id: state.subject_id,
    key_epoch: state.key_epoch,
    shredded: 1
  }
  keep irreversible_shred: next.shredded == 1
  next
}
```

## 5. Wall 2 微内核与威胁模型矩阵

领域 D03 中的每一类威胁均映射到具体的强制执行边界、失效封闭拒绝码以及诚实保证层级（`L1/T1` Lean 抽象模型、`L2/T0` Wall 2 验证器/线协议一致性，或计划中的 `L3/T3` 机械化 Rust 提取）。

| 威胁类别 | 具体攻击向量 | 强制执行组件（墙 / 区） | 失效封闭拒绝 / 诊断 | `v0.2.0` 的证据层级 |
| :--- | :--- | :--- | :--- | :--- |
| **时序与缓存侧信道（PC 模型）** | 依赖机密的 `when` 分支、查找表索引，或对机密字执行 `Div`/`Rem`/`Fdiv` | Wall 2 `gift-mk-crypto-ct`（`MK_ID = 12`，`G-CT-2`）+ Gate 0 `ct_abi_taint_sha256` | `SecretTaintedBranch`、`SecretTaintedMemAddr`、`SecretVarLatencyOp` | `L2/T0` 微内核 + `BINSEC/Rel` CI 门控 |
| **CT 被调函数逃逸 / 间接分派** | 从 `.text.gift_ct` 调用非 CT 辅助函数、动态分派或宿主 `port` | Wall 2 `gift-mk-crypto-ct`（`G-CT-4`） | `NonCtCallee`、`SecretArgMismatch`、`IndirectOrPortDispatch` | `L2/T0` 微内核 |
| **栈 / 寄存器机密残留** | 乱序尾声擦洗、出栈后写栈，或编译器 DSE 移除清零 | Wall 2 `gift-mk-crypto-ct`（`G-CT-3` `EpiloguePhase`）+ Zone B `SecretArena::zeroize_slice` | `InvalidEpilogueOrder`、`SecretArenaError::ActiveCtReaders` | `L2/T0` + 运行时防 DSE（`black_box` + `SeqCst`） |
| **PQC 栈耗尽 / Zone A 膨胀** | 在 Zone A 栈上具象化 ML-KEM/ML-DSA 矩阵（`> 16,384 B`） | Wall 2 `gift-mk-memir`（`MK_ID = 2`，`MAX_STACK_FRAME_BYTES`） | `StackFrameExceedsBound`、`TamperedStackFrameBound` | `L2/T0` 独立调用图重算 |
| **Zone C 内存破坏 / FFI 逃逸** | 密码/解析器轮子中的 C/C++ 缓冲区溢出覆写 Zone A 或 `SecretArena` | Zone C `Wasm-Det`（Tier 0）或由 Wall 2 `gift-mk-mpk-x86`（`MK_ID = 11`）审计的 `MPK+Seccomp` | `RogueWrpkru`、`RogueXrstor`、`RogueSyscall`、`MissingPkruCheck` | `L2/T0` ELF 二进制扫描（`gift-mk-mpk-x86`） |
| **LangSec 解析器 DoS 与散弹枪式解析** | 循环 DNS 指针、嵌套 ASN.1 炸弹、HTTP CL/TE 走私、尾随字节 | Wall 2 `gift-mk-src-za`（`MK_ID = 1`）+ `gift-mk-memir` + Zone A 全函数识别器 | `UnboundedLoopWithoutMeasure`、`NonDecreasingMeasure`、`RecursiveCallCycle` | `L2/T0` Gate 0/2 + Zone A 契约 |
| **环境权限 / SSRF / 路径穿越** | 伪造 `TenantCap`、未认证路由、IMDS `169.254.169.254` SSRF、符号链接逃逸 | Zone B `OsIoHost`（`OsCapabilities`、`NetHostPolicy`）+ `std.auth` | `OsIoError` / `E-CAP-*` / `E-AUTH-UNCHECKED-ENDPOINT` / `E-AUTH-MISSING-TENANT-CAP` | `L2/T0` 编译期 + 默认拒绝运行时 |
| **证明洗白 / 被攻陷的 Wall 1** | 伪造 `GFC3-v1` 证书、注入 `TrustHole` 或缺失微内核收据 | Wall 2 `gift-tcb-core` + `gift-verdict-mux`（`verdict_mux_accept`、`aggregate_evidence`） | `OverallVerdict::Rejected`（`Trust < Dst < Proven` 下确界） | `L1/T1` Lean（`verdictMuxAccept_iff`）+ `L2/T0` |
| **编译器木马（*Trusting Trust*）** | 被篡改的 LLVM/rustc 后端向密码或认证代码注入后门 | `gift-ops-core::ddc_audit::verify_six_way_ddc`（6 条独立 `DdcPath` 通道） | `DdcVerdict::Divergence`、`DdcVerdict::InsufficientPaths` | `L2/T0` 6 路逐比特 SHA-256 一致性 |
| **GDPR PITR 主体复活** | 恢复历史快照导致已擦除的 PII 主体复活 | `gift-ops-core::ddc_audit::verify_pitr_shred_tombstones` + 4 阶段恢复锁 | `Err(resurrected_ids)`（阻塞 `/readyz` `RecoveryGate`） | `L2/T0` 墓碑门控（`GAP-V3-04` 实时存储） |

**Wall 2 预算纪律**：全部 D03 验证职责均直接绑定到现有的 **15 个 Wall 2 crate**（`0` 外部依赖、`#![forbid(unsafe_code)]`、`#![no_std]` 库内核）。不引入任何新的 Wall 2 微内核，从而保持由 `just dag` 与 `just sloc` 强制执行的宪法气隙隔离。

## 6. 诚实的残余风险边界

本节记录基线验证结果、开放工程事项以及软件语言和核验器共有的限制。当前保证范围和验收条件见[信任边界](../../../../../TRUST_BOUNDARY.md)与[开放工程缺口](../../../../../OPEN_GAPS.md)。

### 6.1 `v0.2.0` 基线的验证记录

1. **隔离的 Wall 2 微内核**：`gift-mk-crypto-ct`、`gift-mk-mpk-x86`、`gift-mk-memir`、`gift-mk-src-za`、`gift-tcb-core` 与 `gift-verdict-mux` 均作为 `#![no_std]`、`#![forbid(unsafe_code)]`、零外部依赖的 crate 干净编译，配有单元测试并与 Lean 4（`0 sorry`、`0` 自定义公理）保持自动化 **T0** 线协议常量一致性。
2. **运行时隔离原语**：`SecretArena`（防 DSE 清零 + CT 读取器静默屏障）、`OsIoHost`（5 比特失效封闭 `OsCapabilities`、SSRF `NetHostPolicy`、规范符号链接安全文件系统沙箱）以及 `gift-ops-core`（6 路 DDC 检查器、GDPR PITR 墓碑验证器、CycloneDX/SPDX SBOM 生成器）均在 `#![forbid(unsafe_code)]` 下实现。

### 6.2 活跃工程缺口（`v0.3 -> v1.0`）

1. **端到端编译器到 Gate 2/3 接线（`GAP-V3-01`、`GAP-V3-03`）**：将任意 `.gift` `always`/`keep`/`never` 契约与 `.text.gift_ct` 机器段自动从 `giftc` 降级接入 Gates 2–4，并实现验证器 crate 的 **Level 3 / T3** 机械化 Rust-to-Lean 提取，仍属于开放工程事项。
2. **实时生产持久化与硬件运行器（`GAP-V3-04`、`GAP-V1-01`、`GAP-V1-02`）**：将 `gift-ops pitr`、`ddc`、`sbom` 与 `publish` 接入真实 KMS/HSM 后端、持久化加密存储、托管 OIDC/Sigstore 溯源，以及原生 macOS ARM64 / Windows x86-64 / 裸机 `dudect` 运行器，已规划在 `v0.4`–`v1.0` 推进。
3. **非标量字节切片工程化**：面向复杂协议解析器（HTTP/1.1、ASN.1 DER、TLS）的完整一等 `U8` 与零拷贝 `BytesView` 全后端一致性，正与 `I64` 标量验证并行推进。

### 6.3 不可约简的数学与物理残余风险

1. **硅片、微码与 TEE 厂商信任根**：软件验证无法阻止 Rowhammer/DRAM 比特翻转、CPU 勘误、被攻陷的固件/微码，或被篡改的 TEE 证明根（Intel/AMD/AWS Nitro）。缓解措施依赖 ECC 内存、`GFCBOR1` CRC32C/BLAKE3 分帧、硬件 HSM 以及多厂商证明多样性。
2. **瞬态执行与物理侧信道**：`G_CT`（`gift-mk-crypto-ct`）强制架构级 PC 与内存访问无干扰性；它**不能**消除推测执行（Spectre/Meltdown）、SMT 同核线程间的微架构端口/缓存争用，或物理功耗/电磁辐射。高价值私钥必须保留在专用 HSM/KMS/飞地边界（`SecretSink`）内部。
3. **后端代码生成降级漂移**：在完成 **Level 3 / T3** 经认证后端提取之前，LLVM 或 Cranelift 优化遍仍可能引入非 CT 指令序列；链接后二进制审计（`BINSEC/Rel` / `cargo-checkct`）与 6 路 DDC 仍是强制发布门控。
4. **ZK 电路规范—意图鸿沟**：Gift 在语言边界校验见证绑定前置条件与公开输入承诺，但无法证明外部 Zone C 算术电路（R1CS/PLONKish）不存在欠约束多项式漏洞；外部电路的形式化审计仍为强制要求。
5. **外部 KMS / HSM 可用性与密钥托管沦陷**：在网络分区（CAP）下，硬件密钥释放依赖会失效封闭（以可用性换取机密性），而外部 KMS/HSM 运营方的物理或管理沦陷位于二进制信任边界之外。

## 7. 规范性交叉引用

- **领域图谱索引**：[`docs/domains/README.md`](../../../../domains/README.md)
- **十大工业领域闭环**：[`RFC-004: Ten-Domain Industrial Closure`](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **可视化架构图**：[`G29: Ten-Industry Domain Closure`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **核心规范与信任边界**：[`ARCHITECTURE.md`](../../../../../ARCHITECTURE.md) · [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)
