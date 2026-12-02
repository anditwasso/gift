> **语言**: [English](../../../../domains/README.md) | **简体中文**

# Gift Core v1.0 领域架构图集（`D01`–`D10`）

| 元数据 | 规范 |
| :--- | :--- |
| **文档角色** | 行业领域架构（`D01`–`D10`）的权威 MECE 总索引 |
| **语言基线** | Gift Core v1.0（冻结的 **21 词**严格 LL(1) 文法：`17` 全局、`2` 上下文、`2` 仅循环） |
| **表面关键字增量** | 跨全部 10 个行业领域 **`+0` 全局关键字**、**`+0` 上下文关键字**、**`+0` 语法产生式** |
| **Wall 2 TCB 增量** | **`+0` crate**、**`+0` SLOC**、**`0` 外部依赖**（复用现有 15 crate Gift 工作区 Wall-2 独立可信计算基（TCB）） |
| **规范性锚点** | [`llms-spec.txt`](../../../../../llms-spec.txt) · [`ARCHITECTURE.md`](../../../../../ARCHITECTURE.md) · [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) · [`spec/README.md`](../../../../../spec/README.md) · [`std/MANIFEST.json`](../../../../../std/MANIFEST.json) |

## 1. MECE 十大计算行业领域划分（`D01`–`D10`）

Gift Core v1.0 建立在**选择性控制**原则之上：极简正交代数核心配合严格三区制（Zone A / B / C）隔离（`Zone A <: Zone B <: Zone C`）与物理隔离的 Wall-2 独立可信计算基（TCB）。Gift 不堆砌行业专用关键字或临时编译器扩展，而是将现代软件工程的十大核心行业划分为**相互独立、完全穷尽（MECE）**的领域蓝图，全部干净降级到同一冻结 21 词表面与现有 15 crate Wall 2 验证器上。

| 编号 | 领域规范 | 覆盖的 MECE 子域 | 主三区划分 | 复用的现有 Wall 2 门禁 | 关键字 / Wall 2 增量 |
| :---: | :--- | :--- | :--- | :--- | :---: |
| **`D01`** | [金融、支付、清算、资金管理与复式账本](../../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | 零售/批发支付、复式账本、多币种 FX 与资金管理、ISO 20022/SWIFT/ACH 清算、风控/保证金/托管、双时态会计与三方对账 | Zone A 守恒与 `Dec128`；Zone B `PersistedCPS`、`std.tx`、`std.outbox`、CALM 分片；Zone C PostgreSQL/TigerBeetle/支付通道 | `gift-tcb-core`（`FARKAS_I256`、`RES_CONS`）、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D02`** | [云后端、SaaS、分布式微服务、搜索、OLAP 与 CDC](../../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | 多租户 SaaS API、AuthN/AuthZ/ReBAC（`TenantCap`/`ZedToken`）、收件箱/发件箱与 Saga（`R1`–`R8`）、缓存/限流/特性开关、日历 Cron 与持久化工作流、搜索/OLAP/CDC 三联体系 | Zone A 策略、RRF 与限流数学；Zone B `PersistedCPS`、`std.outbox`、`std.cron`、`std.reconcile`；Zone C HTTP/gRPC/SQL/搜索/OLAP/CDC 成熟轮子 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens` | `+0` / `+0` |
| **`D03`** | [密码学、安全、语言安全（LangSec）、后量子与隐私合规](../../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | 恒定时间原语（`.text.gift_ct`）、PQC 与密码敏捷性（`ML-KEM`/`ML-DSA`）、LangSec 协议解析器、IAM/KMS/HSM 生命周期、供应链（SLSA/SBOM/6 路 DDC）、ZK 见证接缝、GDPR 加密销毁 PITR | Zone A `std.crypto`、`std.secret`、全识别器；Zone B `SecretArena`、`OsIoHost`、PITR 锁；Zone C HSM/KMS/TEE、`aws-lc-rs`、`rustls`、FFI 隔离阶梯 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mpk-x86`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D04`** | [嵌入式、实时、汽车、航空航天与机器人（安全关键）](../../../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) | 裸机 `#![no_std]` MCU/RTOS、SVD 锁定 MMIO 安全、SRP 优先级天花板可调度性、硬实时控制环（PID/MPC/Kalman）、CAN-FD/ARINC-429/MAVLink/DDS 成帧、ISO 26262/DO-178C/IEC 61508 打包 | Zone A 零分配控制核（`StaticDoubleBuf`、`std.unit`）；Zone B 有界队列与 SPSC 环形缓冲区；Zone C `embedded-hal`、RTIC/Embassy、`std.mmio` | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mach-{rv64,a64}`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp` | `+0` / `+0` |
| **`D05`** | [电商、供应链、物流、酒旅预订、ERP 与双时态企业系统](../../../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) | 库存/座位/配额预留（`HoldLease<Q>`）、双时态企业数据、订单到收款与多仓 Saga、地理空间与路由运动学、分层定价/税费/促销、全球化 i18n/l10n/CLDR | Zone A 线性预留、双时态拆分、定价分层、SI 运动学；Zone B `PersistedCPS`、`std.cron`、`std.outbox`、CALM 托管；Zone C ERP/WMS/GDS/ICU4X 端口 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens` | `+0` / `+0` |
| **`D06`** | [科学计算、AI/ML 张量系统与流式数据工程](../../../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) | 确定性仿真（`TotalF64`/`CORE-MATH`/区间）、编译期形状类型张量、AI/ML 推理与智能体气闸（`Untrusted<AgentProposal>`）、GPU SPIR-V 与 AVX2/NEON SIMD、DBSP/Arrow/Parquet 流处理 | Zone A `TotalF64`、`SiDim`、形状契约、AI 策略门禁、SPIR-V/SLP 内核；Zone B `PersistedCPS`、`SimLlm`、`BufLease`；Zone C ONNX/vLLM/GPU/Arrow 驱动 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-gpu-spirv` | `+0` / `+0` |
| **`D07`** | [游戏引擎、实时仿真、空间/CAD 3D 与音视频 DSP](../../../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) | 确定性帧同步与回滚网络代码（`GSP2`/`GFTREC01`）、SoA ECS 与代际竞技场（`FrozenTopologyArena`）、硬实时音视频 DSP、SPIR-V/WebGPU/Wasm-Det 与空间/CAD 3D | Zone A 零分配 tick/ECS/DSP/CAD 内核（`never: CowClone`）；Zone B `BufLease` 资源流式加载、`port Atomic` SPSC 环、回滚网络；Zone C Vulkan/Metal/WebGPU/cpal | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-gpu-spirv`、`gift-mk-mach-wasm` | `+0` / `+0` |
| **`D08`** | [医疗健康、医疗器械、临床安全与生命科学](../../../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) | PHI 隐私与知情同意治理（`Phi<T, Purpose>`）、临床剂量与输液安全（`mg/(kg*h)`、BSA `m^2`）、HL7 FHIR/DICOM LangSec 互操作、IEC 62304 Class C / FDA 510(k) 固件、临床试验与基因组可复现性 | Zone A 给药/告警核、`std.unit`、`Phi<T, P>`；Zone B `by ConsentPort, AuditPort`、`GSP2`、`GFTREC01`、`EpochLens`；Zone C FHIR/DICOM/EHR 与 `std.mmio` 端口 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D09`** | [电信、5G/NFV、高速网络、操作系统/eBPF 与存储引擎](../../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | 线速 L2–L7 与 5G UPF/DPDK/XDP/eBPF 数据面、`O_DIRECT`/`io_uring` WAL/B+Tree/LSM/MVCC 存储引擎、Raft/Paxos/VR 共识与 Jepsen DST、内核/VMM/Hypervisor 隔离 | Zone A 报文解析器、B+Tree/WAL/Raft 纯迁移；Zone B `BufLease<S, 4096>`、`OrphanDmaTable`、`Ring_Wal`、`CausalFrame` DST；Zone C DPDK/AF_XDP/`io_uring`/KVM/MPK | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mpk-x86`、`gift-mk-mmio-svd`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D10`** | [本地优先协作应用、响应式 UI/Wasm、移动/边缘、媒体与开发者工具](../../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) | 本地优先 CRDT（LWW/RGA/Merkle-CRDT）、签名因果 DAG UI 与 `<16 KiB` Wasm-Det（`std.ui`）、移动/边缘 `PersistedCPS` 与 SQLite WAL、沙箱媒体/PDF 流水线、增量 LSP 3.17 / MCP 2.0 开发者工具 | Zone A CRDT 合并、`O(viewport)` UI 数学、容器边界、`GFI2-GUA`；Zone B 反熵同步、`GSP2` 挂起/恢复、`BufLease` 媒体；Zone C DOM/WebGPU/SwiftUI/SQLite/FFmpeg | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mach-wasm`、`gift-mk-epoch-lens` | `+0` / `+0` |

### 边界互斥性与集合完备性

每一项架构关注点都有且仅有一个权威领域归属者，确保跨边界规范绝不相互矛盾：

* **资金守恒 vs. 商业守恒 vs. 临床守恒**：复式清算与多币种结算归属 **D01**；库存稀缺、定价分层与双时态 ERP 归属 **D05**；治疗剂量窗口与临床安全归属 **D08**。
* **密码保密 vs. 合规隐私**：恒定时间 `.text.gift_ct` 原语、PQC、HSM/KMS 与 LangSec 协议识别归属 **D03**；用途限定的临床 `Phi<T, Purpose>` 治理归属 **D08**；多租户 SaaS ReBAC 与 GDPR CDC 加密销毁归属 **D02**（复用 D03 的密钥销毁原语）。
* **内核/报文/存储 vs. 云/SaaS vs. 客户端/边缘**：线速网络、`io_uring` 存储引擎、Raft 共识与 VMM 隔离归属 **D09**；多租户云服务、搜索、OLAP 与 CDC 归属 **D02**；本地优先 CRDT、浏览器 Wasm、移动端生命周期、媒体编解码与 IDE/MCP 工具归属 **D10**。
* **安全关键嵌入式 vs. 交互式仿真 vs. 科学/AI 计算**：硬实时 MCU/RTOS、SVD MMIO 与 SRP 可调度性归属 **D04**；ECS、回滚网络代码、音频 DSP 与 CAD/渲染归属 **D07**；数值/张量仿真、AI 智能体气闸、GPU SPIR-V 与 DBSP 流计算归属 **D06**。

## 2. 跨领域原语复用矩阵

下表展示了 11 项正交的 Gift Core v1.0 原语如何在零领域专用语法的前提下服务全部十大行业。图例：**P** = 核心架构支柱；**S** = 支撑能力；`—` = 关键路径非必需。

| Gift 核心原语 | `D01` 金融 | `D02` 云 | `D03` 安全 | `D04` 嵌入式 | `D05` ERP | `D06` AI/科学 | `D07` 游戏/DSP | `D08` 医疗 | `D09` 网络/存储 | `D10` UI/边缘 | 主要强制机制 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **`Decimal`（`std.decimal` / `Dec128`）** | **P** | S | — | S | **P** | S | S | **P** | — | S | 精确十进制标度（`<= 18`）、显式舍入（`HalfEven`/`Floor`/`Trunc`）、零浮点漂移 |
| **`Unit`（`unit` / `std.unit` $\mathbb{Z}^7$）** | **P** | — | — | **P** | **P** | **P** | **P** | **P** | S | S | 名义货币/临床单位与 $\mathbb{Z}^7$ SI 指数代数（`always` / `G_const`） |
| **`Outcome4`（`OK ⊑ FAIL ⊑ CANCEL ⊑ HALT`）** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | 24B `GFABI1` 严重度半格、Panic 防火墙、冻结 `ArithFault 0x0010..0x0015` |
| **`CapVec5`（`Copy`/`Send`/`Codec`/`Persisted`/`PureFrozen`）** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | **P** | `JPI_5` 自动推断五轴格 + 6 道静态执行边界门禁 |
| **双污点（`CryptoSecret` vs. `PrivacyPhi`）** | **P** | **P** | **P** | S | S | S | — | **P** | **P** | S | $\mathcal{L}_{\text{CT}}$（`Secret<T>` -> `.text.gift_ct`）与 $\mathcal{L}_{\text{PHI}}$（`Phi<T, P>` -> `by ConsentPort, AuditPort`）严格解耦 |
| **`PersistedCPS`（`GSP2` + `GFTREC01`）** | **P** | **P** | S | — | **P** | **P** | S | **P** | S | **P** | Gate 1 `Persisted(T) => Codec(T) && Send(T)`、`BLAKE3_keyed` MAC 快照、回放轨迹 |
| **`BufLease<S, N>`（线性 $\Box_1$ + `OrphanDmaTable`）** | S | S | S | **P** | — | **P** | **P** | S | **P** | **P** | 零 `Pin` 完成型 I/O（`io_uring`/IOCP）、恰好一次线性性（`Tier L-Adj`）、DMA 释放后使用防护 |
| **`CALM`（无协调单调 + 纪元屏障）** | **P** | **P** | — | — | **P** | **P** | — | — | **P** | **P** | 本地托管配额、免共识 Z-set/CRDT 合并；显式 `EpochLens`/围栏屏障 |
| **`AARA / Calf`（`within` + `FARKAS_I256` / `RES_CONS`）** | **P** | S | S | **P** | **P** | **P** | **P** | **P** | **P** | **P** | 5D 成本幺半群（$\mathbb{C}_{\text{add}} \times \mathbb{C}_{\max}$）、Gate 1 线性成本证明、Gate 2 `<= 16 KiB` 栈界 |
| **`G_CT`（`Wall 2C v2` / `gift-mk-crypto-ct`）** | **P** | S | **P** | S | S | S | — | **P** | **P** | S | `.text.gift_ct` 隔离、`G-CT-1..4` 寄存器/内存污点、7 步尾声清零、`DIT`/`DOITM`/`Zkt` |
| **`Wasm-Det / SPIR-V`（`mach-wasm` / `gpu-spirv`）** | S | S | **P** | S | — | **P** | **P** | S | **P** | **P** | `< 16 KiB` 确定性 Wasm 客户端与 SFI 沙箱；SPIR-V 1.6 结构化 CFG 与一致屏障 |

## 3. 跨领域共享库扩展路线图

对全部十大行业的压力测试揭示了 7 项跨多领域复用的高杠杆抽象。以下每一项扩展均严格设计为构建在 Gift Core v1.0 冻结 21 词文法之上的增量 **Zone A/B/C 标准库或生态 crate**（`+0` 新全局关键字、`+0` Wall 2 TCB SLOC）：

| 扩展模块 / 类型 | 定义锚点 | 消费领域 | 分区归属 | 核心代数与安全不变量 |
| :--- | :--- | :--- | :--- | :--- |
| **`Bitemporal<T>`** | `D05`（§3.1）、`D01`（§1.6） | `D01`、`D05`、`D08` | Zone A 代数 + Zone B `std.tx` | 半开区间 `[valid_from, valid_to) × [tx_from, tx_to)` 满足 `QF_LIA` 不重叠、追加写 `tx_time` 单调性与三路追溯拆分重述 |
| **`HoldLease<Q>`** | `D05`（§3.2）、`D01`（§2.1） | `D01`、`D05`、`D09` | Zone A 线性（`q = 1`）+ Zone B `std.cron` | 恰好一次线性预留令牌（`available + held + committed == total_stock`），仅能经 `commit_hold`、`release_hold` 或 `expire_hold` 消解 |
| **`Phi<T, Purpose>`** | `D08`（§3.1） | `D08`、`D02`、`D03`、`D05` | Zone A 包装 + Zone B `by ConsentPort, AuditPort` | 私有 `_payload`（`E-VIS-PRIVATE-FIELD`）、省略原始 `Codec`（`E-CAP-NO-CODEC`）、用途校验最小必要投影、k-匿名门禁、与 `G_CT` 零冲突 |
| **`Tensor<T, Shape>` / `TensorView<T, R>`** | `D06`（§2.2） | `D06`、`D04`、`D07`、`D08` | Zone A 形状/步幅契约 + Zone B/C 缓冲区 | 常量泛型 `G_const` 静态分块 + 秩参数化 `TensorView<T, R>`，配合八角形 $\mathcal{I}_{\text{Oct}}$ 边界消解与 `TotalF64` 确定性 |
| **`std.search` / `std.analytics` / `std.cdc`** | `D02`（§1.6） | `D02`、`D01`、`D05`、`D06`、`D08` | Zone A RRF/围栏数学 + Zone B/C 轮子适配器 | `StaleView<Untrusted<T>>` OLTP 气闸、确定性 `ScaledI64` 混合 RRF、基于 `GFCAS2` 的流式 Arrow/Parquet、带 `shred_lsn` GDPR 墓碑的双通道 CDC |
| **`Crdt<S>`（`LWW` / `RGA` / `Merkle-CRDT`）** | `D10`（§1.1） | `D10`、`D02`、`D05`、`D09` | Zone A 半格合并 + Zone B 反熵同步 | 确定性 HLC `(hlc_ts, replica_id)` 全序、结合/交换/幂等 `join`、BLAKE3 `CAUSAL-M64\0` Merkle-DAG 同步、非单调 GC 显式纪元屏障 |
| **`PageLease<4096>`（`BufLease<S, 4096>`）** | `D09`（§3.1） | `D09`、`D06`、`D07`、`D10` | Zone B 线性（`Tier L-Adj`）+ Zone C `O_DIRECT` 池 | 4096 字节页对齐 `Idle -> Submitted -> Completed` 线性状态机，配合 `OrphanDmaTable` 取消排空与 `Ring_Wal` `NoCancelRegion` 持久化隔离 |

### 分阶段交付

1. **阶段 A — 纯 Zone A 代数库（`std.core` / `std.finance` / `std.health` / `std.crdt`）**：以纯 `#![no_std]` `.gift` 模块形式交付 `Dec128` + `RoundingMode`、`Bitemporal<T>`、`HoldLease<Q>`、`Phi<T, Purpose>`、`TensorView<T, R>` 与 `Crdt<S>`，由 `GFC3-v1` 线性算术与线性所有权证明支撑。
2. **阶段 B — Zone B/C 流处理、存储与云三联体系（`std.search`、`std.analytics`、`std.cdc`、`PageLease<4096>`）**：在 `S1 GFPORT1` 与 `Untrusted<T>` / `StaleView<T>` 气闸之后绑定成熟轮子优先的 Zone C 提供方（`tantivy`、`duckdb`/`arrow`/`parquet`、`pgoutput`、`io_uring`/IOCP），并配备 `GFTREC01` 确定性仿真测试（DST）套件。
3. **阶段 C — 端到端认证闭环（与 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) 对齐）**：闭合跨 Wall 2 Gates 2–4 的任意契约验证条件降级（`GAP-V3-01`）、非 x86_64/HIL 原生执行（`GAP-V3-03`、`GAP-V1-01`）、生产级 `gift-ops` 采集器（`GAP-V3-04`）以及机械化 `T2.5`（`L2.5`）Charon/Aeneas Rust-to-Lean TCB 提取。
