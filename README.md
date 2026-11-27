# Gift

> **TL;DR (English):**
> Gift (`v0.1.0`) is a deterministic, formally verifiable programming language and 11-crate Rust 2024 (`#![forbid(unsafe_code)]`) compiler toolchain built on a 22-keyword, zero-overload LL(1) surface (`P-1`), spanning distributed consensus, network parsers, embedded controllers, storage allocators, and enterprise systems.
> Its 6-stage single-spine compiler emits zero-`unsafe`, zero-implicit-heap Rust 2024 code checked by an independent Wall 2 verifier (`gift-verifier`) and backed by 67 Lean 4.36.0 modules (1,794 theorems, `0 sorry`) and 73 positive `.gift` examples.
> Install `v0.1.0` via `./scripts/install.sh` or `cargo install --path crates/gift-cli`, and run all 8 zero-dependency static gates with `just gates` (see [`ROADMAP.md`](./ROADMAP.md) and [`PROJECT_STATUS.md`](./PROJECT_STATUS.md)).

Gift（`v0.1.0`）是一门面向确定性执行与形式化可验证系统的编程语言及其编译器工具链，覆盖分布式共识、网络协议解析、嵌入式控制、存储分配器与企业级系统等关键领域。语言采用 **P-1 22 词零重载 LL(1) 表层**，通过 6 阶段单主干编译器默认发射零 `unsafe`、零隐式堆分配、可经独立 Wall 2 核验器复验的 Rust 2024 成品代码。公共代码库位于 [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)。

## 30 秒对照：Gift P-1 嵌入式飞控看门狗 → 零开销 Rust 2024

上方为简洁的 Gift P-1 嵌入式飞控油门看门狗状态机（量纲类型 `unit PwmUs` + `always`/`keep`/`never` 安全不变量 + 确定性故障降级，完整示例见 [`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)），下方为编译器默认热路径直接发射的 Rust 2024 成品代码（零手写生命周期、零手写 `#[repr(...)]`、零运行期越界分支）：

```gift
unit PwmUs

type FlightMode =
  | Disarmed
  | Stabilized
  | FailSafeLand

type FlightWatchdog {
  mode: FlightMode = .Disarmed
  missed_ticks: Int = 0
  throttle: PwmUs = 1000PwmUs

  always missed_ticks >= 0
  always throttle >= 1000PwmUs && throttle <= 1800PwmUs
  keep missed_ticks >= 0
  never mode == .Disarmed && throttle > 1000PwmUs

  fn step_throttle(cmd: PwmUs, sensor_age_ms: Int) -> Outcome<PwmUs, Text> {
    check cmd >= 1000PwmUs && cmd <= 1800PwmUs else .OutOfRange
    when sensor_age_ms > 20 {
      missed_ticks += 1
      mode <- .FailSafeLand
      throttle <- 1250PwmUs
      Ok(throttle)
    } else {
      missed_ticks <- 0
      mode <- .Stabilized
      throttle <- cmd
      Ok(throttle)
    }
  }
}
```

```rust
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct PwmUs(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FlightMode {
    Disarmed = 0,
    Stabilized = 1,
    FailSafeLand = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct FlightWatchdog {
    pub mode: FlightMode,
    pub missed_ticks: i64,
    pub throttle: PwmUs,
}

impl FlightWatchdog {
    #[must_use]
    #[inline(always)]
    pub fn step_throttle(&mut self, cmd: PwmUs, sensor_age_ms: i64) -> Option<PwmUs> {
        if !(cmd.0 >= 1000 && cmd.0 <= 1800) {
            return None;
        }
        if sensor_age_ms > 20 {
            // Wall 2 证明擦除：由 always/never 契约消去冗余范围与状态检查
            self.missed_ticks = self.missed_ticks.wrapping_add(1);
            self.mode = FlightMode::FailSafeLand;
            self.throttle = PwmUs(1250);
        } else {
            self.missed_ticks = 0;
            self.mode = FlightMode::Stabilized;
            self.throttle = cmd;
        }
        Some(self.throttle)
    }
}
```

默认产物满足 `#![forbid(unsafe_code)]`、零堆分配、零 `.unwrap()`、`#[repr(C, align(64))]` 缓存行对齐及 Wall 2 证明擦除无分支算术。Gift 覆盖多类系统工程场景，代表性 P-1 源码包括：分布式 Raft 共识核心（[`examples/systems/raft_consensus_core.gift`](./examples/systems/raft_consensus_core.gift)）、零拷贝 HTTP 帧解析器（[`examples/systems/http_frame_parser.gift`](./examples/systems/http_frame_parser.gift)）、无人机 PID 飞控（[`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)）、LSM 存储页分配器（[`examples/systems/lsm_page_allocator.gift`](./examples/systems/lsm_page_allocator.gift)）及企业级业务状态机（完整目录见 [`examples/README.md`](./examples/README.md)，多场景 Rust-0 对照见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)）。

## 双入口直达

| 读者角色 | 推荐入口 | 适用目标 |
| :--- | :--- | :--- |
| **人类开发者（5 分钟上手）** | [`QUICKSTART_HUMAN_5MIN.md`](./docs/guides/QUICKSTART_HUMAN_5MIN.md) · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) · [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md) | 5 分钟跑通首个 P-1 程序、查看端到端 Rust-0 成品对照、从 Rust/Go/TypeScript/Java 渐进迁移。 |
| **AI 编码代理（零样本入口）** | [`llms.txt`](./llms.txt)（364 词极简上下文）· [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) · `giftc ai-skeleton` | 单次加载完整 P-1 语法契约，生成骨架代码并结合 `giftc check --json` 完成单步确定性修复。 |

## 核心硬指标与能力矩阵

所有实时度量指标以机生快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) 与根目录 [`Cargo.toml`](./Cargo.toml) 为单一真源：

| 维度 | 实测基线 | 权威真源 |
| :--- | :--- | :--- |
| **Rust 2024 工作区** | **11** 个活跃 Crate，全量启用 `#![forbid(unsafe_code)]`；含独立 Wall 2 核验器（`gift-verifier`）、`< 16 KiB` `no_std` Wasm 客户端（`gift-client-wasm`）与 `21/21` `sota-wheels` 依赖锁定 | [`Cargo.toml`](./Cargo.toml) · [`SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) |
| **P-1 零重载表层** | **22** 关键字（16 全局 + 4 上下文 + 2 循环域）、**80** 项词元、**150** 条 0 冲突 LL(1) 产生式，硬禁 `;`、`?.`、`@`、`/*`；**73** 个正向 `.gift` 示例零违规通过 | [`tokens.json`](./docs/spec/ref/tokens.json) · [`grammar.ebnf`](./docs/spec/ref/grammar.ebnf) |
| **Lean 4 形式化证明** | **67** 个 Lean 4 模块（`Gift01`..`Gift67`）、**1,794** 条机械化定理、**0 `sorry`** / `0 admit` / `0 custom axiom`（Lean 4.36.0） | [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`proofs/README.md`](./proofs/README.md) |
| **50 维正交完备性** | Gate 7（10 维核心编译器与工具链）+ Gate 8（40 维全生命周期工程维度），`+0` 新增表层关键字 | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) |
| **9 通道 Rust-0 精炼** | 借用消元、无分支算术、迭代器融合、空位枚举优化、零堆容器、常量求值提升、`no_std` 错误人体工学、Clippy Pedantic 门禁与 Crate 发射 | [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) |
| **5 大真实优化算法** | E-Graph 等价饱和重写、Dominator + SSA Liveness 借用消元、区间分析边界检查外提、缓存行亲和图划分、Pettis-Hansen 分支排布 | [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **自动化静态门禁** | **8** 项零外部依赖 Python 3.11+ CI 阻断门禁（SSOT、LL(1)、16 格 Pareto、73 个 P-1 正例、Rust-0 质量、Gate 7 与 Gate 8） | [`LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) |

## 安装（`v0.1.0`）

在具备 Rust 2024 工具链（`rust-version = "1.85"`，见 [`rust-toolchain.toml`](./rust-toolchain.toml)）的环境中，可通过以下任一方式安装 `giftc` 命令行工具：

```bash
# 方式 1：使用仓库安装脚本（安装 giftc 并校验环境）
./scripts/install.sh

# 方式 2：通过 Cargo 从源码安装（等价于 just install）
cargo install --path crates/gift-cli
```

## 本地验证

```bash
# 1. 零外部依赖静态门禁（8 项全量校验，无需安装 Rust 或 Lean 工具链；等价于 just gates）
python3 scripts/gen_ssot_projections.py
python3 scripts/check_ll1_grammar.py
python3 scripts/check_pareto_16cell.py
python3 scripts/check_examples_p1.py
python3 scripts/check_ssot.py
python3 scripts/check_rust0_codegen_quality.py
python3 scripts/check_language_completeness_matrix.py
python3 scripts/check_50dim_completeness_matrix.py

# 2. 全量本地验证（静态门禁 + 11-Crate Rust 测试与 Clippy + Wasm 体积门禁 + Lean 4 公理审计）
just verify
```

分步环境要求与受限容器串行校验命令见 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

## 明确边界与诚实定位

- **认识论与意图边界**：Gift 聚焦可形式化归约的确定性核心（Zone A）与受控编排层（Zone B），将 OS/网络/外部模型推理严格隔离在 `port` 与 `Untrusted<T>` 边界之外（Zone C），并依据 [`ADR-072`](./docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](./docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 与 [`ADR-074`](./docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定 `EB-1`/`EB-2`/`EB-3` 三项边缘边界。完整设计哲学见 [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)。
- **优化可判定性边界**：编译期证明擦除与零开销 Rust-0 代码生成严格区分“可判定静态保证”“有界启发式优化”与“不可判定边界”，不对任意不可判定程序性质作越界承诺，算法细节与边界分析见 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)。
- **工程阶段与实机复验声明**：仓库严格区分已就位的 12 份静态规范、67 个 Lean 4 模块 / 1,794 条定理（0 `sorry`）、73 个正向 `.gift` 示例及 8 项静态门禁，与需在具备完整 Rust 2024 及 Lean 4.36.0 工具链主机上执行的 `v0.1.0` 全量实机测试与公理复核；实时状态、演进路线与变更历史见 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md)、[`ROADMAP.md`](./ROADMAP.md)、[`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](./docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 与 [`CHANGELOG.md`](./CHANGELOG.md)。

## 文档索引与社区治理

- **完整文档导航**：全仓 Diátaxis 目录见 [`docs/README.md`](./docs/README.md)，语言宪法见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md)，命令行参考见 [`docs/reference/CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md)，公开路线图见 [`ROADMAP.md`](./ROADMAP.md)。
- **治理、合规与安全**：项目治理与贡献规范见 [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md)、[`CONTRIBUTING.md`](./CONTRIBUTING.md) 与 [`AGENTS.md`](./AGENTS.md)；工程合规矩阵见 [`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)；安全披露与社区行为准则见 [`.github/SECURITY.md`](./.github/SECURITY.md) 与 [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md)。
