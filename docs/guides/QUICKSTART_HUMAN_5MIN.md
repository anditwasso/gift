---
doc_id: GUIDE-QUICKSTART-HUMAN-5MIN
title: Gift 5 分钟上手与渐进实战教程
diataxis_quadrant: tutorial
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# Gift 5 分钟上手与渐进实战教程

> **阅读预期**：本教程面向系统与业务开发者，用 5 分钟跑通 Gift 的核心开发闭环——从安装工具链、物理量纲纯函数与 4 条日常命令，到 Zone A 可验证状态机、四阶段闭环命令流（`spec-trace` → `evidence-gate` → `build` → `feedback-ingest`）、Zone B 单一装配根与存量工程迁移，再到常驻 IDE LSP。所有 `.gift` 示例均严格遵循冻结的 P-1 22 词表层规范（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）。

## 0. Step 0：安装或源码构建 `giftc 0.1.0`

在开始第一个 `.gift` 程序前，先克隆仓库并通过纯 Python 静态预检（无需安装 Rust/Lean 编译器即可执行全部 8 项静态门禁），或直接构建安装 `giftc 0.1.0` 命令行编译器与独立 Wall 2 核验器 `gift-verifier`（要求仓库 [`rust-toolchain.toml`](../../rust-toolchain.toml) 所固定的 Rust 工具链 / Edition 2024）：

```bash
# 克隆规范仓库并执行纯 Python 零外部依赖静态预检（8/8 门禁，无需编译）
git clone https://github.com/gift-lang/gift.git
cd gift
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all

# 方式 A：运行仓库根目录安装脚本（自动检测环境并安装 giftc）
./scripts/install.sh

# 方式 B：使用 Rust 2024 工具链从本仓库源码构建全工作区或安装 giftc
cargo build --workspace --locked
cargo install --path crates/gift-cli
```

安装完成后，运行版本与环境自检命令确认工具链就绪：

```bash
giftc --version
giftc doctor
```

## 1. 第 1 分钟：30 秒看懂 Gift 是什么

Gift 是一门**面向意图控制与静态证明的通用系统编程语言**：开发者只需以最小语法写清核心逻辑、物理/领域量纲与必须成立的不变量，单主干编译器在编译期完成类型、效应、借用与不变量证明，并默认编译为**零开销、零 `unsafe`（`#![forbid(unsafe_code)]`）、零告警**的 Rust 2024 成品代码。

| 在 `.gift` 源码中声明 | 编译器默认完成的推导与验证 |
| :--- | :--- |
| 物理与领域量纲（`unit`）、数据记录与和类型（`type`） | 生成 `#[repr(transparent)]` 零开销量纲新类型与 1 字节 `#[repr(u8)]` 枚举 |
| 不可变绑定（`bind`）、扁平前置守卫（`check ... else .Variant`） | 自动完成局部类型推导、MVS-2A 零拷贝借用（`&[T]`/`&str`）与冗余 `.clone()` 消除 |
| 状态实体与不变量（`type` / `always` / `keep` / `never`） | 3 层 SMT + 独立 Wall 2 核验后，将已证无溢出算术擦除为无分支 `wrapping_*` |
| 外部能力接口（`port`）与单一装配根（`gift.toml` `[bind]`） | 零 `async/await` 染色，按实际效应行自动生成最小特性的隐藏 `.gift-build/Cargo.toml` |

在开始编写代码前，先明确 Gift 的三区架构模型：

- **Zone A（纯确定性核）**：零堆分配、零 I/O、静态证明不变量，默认编译为 `#![forbid(unsafe_code)]` Rust 2024（并可按需发射 `#![no_std]` 且静态栈 `<= 16 KiB` 的嵌入式核心）。
- **Zone B（服务编排层）**：通过 `port` 与外部存储、遥测管线、网络接口交互，所有跨边界调用统一返回四态 `Outcome<T, E>`（`Ok` / `Fail` / `Cancel` / `Halt`）。
- **Zone C（外部宿主与存量适配层）**：直接复用成熟 Rust 生态与存量系统，由 `catch_unwind` Panic 防火墙与污点校验隔离，不污染核心逻辑。

## 2. 第 2 分钟：第一个程序（5 行 `Hello World` + 物理量纲与纯函数）

### 5 行 `Hello World`（`std.console.Console`）

Gift 将终端 I/O 显式收敛为 Zone C 能力端口 `std.console.Console`（完整示例见 [`00_hello_console.gift`](../../examples/basics/00_hello_console.gift)）：

```gift
bind std.console.Console

fn main() -> Outcome<(), Text> ! Console {
  Console.write_line("Hello, Gift!")?
  Console.write_err("debug: started")?
}
```

> **关于浮点字面量与 `TotalF64` 双向收窄**：Zone A/B 默认使用精确整数与 `Decimal`；当在 Zone B/C 数值计算中显式标注 `TotalF64` 时，双向类型推导会自动收窄上下文中的浮点字面量（例如 `bind x: TotalF64 = 0.0` 后直接书写 `x + 3.14`），无需为每个字面量重复包裹构造器。

### 物理量纲 + 纯函数 + `check ... else .Variant`

在工作区新建 `src/sensor_guard.gift`，使用 Gift 的基础组合：物理量纲声明（`unit Millis`、`unit Celsius`）、不可变绑定（`bind`）、扁平早退守卫（`check ... else .Variant`）与值流管道（`|>`），实现一个温度传感器的采样新鲜度与阈值校验函数。

```gift
// src/sensor_guard.gift
unit Millis
unit Celsius

type SensorError = StaleSample | Overheat

type ThermalReading(
  temp: Celsius,
  age: Millis,
  margin: Celsius,
)

fn check_thermal_window(
  temp: Celsius,
  age: Millis,
  max_temp: Celsius,
  max_age: Millis,
) -> Result<ThermalReading, SensorError> {
  check age >= 0 && age <= max_age else .StaleSample
  check temp <= max_temp else .Overheat

  bind margin = max_temp - temp
  .Ok(ThermalReading(temp: temp, age: age, margin: margin))
}

fn is_valid_temp(x: Int) -> Bool {
  x >= -40 && x <= 125
}

fn to_deci_celsius(x: Int) -> Int {
  x * 10
}

fn sum_valid_deci_celsius(xs: List<Int>) -> Int {
  xs
    |> filter(is_valid_temp)
    |> map(to_deci_celsius)
    |> sum
}

fn main() -> Int {
  bind sample = [24, -60, 38, 150, 31]
  sum_valid_deci_celsius(sample)
}
```

几点核心语法约定：

- **零分号、零 `@` 注解、零块注释**：语句按确定性换行结束，注释统一使用 `//`。
- **编译期量纲隔离**：`Celsius` 与 `Millis` 虽底层均为 `i64`，但在类型层完全隔离，杜绝将毫秒时间戳与摄氏度误相加减。
- **零嵌套早退**：`check 条件 else .变体` 根据当前函数的错误返回类型自动推导对应变体，将多层条件嵌套压平为直白的前置契约。
- **管道优先级在比较符之上**：`xs |> filter(is_valid_temp) |> len > 0` 无需额外括号，直接按左结合数据流解析。

### 日常必用的 4 条 `giftc` 命令

完成源码编写后，日常开发 90% 的操作围绕以下 4 条命令展开（完整子命令清单参见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：

```bash
# 1. 静态检查词法、类型、效应、借用与不变量（CI 可加 --deep 或 --sarif）
giftc check src/sensor_guard.gift

# 2. 编译为自包含、#![forbid(unsafe_code)] 的 Rust 2024 Cargo crate（默认输出到 gift_out/）
giftc build src/sensor_guard.gift --out gift_out

# 3. 降级至 gift-vm 字节码并在默认燃料预算内直接运行 main()，输出单行结果
giftc run src/sensor_guard.gift

# 4. 无损保留注释的规范格式化（CI 门禁使用 --check）
giftc fmt src/sensor_guard.gift
```

> **提示**：需要确认 `giftc fmt` 是否已对齐规范时，运行 `giftc fmt src/sensor_guard.gift --check`。

## 3. 第 3 分钟：Zone A 可验证状态机（`type` + `always` / `keep` + `fn`）

在嵌入式控制、分布式一致性协议（如 Raft 任期管理）或硬件看门狗场景中，核心风险是“某一转移分支遗漏边界校验，导致计时器越界或配置阈值被意外篡改”。在 Gift 中，将状态不变量、双态保持律与状态转移方法直接写入 Zone A 的 `type` 状态实体块，由编译器静态证明。

新建 `src/drone_watchdog.gift`：

```gift
// src/drone_watchdog.gift
unit Millis

type WatchdogError = InvalidStep | TimeoutExceeded

type DroneWatchdog {
  elapsed: Millis = 0
  limit: Millis = 500
  armed: Bool = true

  always elapsed >= 0 && elapsed <= limit
  keep limit == old(limit)

  fn tick(dt: Millis) -> Result<Bool, WatchdogError> {
    check dt > 0 else .InvalidStep
    check elapsed + dt <= limit else .TimeoutExceeded

    elapsed <- elapsed + dt
    .Ok(armed)
  }

  fn feed() -> Result<Bool, WatchdogError> {
    elapsed <- 0
    .Ok(armed)
  }
}
```

这里有四个关键设计细节：

- **`always`**：声明单态不变量——无论初始构造还是任意 `tick`/`feed` 转移之后，`elapsed` 始终处于 `[0, limit]` 闭区间内。
- **`keep ... old(...)`**：声明双态保持律——任意状态转移都不得修改看门狗上限 `limit`。
- **`fn` 与 `check ... else .Variant`**：在方法入口显式声明合法转移的前提条件，供证明器直接推导并在越界输入时返回精确错误变体。
- **`<-` 与 `=` 严格分离**：`=` 仅用于初始化和不可变绑定，`<-` 专用于状态字段跃迁，代码评审时可直接定位全部状态突变点。

### 查看 Wall 2 证明擦除后的无分支 Rust 2024 产物

执行 `giftc build src/drone_watchdog.gift --out gift_out` 后，查看 `gift_out/src/lib.rs`，可以看到编译器默认发射的 Rust 2024 核心结构（完整对照参见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)）：

```rust
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Millis(pub i64);

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WatchdogError {
    InvalidStep,
    TimeoutExceeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct DroneWatchdog {
    pub elapsed: i64,
    pub limit: i64,
    pub armed: bool,
}

impl DroneWatchdog {
    #[must_use]
    #[inline(always)]
    pub fn tick(&mut self, dt: i64) -> Result<bool, WatchdogError> {
        if !(dt > 0) {
            return Err(WatchdogError::InvalidStep);
        }
        if !(self.elapsed + dt <= self.limit) {
            return Err(WatchdogError::TimeoutExceeded);
        }
        self.elapsed = self.elapsed.wrapping_add(dt); // proof-erased by Wall 2
        Ok(self.armed)
    }

    #[must_use]
    #[inline(always)]
    pub fn feed(&mut self) -> Result<bool, WatchdogError> {
        self.elapsed = 0;
        Ok(self.armed)
    }
}
```

关键观察点：

- **量纲零开销**：`Millis` 编译为 `#[repr(transparent)]` 新类型，运行期与原始 `i64` 内存布局一致。
- **防伪共享对齐**：状态实体结构体自动获得 `#[repr(C, align(64))]` 64 字节缓存行对齐，热路径零堆分配。
- **证明驱动的无分支算术**：因为 `dt > 0`、`elapsed + dt <= limit` 与 `always`/`keep` 已通过独立 Wall 2 核验器证明无溢出，编译器将受检加法安全降级为无分支 `wrapping_add`；若缺少证明，编译器保持失效封闭并保留受检算术。

可使用以下两条命令完成静态门禁与确定性仿真验证：

```bash
# 审计 Rust 2024 产物是否满足 10,000 bps 质量门禁与证明擦除率
giftc audit src/drone_watchdog.gift --strict

# 联合执行 Wall 2 静态证明 + 5,000 步确定性仿真（100 种子 x 50 步）
giftc dst src/drone_watchdog.gift --seeds 100 --steps 50
```

### 四阶段闭环工程快速演练（`spec-trace` → `evidence-gate` → `build` → `feedback-ingest`）

若需将需求追踪（`// @req(...)`）、四级证据门禁与故障回写纳入同一闭环，可保存如下最小 Zone A 计数器单元为 `counter.gift`（完整闭环规范与 JSON 输出样例见 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)）：

```gift
// @req(REQ-CTR-01)
type BoundedCounter {
    count: Int
    limit: Int
    always count >= 0
    always count <= limit

    fn try_inc(delta: Int) -> Outcome<Int, Text> {
        when delta < 0 {
            .Fail("negative_delta")
        } else {
            when count + delta <= limit {
                .Ok(count + delta)
            } else {
                .Fail("limit_exceeded")
            }
        }
    }
}
```

依次执行四阶段闭环命令：

```bash
# Stage 1 — 意图与约束双向追踪（spec-trace）
giftc spec-trace counter.gift --json

# Stage 2 — 确定性保证与证据闸门（check + evidence-gate）
giftc check counter.gift --json
giftc evidence-gate counter.gift --zone-a-min proven --json

# Stage 3 — 证明擦除 Rust-0 构建（build）
giftc build counter.gift --out ./build

# Stage 4 — 运行态/影子故障回写为 Stage 1 约束补丁与回归用例（feedback-ingest）
giftc feedback-ingest incident_replay.json --out-dir ./feedback_out --json
```

## 4. 第 4 分钟：Zone B 服务与单一装配根（`port` + `gift.toml` `[bind]`）

生产系统需要与遥测通道、预写日志（WAL）及网络存储交互。Gift 通过 **Zone B 抽象 `port` + `gift.toml` `[bind]` 单一装配根**，将核心编排逻辑与底层传输协议或存储驱动解耦。

### 4.1 用 `port` 声明外部边界，并用四态 `Outcome` 显式区分网络断连

新建 `src/telemetry_service.gift`：

```gift
// src/telemetry_service.gift
unit Millis

type AckReceipt(
  frame_id: Text,
  latency: Millis,
)

type SinkError = Rejected | RateLimited

port TelemetrySink {
  fn publish_frame(frame_id: Text, payload: Text) -> Outcome<AckReceipt, SinkError>
}

port StorageLog {
  fn append_record(frame_id: Text, status: Text) -> Outcome<Bool, SinkError>
}

fn dispatch_telemetry(
  sink: TelemetrySink,
  log: StorageLog,
  frame_id: Text,
  payload: Text,
) -> Outcome<AckReceipt, SinkError> within 3s {
  check frame_id != "" else .Rejected

  bind res = sink.publish_frame(frame_id, payload)
  match res {
    .Ok(receipt) => {
      bind _ = log.append_record(frame_id, "published")
      .Ok(receipt)
    },
    .Fail(err) => .Fail(err),
    .Cancel => .Cancel,
    .Halt => .Halt,
  }
}
```

跨 `port` 调用和 `within 3s` 强制返回四态 `Outcome<T, E>` 而非二态 `Result<T, E>` 的工程原因如下：

- `Ok(T)`：远端已确定接收并提交成功。
- `Fail(E)`：远端明确拒绝且未产生副作用，可按策略降级或重试。
- `Cancel`：协作取消已生效，进入清理路径。
- `Halt`：网络断连或超时截断，远端提交状态**未知**——类型系统强制将其与 `Fail` 隔离，避免盲目重试引发重复写入或状态分叉，引导收敛到幂等重放或状态探针。

### 4.2 用 `gift.toml` `[bind]` 统一装配基础设施

在项目根目录编写唯一的配置清单 `gift.toml`（规范详见 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)）：

```toml
[package]
name = "telemetry_collector"
version = "0.1.0"
edition = "2026"

[bind]
# 未显式声明的标准能力域自动继承 34 项 One-Best-Default 默认实现
"std.db.sql"         = "sqlx-postgres"
"std.http.client"    = "reqwest-rustls"
"std.obs.tracing"    = "tracing-otel"
"port.TelemetrySink" = "adapters/grpc_telemetry_zone_c.gift"
"port.StorageLog"    = "adapters/wal_storage_zone_c.gift"
```

该装配模型带来三个结构性保障：

1. **零手写双套清单**：底层 `.gift-build/Cargo.toml` 由编译器依据静态效应行单向生成，所有外部依赖默认 `default-features = false` 按需裁剪（纯 Zone A 工程不引入异步运行时或网络依赖）。
2. **编译期唯一性门禁**：同一 `port` 在同一目标档位下必须且仅能存在一条生效绑定，禁止第三方包私自孤儿覆写。
3. **离线可复现锁定**：所有 `[bind]` 映射、依赖版本与能力预算均以 BLAKE3 摘要钉扎至 `gift.lock`，无构建期任意代码执行。

### 4.3 用 `giftc lift` 从存量 Rust / SQL / OpenAPI 渐进迁入

针对存量工程，Gift 不采用黑盒全自动反编译，而是提供确定性的三步渐进迁移（绞杀者模式，参见 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §4.2）：

1. **用 `port` 划定绞杀者边界**：将旧系统隔离于 Zone C 适配器外侧，新核心在 Zone A/B 原生编写。
2. **用 `giftc lift` 提取确定性骨架**：从存量 Rust `struct`、SQL DDL、OpenAPI 3.1 JSON 或 Protobuf 定义提取 P-1 规范的 `type` 记录与 `port` 契约骨架（存量浮点数自动升格为精确 `Decimal` 并输出审计提示，敏感字段可自动包裹 `Secret<T>`）。
3. **用 `decide("...")` 显式补全不变量**：无法从外部 Schema 机械推导的系统约束会落为类型化空洞 `decide("reason")`，由工程师逐步补全为 `always` / `keep` / `never` 不变量并通过 Wall 2 发布门禁。

```bash
# 示例：按架构规范从存量接口契约反升 Gift 骨架（支持 Rust struct / SQL DDL / OpenAPI / Protobuf）
giftc lift --from sql schema/telemetry.sql --out src/lifted_telemetry.gift
giftc lift --from openapi api/cluster_openapi.json --out src/lifted_cluster.gift
```

> **实现状态说明**：`giftc lift` 的核心反升引擎（`RustStruct` / `SqlDdl` / `OpenApiJson` / `Protobuf` 四路解析、浮点转精确 `Decimal` 与 `Secret<T>` 包裹）已落地于前端 `p1_interop_lifter_shadow` 模块；完整迁移对照与影子双跑切流步骤请参阅 [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) 与 [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)。

## 5. 第 5 分钟：IDE 常驻 LSP 与下一步地图

### 5.1 接入常驻语言服务器（`giftc lsp`）

Gift 内置标准 JSON-RPC 2.0 / LSP 3.17 语言服务器，直接以 `stdio` 模式运行：

```bash
giftc lsp
```

将其配置到 VS Code（详见 [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md)）、Neovim、Helix 或 Zed 的自定义 LSP 客户端后，日常编辑的核心能力包括：

- **精确类型驱动补全（`.` 与 `else .`）**：在记录、量纲或集合后键入 `.` 仅列出合法字段与纯值组合子（如 `.rev()` / `.step()` / `.indexed()`）；在 `check 条件 else .` 后键入点号时，直接枚举当前函数返回错误和类型的全部合法变体。
- **未闭合语法局部恢复**：得益于唯一的 `{ ... }` 块定界与零重载顶层关键字，正在编辑的未闭合函数体不会破坏文件其余部分的跳转定义（Go to Definition）与类型悬停（Hover）。
- **函数体级 Early-Cutoff 与亚 50 ms 响应**：每个模块维护 `GFI1 v2` 四哈希指纹（`ast_hash` / `sig_hash` / `effect_hash` / `proof_hash`）。仅修改函数体内部逻辑时，后三项接口哈希不变，下游依赖模块重检数为 `0`；击键热路径仅执行无 SMT 的静态检查，耗时证明异步解耦于后台有界进程池。

### 5.2 下一步学习地图

完成上述 5 分钟流程后，可按目标跳转到对应专题文档：

| 后续目标 | 推荐阅读 |
| :--- | :--- |
| 查阅 Gift 语言宪法、P-1 22 词表层总览与冻结主数值总账 | [`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) |
| 深入四阶段闭环软件工程主循环规范、JSON 契约与回滚止损协议 | [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) |
| 查看更多 Gift 源码到零开销 Rust 2024 成品的逐行对照（无人机 PID 看门狗、有界 HTTP/1.1 帧解析器、LSM 页分配器） | [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) |
| 了解 10 大行业意图域的 22 词建模映射、8 类编译器自动推导合约与常驻 LSP 架构 | [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) |
| 指导 AI Coding Agent 零样本生成一次通过编译的 `.gift` 代码并规避常见语法陷阱 | [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md) |
| 从 Rust / Go / TypeScript / Python / C/C++ 团队渐进迁移存量工程到 Gift | [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) |
| 对外部真实仓库执行反升迁移与工程基准评测 | [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md) |
| 体验离线浏览器语法演练场与安装 VS Code LSP 扩展 | [`playground/index.html`](../../playground/index.html) · [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md) |
| 查阅全部 `giftc` 子命令的参数、JSON/SARIF 输出格式与退出码 | [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) |
| 查阅冻结 22 词表层、7 项否决的伪优雅陷阱与生态迁移硬边界 | [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) |

## 6. 知识图谱关联边

- `[leads_to]` -> [`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)
- `[leads_to]` -> [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `[leads_to]` -> [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- `[leads_to]` -> [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)
- `[leads_to]` -> [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md)
- `[leads_to]` -> [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md)
- `[leads_to]` -> [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)
- `[references]` -> [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- `[references]` -> [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
- `[grounded_in]` -> [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
