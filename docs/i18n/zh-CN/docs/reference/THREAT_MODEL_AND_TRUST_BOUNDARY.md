> **语言**: [English](../../../../reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md) | **简体中文**

# Gift 威胁模型与信任边界规范

> **规范状态**：权威安全参考  
> **设计基准**：seL4（极小不可绕过 TCB 与单调 CSpace 能力）、Wasmtime / `cap-std`（基于句柄的文件系统沙箱与有界确定性执行），以及 SLSA v1.0 Level 4 + Sigstore（密闭可复现构建与失效封闭溯源校验）。  
> **RFC 2119 约定**：本文档中的关键词 **MUST**、**MUST NOT**、**REQUIRED**、**SHOULD**、**SHOULD NOT** 与 **MAY** 按 RFC 2119 与 RFC 8174 解释。

---

## 1. 安全目标与受保护资产

Gift 的安全架构围绕五项核心资产设计：

1. **裁决完整性（`Wall 2` 保证）**：不可信编译器或恶意产物 **MUST NOT** 在未真正满足绑定至单一产物摘要的全部必需验证门禁时，从 `gift-verifier` 获得 `OverallVerdict::Accepted`。
2. **秘密机密性（`Secret<T>` 与 `SecretArena`）**：密码学密钥与秘密载荷 **MUST NOT** 经由堆/交换区转储、核心转储文件、非恒定时间分支、内存地址索引、有符号溢出陷阱或未经鉴权的 FFI 读取而泄漏，且在释放或停机时 **MUST** 针对死存储消除（DSE）可靠清零。
3. **宿主能力遏制（文件系统、网络、环境、FFI）**：在 Zone A/B 中执行的客体代码 **MUST NOT** 逃逸其衰减后的 `CapabilityPolicy`、沿符号链接/硬链接越出其根目录句柄、触达未授权的环回/元数据网络端点，或跨越 C-ABI 边界破坏宿主内存。
4. **确定性可用性（有界资源与抗 DoS）**：不可信输入（源文件、`GFC3-v1` 证明证书、HTTP 响应、缓存键、调度任务、代际 arena）**MUST NOT** 触发无界内存增长、栈溢出、无限活锁、arena 砖化，或 TCB/FFI 边界内的 panic。
5. **供应链与构建溯源完整性**：已发布工具链、标准库模块与第三方 `GFCAS2-Pkg` 包 **MUST** 能够针对密闭构建溯源与能力上限执行失效封闭的密码学校验。

---

## 2. 攻击者能力与威胁行动者

本威胁模型评估针对五类显式敌手的防御（规范行动者表见 [`SECURITY_AND_THREAT_MODEL.md`](SECURITY_AND_THREAT_MODEL.md)）：

- 敌手 `A1`（被攻破或有缺陷的 Wall 1 编译器）：完全控制 `giftc`、优化遍、SMT/组合求解器与代码生成器；可发射畸形 `GFC3-v1` 流、伪造证明步骤、不匹配门禁回执、无界 Wasm 内存、流氓 `SYSCALL` 操作码或静默错误编译的机器码。目标攻击面：Wall 2（`gift-tcb-core`、`gift-verdict-mux`、12 个 `gift-mk-*` 微内核）。
- 敌手 `A2`（恶意客体代码 / 依赖包）：依赖或 Zone B/C 模块中的任意合法或非法 `.gift` 源码，企图能力提权（`Fs`/`Net`/`Ffi`）、燃料/内存/缓存耗尽、通过 panic 使锁中毒，或伪造自报调度器指标。目标攻击面：`gift-typeck`、`gift-runtime`、`CapFsHost`、`StructuredScheduler`、`mvs_pkg`。
- 敌手 `A3`（并发本地 OS / 网络敌手）：并发文件系统变更（可写子树内的符号链接/硬链接 TOCTOU 竞态）、恶意对端响应（HTTP/1.1 CL.TE 走私、控制字符）以及环回/IMDS SSRF 探测。目标攻击面：`os_runtime`、`std_host_bridge`、`StrictHttp11Parser`、`NetPolicyGuard`。
- 敌手 `A4`（软件侧信道观察者）：在共享 CPU 核心上观察执行时序、程序计数器轨迹、缓存行访问模式及运行时陷阱/错误预言机（`i64::MIN` 上的 `IntOverflow`）*（物理 EM/功耗 DPA 与微架构瞬态执行位于范围之外；见第 7 节）*。目标攻击面：`.text.gift_ct`、`std/sys/crypto.gift`、`gift-mk-crypto-ct`、`SecretArena`。
- 敌手 `A5`（供应链与发布流水线敌手）：企图 CI 缓存投毒、恶意传递性 Rust crate 注入、发布压缩包篡改（Tar-Slip、未签名二进制），或在缺失 `cosign` 时降级安装器签名校验。目标攻击面：`.github/workflows/`、`scripts/install.sh`、`Cargo.lock`、`flake.lock`、`mvs_pkg`。

---

## 3. 极小信任根（TCB 清单）

Gift 中的每项安全主张均显式建立在以下信任根之上。此清单之外不允许存在隐含信任假设：

1. **Wall 2 验证 TCB（15 个 Rust Crate，硬安全不变量；零任意 LOC/SLOC 上限）**：
   - `crates/gift-tcb-core`（`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖、`0` 内联测试）：`GFC3-v1 Raw` 解析器、Hinted-RUP、`EQ_CHAIN`、`FARKAS_I256`、`ANTI_TAUT`、`RES_CONS`、SHA-256 与 `I256`。
   - `tcb/gift-verdict-mux`（`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖、`0` 内联测试）：绑定至单一 `artifact_sha256` 的 4 门失效封闭裁决聚合器，产出密封回执。
   - `tcb/gift-mk-*`（12 个领域微内核，`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖、`0` 内联测试）：`src-za`、`memir`、`mach-{x86,a64,rv64,wasm}`、`mpk-x86`、`crypto-ct`、`epoch-lens`、`gpu-spirv`、`mmio-svd`、`rtic-srp`。
   - `bin/gift-verifier`（仅 `std` CLI、`#![forbid(unsafe_code)]`、`0` 外部依赖、`0` 内联测试）：独立验证器入口。
   - **TCB 无恐慌门禁**：所有 Wall 2 crate **MUST** 强制 `#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`，使用零拷贝 `SafeSliceCursor` 边界检查解码与强类型 `#[repr(u8)]` 枚举替代 `const panic!`。
2. **极小经审计 Zone C 不安全适配器（隔离于 Wall 2 之外）**：
   - `crates/gift-secret-mem`：隔离的 OS 内存保护包装器（`mmap`、`mprotect(PROT_NONE)` 保护页、`mlock`、`MADV_DONTDUMP`/`MADV_NOCORE`、`PR_SET_DUMPABLE=0`、`zeroize` 易失清零 + `SeqCst` 编译器栅栏）。
   - `crates/gift-ffi-bridge`：隔离的 `extern "C" fn gift_host_call` 边界，具备指针/长度校验、`CapHandle` CSpace 查找、`std::panic::catch_unwind` 与粘滞 `poisoned` 锁存。
3. **宿主 OS 内核与硬件**：正确强制虚拟内存隔离、`openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)`、`mlock`、`seccomp-bpf`、OS CSPRNG（`getrandom`）以及 CT 策略要求的 CPU 数据独立时序（`DIT`/`DOITM`）。
4. **构建工具链与证明内核**：构建 Wall 2 二进制文件的 Rust 编译器（`rustc`/LLVM，通过多样化双编译 `E-DDC-HASH-MISMATCH` 缓解信任之信任攻击）以及审计 `T1` 抽象模型的 Lean 4 内核（`propext`、`Classical.choice`、`Quot.sound`）。

---

## 4. Wall 1 与 Wall 2 零信任架构

Gift 强制执行严格的对称破坏信任边界：**Wall 2 完全不信任 Wall 1**。Wall 1 可在特性门控后使用经审计的外部 crate（`cranelift`、`egg`、`wasm-encoder`、`salsa`、`z3`/`cvc5`、`cap-std`、`hmac`、`sha2`、`blake3`、`httparse`），而 Wall 2 具有**零第三方依赖**且**从 Wall 1 到 Wall 2 零依赖边**。

```mermaid
flowchart TB
    subgraph W1["Wall 1 — UNTRUSTED PRODUCER PLANE (giftc, Solvers, Optimizers, Runtime)"]
        SRC[".gift Source & gift.toml"]
        FE["Frontend & Type/Effect/Mem Checkers"]
        OPT["GPQ-SSA Optimizer & Codegen\n(Native ELF/Mach-O/PE, Wasm32, Rust-0)"]
        SOLVE["SMT Portfolio & GFC3 Emitter"]
        SRC --> FE --> OPT
        FE --> SOLVE
    end

    subgraph WIRE["FROZEN ZERO-TRUST WIRE BOUNDARY (Fail-Closed Parsing)"]
        ART["Compiled Artifact\n(artifact_sha256)"]
        CERT["GFC3-v1 Raw Certificate\n(vc_sha256, target_sha256)"]
    end

    OPT --> ART
    SOLVE --> CERT

    subgraph W2["Wall 2 — AIR-GAPPED TCB (0 External Deps, #![no_std] Libs, #![forbid(unsafe_code)])"]
        G1["Gate 1: gift-tcb-core\n(GFC3-v1 Proof & Anti-Vacuity)"]
        G2["Gate 2: src-za / memir\n(Zone A & IR Invariants)"]
        G3["Gate 3: mach-{x86,a64,rv64,wasm}\nmpk-x86 / crypto-ct / gpu-spirv"]
        G4["Gate 4: epoch-lens / mmio-svd / rtic-srp\n(Domain & Migration Seals)"]
        MUX["gift-verdict-mux\n(SealedGateReport + Unified artifact_sha256\n+ Distinct GateId + Fail-Closed Verdict)"]
        G1 --> MUX
        G2 --> MUX
        G3 --> MUX
        G4 --> MUX
    end

    CERT --> G1
    ART --> G1
    ART --> G2
    ART --> G3
    ART --> G4
    MUX --> OUT["OverallVerdict::Accepted | Rejected"]
```

### 4.1 跨越 Wall 1 / Wall 2 接缝的零信任不变量

1. **禁止自认证（`E-TCB-SELF-CERT`）**：`GateReport` 构造已密封（`SealedGateReport`）；外部调用方与 Wall 1 crate **MUST NOT** 直接构造 `Proven` 回执。Wall 2 微内核内禁止任何返回 `EvidenceLevel::Trust` 的 `verify_stub` 函数。
2. **跨门产物绑定（`E-MUX-EXT-MASK`）**：`VerdictMux::finalize` **MUST** 验证全部 4 个门禁提交了互异的 `GateId`、合法的域分离标签以及相同的 `artifact_sha256` 摘要——防止将良性产物 $A$ 的 Gate 1–2 回执与恶意产物 $B$ 的 Gate 3–4 回执混拼。
3. **失效封闭指令与字节码解码**：
   - `gift-mk-mach-x86` **MUST** 无论 `ct_mode` 为何都拒绝所有未识别操作码（无通配符 `_ => {}` 1 字节跳过，防止指令流失步与隐藏 `SYSCALL` 走私）。
   - `gift-mk-mpk-x86` **MUST** 扫描 `.text` 中的流氓 `SYSCALL (0F 05)`、`SYSENTER (0F 34)`、`INT (CD xx)` 与 `WRMSR (0F 30)`，并强制精确 26 字节 `ENDBR64 .. WRPKRU .. RDPKRU .. CMP(imm != 0) .. JNE -> UD2` 跳板（配合宿主 `seccomp-bpf` 阻断 `pkey_mprotect`/`rt_sigreturn` PKRU 篡改）。
   - `gift-mk-mach-wasm` **MUST** 拒绝无界线性内存（`maximum: None`）、在 `forbid_floats = true` 时拒绝非确定性 `f32`/`f64` 操作码，并校验控制栈深度（`<= 64`）与操作数栈平衡（`<= 256`）。
   - `gift-mk-crypto-ct` **MUST** 将真实 `.text.gift_ct` 机器字节解码为基本块 CFG，通过工作列表不动点迭代追踪寄存器与栈槽污点位图，并强制跨过程 `secret_param_mask` 契约。
4. **诚实保证披露**：在 `v0.2.0` 中，`gift-verifier --verify-gfc3` 针对 `GFC3-v1` 证书执行 Gate 1；从 `giftc` 完整端到端接入 Gates 2–4 以及 `L2.5`/`L3` 机械化 Rust 提取均显式追踪于 `OPEN_GAPS.md` 中，绝不夸大。

---

## 5. STRIDE 威胁矩阵与工程缓解措施

| 领域 | STRIDE 威胁 | 具体攻击向量 | 强制规范缓解措施 | 验证门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **文件系统沙箱** | 篡改 / 信息泄露 | `canonicalize()` 与 `File::open()` 之间的并发符号链接切换（TOCTOU）、硬链接逃逸或可预测临时文件 DoS。 | 经由 `cap-std` 的句柄锁定 `CapFsHost`（`openat2(RESOLVE_BENEATH \| RESOLVE_NO_SYMLINKS)`）、`nlink == 1` 检查、带 `O_CREAT \| O_EXCL \| O_NOFOLLOW` 的 128 位 `getrandom` 临时文件名、`fdatasync`、`renameat`、`fsync(dirfd)`。 | `RT-A01`, `RT-A02` |
| **网络与 HTTP** | 欺骗 / 篡改 | 环回/IMDS SSRF（`127.0.0.1`、`::ffff:127.0.0.1`、`169.254.169.254`）、HTTP/1.1 CL.TE 响应走私、控制字符头部注入。 | `NetPolicyGuard` 对照 `(IpNet, PortRange)` 白名单校验解析后的 `SocketAddr`（含 IPv4 映射 IPv6）；`StrictHttp11Parser`（`httparse`）拒绝裸 `\n\n`、控制字节及重复/冲突的 `Content-Length`/`Transfer-Encoding`。 | `RT-A04`, `RT-A05` |
| **密码学与秘密** | 信息泄露 | 非密码学哈希充当 HMAC、硬编码密封密钥、DSE 剥离 `black_box` 清零、交换区/核心转储泄漏、`0 - i64::MIN` 陷阱预言机。 | 经审计的 `hmac` + `sha2` / `blake3` + `getrandom` 临时密钥；`gift-secret-mem`（`mmap` + `PROT_NONE` 保护页 + `mlock` + `MADV_DONTDUMP` + `PR_SET_DUMPABLE=0` + `zeroize` 易失清零）；`std/sys/crypto.gift` 中的无分支 `>>>` 归约（`ct_word_eq`/`ct_tag_eq`/`ct_word_select`）。 | `RT-B01`, `RT-B02`, `RT-B03`, BINSEC/Rel, `dudect` (`\|t\| < 4.5`) |
| **FFI、信号与运行时** | 权限提升 / DoS | 伪造调用方 `cap_mask`、跨 C-ABI 的 Rust panic 回滚（UB）、非 CT ABI 上的 `Secret` 读取、静默 `Ok(0)` 宿主调用桩、伪造调度器燃料/时间、arena 代次溢出砖化。 | `gift-ffi-bridge`（`extern "C"` + `CapHandle` CSpace 查找 + `catch_unwind` + 粘滞 `poisoned` 锁存 + `AllocKind::Secret` 拒绝）；真实 `signal-hook`/`signalfd` 停机线程与有界 `Condvar` 排空；失效封闭 `UpqVm::exec_std_host_call`；宿主计量 `VmStepper` 燃料/时钟；退役 `u32::MAX` arena 槽位。 | `RT-C01`–`RT-C05` |
| **Wall 2 TCB 与审计日志** | 抵赖 / 权限提升 | 跨产物拼凑门禁回执、x86 解码失步走私 `SYSCALL`、奇数节点 Merkle 第二原像碰撞（`[A,B,C]` vs `[A,B,C,C]`）、`clear_audit_log()`、硬编码 `"HARDENED"` doctor 输出。 | `VerdictMux` 中的 `SealedGateReport` + 统一 `artifact_sha256`；失效封闭 x86/MPK/Wasm/CT 验证器；`compute_merkle_root` 中的 RFC 6962 奇数节点提升；仅追加 SHA-256 哈希链审计日志（移除 `clear_audit_log()`）；`gift-ops doctor` 中的实时内核/TCB 姿态探测。 | `RT-D01`–`RT-D05` |
| **原生发射器与供应链** | 篡改 | Mach-O 尾随未签名字节、可写 PE `.idata` / 缺失 `GUARD_CF`、未校验 CI 依赖、可变发布缓存、失效开放跳过 `cosign` 的 `install.sh`、Tar-Slip 解包。 | `macho64.rs` 中严格 `dataoff + datasize == len` + `CS_RUNTIME`；`pe64.rs` 中只读 `.rdata` + `.pdata` + `GUARD_CF`；CI `cargo deny check` + `cargo audit`；密闭离线发布镜像 + `SOURCE_DATE_EPOCH` + `--remap-path-prefix` + SLSA v1.0 in-toto DSSE（`actions/attest-build-provenance`）；失效封闭 `install.sh` + 解包前 Tar-Slip 扫描。 | SLSA L4 CI 门禁, `cargo deny`, `cargo audit` |

---

## 6. 已知物理与数学硬边界

没有任何编程语言或形式化验证器能够绕过可计算性理论、分布式系统理论或半导体物理的基本定律。Gift 将这些边界与其工程缓解措施一并显式陈述：

| 硬边界 | 理论 / 物理定律 | Gift 中的实际后果 | 具体缓解措施 |
| :--- | :--- | :--- | :--- |
| **验证完备性** | Rice 定理与停机问题（Turing 1936；Rice 1953） | 没有任何健全且终止的验证器能够判定所有行为属性或非线性算术（`QF_NIA` / 量化公式）。 | 确定性 `Op-Count`/`rlimit` 预算；失效封闭 `Unknown`（`E-VER-TIMEOUT`，绝不静默 `Proven`）；交互式 `decide` + MARCO MUS/MCS 反馈；可选 Lean 4 证明消解。 |
| **静态别名精度** | Landi 别名不可判定性（Landi, LOPLAS 1992） | 一般情形下的精确跨过程指针/引用别名不可判定。 | 保守 `PlaceTrie` 不交性（`E-MEM-DISJOINT-FAIL`）与 Perceus 运行时 `CowFallback`，经由 LSP `inlayHint` 透明投影并受 `forbid_cow_clone`（`E-COST-COW-FORBIDDEN`）门控。 |
| **类型推导复杂度** | Hindley-Milner `let`-多态为 DEXPTIME-完备（Mairson, POPL 1990；Kfoury 等，POPL 1990） | 病态深层嵌套 `let` 链可导致指数级类型方案膨胀。 | 确定性 `type_ops` 预算，超限时以 `E-TYP-BUDGET-EXCEEDED` 失效封闭失败。 |
| **寄存器着色最优性** | 预着色 / 别名图着色为 NP-完备（Pereira & Palsberg, APLAS 2005） | $O(\|V\|+\|E\|)$ LexBFS-PEO 精确着色仅在无 ABI 预着色冲突的严格 CSSA 上成立。 | 验证 `is_perfect_elimination_order`；确定性回退至 George-Appel 迭代寄存器合并（TOPLAS 1996）。 |
| **分布式协调** | CAP 定理（Gilbert & Lynch 2002）、FLP 不可能性（Fischer 等 1985）、两将军问题 | 非单调分布式状态迁移无法在不经过同步协调（`>= 1 RTT`）的情况下保证强一致性。 | CALM 单调性分类器（`E-CALM-NONMONOTONE-ZERO-RTT`）+ 用于 `0 RTT` 本地配额的有界 Escrow CRDT + 用于非单调迁移的显式 `EpochBarrier`。 |
| **硬件时序与微架构** | CPU DIT/DOITM、推测执行（Spectre/Meltdown）、物理侧信道 | 除非启用硬件 DIT，否则软件无分支代码无法防御推测瞬态执行、电磁/功耗 DPA 或具有数据相关指令延迟的 CPU。 | 在严格 CT 策略下强制 `E-CT-NO-HW-DIT`；将瞬态执行与物理探测显式归类为范围外非目标（第 7 节）。 |
| **规范 / 预言机漂移** | 形式化验证鸿沟 | 证明核验的是与形式化规范的一致性，而非与未形式化人类意图的一致性；`T1` 抽象 Lean 模型不蕴含 `T3` 实现精化。 | 严格 `T0`/`T1`/`T2`/`T3` 标注、反永真检查（`REQ_ANTI_TAUT`）、DST 故障注入测试与透明的 `OPEN_GAPS.md` 追踪。 |

---

## 7. 显式非目标

为保持审计诚实性，Gift 显式声明以下威胁类别**不在**其语言与 Wall 2 TCB 保证范围之内：

1. **物理与微架构侧信道**：功耗分析（SPA/DPA）、电磁辐射、故障注入（电压/时钟毛刺、Rowhammer）以及微架构瞬态执行（Spectre v1/v2/v4、Meltdown、MDS、LVI）不由 Gift 的软件恒定时间模型缓解。
2. **被攻破的宿主 OS 内核或 Hypervisor**：若宿主 OS 内核、root 用户或 hypervisor 被攻破，`mlock`、`MADV_DONTDUMP`、`openat2`、`seccomp-bpf` 与 `PR_SET_DUMPABLE` 无法保护进程内存或能力隔离。
3. **未经检查的 Zone C 外部代码**：跨越 Zone C FFI 调用的外部 C/C++/Rust 库*内部*发生的缺陷、内存破坏或数据竞争无法由 Gift 类型系统阻止；Gift 将其保证限定于 `gift-ffi-bridge` 边界（鉴权、秘密槽隔离与 panic 遏制）。
4. **`v0.2.0` 中的端到端认证编译（`T3` / `L3`）**：Gift 当前不主张从 `.gift` 源码经由 `rustc`/Cranelift/LLVM 到目标机器码的机检语义精化。
5. **恶意接受的能力授权**：若运维人员在 `gift.toml` 中显式授予某个包过宽的文件系统或网络能力，或运行 `install.sh --insecure-skip-verify`，Gift 将忠实执行所授予的策略而不越俎代庖质疑运维意图。

---

## 8. 漏洞报告与验证姿态

- **协调漏洞披露**：请遵循 [SECURITY.md](../../SECURITY.md) 私下报告疑似安全漏洞，而非公开提交 issue。
- **诚实运行时姿态报告**：`gift-ops doctor` **MUST** 严格从实时运行时检查（`PR_SET_DUMPABLE == 0`、实时 `VerdictMux` 4 门自检、`mlock` 能力探测与 SHA-256 KAT）派生其安全姿态，且 **MUST NOT** 输出硬编码的 `"HARDENED"` 标签。
- **失效封闭产物安装**：发布产物在执行前 **MUST** 通过 Sigstore Cosign 针对 Rekor 中的 SLSA v1.0 in-toto DSSE 溯源完成校验。缺失校验工具时 **MUST** 失效封闭中止安装，除非运维人员显式传入 `--insecure-skip-verify`。
