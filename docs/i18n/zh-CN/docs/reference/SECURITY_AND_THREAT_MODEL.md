> **语言**: [English](../../../../reference/SECURITY_AND_THREAT_MODEL.md) | **简体中文**

# Gift 安全架构与威胁模型参考

| 元数据 | 规范性取值 |
| :--- | :--- |
| **文档编号** | `GIFT-REF-SECURITY-THREAT-MODEL-2026` |
| **状态** | 权威安全参考（`Gift Core v1.0` / `v0.2.0` 工作区对齐） |
| **设计基准** | seL4（极小不可绕过 TCB 与单调 CSpace 撤销）、Wasmtime / `cap-std`（句柄锁定文件系统沙箱与有界确定性执行）、NIST FIPS 203 / 204（后量子密码学）、SLSA v1.0 Level 4 + Sigstore（密闭可复现构建） |
| **规范性约定** | `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 RFC 2119 与 RFC 8174 解释 |
| **权威交叉引用** | [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · [`D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md`](../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |

## 1. 受保护资产、敌手模型与极小信任根

### 1.1 受保护安全资产

1. **裁决完整性（Wall 2 保证）**：不可信编译器或恶意产物 `MUST NOT` 在未真正满足绑定至单一 `artifact_sha256` 的全部必需验证门禁时，从 `gift-verifier` 获得 `OverallVerdict::Accepted`。
2. **密码学机密性（`CryptoSecret` / `SecretArena`）**：密码学密钥与秘密材料 `MUST NOT` 经由堆/交换区转储、核心转储文件、非恒定时间分支、秘密索引内存访问、可变延迟指令、溢出陷阱预言机或未经鉴权的 FFI 读取而泄漏，且在释放或停机时 `MUST` 针对死存储消除（DSE）进行确定性清零。
3. **受监管隐私与用途完整性（`PrivacyPhi`）**：受保护健康信息（PHI）与个人可识别信息（PII）`MUST NOT` 绕过同意/审计门禁或泄漏至未脱敏日志、追踪或线缆出口，同时仍可自由使用常规临床分支、除法与加密持久化，而不会触发虚假的恒定时间拒绝。
4. **宿主能力遏制**：在 Zone A/B 中执行的客体代码 `MUST NOT` 提权超越其衰减后的 `CapabilityPolicy`、沿符号链接或硬链接越出其根目录句柄、触达未授权的环回/私有/元数据网络端点，或跨越 C-ABI 边界破坏宿主内存。
5. **确定性可用性与供应链溯源**：不可信输入（`GFC3-v1` 证书、HTTP 响应、缓存、调度任务、代际 arena）`MUST NOT` 触发无界内存增长、栈溢出、arena 砖化或 TCB panic，且已发布产物 `MUST` 能够针对密闭构建溯源与 6 路多样化双编译（DDC）执行失效封闭校验。

### 1.2 威胁行动者

| 编号 | 敌手类别 | 假定能力 | 主要目标攻击面 |
| :---: | :--- | :--- | :--- |
| **A1** | **被攻破或有缺陷的 Wall 1 编译器** | 完全控制 `giftc`、优化器、SMT 求解器与代码生成。可发射畸形 `GFC3-v1` 流、伪造证明步骤、拼凑门禁回执、无界 Wasm 内存、流氓 `SYSCALL` 操作码或错误编译的机器码。 | Wall 2（`gift-tcb-core`、`gift-verdict-mux`、12 个 `tcb/gift-mk-*` 微内核） |
| **A2** | **恶意客体代码或依赖包** | 依赖或 Zone B/C 模块中的任意 `.gift` 源码；企图能力提权、耗尽燃料/内存/缓存、通过 panic 使锁中毒，或伪造调度器自报指标。 | `gift-typeck`、`gift-runtime`、`OsKernelHost`、`StructuredScheduler`、`mvs_pkg` |
| **A3** | **并发本地 OS / 网络敌手** | 在可写子树内发起并发符号链接/硬链接 TOCTOU 竞态、恶意 HTTP/1.1 CL.TE 走私响应、DNS 重绑定以及环回/IMDS SSRF 探测。 | `os_runtime`、`std_host_bridge`、`NetPolicyGuard`、`StrictHttp11Parser` |
| **A4** | **软件侧信道观察者** | 在共享 CPU 核心上观察执行时序、程序计数器轨迹、缓存行访问模式及运行时陷阱/错误预言机。*（物理 EM/功耗 DPA 与微架构瞬态执行位于软件证明范围之外；见第 7 节。）* | `.text.gift_ct`、`std/sys/crypto.gift`、`gift-mk-crypto-ct`、`SecretArena` |
| **A5** | **供应链与发布流水线敌手** | 企图 CI 缓存投毒、恶意传递性 crate 注入、发布压缩包篡改（Tar-Slip），或在缺失 `cosign` 时降级安装器签名校验。 | `Cargo.lock`、`GFCAS2-Pkg`、发布工作流、`gift-ops` |

### 1.3 极小信任根（双墙 TCB）

- **Wall 2 隔离验证 TCB（15 个 crate，`0` 外部依赖，`rustfmt` 后硬 SLOC 上限 `<= 8,020`）**：`crates/gift-tcb-core`（`<= 2,000` SLOC、`#![no_std]`、`#![forbid(unsafe_code)]`）、`tcb/gift-verdict-mux`（`<= 220` SLOC、`#![no_std]`、`#![forbid(unsafe_code)]`）、12 个领域微内核 `tcb/gift-mk-*`（每个 `<= 450` SLOC / 合计 `<= 5,400`、`#![no_std]`、`#![forbid(unsafe_code)]`）以及独立 CLI `bin/gift-verifier`（`<= 400` SLOC、`#![forbid(unsafe_code)]`）。Wall 2 crate `MUST` 强制无恐慌（禁止 `clippy::indexing_slicing`、`unwrap_used`、`expect_used`、`panic`、`unreachable`）且 `src/` 内含 `0` 行内联 `#[cfg(test)]`。
- **隔离的 L0 不安全适配器（严格位于 Wall 2 之外）**：`crates/gift-secret-mem`（OS 内存页保护与易失清零）与 `crates/gift-ffi-bridge`（`extern "C"` 边界、指针校验与 panic 防火墙）。
- **宿主 OS 内核、硬件与证明内核**：OS 虚拟内存、`openat2`、`mlock`、`seccomp-bpf`、`getrandom`、CPU 数据独立时序（`DIT`/`DOITM`）以及 Lean 4 内核（`propext`、`Classical.choice`、`Quot.sound`）。

## 2. 六层 MECE 运行时纵深防御栈

为消除跨运行时组件的重叠宿主外观、分裂秘密 arena 与静默能力提权，`crates/gift-runtime` 及其两个隔离的 L0 适配器构成严格无环的六层纵深防御栈。每层拥有排他职责，零重复物理 OS、arena、秘密或调度器实例。

```text
+------------------------------------------------------------------------------+
| L5: Verification & Chaos Harness (TestOnly Domain: SimHost / Jepsen / Oracle)|
|     VirtualClock, 4-Axis 12-Fault Injection, Incomplete-Op Linearizability   |
+--------------------------------------+---------------------------------------+
                                       | (test domain only; banned in prod)
+--------------------------------------v---------------------------------------+
| L4: Execution & ABI Frontends (`UpqVm` + `NativeHostRuntime`)                |
|     Host-Metered `VmStepper`, Frozen `ArithFault (0x0010..0x0015) -> HALT`,  |
|     CDT Cascading `CapHandle` CSpace, `GFABI1` / `Outcome4` / `GFPORT1`      |
+--------------------------------------+---------------------------------------+
                                       | shared `&HostKernel` + `StdHostBridge`
+--------------------------------------v---------------------------------------+
| L3: High-Level `std.*` Service Bridge (`StdHostBridge`)                      |
|     Strict RFC 9112 HTTP/1.1, Bounded WAL `TxStore`, O(log N) RateLimiter,   |
|     58 `std.*` Modules Classified by 3-Way `DstClass` (Pure/SimMocked/NonDet)|
+--------------------------------------+---------------------------------------+
                                       | delegates ALL OS/Arena/Secret ops
+--------------------------------------v---------------------------------------+
| L2: Unified Capability & OS Sandbox (`OsKernelHost` + `CapabilityPolicy`)    |
|     Monotonic `B^5 -> 13-bit CapSet -> Policy -> CapHandle`, `cap-std` Dir,  |
|     6-Class IPv4/IPv6 SSRF Guard, Append-Only SHA-256 Hash-Chained Audit Log |
+--------------------------------------+---------------------------------------+
                                       |
+--------------------------------------v---------------------------------------+
| L1: Core Resource Kernel (`#![forbid(unsafe_code)]`, Single Physical Owners) |
|     `GenerationalArena` (Non-Secret Only; Retires u32::MAX), `SecretArena`   |
|     (Sole Secret Owner; Per-Slot CT Readers), `StructuredScheduler`,         |
|     `SignalCoordinator` (`Ring_Biz`/`Ring_Wal` + `ForceRevoked`), `ChaCha12` |
+--------------------------------------+---------------------------------------+
                                       | sole audited `unsafe` boundary
+--------------------------------------v---------------------------------------+
| L0: Quarantined OS Primitives (`gift-secret-mem` & `gift-ffi-bridge`)        |
|     `mmap` + `PROT_NONE` Guard Pages + `mlock` + `MADV_DONTDUMP`/`WIPEONFORK`|
|     + Volatile `zeroize`; `extern "C"` Entry + `catch_unwind` + Poison Latch |
+------------------------------------------------------------------------------+
```

各层所有权边界（参见 [`ARCHITECTURE.md`](../../ARCHITECTURE.md) 中的权威层级拓扑）：

- **Layer `L0`**（`crates/gift-secret-mem`、`crates/gift-ffi-bridge`）：经审计的 OS 内存保护（`mmap`、`PROT_NONE`、`mlock`、`MADV_DONTDUMP`、`MADV_WIPEONFORK`、`PR_SET_DUMPABLE=0`、易失 `zeroize`）与原始 `extern "C" fn gift_host_call` / `__gift_rt_*` 指针校验、`catch_unwind` 及粘滞 `poisoned` 锁存。禁止：策略决策、业务逻辑或 Wall 2 TCB 验证。
- **Layer `L1`**（`arena.rs`、`secret_arena.rs`、`async_sched.rs`、`signal_coord.rs`、`det_collections.rs`）：`GenerationalArena`（仅非秘密堆，退役耗尽的 `u32::MAX` 代次）、`SecretArena`（全部秘密字节的唯一所有者，具备按槽 `AtomicUsize` CT 读者计数与 `in_use` 校验）、`StructuredScheduler`（宿主计量时间片 + 有界 `VecDeque` 轨迹）、`SignalCoordinator`（`signal-hook`/`signalfd` + `Ring_Biz`/`Ring_Wal` + `ForceRevoked` 超时）与无偏 `ChaCha12` `DetRng` 的单一物理所有者。禁止：OS 文件系统/网络/环境/进程系统调用、`std.*` 协议解析及任何 `unsafe` 代码（`#![forbid(unsafe_code)]`）。
- **Layer `L2`**（`os_runtime.rs`、`std_registry.rs`）：统一能力格（`CapabilityPolicy` + 单调 `attenuate()`）、`cap-std` dirfd 文件系统沙箱、6 类 IPv4/IPv6 SSRF 守卫、`Env`/`Process`/`Clock` 策略及仅追加 SHA-256 哈希链审计日志的唯一所有者。禁止：执行 `UpqVm`、维护 HTTP/SQL/缓存/限流协议状态以及暴露 `clear_audit_log()`。
- **Layer `L3`**（`std_host_bridge.rs`）：有状态 `std.*` 驱动（`http`、`tls`、`sql`、`tx`、`outbox`、`cache`、`ratelimit`、`observe`、`crypto`、`secret`、`async_io`、`ai`），将全部 OS/Arena/Secret/Scheduler 调用委托给 L1+L2；失效封闭 `getrandom` 密封；`httparse` RFC 9112 防走私；3 路 `DstClass`（`PureDet`、`SimMockedDet`、`NonDetExternal`）。禁止：复制 `OsKernelHost`/`Arena`/`Scheduler` 所有权或暴露 `os_host_mut()` / `arena_mut()`。
- **Layer `L4`**（`vm.rs`、`c_abi.rs`）：共享 L1–L3 内核之上的两个对等前端：`UpqVm`（`VmStepper` 抢占式燃料/取消、冻结 `ArithFault 0x0010..0x0015 -> Outcome4.HALT`、有界 `stdout`/`aggregates`、失效封闭 `eff_idx`）与 `NativeHostRuntime`（CDT 级联 `CapHandle` CSpace、`GFABI1`/`Outcome4`/`GFPORT1`/`BudgetEntryV1`）。禁止：信任调用方提供的 `cap_mask` 或将算术陷阱映射为可重试的 `Fail`。
- **Layer `L5`**（`dst_runtime.rs`、`jepsen_linearizability.rs`、`diff_oracle.rs`）：共享 `VirtualClock`、4 轴 12 故障注入（`NetFault`、`DiskFault`、`NodeFault`、`ClockFault`）、未完成操作线性一致性（`return_time: Option<u64>`）与 3 路陷阱/成本感知差分预言机（`GFTREC01` 32B+48B BLAKE3）。禁止：链接进入 `TestOnly` 编译域之外的生产 OS 执行路径。

## 3. 双污点格（`CryptoSecret` vs. `PrivacyPhi` vs. `Untrusted` vs. `Clean`）

Gift 将**机密性/恒定时间强制**、**受监管隐私/目的限定**与**入口完整性**分离为正交的信息流类别，从而使临床、金融与企业工作流永不遭遇虚假的恒定时间拒绝，同时密码学密钥保留严格的无干扰性。

$$\mathcal{L}_{\text{sec}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}} \times \mathcal{L}_{\text{Integrity}}$$

四个正交敏感度类别（规范边界表见 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)）：

- **`CryptoSecret` 类**（经 `std.secret` + `pc_secret` + `.text.gift_ct` 的 `Secret<T>`）：防御针对密码学密钥的时序、缓存索引、可变延迟与内存残留提取。分支/除法**被禁止**（`gift-mk-crypto-ct` `G-CT-1..4` 拒绝秘密污点分支、内存地址、`Div`/`Rem`/`Fdiv`）；`GSP2`/`GFTREC01` 持久化**被禁止**（`!Persisted`、`E-SEC-EXPOSE-CPS`、`E-SEC-PC-PERSIST`）；原始日志/出口**被禁止**（`E-SEC-FORBIDDEN-IMPL`、`E-ABI-SECRET-EXPORT`、`E-OBS-SECRET-LEAK`）。迁移路径：`.text.gift_ct` 内的作用域 `.expose_scoped` + `SecretArena` CT 读者静默与易失清零。
- **`PrivacyPhi` 类**（经 `private(_)` `_payload` + 省略原始 `Codec` + 脱敏 `Debug` 的 `Phi<T, Purpose>`）：防御未经授权的披露、未脱敏日志、目的蔓延与未经审计的 PHI/PII 访问。分支/除法**被允许**（临床条件、剂量算术与队列检查运行而不触发 `G-CT`）；持久化**经受控边界被允许**（带按主体 DEK 的静态加密 `GSP2` 载荷，以及 `GFTREC01` 中的脱敏哈希引用）；原始日志/出口**默认被阻断**（`E-VIS-PRIVATE-FIELD`、`E-CAP-NO-CODEC`）。迁移路径：显式 Zone B 组合子（`by ConsentPort, AuditPort`），校验实时 `ConsentProof`、追加脱敏 `GFTREC01` 审计帧，并投影最小必要字段或 `k`-匿名队列（`min_class >= k`）。
- **`Untrusted` 类**（`Untrusted<T>`，Zone C 入口包装器，Gate 6）：防御注入、解析器差分、散弹解析（shotgun parsing）、整数/长度欺骗及畸形线缆帧。仅允许在有界语言安全（LangSec）校验器/识别器内进行分支/除法；直接进入或持久化至 Zone A **被阻断**（`E-ZONE-BOUNDARY`），直至完成校验。迁移路径：单遍 Zone A/B 全识别器（`validate` / 有界 `std.cbor`/`std.json`）强制 `MAX_DEPTH = 64`、`MAX_ALLOC_BYTES = 16 MiB` 与领域契约，将值提升为 `Clean`。
- **`Clean` 类**（已校验的名义 Zone A/B 领域值，如 `Decimal<S>`、SI `unit` 与有界类型）：防御领域不变量违例与算术溢出。分支/除法（受检定宽算术 + `VerifiedRange` 收窄）、持久化（`Persisted(T) => Codec(T) && Send(T)`）与线缆出口（显式 `by Codec` 与 `#N` 线缆标签）均**被允许**。迁移路径：直接进入 Zone A 核，其 `always`/`keep`/`never` 契约经 Wall 2 `GFC3-v1` 验证。

**零关键词与零 Wall-2 膨胀特性**：将 `PrivacyPhi` 与 `CryptoSecret` 分离对语言增加 `0` 个全局关键词，对 Wall 2 增加 `0` 行 SLOC。`CryptoSecret` 复用现有 `Secret<T>` 与 `gift-mk-crypto-ct`；`PrivacyPhi` 复用现有 `_`-前缀 `private(_)` 封装、省略 `by Codec` 与静态检查的 `by` 效应行；`Untrusted` 复用现有 Zone C 入口门禁。

## 4. `OsRuntime` 能力位掩码与宿主隔离不变量

### 4.1 完备正交 `OsRuntime` 能力位掩码

Gift 中的每项权限均沿单一无损链单调投影：编译期 5 轴负格 `B^5` -> 模块 13 位 `CapSet` -> 运行时 `CapabilityPolicy` -> 宿主签发 CSpace `CapHandle`。由于读/写、单调/墙钟以及环回/出口权限占据**互异的正交位**，往返转换绝不会静默提权。

| 位 | 能力标志 | 作用域与默认姿态（默认拒绝） | 作用域策略约束（`CapabilityPolicy`） |
| :-: | :--- | :--- | :--- |
| `0` | **`FsRead`** | 对固定根目录句柄下文件的只读访问 | `fs_read_prefixes: BTreeSet<NormalizedRelPath>` + `max_file_bytes` |
| `1` | **`FsWrite`** | 固定根目录句柄下的原子创建/写入/重命名（绝不由 `FsRead` 隐含） | `fs_write_prefixes: BTreeSet<NormalizedRelPath>` + `max_file_bytes` |
| `2` | **`NetLoopback`** | 仅限本地环回 TCP/UDP 套接字（`127.0.0.0/8`、`::1/128`） | 显式 `allow_loopback` + 精确 `(IpAddr, PortRange)` 白名单 |
| `3` | **`NetEgress`** | 出站/外部网络套接字（`std.net`、`std.http`、`std.tls`） | 解析后经 `classify_ip()` 检查的显式 `(IpNet, PortRange)` 白名单 |
| `4` | **`ClockMono`** | 用于租约与截止时间的单调/启动时钟（`CLOCK_MONOTONIC`、`CLOCK_BOOTTIME`） | `SimHost` 下为确定性虚拟时钟；绝不隐含 `ClockWall` |
| `5` | **`ClockWall`** | 民用墙钟时间戳（`std.time`、`std.cron`、UUIDv7） | 确定性截止时间上下文中禁止使用（`E-TIME-WALL-IN-DEADLINE`） |
| `6` | **`Env`** | 对显式列入白名单的进程环境变量的只读访问（`std.env`、`std.flags`） | `env_allow_keys: BTreeSet<String>`（默认拒绝；绝不暴露完整 `environ`） |
| `7` | **`Process`** | 受控子进程派生（`std.process`） | `subproc_allow_bins: BTreeSet<NormalizedRelPath>`、强制 `env_clear()`、`RLIMIT_*`、无 shell（仅 `execve`） |
| `8` | **`Stdio`** | 标准流（`stdin`/`stdout`/`stderr`、`std.io`） | 与 `FsRead`/`FsWrite` 分离；有界 `stdout` 字节配额 |
| `9` | **`Signal`** | OS 终止/静默信号协调（`std.signal`） | 与 `Env` 分离；排他接线至 `SignalCoordinator` |
| `10` | **`Ffi`** | 沙箱化外部/Wasm/MMIO 宿主边界（`std.wasm`、`std.mmio`、Zone C 端口） | 受 FFI 隔离阶梯约束（`Wasm-Det`/`RLBox` -> `MPK+Seccomp`/`CHERI` -> `IsolatedPool`/`trusted_native.lock`） |
| `11` | **`Ai`** | 外部 AI/LLM 推理端口（`std.ai`） | `ai_allow_models: BTreeSet<String>`；输出包装为 `Untrusted<AgentProposal>` |
| `12` | **`Entropy`** | OS 密码学随机数（`getrandom`、`port CryptoRng`） | 仅限 Zone B/C；Zone A 禁用 |

### 4.2 SSRF、符号链接/硬链接 TOCTOU 与审计日志不变量

1. **完备 6 类 MECE IPv4/IPv6 SSRF 分类器**：在任何套接字 `connect` 或 `bind`（包括 `tcp_bind_loopback`）之前，`NetPolicyGuard` 归一化 IPv4 映射 IPv6（`::ffff:0:0/96`）与 NAT64（`64:ff9b::/96`）地址，并将每个解析后的 `IpAddr` 精确划分入六个互斥类别之一：
   - **Class 1（未指定）**：`0.0.0.0/8`、`::/128` -> **拒绝（DENY）**。
   - **Class 2（环回）**：`127.0.0.0/8`、`::1/128` -> **拒绝（DENY）**，除非持有 `NetLoopback` + 显式地址/端口规则。
   - **Class 3（链路本地 / 云 IMDS）**：`169.254.0.0/16`、`fe80::/10` -> **无条件拒绝（DENY）**。
   - **Class 4（私有 / 内部 / CGNAT / ULA）**：`10.0.0.0/8`、`172.16.0.0/12`、`192.168.0.0/16`、`100.64.0.0/10`、`fc00::/7` -> **拒绝（DENY）**，除非在 `NetEgress` 下具备显式 CIDR 白名单。
   - **Class 5（多播 / 广播 / 文档 / 保留）**：`224.0.0.0/4`、`240.0.0.0/4`、`255.255.255.255/32`、`192.0.0.0/24`、`192.0.2.0/24`、`198.18.0.0/15`、`198.51.100.0/24`、`203.0.113.0/24`、`ff00::/8`、`2001:db8::/32`、`100::/64` -> **拒绝（DENY）**。
   - **Class 6（全球公网单播）**：Classes 1–5 的补集 -> **拒绝（DENY）**，除非持有 `NetEgress` + 匹配的 `(IpNet, PortRange)` 白名单。
   - **HTTP/1.1 防走私（`RFC 9112`）**：`StrictHttp11Parser`（`httparse`）`MUST` 严格要求 `\r\n\r\n`（拒绝裸 `\n\n`）、拒绝请求路径中的所有控制字节（`0x00..=0x20`、`0x7F`）、拒绝重复 `Content-Length`、拒绝 `Content-Length` + `Transfer-Encoding` 共存，并强制精确满足 `body.len() == Content-Length`。
2. **符号链接与硬链接 TOCTOU 消除**：禁止先路径字符串 `canonicalize()` 再 `File::open()`。`OsKernelHost` 严格通过句柄锁定的 `cap-std::fs::Dir`（`openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)`）操作，校验 `metadata.nlink() == 1` 以阻断沙箱外硬链接逃逸，使用 128 位 `getrandom` nonce 配合 `O_CREAT | O_EXCL | O_NOFOLLOW` 生成临时文件名，并通过 `fdatasync`、`renameat` 与 `fsync(dirfd)` 原子提交。
3. **防篡改仅追加审计日志**：每次 L2 能力检查与 OS 操作均追加不可变 `AuditEntry`，经 `SHA-256("GIFT-AUDIT-v1\0" || prev_hash || seq || elapsed_nanos || effect || decision || target || bytes)` 链接。严格禁止任何可变的 `clear_audit_log()` API。

### 4.3 C-ABI Panic 防火墙与级联 CSpace 不变量

- **隔离 `extern "C"` 入口（`crates/gift-ffi-bridge`）**：所有原生/C/Cranelift/Wasm 宿主调用均跨越 `extern "C" fn gift_host_call`（及 `__gift_rt_*` 符号），在进入 Rust 前校验指针对齐、非重叠以及 `in_len`/`out_cap` 边界。
- **回滚遏制与粘滞中毒锁存**：每个 C-ABI 入口均将执行包裹在 `std::panic::catch_unwind` 中；任何捕获的 panic 都会设置粘滞原子 `poisoned` 锁存、脱敏内部 panic 详情，并返回满足 `ZERO-PAD-INVARIANT` 的 24 字节 `Outcome4`（`tag = 3 (HALT)`、`pad0 = [0u8; 7]`）。后续针对已中毒运行时的调用立即失效封闭拒绝（`RuntimePoisoned`）。
- **级联 CSpace 能力撤销**：`CapSlot` 记录 `{ generation: u32, granted_caps: CapSet, parent: Option<CapHandle>, active: bool }`，具备 `O(1)` 空闲链表分配与 `MAX_CAP_SLOTS` 上限。撤销父 `CapHandle` 将递归撤销其能力派生树（CDT）中的所有活跃后代。
- **秘密边界强制**：`NativeHostRuntime` `MUST NOT` 暴露 `pub arena_mut()`。非 CT `ArenaReadI64` 与 `ArenaWriteI64` 均直接查询槽位分类，并以 `SecretBoundaryViolation`（`Outcome4.HALT`）拒绝任何 `AllocKind::Secret` 句柄。

## 5. 后量子密码学（FIPS 203 / FIPS 204）与密码敏捷性

Gift 仅通过经审计的 Zone C 密码学轮子（`aws-lc-rs` / 经 FIPS 认证的 `aws-lc-fips-sys` 及 `rustls` 混合 `X25519MLKEM768`）采纳 NIST 标准化后量子方案，而非自研格密码实现，同时解决大型 PQC 密钥与 Zone A `16 KiB`（`MAX_STACK_FRAME_BYTES = 16_384`）Wall 2 上限（`gift-mk-memir`）之间的根本栈预算张力：

| 标准与方案 | 公钥 | 私钥 | 密文 / 签名 | 工作矩阵状态 | 分区放置与栈策略 |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **NIST FIPS 203 `ML-KEM-768`** | 1,184 B | 2,400 B | 1,088 B (ct) | ~8–12 KiB | Zone C 轮子（`PqcKemPort`）；私钥驻留 `SecretArena`，公钥/ct 驻留线性 `BufLease`；Zone A 仅持有 32 B `SecretSlot` + `Word256` 摘要（`< 2 KiB` 栈） |
| **NIST FIPS 203 `ML-KEM-1024`** | 1,568 B | 3,168 B | 1,568 B (ct) | ~14–18 KiB（超过 16 KiB） | Zone C 轮子（`PqcKemPort`）+ `SecretArena` / `BufLease` 间接引用；Zone A 栈上零原始密钥字节 |
| **NIST FIPS 204 `ML-DSA-65`** | 1,952 B | 4,032 B | 3,309 B (sig) | ~35–48 KiB（3x 16 KiB） | Zone C 轮子（`PqcSigPort`）+ 面向长生命周期根签名密钥的 `SecretSink`（HSM/KMS/TEE） |
| **NIST FIPS 204 `ML-DSA-87`** | 2,592 B | 4,896 B | 4,627 B (sig) | ~56–72 KiB（4.5x 16 KiB） | Zone C 轮子（`PqcSigPort`）+ 面向 CNSA 2.0 代码签名与发布证明的 `SecretSink`（HSM/KMS/TEE） |

- **Zone A 内的恒定时间混合组合器**：Zone C 执行经典（`X25519`）与后量子（`ML-KEM-768/1024`）解封装后，Zone A 在 `.text.gift_ct` 内（经 `gift-mk-crypto-ct` 审计）使用域分离哈希组合两个 32 字节共享秘密（`Word256`），确保只要经典 ECDH 或模 LWE 其一成立即维持机密性。
- **失效封闭密码敏捷性（`GFTAGL01`）**：每个持久化密文、MAC 或签名信封均携带不可变数字 `alg_id`、`key_epoch`、`sunset_epoch`、`payload_len` 与 `trailing_bytes == 0`，在任何 Zone C 密码学操作执行前于 Zone A 内校验。未知算法、过期套件或尾随字节立即失效封闭拒绝。

## 6. 完备 7×6 MECE STRIDE 威胁矩阵

| 领域 | **S** 欺骗 | **T** 篡改 | **R** 抵赖 | **I** 信息泄露 | **D** 拒绝服务 | **E** 权限提升 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1. `UpqVm` 与燃料/陷阱** | 伪造 `fn_def_id` / `std.*` 符号 -> 精确签名查找 + `CapabilityPolicy` | 畸形 `UpqNode`/`Phi`/`EffIdx` -> 失效封闭 `MalformedIr` | 缺失步进/效应轨迹 -> `VmRunResult` + `GFTREC01` | 依赖秘密的 `0 - i64::MIN` 陷阱 -> 无分支 `>>>` CT 归约 | 死循环、深度递归、无界 `stdout`/`aggregates` -> `max_steps`、`MAX_CALL_DEPTH`、字节上限 | 未识别宿主调用返回 `Ok(0)` -> 失效封闭 `HostUnavailable` |
| **2. `OsRuntime`（FS/Net/Env/Proc）** | DNS 重绑定、IPv4 映射 `::ffff:127.0.0.1` -> 解析后 6 类 `classify_ip()` | 符号链接 TOCTOU、硬链接（`nlink > 1`）-> `cap-std` `Dir`（`openat2`）+ `nlink == 1` | `clear_audit_log()` 擦除 -> 删除方法 + SHA-256 哈希链 | 路径/环境变量泄漏 -> `fs_read_prefixes` + `env_allow_keys` 白名单 | 可预测临时文件碰撞、超大文件 -> 128 位 `getrandom` + `max_file_bytes` | `FsRead -> AllowFs -> FsWrite` 往返 -> 正交 13 位 `CapSet` |
| **3. `StdHostBridge`** | Host 头欺骗 -> 严格 `Host` 与 `SocketAddr` 检查 | HTTP/1.1 CL.TE / 裸 `\n\n` 走私 -> `httparse` + 拒绝重复 `CL`/裸 LF | 经 `os_host_mut()` 未记录绕过 -> 删除 `os_host_mut()` | 弱 `/dev/urandom` 回退、未清零调用方缓冲区 -> 失效封闭 `getrandom` + `Zeroizing` | 无界 `TxStore`、`BoundedCache` 开销、O(N) `RateLimiter` -> 字节配额 + O(log N) 驱逐 | 跨租户缓存/限流投毒 -> 按租户键上限 + `CapSet` |
| **4. C-ABI 与 `gift-ffi-bridge`** | 伪造 `CapHandle` / 调用方 `cap_mask` -> 宿主 CSpace `(slot, gen)` 查找 | 未对齐/空指针、非零 `GFABI1` 填充 -> 指针检查 + `ZERO-PAD-INVARIANT` | 未归属 FFI 调用 -> `CapHandle` 记入 L2 审计链 | 对 `Secret` 的非 CT `ArenaReadI64`、panic 消息泄漏 -> `SecretBoundaryViolation` + 脱敏 `HALT` | Panic 回滚 UB、`cap_table` 耗尽 -> `catch_unwind` + 粘滞 `poisoned` + `MAX_CAP_SLOTS` | 撤销后孤儿子句柄、`arena_mut()` 绕过 -> CDT 级联撤销 + 删除 `arena_mut()` |
| **5. `SecretArena` 与 `SignalCoordinator`** | 过期 `SecretSlotId` -> 代际句柄 + `in_use` 检查 | CT 读取期间并发清零 -> 按槽 `AtomicUsize` 读者 | 缺失停机审计 -> `NoCancelRegion` 内刷新 `ShutdownReport` + `Ring_Wal` | 交换区、核心转储、DSE、`fork()` -> `gift-secret-mem`（`mlock`、`MADV_DONTDUMP`、`WIPEONFORK`、`PROT_NONE`、`zeroize`） | 全局读者饿死、互斥锁中毒、`QuiescingCt` 死锁 -> 按槽读者 + 中毒恢复 + `ForceRevoked` 超时 | OS `SIGTERM` 绕过清零 -> 真实 `signal-hook`/`signalfd` 线程 |
| **6. `StructuredScheduler` 与 `GenerationalArena`** | 任务伪造 `TaskId`/`NurseryId` -> 宿主铸造的不透明 ID | 自报 `fuel_used=0` 或 `elapsed_ns=u64::MAX` -> 宿主计量 `VmStepper` 时间片 | 无界/缺失轨迹 -> 有界 `VecDeque` 环 + `GFTREC01` | Panic 时跨任务状态泄漏 -> `catch_unwind` -> `TaskOutcome::Halt` + nursery 取消 | `u32::MAX` 代次砖化、无界轨迹 -> 退役 `u32::MAX` 槽位 + 有界环 | 任务逃逸 nursery 取消/截止时间 -> 轮询前 + 回边取消检查 |
| **7. Wall 2 TCB 与供应链** | 伪造 `GateReport` / `Trust` 占位桩 -> `SealedGateReport` + 零占位桩（`E-TCB-SELF-CERT`） | x86 解码失步、Mach-O 尾随字节、Tar-Slip -> 失效封闭解码器 + 解包前扫描 | 硬编码 `"HARDENED"` doctor -> 实时 `PR_SET_DUMPABLE` + 4 门检查 | `.text.gift_ct` 栈溢出污点洗白 -> CFG 不动点 + `stack_slot_taint` | 无界 Wasm 内存、TCB `[i]` panic -> `maximum: Some(...)` + `SafeSliceCursor` | 拼凑 `artifact_sha256`、失效开放安装器 -> 统一 mux 摘要 + 失效封闭 `cosign` + 6 路 DDC |

## 7. 诚实剩余风险边界与显式非目标

依据 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) 与 [`OPEN_GAPS.md`](../../OPEN_GAPS.md)，Gift 明确区分已验证控制、未闭合工程缺口以及不可约减的数学或物理限制。

### 7.1 未闭合工程边界（`v0.2.0` 至 `v1.0`）

- **完整契约 VC 降级与 Level 3 提取（`GAP-V3-01`、`GAP-V3-03`）**：Wall 2（`gift-tcb-core`、12 个 `tcb/gift-mk-*` 微内核、`gift-verdict-mux`）与 `gift-verifier` 已具备零外部依赖且可运行，并与 Lean 4 保持自动化 T0 线缆常量一致（`0 sorry`、`0` 自定义公理）。将任意 `.gift` 契约完整自动化降级经由 Gates 2–4，以及编译器与验证器 crate 的机械化 Level 3 Rust-to-Lean 提取，仍为待完成工程交付物。
- **L0 隔离 Crate 与实时生产运维（`GAP-V3-04`、`GAP-V1-01`、`GAP-V1-02`）**：提取 `gift-secret-mem` 与 `gift-ffi-bridge`、将 `cap-std` dirfd 沙箱与 `signal-hook` 接入 `gift-runtime`、将 `gift-ops`（`pitr`、`ddc`、`sbom`、`publish`）连接至真实 KMS/HSM/持久化存储，以及运行原生 macOS ARM64 / Windows x86-64 / 裸机 `dudect` 运行器，均列入 `v0.3`–`v1.0` 追踪范围。

### 7.2 不可约减的数学、物理与运维限制（显式非目标）

1. **物理与微架构侧信道**：软件恒定时间验证（`gift-mk-crypto-ct` + `BINSEC/Rel`）强制架构级程序计数器与内存访问无干扰；它**不能**消除推测瞬态执行（Spectre v1/v2/v4、Meltdown、MDS、LVI）、SMT 同胞竞争、DVFS 降频（Hertzbleed）、Rowhammer/DRAM 位翻转，或物理功耗/电磁侧信道（SPA/DPA）。高价值私钥 `MUST` 驻留于专用 HSM、KMS 或经认证的飞地边界内（`SecretSink`）。
2. **被攻破的宿主 OS 内核、Hypervisor 或芯片**：若宿主 OS 内核、root 账户、hypervisor、CPU 微码或 TEE 证明根被攻破，`mlock`、`MADV_DONTDUMP`、`openat2`、`seccomp-bpf` 与 `PR_SET_DUMPABLE` 无法保护进程内存或能力隔离。
3. **未经检查的 Zone C 外部库内部**：跨越 Zone C FFI 调用的外部 C/C++ 库*内部*发生的内存破坏或数据竞争无法由 Gift 类型系统阻止；Gift 将其保证严格限定于隔离层级（`Wasm-Det`/`RLBox` -> `MPK+Seccomp`/`CHERI` -> `IsolatedPool`）、`Untrusted<T>` 入口隔离与 `gift-ffi-bridge` panic 遏制。
4. **可判定性与规范-意图鸿沟**：受限于 Rice 定理、停机问题与 Landi 别名不可判定性，任意非线性算术（`QF_NIA`）与精确跨过程别名无法自动判定；确定性求解器预算超时后失效封闭（`Unknown`）而非洗白证据。形式化验证证明的是 `code |= spec`，而非 `spec |= human_intent`——运维人员授予的过宽能力、配置错误的临床/业务规则或欠约束的外部 ZK 电路均位于编译器证明范围之外。
5. **分布式不可能性（CAP / FLP / 两将军问题）**：非单调分布式状态迁移（包括外部 KMS 密钥释放或跨副本墓碑压缩）在网络分区期间无法同时实现强一致性与可用性；Gift 对 CP 操作在分区时失效封闭，并要求对不透明外部副作用显式编写对账 Saga。
