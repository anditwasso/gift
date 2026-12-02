> **语言**: [English](../../../../reference/STDLIB_CATALOG.md) | **简体中文**

# Gift 标准库目录（`docs/reference/STDLIB_CATALOG.md`）

| 元数据 | 规范性取值 |
| :--- | :--- |
| **文档范围** | 已交付 63 个 `std.*` 模块及 3 项 Phase B 零关键词库扩展提案的权威参考目录 |
| **已交付清单 SSOT** | [`std/MANIFEST.json`](../../../../../std/MANIFEST.json) · [`crates/gift-runtime/src/std_registry.rs`](../../../../../crates/gift-runtime/src/std_registry.rs) · [`crates/gift-runtime/src/os_runtime.rs`](../../../../../crates/gift-runtime/src/os_runtime.rs) |
| **已交付模块数** | **63** 个内嵌 `.gift` 模块（`27` 个 `ZoneA` + `26` 个 `ZoneB` + `10` 个 `ZoneC`） |
| **扩展提案** | **3** 项 Phase B 库层扩展提案（**尚未交付**于 `std/MANIFEST.json` 或 `STD_MODULES`） |
| **规范性用语** | RFC 2119（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`） |

## 1. 能力位掩码与三区制（Zone A / B / C）治理

每个 `std.*` 模块均分配一个单一 `ZoneTag`（`ZoneA`、`ZoneB` 或 `ZoneC`）以及一个失效封闭的 `CapabilityGate` 需求（`CapFlag`）。在 `CapabilityGate::deny_all()` 下，所有 `ZoneA` 模块（`CapFlag::None`）无条件可访问，而任何受能力门控的 `ZoneB`/`ZoneC` 模块除非在运行时显式授权，否则一律失效封闭拒绝。

### 1.1 `CapFlag` 至 `OsCapabilities` 位掩码映射

`crates/gift-runtime/src/os_runtime.rs` 将运行时 `CapFlag` 授权映射到面向沙箱化宿主执行的 5 位硬件/OS I/O 位掩码（`OsCapabilities`），而非 I/O 宿主策略则由 `CapabilityGate` 直接强制：

| `CapFlag`（`std_registry.rs`） | `OsCapabilities` 位（`os_runtime.rs`） | 位掩码 | 强制作用域 |
| :--- | :--- | :---: | :--- |
| `None` | *（无）* | `0x00` | 纯确定性计算、内存数据结构或沙箱化确定性端口 |
| `AllowNet` | `CAP_BIT_NET_LOOPBACK` (`1 << 0`) | `0x01` | 网络套接字、HTTP/TLS、SQL、分布式 RPC、缓存、事件、发件箱与鉴权端口 |
| `AllowFs` | `CAP_BIT_FS_READ` (`1 << 1`) \| `CAP_BIT_FS_WRITE` (`1 << 2`) | `0x06` | 沙箱化文件系统读写、`io_uring`/IOCP `BufLease` 完成 I/O、对账文件 |
| `AllowClock` | `CAP_BIT_CLOCK_MONOTONIC` (`1 << 3`) \| `CAP_BIT_CLOCK_WALL` (`1 << 4`) | `0x18` | 单调/民用时钟、cron 周期调度与限流器时间查询 |
| `AllowEnv` | *（仅门控策略；5 位 `OsCapabilities` 中为 `0x00`）* | `0x00` | 环境变量、`SIGTERM` 信号协调器与特性开关配置 |
| `AllowSubproc` | *（仅门控策略；5 位 `OsCapabilities` 中为 `0x00`）* | `0x00` | 子进程派生（`deterministic_in_dst = false`） |
| `AllowFfi` | *（仅门控策略；5 位 `OsCapabilities` 中为 `0x00`）* | `0x00` | 经 SVD 验证的 MMIO 寄存器端口（`deterministic_in_dst = false`） |
| `AllowAi` | *（仅门控策略；5 位 `OsCapabilities` 中为 `0x00`）* | `0x00` | 返回 `Untrusted<AgentProposal>` 的外部 AI/LLM 编排 |

### 1.2 行业领域分类（`D01`–`D10`）

标准库映射至十大行业领域（规范跨领域架构图谱见 [`docs/domains/README.md`](../domains/README.md)）：

- 领域 `D01`：金融服务、支付、核心银行与交易系统
- 领域 `D02`：云原生后端、微服务、SaaS 与分布式工作流
- 领域 `D03`：医疗健康、生命科学、临床与受监管隐私系统
- 领域 `D04`：航空航天、汽车、机器人、工业控制与嵌入式系统
- 领域 `D05`：AI/ML 基础设施、智能体编排与科学/GPU 计算
- 领域 `D06`：网络安全、密码学、身份认证（IAM）与供应链完整性
- 领域 `D07`：电子商务、供应链、物流与实时运营
- 领域 `D08`：数据工程、流式分析、搜索与事件平台
- 领域 `D09`：电信、5G/NFV、高速网络、OS/eBPF 与存储引擎/数据库
- 领域 `D10`：交互式 Web、边缘/Wasm、桌面/CLI 工具链与协作应用

## 2. 已交付标准库目录（58 个内嵌模块）

以下全部 **58** 个模块目前均已交付于 `std/`、注册于 [`std/MANIFEST.json`](../../../../../std/MANIFEST.json)，并由 `crates/gift-runtime/src/std_registry.rs::STD_MODULES` 强制校验。

### 2.1 核心族（`std/core/` — 15 个模块，全部为 `ZoneA`）

| # | 模块 | 源码路径 | `ZoneTag` | `CapFlag` / `OsCapabilities` 位 | DST 确定性 | 主要领域 | 职责 |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 1 | `std.core` | `std/core/core.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 核心恒等、序关系与基础不变量 |
| 2 | `std.option` | `std/core/option.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 无空指针的可选值表示 |
| 3 | `std.result` | `std/core/result.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 类型化可恢复错误值 |
| 4 | `std.outcome4` | `std/core/outcome4.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 四态 `Ok`/`Fail`/`Cancel`/`Halt` 结果代数 |
| 5 | `std.num` | `std/core/num.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 受检定宽整数算术 |
| 6 | `std.math` | `std/core/math.gift` | `ZoneA` | `None` (`0x00`) | 是 | D04, D05, D08, D09 | 确定性数学原语 |
| 7 | `std.decimal` | `std/core/decimal.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D03, D07 | 精确固定标度 `Decimal<S<=18>` 算术 |
| 8 | `std.unit` | `std/core/unit.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D03, D04, D09 | SI 量纲单位代数 |
| 9 | `std.str` | `std/core/str.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 经 UTF-8 校验的字符串操作 |
| 10 | `std.bytes` | `std/core/bytes.gift` | `ZoneA` | `None` (`0x00`) | 是 | D06, D08, D09, D10 | 不可变字节切片与缓冲区工具 |
| 11 | `std.cmp` | `std/core/cmp.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 全序与相等性见证 |
| 12 | `std.hash` | `std/core/hash.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D06, D08, D09 | 域分离 SHA-256 与 BLAKE3 哈希 |
| 13 | `std.fmt` | `std/core/fmt.gift` | `ZoneA` | `None` (`0x00`) | 是 | D02, D04, D09, D10 | 确定性有界文本格式化 |
| 14 | `std.slice` | `std/core/slice.gift` | `ZoneA` | `None` (`0x00`) | 是 | D04, D05, D09, D10 | 带边界检查的连续切片视图 |
| 15 | `std.iter` | `std/core/iter.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01–D10 | 确定性拉取迭代组合子 |

### 2.2 数据族（`std/data/` — 17 个模块：8 个 `ZoneA`、9 个 `ZoneB`）

| # | 模块 | 源码路径 | `ZoneTag` | `CapFlag` / `OsCapabilities` 位 | DST 确定性 | 主要领域 | 职责 |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 16 | `std.vec` | `std/data/vec.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D05, D08, D10 | 带 Perceus 复用的可增长堆向量 |
| 17 | `std.map` | `std/data/map.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01, D02, D07, D08 | 确定性有序映射（零 `HashMap` 熵） |
| 18 | `std.set` | `std/data/set.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D06, D07, D08 | 确定性有序集合 |
| 19 | `std.bounded` | `std/data/bounded.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D04, D09 | 零分配固定容量 `BoundedVec`/`Map`/`Set` |
| 20 | `std.queue` | `std/data/queue.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D07, D08, D09 | 有界 FIFO 工作队列 |
| 21 | `std.ring` | `std/data/ring.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D04, D09 | 无等待固定容量环形缓冲区 |
| 22 | `std.json` | `std/data/json.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D03, D05, D07, D10 | 带深度限制的严格 RFC 8259 JSON 编解码器 |
| 23 | `std.cbor` | `std/data/cbor.gift` | `ZoneA` | `None` (`0x00`) | 是 | D04, D06, D08, D09 | 规范 `GFCBOR1` RFC 8949 CDE 线缆编解码器 |
| 24 | `std.csv` | `std/data/csv.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01, D03, D07, D08 | 流式 RFC 4180 CSV 解析器 |
| 25 | `std.uuid` | `std/data/uuid.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01, D02, D03, D07 | 确定性 UUIDv7/UUIDv4 标识符 |
| 26 | `std.time` | `std/data/time.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | 是 | D01, D02, D03, D07, D09 | 单调与民用时间戳 |
| 27 | `std.duration` | `std/data/duration.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D04, D09 | 受检纳秒时长算术 |
| 28 | `std.tz` | `std/data/tz.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01, D02, D03, D07 | 固定版本 IANA 时区数据库转换 |
| 29 | `std.semver` | `std/data/semver.gift` | `ZoneA` | `None` (`0x00`) | 是 | D02, D06, D10 | 语义化版本 2.0.0 解析与比较器 |
| 30 | `std.data.bitemporal` | `std/data/bitemporal.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D05, D08 | 纯有效时间 × 事务时间双时态记录代数 |
| 31 | `std.data.hold` | `std/data/hold.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D05, D09 | 线性 `HoldLease<Q>` 托管/库存预留令牌 |
| 32 | `std.data.crdt` | `std/data/crdt.gift` | `ZoneA` | `None` (`0x00`) | 是 | D02, D09, D10 | 纯并半格 CRDT（G-Counter、LWW、HLC） |

### 2.3 系统与数学族（`std/sys/` — 16 个模块：3 个 `ZoneA`、5 个 `ZoneB`、8 个 `ZoneC`；`std/math/` — 1 个模块：`ZoneA`）

| # | 模块 | 源码路径 | `ZoneTag` | `CapFlag` / `OsCapabilities` 位 | DST 确定性 | 主要领域 | 职责 |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 30 | `std.io` | `std/sys/io.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | 是 | D02, D08, D09, D10 | 具效应字节流读写器 |
| 31 | `std.fs` | `std/sys/fs.gift` | `ZoneC` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | 是 | D02, D08, D09, D10 | 受能力门控的文件系统操作 |
| 32 | `std.path` | `std/sys/path.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D06, D09, D10 | 归一化跨平台路径操作 |
| 33 | `std.env` | `std/sys/env.gift` | `ZoneC` | `AllowEnv`（仅门控，`0x00`） | 是 | D02, D06, D10 | 受能力门控的环境变量 |
| 34 | `std.net` | `std/sys/net.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D02, D06, D09 | 受能力门控的 TCP/UDP 套接字 |
| 35 | `std.http` | `std/sys/http.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D05, D07, D10 | 结构化 HTTP/1.1-2-3 客户端与服务端端口 |
| 36 | `std.tls` | `std/sys/tls.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D03, D06, D09 | 恒定时间 TLS 1.3 传输安全 |
| 37 | `std.crypto` | `std/sys/crypto.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D03, D06, D09 | 恒定时间 `.text.gift_ct` 密码学原语 |
| 38 | `std.secret` | `std/sys/secret.gift` | `ZoneA` | `None` (`0x00`) | 是 | D01, D03, D06, D09 | 带 `SecretArena` 清零的无干扰 `Secret<T>` |
| 39 | `std.sync` | `std/sys/sync.gift` | `ZoneB` | `None` (`0x00`) | 是 | D04, D05, D08, D09 | 不交 Fork-Join 与结构化通道 |
| 40 | `std.async_io` | `std/sys/async_io.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | 是 | D01, D08, D09 | 零 `Pin` 线性 `BufLease` 完成 I/O |
| 41 | `std.signal` | `std/sys/signal.gift` | `ZoneC` | `AllowEnv`（仅门控，`0x00`） | 是 | D02, D09, D10 | 专用 `SIGTERM` 协调器与静默排空 |
| 42 | `std.process` | `std/sys/process.gift` | `ZoneC` | `AllowSubproc`（仅门控，`0x00`） | 否 | D02, D06, D10 | 受能力门控的子进程派生 |
| 43 | `std.wasm` | `std/sys/wasm.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D06, D09, D10 | 沙箱化 `Wasm-Det` 模块宿主端口 |
| 44 | `std.mmio` | `std/sys/mmio.gift` | `ZoneC` | `AllowFfi`（仅门控，`0x00`） | 否 | D04, D09 | 经 SVD 验证的嵌入式 MMIO 寄存器端口 |
| 45 | `std.sys.privacy` | `std/sys/privacy.gift` | `ZoneA` | `None` (`0x00`) | 是 | D02, D03, D08 | 用途绑定 `PrivacyPhi` 数据衰减包装器 |
| 46 | `std.math.tensor` | `std/math/tensor.gift` | `ZoneA` | `None` (`0x00`) | 是 | D04, D06, D07 | 静态定形带边界检查的张量代数 |

### 2.4 分布式与应用族（`std/dist/` — 14 个模块：12 个 `ZoneB`、2 个 `ZoneC`）

| # | 模块 | 源码路径 | `ZoneTag` | `CapFlag` / `OsCapabilities` 位 | DST 确定性 | 主要领域 | 职责 |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 45 | `std.sql` | `std/dist/sql.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D03, D07, D08 | 带污点防御的参数化 SQL 查询端口 |
| 46 | `std.tx` | `std/dist/tx.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D03, D07 | 线性 `Db.Tx` 事务作用域 |
| 47 | `std.events` | `std/dist/events.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D02, D07, D08, D09 | CloudEvents/`GFCBOR1` 类型化事件信封 |
| 48 | `std.outbox` | `std/dist/outbox.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D07, D08 | 带 `DISPATCHING` 栅栏的事务性收件箱/发件箱 |
| 49 | `std.auth` | `std/dist/auth.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D01, D02, D03, D06, D10 | 编译期 `Principal`/`TenantCap` 鉴权证明 |
| 50 | `std.cron` | `std/dist/cron.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | 是 | D01, D02, D07, D08 | 时区安全的民用周期调度器 |
| 51 | `std.cache` | `std/dist/cache.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | 是 | D02, D07, D08, D09 | 有界确定性缓存端口 |
| 52 | `std.ratelimit` | `std/dist/ratelimit.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | 是 | D01, D02, D06, D09 | 令牌桶与 GCRA 限流器 |
| 53 | `std.flags` | `std/dist/flags.gift` | `ZoneB` | `AllowEnv`（仅门控，`0x00`） | 是 | D02, D07, D10 | 类型化特性开关求值 |
| 54 | `std.observe` | `std/dist/observe.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01–D10 | W3C TraceContext 与 `Secret`-安全结构化跨度 |
| 55 | `std.reconcile` | `std/dist/reconcile.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | 是 | D01, D07, D08 | 三方账本对账 Saga |
| 56 | `std.ai` | `std/dist/ai.gift` | `ZoneC` | `AllowAi`（仅门控，`0x00`） | 是 | D02, D03, D05, D10 | `Untrusted<AgentProposal>` AI 编排端口 |
| 57 | `std.ui` | `std/dist/ui.gift` | `ZoneB` | `None` (`0x00`) | 是 | D02, D03, D07, D10 | Pass-5 签名因果 DAG UI 原语 |
| 58 | `std.test` | `std/dist/test.gift` | `ZoneB` | `None` (`0x00`) | 是 | D01–D10 | 单元、属性、模糊、基准与 DST 测试端口 |

## 3. 标准库扩展提案（Phase B — 尚未交付）

> **严格诚实边界**：Phase A（`std.data.bitemporal`、`std.data.hold`、`std.data.crdt`、`std.sys.privacy`、`std.math.tensor`）现已交付于 `std/MANIFEST.json`（共计 `63` 个模块）。以下列出的 **3** 个 Phase B 模块仍为由行业领域 D01–D10 驱动的**拟议零关键词库层契约**。实现其中任何模块 `MUST` 新增 **+0 全局关键词**与 **+0 Wall 2 TCB crate**，严格作为 Tier 1 库 `.gift` 模块与 `port` 契约落地，并附带 `port Sim` DST 覆盖。

| 提案 | 拟议目标路径 | 拟议 `ZoneTag` | 拟议 `CapFlag` / `OsCapabilities` | 主要领域 | 零关键词库契约与核心原语 |
| :--- | :--- | :---: | :--- | :--- | :--- |
| **`std.dist.search`** | `std/dist/search.gift` | `ZoneC`（端口）/ `ZoneB`（规划器） | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | D02, D05, D07, D08 | 混合词法/向量搜索端口，返回带有限 `within` 延迟与结果计数预算的 `Untrusted<SearchHit>` 分页；零原始查询字符串拼接。 |
| **`std.dist.analytics`** | `std/dist/analytics.gift` | `ZoneB` | `AllowNet` (`0x01`) 或 `AllowFs` (`0x06`) | D01, D02, D07, D08 | 增量 OLAP 与有界窗口流式聚合（DBSP 风格增量算子），具备确定性固定顺序归约与 `Outcome4` 背压。 |
| **`std.dist.cdc`** | `std/dist/cdc.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | D01, D02, D08, D09 | 变更数据捕获（CDC）流端口，携带单调 LSN/偏移游标、`fence_token` 序与面向幂等重放的 `GFCBOR1` 事件信封。 |
