> **语言**: [English](../../../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) | **简体中文**

# 域架构 D08：医疗健康、医疗器械、临床安全与生命科学

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-DOMAIN-D08` |
| **目标语言基线** | Gift Core v1.0（21 词冻结 LL(1) 表层、三区制选择性控制、Gift 工作区双墙 TCB） |
| **规范性用语** | `MUST`、`MUST NOT`、`REQUIRED`、`SHOULD`、`MAY` 依 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |
| **表层关键字增量** | `+0` 全局关键字、`+0` 上下文关键字、`+0` 语法产生式 |
| **Wall-2 TCB 增量** | `+0` Crate、`+0` SLOC（复用既有 `gift-tcb-core`、`gift-verdict-mux` 与 12 个微内核） |
| **主要监管对齐** | IEC 62304（Class A/B/C）、FDA 510(k) 与 21 CFR Part 11、HIPAA 隐私与安全规则（45 CFR Parts 160 & 164）、HL7 FHIR R4/R5、DICOM PS3.5 |

## 1. 域范围与 MECE 子域划分

医疗健康、医疗器械与生命科学软件运行于致命物理驱动、严格患者隐私治理、敌意互操作解析器以及多年科学可复现性的交汇点。单个缺陷即可造成不可逆的临床伤害（例如 10 倍输液过量或静默告警抑制）、HIPAA/GDPR 法定隐私泄露，或监管申报材料作废。

为消除重叠与盲区，域 D08 划分为五个互斥且穷尽（MECE）的子域：

| 子域 | 主要失效模式 | 核心工程目标 | 主导 Gift 区域 |
| :--- | :--- | :--- | :--- |
| **1. PHI 隐私与知情同意治理** | 日志/链路中出现未脱敏 PHI、用途越界、缺失同意校验、共享队列重识别 | 强制用途限定、最小必要投影、同意令牌证明、k-匿名/去标识化与不可篡改审计轨迹，**同时不触发**密码学恒定时间拒绝 | Zone A（`Phi<T, P>` 数据与策略）+ Zone B（`AuditPort`、`ConsentPort`） |
| **2. 临床剂量与输液安全** | 单位混淆（`mg` vs `mcg`、`kg` vs `lb`）、小数点错误、浮点舍入漂移、超窗滴定 | 强制 SI/医学量纲代数（`mg/(kg*h)`、BSA `m^2`）、精确固定标度 `Decimal` 算术与机器核验 `always`/`never`/`keep` 治疗窗契约 | Zone A（`core_m0`、`std.unit`、`std.decimal`） |
| **3. HL7 FHIR、DICOM 与 EHR 互操作** | 二进制 DICOM VR 解码器内存破坏、JSON/XML 深度炸弹、跨院区 EHR 模式漂移、非可信注入 | 将全部线协议解析隔离于 Zone C `port` 边界之后，配合 `Untrusted<T>` 隔离、LangSec 有界解码器与规范 `GFCBOR1`/严格 JSON 校验 | Zone C（适配器）-> Zone B（校验）-> Zone A（临床规则） |
| **4. 医疗器械固件（IEC 62304 Class C / FDA 510(k)）** | 优先级反转、栈溢出、未经核验的 MMIO 寄存器写入、静默算术溢出、需求-二进制追溯断裂 | 弹射 `#![no_std]` `#![forbid(unsafe_code)]` Rust-0 或裸机 ARM/RISC-V 代码，具 SVD 核验 MMIO、SRP 单栈无死锁、确定性 `Outcome4` 故障安全陷阱与密码学构建-源码追溯 | Zone A（控制/告警内核）+ Zone C（`std.mmio` 硬件端口） |
| **5. 临床试验与基因组管线可复现性** | 跨平台浮点分歧、哈希表遍历非确定性、跨多年队列静默模式破坏、来源不可验证 | 保证逐比特确定性数学（IEEE 754-2019 RNE + `CORE-MATH` <= 0.5 ULP）、确定性有序集合（`std.map`）、BLAKE3 溯源链（`GFTREC01`）与 `EpochLens` 队列迁移 | Zone A（统计/生信内核）+ Zone B（`GFTREC01`、`EpochLens`） |

### 1.1 架构区分：PHI 隐私 vs 密码学秘密

域 D08 的核心设计要求是：**受保护健康信息（PHI）不是密码学秘密**。将患者记录（`PatientName`、`HbA1c`、`DiagnosisCode`、`WeightKg`）当作密码学 `Secret<T>` 值会直接导致架构失效：

1. **密码学 `Secret<T>`** 保护高熵密钥材料（AES/ChaCha20 密钥、Ed25519 私钥、HMAC 种子）免受微架构时序与缓存侧信道攻击。在 Gift Core v1.0 中，`Secret<T>` 置位 `pc_secret = true`，将所在函数路由至 `Wall 2C v2`（`G-CT-1..4`）监管的 `.text.gift_ct`，禁止秘密相关控制流（`G-CT-1`）与变延迟除法（`G-CT-2`），禁止 CPS 挂起（`E-SEC-EXPOSE-CPS`），并禁止 `GFTREC01` 黑匣子记录或 `GSP2` 持久化（`E-SEC-PC-PERSIST`）。
2. **临床 `Phi<T, Purpose>`** 保护受监管的人类身份与医疗记录免受**未授权披露、用途越界、过度字段暴露与未审计访问**。临床软件*必须*对 PHI 做条件分支（如 `when potassium > 5.5`）、*必须*对 PHI 数值做除法（如计算肌酐清除率或按体重给药）、*必须*跨多日耐久临床工作流持久化 PHI（`GSP2`），且*必须*在访问 PHI 时发射不可篡改 HIPAA 审计记录（`GFTREC01`）。

第 3 节通过建立**双污点格（Dual Taint Lattice）**正式解决这一冲突，实现零新增语言关键字与零 Wall-2 TCB 扩张。

## 2. 向 Gift Core v1.0 原语的精确映射

Gift 的三区制选择性控制模型（`Zone A <: Zone B <: Zone C`）直接映射至临床安全与隐私边界，无需改动冻结的 21 词文法或增加专用语法。

### 2.1 Zone A：临床决策、给药、告警与隐私策略内核

Zone A（`core_m0`）执行全函数、停机且分配有界的逻辑（默认 `never: CowClone`，目标证据为 `Proven`）。在域 D08 中，Zone A 拥有：

* **SI 与医学量纲代数（`std.unit` + `unit` 声明）**：将基本量纲表示为 $\mathbb{Z}^7$ 指数向量 `(m, kg, s, amp, kelvin, mol, cd)`，并配合名义 `unit` 类型（`unit Microgram`、`unit Milligram`、`unit Kilogram`、`unit SquareMeter`、`unit MilliliterPerHour`）。按体重输注速率（`mg/(kg*h)`）与体表面积（`m^2`）在静态或经由 `always`/`keep` 量纲不变量校验，使 `mg` 与 `mcg` 相加或误用 `lb` 替代 `kg` 在部署前即被拒绝。
* **精确临床算术（`std.decimal` + 带检定宽整数）**：消除给药医嘱计算中的 `usize`/`isize` 平台漂移与浮点十进制表示误差（`0.1 + 0.2 != 0.3`）。每次除法或重标度均使用显式舍入策略（`HalfEven`、`Floor`、`Trunc`）或返回 `T?` 的 `.checked_*` 方法（降级为 `Outcome4.FAIL` 而非静默回绕）。
* **治疗窗与告警状态契约（`always`、`never`、`keep`、`within`）**：硬临床安全限制——单次最大推注量、24 小时最大累积剂量、硬输液速率上限、强制告警锁存以及有界响应燃料（`within GasBudget(...)`）——以内联可执行契约编码，由 Wall-1 SMT 求解器验证并固化于 `GFC3-v1 Raw`。
* **`Phi<T, Purpose>` 能力包装器**：名义库类型，利用 Gift 以 `_` 为前缀的 `private(_)` 字段可见性（`_payload: T`）阻止未经介导的直接读取、未脱敏格式化或原始序列化。
* **密码学密钥隔离（`std.secret` / `std.crypto`）**：严格限定用于 TLS 1.3 传输密钥、FHIR OAuth2/SMART-on-FHIR 签名密钥以及 HIPAA 静态加密 DEK/KEK（`Secret<T>` + `SecretArena` 清零）。

### 2.2 Zone B：HIPAA 知情同意、审计、耐久临床工作流与队列管线

Zone B 编排托管效应工作流、耐久 CPS 检查点（`GSP2`）与显式能力门控端口。在 Gift Core v1.0 表层语法中，概念性效应行（`! Audit, Consent`）使用冻结的 `by` 效应子句（`by AuditPort, ConsentPort`）表达，零新增关键字：

* **显式效应行（`by AuditPort, ConsentPort`）**：任何解包、投影、去标识化或披露 `Phi<T, Purpose>` 的工作流均 MUST 声明 `by AuditPort, ConsentPort`（或特定域超端口）。因 `JPI_5` 跨调用图静态推断并检查效应行，纯 Zone A 辅助函数或未经审计的 Zone B 处理器无法静默外泄 PHI。
* **主体与租户授权（`std.auth`）**：将 `AuthToken` 新鲜度/吊销校验和 `TenantCap` 角色位证明与患者专属 `ConsentGrant` 记录结合（支持 HIPAA 治疗/支付/运营、研究 IRB 范围及经审计的紧急破窗覆盖）。
* **脱敏可观测性（`std.observe`）**：结构化 `TraceContext` 与 `SpanRecord` 日志追踪 `redacted_fields` 计数且绝不接收原始 `Phi<T, Purpose>` 值，因为 `Phi` 刻意不提供原始 `by Codec` 并在 `Debug` 下仅输出 `"Phi(<redacted>)"`。
* **不可篡改黑匣子记录（`GFTREC01`）与模式演进（`EpochLens`）**：每次同意检查、最小必要投影、临床医嘱状态跃迁与告警确认均追加至 BLAKE3 哈希链式 `GFTREC01` 审计日志。跨多年纵向试验模式通过 `EpochLens<V1, V2>` 跨纪元原子演进，既不丢失历史记录，也不破坏 `IdempotencyKey` 去重。

### 2.3 Zone C：HL7 FHIR、DICOM、EHR 网关与医疗器械硬件端口

Zone C 将全部外部 I/O、FFI、网络套接字与硬件寄存器隔离于显式 `port` 声明之后：

* **强制 `Untrusted<T>` 入口隔离**：来自 HL7 FHIR REST 端点（`std.http`）、HL7v2 MLLP 套接字（`std.net`）、DICOM PACS 存储（`std.fs`）或外部床旁传感器的每段字节切片均包装为 `Untrusted<T>` 进入 Zone B（Gate 6，`E-ZONE-BOUNDARY`）。未经有界 LangSec 校验器解析并校验为类型化域记录，Zone A 临床逻辑无法消费原始入口数据。
* **LangSec 有界解析（`std.json`、`std.cbor`、`std.bounded`、`std.slice`）**：强制严格 RFC 8259 JSON 深度限制、RFC 8949 CDE `GFCBOR1` 规范编码（`MAX_DEPTH = 64`、`MAX_ALLOC_BYTES = 16 MiB`）、显式长度前缀 DICOM 值表示（VR）帧封装以及无裸指针算术的零拷贝边界检查切片解析。
* **硬件执行器与传感器端口（`std.mmio`）**：医疗器械驱动（步进电机输液泵、脉搏血氧仪 ADC、呼吸机压力阀、硬件看门狗）独占通过 `MmioPort` 访问寄存器，其 `MmioRegion` 与 `RegOffset` 描述符锚定至 SHA-256 钉扎的硬件 SVD 文件（`gift.lock`，AC-1）并由 `gift-mk-mmio-svd` 审计。
* **Panic 防火墙（`Outcome4.HALT`）**：每个 Zone C 边界均跨 `GFABI1` 强制不可绕过的 Panic 防火墙，将任何宿主驱动故障或畸形外部回调转换为确定性 `Outcome4.HALT`，驱动设备进入临床故障安全状态（如 KVO 保持静脉通路或硬阻塞停机 + 声光 Class C 告警）。

## 3. 压力测试与零关键字缺口闭合

### 3.1 双污点格的形式化分离（`CryptoSecret` vs `PrivacyPhi`）

为消除恒定时间强制检查带来的误报并保证零意外 PHI 泄漏，Gift 将信息流控制分离为两个正交格，其乘积构成系统安全格：

$$\mathcal{L}_{\text{sec}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$$

1. **密码学恒定时间格（$\mathcal{L}_{\text{CT}}$）**：
   $$\bot_{\text{CT}} \sqsubset \text{CryptoSecret}$$
   由编译器内置 `Secret<T>` 原语与 `pc_secret` 污点传播追踪。强制执行 Gate 3（`expose_scoped` Rank-2 `!CPS`、`.text.gift_ct` 路由）、Gate 4（`pc_secret` 下禁止 `GSP2`/`GFTREC01`/I/O/`CowFallback`）以及 Wall-2 `gift-mk-crypto-ct`（`G-CT-1..4`）。

2. **隐私与用途限定格（$\mathcal{L}_{\text{PHI}}$）**：
   $$\bot_{\text{PHI}} \sqsubset \text{Deidentified}(k) \sqsubset \text{LimitedDataSet} \sqsubset \text{PrivacyPhi}(P)$$
   其中 $P \subseteq \{\text{Treatment}, \text{Payment}, \text{Operations}, \text{Research}, \text{PublicHealth}, \text{BreakGlass}\}$ 为名义用途标签，在 Gift 既有 `TypeNS` 下编码为零大小标记类型（`type PurposeTreatment {}`、`type PurposeResearch {}` 等）。

| 属性 / 强制机制 | `CryptoSecret`（`Secret<T>`） | `PrivacyPhi`（`Phi<T, P>`） |
| :--- | :--- | :--- |
| **威胁模型** | 时序、缓存与内存残留对密码学密钥的提取 | 未授权披露、未脱敏日志、用途越界与未审计访问患者数据 |
| **分支与除法（`G-CT-1`、`G-CT-2`）** | **禁止**（`gift-mk-crypto-ct` 拒绝非恒定时间） | **允许**（临床条件判断与剂量算术正常执行） |
| **CPS 持久化（`GSP2`）与黑匣子记录（`GFTREC01`）** | **禁止**（`!Persisted`、`E-SEC-EXPOSE-CPS`、`E-SEC-PC-PERSIST`） | **经受控边界允许**（静态加密 `GSP2` 载荷；`GFTREC01` 审计帧中的脱敏/哈希引用） |
| **未脱敏日志 / `Debug` / 原始 `Codec`** | 编译器阻断（`E-SEC-FORBIDDEN-IMPL`、`E-CAP-NO-CODEC`） | 由 `private(_)` 字段封装 + 省略原始 `Codec` + 脱敏 `Debug` 阻断（`E-VIS-PRIVATE-FIELD`、`E-CAP-NO-CODEC`） |
| **解密 / 释放条件** | `.text.gift_ct` 内作用域 `.expose_scoped` + `SecretArena` 清零 | 显式 Zone B 组合子，要求 `ConsentProof` + `AuditPort` 效应 + 最小必要投影或 k-匿名门禁 |
| **所需新增全局关键字** | `0`（已内置于 Core v1.0） | `0`（纯库类型 + 既有可见性/能力/效应规则） |
| **所需新增 Wall-2 TCB 代码** | `0`（`gift-mk-crypto-ct` 已存在） | `0`（由 Wall-1 可见性/效应/能力门禁 + `GFC3-v1` 契约强制） |

#### 零关键字实现机制

由于 Gift Core v1.0 已提供四级结构化可见性（通过 `_` 前缀字段实现 `private(_)`）、能力检查（`Codec` / `Persisted`）、线性资源追踪（`q = 1`）以及静态闭合 `by` 效应行，`Phi<T, P>` 需要**零文法扩展**：

1. **封装（`E-VIS-PRIVATE-FIELD`）**：`type Phi<T, P> { #1 _payload: T, #2 _patient_hash: I64, #3 _consent_epoch: I64 }` 将 `_payload` 隐藏于定义模块 `health.phi` 之外。下游临床代码无法直接读取、打印或序列化 `_payload`。
2. **禁止意外线协议外泄（`E-CAP-NO-CODEC`）**：`Phi<T, P>` 刻意不为原始 JSON/HTTP 外泄实现 `by Codec`。将 `Phi<T, P>` 值传入 `std.http`、`std.json` 或 `std.observe` 会在编译期 Gate 5（`E-CAP-NO-CODEC`）失败。
3. **用途校验的作用域读取**：读取临床字段须调用受控模块函数（如 `read_for_treatment(phi, consent, audit_ctx)`），其效应行为 `by AuditPort, ConsentPort`。该函数校验 `consent.purpose == PURPOSE_TREATMENT`、检查吊销与过期、写入脱敏 BLAKE3 链式 `AuditEvent`（仅记录操作者、患者哈希、用途码与时间戳——绝不记录原始 PHI 值），并仅返回**最小必要投影结构体**（如 `DosingInputs { weight_g, height_cm, egfr_ml_min }`）而非完整患者人口学信息。
4. **去标识化与 k-匿名门禁**：导出研究队列须经过 `deidentify_cohort` 边界，剥离 18 项 HIPAA Safe Harbor 标识符、泛化准标识符（如年龄 >= 90 截断、邮编截断至前 3 位），并强制契约 `always k_anon_bound: min_equivalence_class >= k_threshold`（`k_threshold >= 5` 或 IRB 指定下限），之后才返回实现 `by Codec` 的 `DeidentifiedCohort`。
5. **与 `G-CT` 严格无干扰**：因 `Phi<T, P>` 不包装 `Secret<T>` 且永不调用 `.expose_scoped`，编译器的 `ct_abi_taint_sha256` 保持清零。临床给药内核通过标准 Zone A / Rust-0 / Cranelift / ARM / RISC-V 管线编译而不触发误报 `G-CT-1..4` 拒绝，同时同一二进制中的密码学模块（如 TLS 1.3 或 HIPAA 数据库密钥包装）保留完整的 `Wall 2C v2` 恒定时间隔离。

### 3.2 将 `GFTSPAN1`、`GFC3-v1` 与 `GFTREC01` 映射至监管审计证据

医疗器械上市前申报（IEC 62304 Class C、FDA 510(k) 增强文档级）与 HIPAA 安全规则审计要求从需求到源码、验证证明、二进制产物与运行时操作日志的双向可追溯性。Gift 的冻结线协议在不膨胀 Wall-2 的前提下机械产出这些证据：

| 监管要求 | 标准参考 | Gift 线协议产物 / 机制 | 产出的可核验证据 |
| :--- | :--- | :--- | :--- |
| **需求-代码-测试可追溯性** | IEC 62304 §5.1.1、§5.5.3、§5.7；FDA 510(k) 追溯矩阵 | **`GFTSPAN1`** + `gift.causal_quadruple.v1`（`--export-causal-quadruple`） | 确定性 UTF-8 字节 Span（`b<start>..<end>`）与 SHA-256 `quadruple_id`，将每条具名临床契约（`always max_infusion_rate`、`never bolus_overflow`）从 `.gift` 源码关联至 `UpqNode` IR、发射的 Rust-0/机器码及测试/证明裁决 |
| **Class C 安全单元的形式化验证** | IEC 62304 §5.5.4（单元验证）与 §5.6（集成） | **`GFC3-v1 Raw`**（`gift-verifier --verify-gfc3`）+ `AntiTautologyWitness` | 独立、零依赖 Wall-2 核验安全义务在无 `TrustHole` 操作码与无空洞/矛盾前提（`REQ_ANTI_TAUT`）下消解，密码学绑定至 `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` |
| **硬件/固件隔离与确定性** | IEC 62304 §5.3（架构）与 §5.5.2（验收标准） | **`gift-mk-mmio-svd`** + **`gift-mk-rtic-srp`** + **`gift-mk-mach-*`** + `gift.lock` | SHA-256 钉扎的硬件 SVD 寄存器权限检查（AC-1）、SRP 优先级天花板无死锁与单栈界，以及确定性目标指令白名单 |
| **防篡改临床与 PHI 访问审计** | HIPAA §164.312(b)（审计控制）；FDA 21 CFR Part 11 §11.10(e) | **`GFTREC01`**（32B 头 + 48B 帧头 + `GFCBOR1` 载荷 + 32B BLAKE3 尾链） | 只追加密码学哈希链（`H_n = BLAKE3("GFTREC01\0" \|\| H_{n-1} \|\| frame_hdr \|\| payload)`），配严格单调 `seq_no` 与 `causal_frame_m64`，串联每次 PHI 访问、同意检查、剂量变更与告警事件以支持确定性取证重放（`gift-ops`） |
| **软件物料清单（SBOM）与可复现构建** | FDA 上市前网络安全（FD&C Act §524B）；IEC 62304 §8（配置管理） | **`GFI2-GUA`** + **`gift.lock`** + CycloneDX SBOM + 3 路 DDC | Wall-2 零外部依赖（`0` 第三方 Crate）、钉扎 SHA-256/BLAKE3 依赖图、接口摘要指纹（`GFI2-GUA`）与逐比特可复现构建校验 |
| **最小必要与知情同意问责** | HIPAA §164.502(b)、§164.508、§164.514(b) | **`Phi<T, P>`** + `by AuditPort, ConsentPort` + `GFTREC01` | 编译期证明原始 PHI 无法绕过同意/审计门禁，配合运行时 `GFTREC01` 帧证明每次访问均携带有效未过期 `ConsentGrant` 且仅投影最小必要字段 |

## 4. 规范惯用 Gift v1.0 代码蓝图

以下蓝图严格遵循 Gift Core v1.0 冻结 21 词 LL(1) 文法，演示：(a) 输液泵的 Zone A 量纲剂量计算与治疗窗契约，(b) 带有 `by AuditPort, ConsentPort` 效应行的 Zone A/B `Phi<T, Purpose>` 隐私治理（零 `Secret<T>` / `G-CT` 冲突），以及 (c) Zone C `Untrusted<T>` FHIR 入口与 SVD 有界 MMIO 泵驱动。

```gift
//! Clinical infusion safety and HIPAA PHI governance blueprint.
//! Demonstrates Zone A dosing contracts, Dual Taint Lattice Phi<T, P>,
//! Zone B AuditPort/ConsentPort effects, and Zone C Untrusted/MMIO ports.

bind std.outcome4.{Outcome4}
bind std.mmio.{MmioRegion, RegOffset, MmioPort}

// ---------------------------------------------------------------------------
// 1. Nominal Clinical Units & Therapeutic Window Types (Zone A)
// ---------------------------------------------------------------------------

/// Mass in micrograms (1 mg = 1000 mcg) to avoid fractional float drift.
unit Microgram = I64 by Eq, Ord, Codec

/// Patient mass in grams (1 kg = 1000 g; pediatric-safe resolution).
unit Gram = I64 by Eq, Ord, Codec

/// Body surface area scaled by 10_000 (e.g., 17_500 represents 1.7500 m^2).
unit BsaTenThousandthM2 = I64 by Eq, Ord, Codec

/// Infusion rate in micrograms per kilogram per hour (mcg / (kg * h)).
unit McgPerKgHour = I64 by Eq, Ord, Codec

/// Volumetric pump flow rate in tenths of mL/h (e.g., 125 = 12.5 mL/h).
unit TenthMlPerHour = I64 by Eq, Ord, Codec

/// Drug concentration in micrograms per milliliter (mcg / mL).
unit McgPerMl = I64 by Eq, Ord, Codec

/// Purpose marker types for the PrivacyPhi lattice (zero runtime cost).
type PurposeTreatment {} by Eq
type PurposeResearch {} by Eq

/// HIPAA-governed PHI container: private `_payload` blocks direct reads
/// (E-VIS-PRIVATE-FIELD) and omitted raw Codec blocks accidental egress
/// (E-CAP-NO-CODEC), while remaining strictly outside Secret<T> / G-CT.
type Phi<T, P> {
  #1 _payload: T
  #2 _patient_hash: I64
  #3 _consent_epoch: I64
}

/// Full patient clinical record held inside Phi<PatientRecord, P>.
type PatientRecord {
  #1 mrn_hash: I64
  #2 weight_g: Gram
  #3 bsa_scaled: BsaTenThousandthM2
  #4 allergy_mask: I64
  #5: _
} by Eq

/// Minimum-necessary projection extracted for infusion dosing only.
/// Contains zero direct patient identifiers (no name, MRN, or DOB).
type DosingInputs {
  #1 weight_g: Gram
  #2 bsa_scaled: BsaTenThousandthM2
  #3 allergy_mask: I64
} by Eq, Codec

/// Verified consent token issued by Zone B ConsentPort.
type ConsentProof {
  #1 patient_hash: I64
  #2 actor_id: I64
  #3 purpose_code: I64
  #4 issued_epoch: I64
  #5 expires_epoch: I64
  #6 revoked: I64
} by Eq, Codec

/// Redacted HIPAA audit record appended to GFTREC01 (contains zero raw PHI).
type PhiAuditEvent {
  #1 patient_hash: I64
  #2 actor_id: I64
  #3 purpose_code: I64
  #4 timestamp_epoch: I64
  #5 fields_projected: I64
} by Eq, Codec

/// Infusion pump command validated against hard therapeutic limits.
type InfusionCommand {
  #1 flow_tenth_ml_hr: TenthMlPerHour
  #2 dose_mcg_kg_hr: McgPerKgHour
  #3 max_bolus_mcg: Microgram
} by Eq, Codec

/// Deterministic clinical alarm state machine for Class C infusion control.
type PumpSafetyState = {
  | #1 SafeDelivering(InfusionCommand)
  | #2 HardLimitBlocked(I64)
  | #3 FailSafeKvoAlarm(I64)
  | #4: _
} by Eq, Debug, Codec

// ---------------------------------------------------------------------------
// 2. Zone B & Zone C Capability Ports (Effect Rows via `by`)
// ---------------------------------------------------------------------------

port ConsentPort {
  fn verify_consent(patient_hash: I64, actor_id: I64, purpose_code: I64, now_epoch: I64) -> ConsentProof
}

port AuditPort {
  fn append_phi_audit(ev: PhiAuditEvent) -> Outcome4
}

/// Zone C ingress port: external HL7 FHIR MedicationRequest arrives Untrusted.
type RawFhirOrder {
  #1 drug_class_bit: I64
  #2 ordered_rate_mcg_kg_hr: I64
  #3 concentration_mcg_ml: I64
  #4 bolus_mcg: I64
} by Eq, Codec

port FhirIngressPort {
  fn fetch_medication_order(order_id: I64) -> Untrusted<RawFhirOrder>
}

// ---------------------------------------------------------------------------
// 3. Zone A Pure Clinical Dosing & Therapeutic-Window Kernel
// ---------------------------------------------------------------------------

/// Computes volumetric pump rate (0.1 mL/h) from weight-based dose (mcg/kg/h)
/// and drug concentration (mcg/mL) using exact checked integer scaling.
/// Enforces hard therapeutic bounds and allergy contraindication checks.
fn compute_safe_infusion(
  inputs: DosingInputs,
  drug_class_bit: I64,
  ordered_rate: McgPerKgHour,
  concentration: McgPerMl,
  bolus_mcg: Microgram,
  hard_max_rate: McgPerKgHour,
  hard_max_bolus: Microgram
) -> PumpSafetyState {
  always valid_weight_lo: inputs.weight_g >= 500
  always valid_weight_hi: inputs.weight_g <= 300000
  always valid_bsa_lo: inputs.bsa_scaled >= 1000
  always valid_bsa_hi: inputs.bsa_scaled <= 40000
  always positive_conc: concentration > 0
  always valid_ceilings: hard_max_rate > 0 && hard_max_bolus >= 0
  never zero_concentration: concentration == 0
  never negative_order: ordered_rate < 0 || bolus_mcg < 0

  // Allergy contraindication check (branching on clinical data is allowed
  // because DosingInputs is NOT under Secret<T> / G-CT).
  when (inputs.allergy_mask & drug_class_bit) != 0 {
    PumpSafetyState.HardLimitBlocked(1001)
  } else when ordered_rate > hard_max_rate {
    PumpSafetyState.HardLimitBlocked(1002)
  } else when bolus_mcg > hard_max_bolus {
    PumpSafetyState.HardLimitBlocked(1003)
  } else {
    // Exact integer dimensional conversion:
    // rate_mcg_hr = (ordered_rate * weight_g) / 1000
    // flow_tenth_ml_hr = (rate_mcg_hr * 10) / concentration
    //                  = (ordered_rate * weight_g) / (concentration * 100)
    // Division uses floor (conservative under-delivery bias) to prevent overdose.
    bind numerator = ordered_rate * inputs.weight_g
    bind denom = concentration * 100
    always pos_denom: denom > 0
    bind flow = numerator / denom

    // Hard physical pump ceiling: 1200.0 mL/h (12_000 tenths of mL/h).
    when flow > 12000 {
      PumpSafetyState.FailSafeKvoAlarm(2001)
    } else {
      bind cmd = InfusionCommand {
        flow_tenth_ml_hr: flow,
        dose_mcg_kg_hr: ordered_rate,
        max_bolus_mcg: bolus_mcg
      }
      keep bounded_rate: cmd.dose_mcg_kg_hr <= hard_max_rate
      keep bounded_bolus: cmd.max_bolus_mcg <= hard_max_bolus
      keep bounded_flow: cmd.flow_tenth_ml_hr <= 12000
      PumpSafetyState.SafeDelivering(cmd)
    }
  }
}

// ---------------------------------------------------------------------------
// 4. Zone B Privacy-Governed Minimum-Necessary Projection & Actuation
// ---------------------------------------------------------------------------

/// Projects minimum-necessary dosing fields from Phi<PatientRecord, PurposeTreatment>
/// after verifying live consent and appending an immutable HIPAA audit frame.
fn project_for_dosing(
  phi: Phi<PatientRecord, PurposeTreatment>,
  actor_id: I64,
  now_epoch: I64,
  consent_port: ConsentPort,
  audit_port: AuditPort
) -> DosingInputs? by ConsentPort, AuditPort {
  bind proof = consent_port.verify_consent(phi._patient_hash, actor_id, 1, now_epoch)
  when proof.revoked != 0 || proof.purpose_code != 1 || now_epoch < proof.issued_epoch || now_epoch >= proof.expires_epoch {
    None
  } else {
    bind ev = PhiAuditEvent {
      patient_hash: phi._patient_hash,
      actor_id: actor_id,
      purpose_code: 1,
      timestamp_epoch: now_epoch,
      fields_projected: 3
    }
    bind logged = audit_port.append_phi_audit(ev)
    match logged {
      Outcome4.OK -> Some(DosingInputs {
        weight_g: phi._payload.weight_g,
        bsa_scaled: phi._payload.bsa_scaled,
        allergy_mask: phi._payload.allergy_mask
      })
      _ -> None
    }
  }
}

/// End-to-end Zone B workflow: validates Untrusted FHIR order, projects PHI
/// under consent/audit effects, runs Zone A safety kernel, and writes to SVD MMIO.
fn execute_infusion_order(
  order_id: I64,
  phi: Phi<PatientRecord, PurposeTreatment>,
  actor_id: I64,
  now_epoch: I64,
  pump_region: MmioRegion,
  rate_reg: RegOffset,
  fhir: FhirIngressPort,
  consent_port: ConsentPort,
  audit_port: AuditPort,
  mmio: MmioPort
) -> Outcome4 by FhirIngressPort, ConsentPort, AuditPort, MmioPort {
  within GasBudget(5000) {
    bind untrusted_order = fhir.fetch_medication_order(order_id)
    bind raw = untrusted_order.validate(|o| o.ordered_rate_mcg_kg_hr >= 0 && o.concentration_mcg_ml > 0 && o.bolus_mcg >= 0)?
    bind inputs = project_for_dosing(phi, actor_id, now_epoch, consent_port, audit_port)?
    bind state = compute_safe_infusion(
      inputs,
      raw.drug_class_bit,
      raw.ordered_rate_mcg_kg_hr,
      raw.concentration_mcg_ml,
      raw.bolus_mcg,
      50,
      200
    )
    match state {
      PumpSafetyState.SafeDelivering(cmd) -> {
        bind _status = mmio.write_reg32(pump_region, rate_reg, cmd.flow_tenth_ml_hr)
        Outcome4.OK
      }
      PumpSafetyState.HardLimitBlocked(_code) -> Outcome4.FAIL
      PumpSafetyState.FailSafeKvoAlarm(_code) -> Outcome4.HALT
    }
  }
}
```

## 5. 临床安全与隐私矩阵

下表将高严重度临床、隐私、互操作、固件与生命科学危害映射至其精确 Gift Core v1.0 控制措施、诊断码、证据层级与 Wall-2 TCB 影响。

| 危害 / 失效模式 | 监管影响 | Gift 强制层与机制 | 诊断 / 失败关闭动作 | 证据层级 | Wall-2 增量 |
| :--- | :--- | :--- | :--- | :--- | :---: |
| **10 倍小数点过量或浮点舍入漂移** | FDA Class I 召回 / 患者死亡 | Zone A `std.decimal` 定标算术 + 带检整数缩放 + `never`/`keep` 治疗窗界 | 编译期 `E-VER-CONTRACT-VIOLATION`；若发生未检陷阱则触发 `Outcome4.HALT`（`ArithFault 0x0010..0x0013`） | `Proven`（Zone A） | `+0` |
| **单位不匹配（`mcg` vs `mg`、`lb` vs `kg`、`m^2` BSA）** | 临床给药差错（ISMP 高警戒） | Zone A `unit` 名义类型 + `std.unit` $\mathbb{Z}^7$ SI 量纲代数（`quantity_add` / `dim_eq`） | 编译期类型不匹配或 `E-VER-CONTRACT-VIOLATION` | `Proven`（Zone A） | `+0` |
| **未脱敏 PHI 写入链路日志或外发网络** | HIPAA 泄露（§164.402） | `Phi<T, P>` `_payload` `private(_)` 封装 + 省略原始 `Codec` + 脱敏 `Debug` | 编译期 `E-VIS-PRIVATE-FIELD` / `E-CAP-NO-CODEC` | `Proven`（静态类型/能力） | `+0` |
| **临床工作流遭遇恒定时间误报拒绝** | 系统不可用 / 工程绕过 | 双污点格（`PrivacyPhi` 与 `CryptoSecret` 分离）；`Phi<T, P>` 不置位 `pc_secret = true` | 零误报 `G-CT-1..4` / `E-SEC-EXPOSE-CPS` / `E-SEC-PC-PERSIST` | `Proven`（静态分离） | `+0` |
| **无有效同意或无审计轨迹访问 PHI** | HIPAA §164.312(b)、§164.508 | Zone B `by ConsentPort, AuditPort` 效应行 + 投影前失败关闭 `Outcome4.OK` 审计门禁 | 编译期效应行不匹配；运行时若同意吊销或审计失败则返回 `None` / `Outcome4.FAIL` | `Proven`（效应）+ `Dst`（运行时） | `+0` |
| **导出研究队列重识别** | HIPAA §164.514(b) / GDPR Art. 89 | Zone A/B 去标识化门禁强制 Safe Harbor 剥离 + `always k_anon_bound: min_class >= k` | `E-VER-CONTRACT-VIOLATION` 或失败关闭拒绝导出 | `Proven`（阈值） | `+0` |
| **畸形 FHIR JSON 或 DICOM VR 缓冲区溢出 / DoS** | FDA 网络安全 / RCE / EHR 崩溃 | Zone C `Untrusted<T>` 隔离 + `std.json`/`GFCBOR1` `MAX_DEPTH=64`、`MAX_ALLOC_BYTES=16 MiB` + 边界检查切片 | 未校验报 `E-ZONE-BOUNDARY`；畸形线字节触发确定性 `Outcome4.FAIL`/`HALT` | `Proven`（边界）+ `Dst`（模糊测试） | `+0` |
| **输液泵未授权 MMIO 寄存器写入** | IEC 62304 Class C 危害 | Zone C `std.mmio`（`MmioRegion`/`RegOffset`）+ `gift.lock` 中 SHA-256 钉扎 SVD + `gift-mk-mmio-svd` | Wall-2 微内核拒绝越界或只读寄存器写入 | `Proven`（Wall-2 SVD 门禁） | `+0` |
| **器械 RTOS 中优先级反转或栈溢出** | IEC 62304 Class C 看门狗复位 | `gift-mk-rtic-srp` 优先级天花板与单栈审计 + Zone A `never: CowClone` + `within GasBudget` | Wall-2 微内核拒绝优先级天花板环或无界栈 | `Proven`（Wall-2 SRP 门禁） | `+0` |
| **审计日志遭篡改或试验分析不可复现** | FDA 21 CFR Part 11 / GxP 数据完整性 | `GFTREC01` BLAKE3 哈希链帧 + IEEE 754-2019 RNE / `CORE-MATH` <= 0.5 ULP + 确定性 `std.map` | 任意帧被篡改或丢弃均导致 `GFTREC01` 链哈希校验失败关闭 | `Proven`（密码学链） | `+0` |

## 6. 诚实剩余风险边界

依据 Gift 的证明层级诚实规则（[TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md)）与活跃工程缺口台账（[OPEN_GAPS.md](../../OPEN_GAPS.md)），域 D08 明确区分 Gift 今日已证明的能力、尚在进行中的工作以及任何编程语言或形式化验证器都无法消除的极限。

### 6.1 当前工具链与验证成熟度（`v0.2.0`）

1. **完整源码到 Wall-2 VC 降级与 L3/T3 提取（`GAP-V3-01`）**：目前 Lean 4 形式化建立了 **Level 1 / T1** 抽象模型一致性与 **Level 2 / T0** 线常量一致性（`GFC3-v1`、`BackendBisimulation.lean`），`gift-verifier` 在展示程序上核验 `GFC3-v1` 头/摘要/步完整性。将任意临床 `always`/`keep`/`never` 契约全自动降级过 Gate 2–4 机器核验证书，以及编译器与验证器 Crate 的机械化 Rust-to-Lean 提取（**Level 3 / T3**），仍为开放工程交付项。
2. **硬件在环（HIL）与嵌入式目标执行（`GAP-V3-03`、`GAP-V1-01`）**：ARM64 与 RISC-V 64 发射器已在 Linux x86-64 宿主上完成结构核验；在 Class C 生产部署前，仍需在医疗级 Cortex-M / RISC-V / ARM64 目标上完成带实测最坏执行时间（WCET）与栈高水位的持续原生 HIL 执行。
3. **生产审计持久化（`GAP-V3-04`）**：`GFTREC01` 定义了密码学帧格式与链校验，但耐久 WORM（一次写入多次读取）存储、基于 HSM 的 `GSP2` 快照密钥轮换以及实时 SIEM/OTLP 采集器尚需生产 Zone C 集成与运行确认（OQ）。

### 6.2 根本性的数学、物理与临床不可能性

即使拥有完整的 Level 3 认证编译器与经验证固件，仍有五项不可约剩余风险位于信任边界之外：

1. **规范与临床意图差距**：Gift 证明输液内核遵守其书面 `always`/`never` 边界（如 `ordered_rate <= 50`），但无法证明 `50 mcg/(kg*h)` 对某位患有未记录肝功能不全、新型药物相互作用或依据错误临床指南的患者而言在临床上安全。临床安全仍须同行评审药典验证与医师把关。
2. **外部预言机与传感器漂移**：Zone C `Untrusted<T>` 校验保证句法与范围良构性，而非物理真实性。若床旁护士在旧式 EHR 界面中将磅为单位的体重误填入千克字段，或光学气泡传感器/压力传感器发生物理漂移，Zone A 内核收到的便是类型合法但物理虚假的输入。缓解需依靠双通道物理传感器表决、与历史体重增量的合理性交叉检查以及条码给药（BCMA）工作流。
3. **准标识符链接与差分隐私耗尽**：强制结构性 k-匿名（`min_equivalence_class >= k`）与 HIPAA Safe Harbor 剥离在数学上无法阻止持有丰富外部辅助数据集的攻击者实施链接攻击，或对研究数据库发起重复自适应查询。高敏感基因组与罕见病数据集仍需外部法律数据使用协议（DUA）、飞地访问控制与形式化 $(\varepsilon, \delta)$-差分隐私预算计账。
4. **硬件、硅片与电磁故障**：单粒子翻转（SEU）、欠压、泵管路机械阻塞、步进电机堵转与 CPU 勘误表可在物理层破坏软件级不变量。IEC 62304 Class C 器械 MUST 将经验证固件与独立硬件看门狗、双 MCU 锁步或监控电路、物理流量传感器及 IEC 60601-1 电气/EMC 合规性配对使用。
5. **不可替代监管认证**：`GFTSPAN1`、`GFC3-v1` 与 `GFTREC01` 提供可显著降低审计摩擦的机器可核验技术证据，但不能替代 ISO 14971 风险管理、IEC 62366 可用性/人因工程、临床试验、HIPAA 商业伙伴协议（BAA）或正式 FDA 510(k)/PMA/CE 公告机构评审。

## 交叉引用与治理锚点

- **域总览**：[`docs/domains/README.md`](README.md) —— 十大行业 MECE 划分、原语复用矩阵与共享库路线图
- **十大行业零关键字闭合**：[`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) —— 双污点格（`CryptoSecret` vs `PrivacyPhi`）与零关键字库扩展
- **MECE 概念边界宪法**：[`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) —— 双轴包含边界与内在边界规则
- **架构图谱**：[`G29_world_ten_industry_domains.mmd`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) —— `D01`–`D10` 向三区制选择性控制与 Wall-2 TCB 的可视化映射
