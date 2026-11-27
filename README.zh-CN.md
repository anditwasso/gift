# Gift

[English](./README.md) | [中文](./README.zh-CN.md)

Gift（`v0.1.0`）是一门面向确定性执行与形式化可验证系统的编程语言及 11-Crate Rust 2024（`#![forbid(unsafe_code)]`）编译器工具链，覆盖分布式共识、网络协议解析、嵌入式控制、存储分配器与有状态后端服务。语言采用零重载 22 词 LL(1) 表层（`P-1`），通过 6 阶段单主干编译器默认发射零 `unsafe`、零隐式堆分配的 Rust 2024 代码，经独立 Wall 2 核验器（`gift-verifier`）复验，并由 68 个 Lean 4.36.0 模块（1,923 条定理，`0 sorry`）提供形式化证明支撑。

代码库：[`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift) · 许可证：[`MPL-2.0`](./LICENSE)

## 30 秒对照：Gift P-1 嵌入式飞控看门狗 → 零开销 Rust 2024

下方为简洁的 Gift P-1 嵌入式飞控油门看门狗状态机（量纲类型 `unit PwmUs` + `always`/`keep`/`never` 安全不变量 + 确定性故障降级，完整示例见 [`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)），随后为编译器默认热路径直接发射的 Rust 2024 成品代码（零手写生命周期、零手写 `#[repr(...)]`、零运行期越界分支）：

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
    check cmd >= 1000PwmUs && cmd <= 1800PwmUs else .Fail("out_of_range")
    when sensor_age_ms > 20 {
      missed_ticks += 1
      mode <- .FailSafeLand
      throttle <- 1250PwmUs
      .Ok(throttle)
    } else {
      missed_ticks <- 0
      mode <- .Stabilized
      throttle <- cmd
      .Ok(throttle)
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
    pub fn step_throttle(&mut self, cmd: PwmUs, sensor_age_ms: i64) -> Outcome<PwmUs, &'static str> {
        if !(cmd.0 >= 1000 && cmd.0 <= 1800) {
            return Outcome::Fail("out_of_range");
        }
        if sensor_age_ms > 20 {
            // Wall 2 证明擦除：由 always/never 契约消去冗余范围与状态检查
            self.missed_ticks = match self.missed_ticks.checked_add(1) {
                Some(next) => next,
                None => return Outcome::Fail("missed_ticks_overflow"),
            };
            self.mode = FlightMode::FailSafeLand;
            self.throttle = PwmUs(1250);
        } else {
            self.missed_ticks = 0;
            self.mode = FlightMode::Stabilized;
            self.throttle = cmd;
        }
        Outcome::Ok(self.throttle)
    }
}
```

默认产物满足 `#![forbid(unsafe_code)]`、零堆分配、零 `.unwrap()`、`#[repr(C, align(64))]` 缓存行对齐及 Wall 2 证明擦除无分支算术。Gift 覆盖多类系统工程场景，代表性 P-1 源码包括：分布式 Raft 共识核心（[`examples/systems/raft_consensus_core.gift`](./examples/systems/raft_consensus_core.gift)）、零拷贝 HTTP 帧解析器（[`examples/systems/http_frame_parser.gift`](./examples/systems/http_frame_parser.gift)）、无人机 PID 飞控（[`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)）与 LSM 存储页分配器（[`examples/systems/lsm_page_allocator.gift`](./examples/systems/lsm_page_allocator.gift)）（完整目录见 [`examples/README.md`](./examples/README.md)，多场景 Rust-0 对照见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)）。

## 四阶段闭环工程工作流

```text
Stage 1: 意图约束 (spec-trace) ──▶ Stage 2: 确定性保证 (evidence-gate)
   ▲                                                               │
   │ 回到 Stage 1                                                  ▼
Stage 4: 反馈回写约束 (feedback-ingest) ◀── Stage 3: 分区实现 (build)
```

- **Stage 1 → 2（`spec-trace` → `evidence-gate`）**：将 `@req(...)` 意图与 `always`/`keep`/`never` 不变量映射至 Wall 2（`gift-verifier`）与 DST 证据门禁（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）。
- **Stage 3 → 4 → 1（`build` → `feedback-ingest`）**：分区发射 Zone A/B 证明擦除 Rust-0 与 Zone C `port` 适配器，并将运行期回放（`GFTREC01`）、影子比对与回滚证据回写为 Stage 1 约束补丁与回归测试（见 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md)）。

## 读者入口与原生英文指南

| 读者角色 | 推荐入口 | 适用目标 |
| :--- | :--- | :--- |
| **开发者与编程语言研究者** | [`QUICKSTART_EN.md`](./docs/guides/QUICKSTART_EN.md) · [`OVERVIEW_EN.md`](./docs/spec/OVERVIEW_EN.md) · [`ARCHITECTURE.md`](./ARCHITECTURE.md) | 5 分钟跑通首个 P-1 程序、速览英文规范总览并审阅 6 阶段单主干编译器架构。 |
| **闭环工程与存量迁移团队** | [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md) · [`MIGRATION_EN.md`](./docs/guides/MIGRATION_EN.md) · [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md) | 实操四阶段闭环演练，并通过 `lift-repo` → `sync-upstream` 渐进迁移 Rust/Go/TS/Python/C 仓库。 |
| **形式化方法与 Lean 4 审计者** | [`proofs/README.md`](./proofs/README.md) · [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) | 核查 7 域无环 Lean 4.36.0 证明 DAG、公理白名单审计与冻结数值不变量。 |
| **AI 编码代理** | [`llms.txt`](./llms.txt) · [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) · `giftc ai-skeleton` | 单次加载紧凑 P-1 语法契约，生成骨架代码并结合 `giftc check --json` 完成确定性修复。 |

## 核心硬指标与能力矩阵（`v0.1.0`）

所有实时度量指标以机生快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md)、[`Cargo.toml`](./Cargo.toml)、[`docs/spec/ref/`](./docs/spec/ref/tokens.json) 与 [`proofs/lean4/`](./proofs/README.md) 为单一真源：

| 维度 | `v0.1.0` 实测基线 | 权威真源 |
| :--- | :--- | :--- |
| **Rust 2024 工作区与 CLI** | **11** 个活跃 Crate（`#![forbid(unsafe_code)]`，`rust-version = "1.85"`），含独立 Wall 2 核验器（`gift-verifier`）、`< 16 KiB` `no_std` Wasm 客户端（`gift-client-wasm`）与 **53** 个 `giftc` CLI 子命令 | [`Cargo.toml`](./Cargo.toml) · [`CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md) |
| **P-1 零重载表层与示例** | **22** 关键字（16 全局 + 4 上下文 + 2 循环域）、**80** 项词元、**150** 条 0 冲突 LL(1) 产生式，硬禁 `;`、`?.`、`@`、`/*`；**21** 份独立示例 + **1** 个多文件工作区（24 个 `.gift` 文件） | [`tokens.json`](./docs/spec/ref/tokens.json) · [`grammar.ebnf`](./docs/spec/ref/grammar.ebnf) · [`examples/README.md`](./examples/README.md) |
| **标准库与仓内 Agent Skill** | **34** 个 `std.*` 标准库模块（`std/core.gift`..`std/units.gift`）与 **6** 个可执行仓内 Agent Skill（位于 `.agents/skills/`） | [`std/README.md`](./std/README.md) · [`AGENTS.md`](./AGENTS.md) |
| **Lean 4.36.0 形式化证明** | **68** 个 Lean 4.36.0 模块（`Gift01`..`Gift68`，覆盖 7 个无环领域）、**1,923** 条机械化定理、**0 `sorry`** / `0 admit` / `0 custom axiom` | [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`proofs/README.md`](./proofs/README.md) |
| **50 维完备性与 Rust-0 精炼** | Gate 7 + Gate 8 共 50 维正交完备性（`+0` 新增关键字）；9 通道 Rust-0 精炼与 5 大优化算法（E-Graph 等价饱和、SSA 借用消元、区间边界外提、缓存行划分、Pettis-Hansen 分支排布） | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) · [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) |
| **自动化静态门禁** | **8** 项零外部依赖 Python 3.11+ CI 阻断门禁（SSOT、LL(1)、16 格 Pareto、21 份独立示例 + 1 个多文件工作区（24 个 .gift 文件）/ 全量 P-1 语料、仓库卫生、Rust-0 质量、Gate 7 与 Gate 8） | [`LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) |

## 安装与本地验证（`v0.1.0`）

在具备 Rust 2024 工具链（`rust-version = "1.85"`，见 [`rust-toolchain.toml`](./rust-toolchain.toml)）的环境中，安装 `giftc` 并运行校验：

```bash
# 1. 安装 giftc（使用仓库安装脚本或通过 Cargo 从源码安装，等价于 just install）
./scripts/install.sh
cargo install --path crates/gift-cli

# 2. 零外部依赖静态门禁（8 项全量校验，无需 Rust/Lean；等价于 just gates）
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
# 3. 全量本地验证（静态门禁 + 11-Crate Rust 测试与 Clippy + Wasm 体积 + Lean 4 公理审计）
just verify
```

分步环境要求与受限容器串行校验命令见 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

## 明确边界与诚实定位

- **认识论与意图边界**：Gift 聚焦可形式化归约的确定性核心（Zone A）与受控编排层（Zone B），将 OS/网络/外部模型推理严格隔离在 `port` 与 `Untrusted<T>` 边界之外（Zone C），并依据 [`ADR-072`](./docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](./docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 与 [`ADR-074`](./docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定 `EB-1`/`EB-2`/`EB-3` 三项边缘边界。完整设计哲学见 [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)。
- **优化可判定性边界**：编译期证明擦除与零开销 Rust-0 代码生成严格区分“可判定静态保证”“有界启发式优化”与“不可判定边界”，不对任意不可判定程序性质作越界承诺，算法细节与边界分析见 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)。
- **工程阶段与实机复验声明**：仓库严格区分已就位的静态规范、68 个 Lean 4 模块 / 1,923 条定理（0 `sorry`）、21 份独立示例 + 1 个多文件工作区（24 个 `.gift` 文件）、34 个 `std.*` 标准库模块、53 个 `giftc` CLI 子命令、6 个可执行仓内 Agent Skill 及 8 项静态门禁，与需在具备完整 Rust 2024 及 Lean 4.36.0 工具链主机上执行的 `v0.1.0` 全量实机测试与公理复核；实时状态、演进路线与变更历史见 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md)、[`ROADMAP.md`](./ROADMAP.md)、[`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](./docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 与 [`CHANGELOG.md`](./CHANGELOG.md)。

## 文档索引与社区治理

- **原生英文指南索引**：[`QUICKSTART_EN.md`](./docs/guides/QUICKSTART_EN.md)（5 分钟快速上手）· [`OVERVIEW_EN.md`](./docs/spec/OVERVIEW_EN.md)（规范与架构总览）· [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md)（四阶段闭环实战）· [`MIGRATION_EN.md`](./docs/guides/MIGRATION_EN.md)（多语言仓库迁移），中文快速上手见 [`QUICKSTART_HUMAN_5MIN.md`](./docs/guides/QUICKSTART_HUMAN_5MIN.md)。
- **完整文档导航**：全仓 Diátaxis 目录见 [`docs/README.md`](./docs/README.md)，架构总览见 [`ARCHITECTURE.md`](./ARCHITECTURE.md)，命令行参考见 [`docs/reference/CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md)，工程合规矩阵见 [`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)。
- **治理、维护者、稳定性与安全**：项目治理、维护者分工、稳定性策略与贡献规范见 [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md)、[`MAINTAINERS.md`](./MAINTAINERS.md)、[`STABILITY.md`](./STABILITY.md)、[`CONTRIBUTING.md`](./CONTRIBUTING.md) 与 [`AGENTS.md`](./AGENTS.md)；安全披露与社区行为准则见 [`.github/SECURITY.md`](./.github/SECURITY.md) 与 [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md)。
