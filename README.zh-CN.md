> **语言**: [English](README.md) | **简体中文**

# Gift

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`README.md`](README.md)。如存在表述差异，以规范性英文原件为准。

Gift 是一门静态检查的系统编程语言，拥有冻结的 **21 关键字** LL(1) 文法、内联规范契约（`always`、`keep`、`never`）、确定性执行语义，以及独立的零依赖证书验证器（**Wall-2 独立可信计算基（TCB）**）。你可以直接在函数内部声明领域不变量；编译器负责验证这些不变量，生成原生可执行文件、WebAssembly 或独立的 `#![no_std]` `#![forbid(unsafe_code)]` Rust 2024 代码，并产出可独立验证的 `GFC3-v1` 证书。

> **60 秒可证伪验证**：克隆仓库，运行 `giftc doctor`，验证 `examples/v1_showcase/` 中的任意示例，篡改一条算术不变量或 `.gfc3` 证书中的任意一个字节，并确认编译器或 `gift-verifier` 以故障关闭（fail-closed）方式拒绝它。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/diagrams/rendered/G01_hero_architecture.dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/diagrams/rendered/G01_hero_architecture.light.svg">
    <img alt="Gift 单一主干编译器流水线与双墙信任边界架构" src="docs/diagrams/rendered/G01_hero_architecture.light.svg" width="960">
  </picture>
</p>

## 为什么选择 Gift：纯意图内核 vs. 手写等价防御性 Rust

Gift 采用**选择性控制（Selective Control）**：你只需声明领域规则（`always`、`keep`、`never`）与值语义——没有 `'a` 生命周期、没有 `&mut`、没有 `;`、没有 `unsafe`，也没有 `Result` / `checked_*` 样板。以 `01_payment_ledger.gift` 为例，`giftc eject` 会将其自动导出为 **3 个 crate、7 个文件的 `#![no_std]` `#![forbid(unsafe_code)]` Rust 工作区**（仅 `core_domain/src/lib.rs` 即达 `116` 行）：

<table>
<tr>
<th>Gift 纯意图内核</th>
<th>等价手写确定性 Rust 核心</th>
</tr>
<tr>
<td>

```gift
/// Double-entry account ledger.
type Ledger {
  from_bal: Int
  to_bal: Int
  total: Int
}

/// Transfers `amt` while conserving `total`.
fn transfer(l: Ledger, amt: Int) -> Ledger {
  always amt >= 0
  always l.from_bal >= amt
  never l.from_bal - amt < 0

  bind next = Ledger {
    ..l,
    from_bal: l.from_bal - amt,
    to_bal: l.to_bal + amt,
  }
  keep next.from_bal + next.to_bal == next.total
  next
}
```

</td>
<td>

```rust
#![no_std]
#![forbid(unsafe_code)]

#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Ledger {
    pub from_bal: i64,
    pub to_bal: i64,
    pub total: i64,
}

#[repr(u8)]
pub enum DomainError {
    ArithmeticOverflow,
    ContractViolation,
}

pub fn transfer(
    ledger: Ledger,
    amount: i64,
) -> Result<Ledger, DomainError> {
    if amount < 0 || ledger.from_bal < amount {
        return Err(DomainError::ContractViolation);
    }
    let from_bal = ledger
        .from_bal
        .checked_sub(amount)
        .ok_or(DomainError::ArithmeticOverflow)?;
    if from_bal < 0 {
        return Err(DomainError::ContractViolation);
    }
    let to_bal = ledger
        .to_bal
        .checked_add(amount)
        .ok_or(DomainError::ArithmeticOverflow)?;
    let next = Ledger {
        from_bal,
        to_bal,
        total: ledger.total,
    };
    let sum = next
        .from_bal
        .checked_add(next.to_bal)
        .ok_or(DomainError::ArithmeticOverflow)?;
    if sum != next.total {
        return Err(DomainError::ContractViolation);
    }
    Ok(next)
}
```

</td>
</tr>
</table>

| 对比维度 | Gift（`v0.3.0`） | 纯手写 Rust（仅 `rustc`） |
| :--- | :--- | :--- |
| **编写心智负担** | **21 个冻结关键字**；无 `'a`、无 `&mut`、无 `;`、无 `unsafe`、无满屏 `checked_*`；`..l` 展开更新；局部 `bind` 自动推导类型（公共边界保留领域签名以支持 `GFI2` 增量截断与 `GFABI1`）。 | 必须处理 `'a`、`&mut`、`Result`/`?`、手动 `checked_sub`/`checked_add`、错误枚举与 `#![no_std]`/`#![forbid(unsafe_code)]` 样板。 |
| **确定性与安全性** | 领域级定宽 `Int` / `Decimal<S>`（核心区禁止平台相关 `usize`/`isize`）、Zone A 零堆分配 `--strict`、确定性 `UpqVm` 与 `Zone A <: Zone B <: Zone C` 隔离。 | Release 模式下整型默认静默回绕（Debug 下 panic），除非每处手写 `checked_*`；默认允许任意堆分配、浮点与环境 I/O。 |
| **形式验证与独立审计** | 内联 `always`/`keep`/`never` 由双证反重言式/反空真 VC（`giftc verify`）检验，并由零依赖的 Wall 2 验证器（`gift-verifier`）独立验签 `GFC3-v1` 证书。 | 仅保证类型与内存安全；形式契约证明必须另配 Kani / Verus / Prusti 等外挂工具，且无独立证书格式。 |
| **部署与零锁定退出** | 支持原生二进制（`ELF64`、`Mach-O64`、`PE32+`）、`Wasm32`，或通过 `giftc eject` 导出零运行时锁定的 `#![no_std]` Rust 2024 Cargo 工作区。 | 直接编译原生 Rust，拥有成熟的 `crates.io` 生态与 `1.0+` ABI 稳定性（详见[何时不该用 Gift](docs/concepts/WHEN_NOT_TO_USE_GIFT.md)）。 |

验证 `examples/v1_showcase/01_payment_ledger.gift` 并用 Wall 2 独立验签 `GFC3-v1` 证书 —— 篡改任意 1 个字节都会故障关闭拦截：

```text
$ giftc verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/ledger.gfc3
giftc verify OK: examples/v1_showcase/01_payment_ledger.gift (2 fn(s), 4 obligation(s) proved, emitted target/ledger.gfc3 (508 bytes))

$ gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact examples/v1_showcase/01_payment_ledger.gift
gfc3: ACCEPTED steps=2 vc_sha256=c8ee319f... attestation=0decb32f...

# 篡改已验签产物中的任意 1 个字节后重跑 Wall 2：
error: gfc3: REJECTED (TargetDigestMismatch) attestation=04afcebd...
```

## 三区制（Zone A / B / C）选择性控制

Gift 通过强制执行的区界将纯决策逻辑、持久化编排与外部宿主 I/O 隔离（参见[系统架构](docs/i18n/zh-CN/ARCHITECTURE.md)、[宪法与边界](spec/00_CONSTITUTION_AND_BOUNDARIES.md)与 [Rust 2024 分区规范](docs/reference/RUST_2024_ZONE_PARTITION.md)）：

- **Zone A（硬实时/零分配核区 — `core_domain`）**：全函数终止、有界栈、默认 `never: CowClone`；`#![forbid(unsafe_code)]`，零隐式环境 I/O；证据下限为 `Proven`（在 `--strict` 模式下故障关闭）。
- **Zone B（常规应用托管区 — `app_workflow`）**：有界循环、`PersistedCPS`、显式 `within` 预算；`#![forbid(unsafe_code)]`，通过 `port` 介导 I/O；证据下限为 `Proven` 或受控的 `Dst`。
- **Zone C-Safe（宿主适配器 — `host_runtime`）**：安全的宿主 SDK、套接字与存储驱动；`#![forbid(unsafe_code)]`，具备 Panic 防火墙与 `Untrusted<T>` 污点入口；证据下限为 `Trust`。
- **Zone C-UnsafeFFI（显式不安全/FFI 边界区隔离舱 — `host_ffi_quarantine`）**：可选的原始 FFI、`PtrInt`、硬件/驱动垫片；`#![deny(unsafe_op_in_unsafe_fn)]` + `// SAFETY:`，沙箱隔离；证据下限为 `Trust` + 沙箱。

## 十大行业零关键字领域覆盖

Gift 不增加领域专用语法，也不膨胀 Wall-2 验证器，而是将十大主流软件行业全部映射到同一套冻结的 21 关键字表层语法（`+0` 关键字、`+0` Wall-2 SLOC）。规范的跨领域原语矩阵与标准库路线图详见[领域架构图谱](docs/domains/README.md)与 [RFC-004](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)：

- [`D01` — 金融、支付、清算、资金管理与复式账本](docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)：`std.decimal`/`Dec128`、`Outcome4`、`std.tx`、`std.outbox`、`std.reconcile`、CALM 分片。
- [`D02` — 云后端、SaaS、微服务、搜索、OLAP 与 CDC](docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)：`std.auth`、`PersistedCPS`、`std.cron`、`std.ratelimit`、`std.outbox`、`StaleView<T>`。
- [`D03` — 密码学、安全、语言安全（LangSec）、后量子与隐私](docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)：`std.crypto`（`.text.gift_ct`）、`std.secret`、全函数解析器、`gift-mk-crypto-ct`、`gift-mk-mpk-x86`。
- [`D04` — 嵌入式、实时系统、汽车电子、航空航天与机器人](docs/domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md)：`std.unit`、`within` 预算、`std.mmio`、`std.ring`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp`。
- [`D05` — 电商、供应链、物流、差旅与双时态 ERP](docs/domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md)：`HoldLease<Q>`、`Bitemporal<T>`、`std.decimal`、`PersistedCPS`、`gift-mk-epoch-lens`。
- [`D06` — 科学计算、AI/ML 张量系统与流式数据工程](docs/domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)：`CORE-MATH` `F64`、`Tensor<T, Shape>`、`std.ai`（`Untrusted<AgentProposal>`）、`gift-mk-gpu-spirv`。
- [`D07` — 游戏引擎、实时仿真、空间/CAD 3D 与 DSP](docs/domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md)：`never: CowClone`、`FrozenTopologyArena`、`GSP2`/`GFTREC01` 回滚、`BufLease`、`gift-mk-mach-wasm`。
- [`D08` — 医疗健康、医疗科技、临床安全与生命科学](docs/domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)：`Phi<T, Purpose>`、`std.unit`、`std.decimal`、`ConsentPort`/`AuditPort`、`gift-mk-rtic-srp`。
- [`D09` — 电信、5G/NFV、高速网络、OS/eBPF 与存储引擎](docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)：`PageLease<4096>`、`BufLease<S, N>`、`OrphanDmaTable`、`CausalFrame` `PCT-d`、`gift-mk-mpk-x86`。
- [`D10` — 本地优先应用、响应式 UI/Wasm、移动/边缘与开发者工具](docs/domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)：`Crdt<S>`、`std.ui`（`< 16 KiB` Wasm-Det）、`PersistedCPS`、`GFI2-GUA`、MCP 2.0。

## 60 秒快速上手

可直接从 [`v0.3.0` 发布页](https://github.com/anditwasso/gift/releases/tag/v0.3.0)下载已签名的预编译二进制，或使用 [`rust-toolchain.toml`](rust-toolchain.toml) 中锁定的 Rust 工具链从源码构建：

```sh
# 1. Build the compiler and isolated Wall 2 verifier
cargo build --locked -p giftc -p gift-verifier

# 2. Check environment health and toolchain readiness
cargo run --locked -p giftc -- doctor

# 3. Type-check and execute a double-entry payment ledger in the deterministic VM
cargo run --locked -p giftc -- check examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p giftc -- run examples/v1_showcase/01_payment_ledger.gift

# 4. Emit a GFC3-v1 certificate and verify it independently with Wall 2
cargo run --locked -p giftc -- verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/ledger.gfc3
cargo run --locked -p gift-verifier -- \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift

# 5. Eject a standalone #![no_std] Rust 2024 Cargo workspace (zero runtime lock-in)
cargo run --locked -p giftc -- eject examples/v1_showcase/01_payment_ledger.gift \
  -o target/ejected_ledger
```

如需查看使用纯意图 Gift 编写的真实业务应用，请浏览 [`examples/product_showcase/`](examples/product_showcase/) —— **10 个已验证的生产级应用**（`01`..`10`，共 136 条已证明义务），涵盖国际化错误目录、订单/库存 Saga、多租户 RBAC、API 限流器、Webhook 幂等账本、三方对账、临床剂量安全、熔断与重试 Saga、配置模式校验器以及多币种外汇结算。你也可以通过 333 KB 的浏览器 Wasm32 Playground（[`playground/index.html`](playground/index.html)）在线编辑并运行 Gift。

## 文档与架构导航

浏览按 [Diátaxis](https://diataxis.fr/) 组织并受[五平面文档架构](docs/governance/DOCS_ARCHITECTURE.md)治理的完整[文档中心](docs/i18n/zh-CN/docs/README.md)，或直接跳转至所需板块：

| 板块 | 入口 |
| :--- | :--- |
| **教程** *（学习导向）* | [5 分钟快速上手](docs/tutorials/01_five_minute_quickstart.md) · [你的第一个已验证状态机](docs/tutorials/02_your_first_verified_state_machine.md) · [扩展快速入门](docs/tutorials/QUICKSTART.md) · [浏览器 Wasm Playground](playground/index.html) |
| **操作指南** *（任务导向）* | [在 Rust Cargo 中嵌入 Gift](docs/how-to/embed_gift_in_rust_cargo.md) · [编写地道 Gift 代码](docs/guides/AUTHORING_IDIOMATIC_GIFT.md) · [代码生成与编译目标](docs/guides/CODEGEN_AND_TARGETS.md) · [测试与诊断](docs/guides/TESTING_AND_DIAGNOSTICS.md) |
| **原理解释** *（理解导向）* | [何时不该用 Gift 与诚实对比](docs/concepts/WHEN_NOT_TO_USE_GIFT.md) · [语言哲学与选择性控制](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [验证与证明矩阵](docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [ADR-078：永久 Rust 编译器与非自举裁决](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [编译器架构](docs/architecture/README.md) · [系统架构](docs/i18n/zh-CN/ARCHITECTURE.md) · [信任边界](docs/i18n/zh-CN/TRUST_BOUNDARY.md) |
| **参考手册** *（查阅导向）* | [CLI 参考手册](docs/reference/CLI_REFERENCE.md) · [工具链与构建配置](docs/reference/TOOLCHAIN.md) · [Rust 2024 分区规范](docs/reference/RUST_2024_ZONE_PARTITION.md) · [`v0.3.0` 发布说明](docs/releases/v0.3.0.md) · [系统快照](docs/generated/SYSTEM_SNAPSHOT.md) · [基准测试套件](benchmarks/README.md) |
| **规范与架构图** | [Clean Spec v1.0 导航](spec/README.md) · [LLM 编写契约](llms-spec.txt) · [30 图可视化架构中心（`G01`–`G30`）](docs/diagrams/README.md) · [Lean 4 证明套件](proofs/README.md) |
| **现行 RFC** | [RFC 流程](rfcs/README.md) · [RFC-001（泛型与后端整合）](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002（真 GFC3 与 Wall-2）](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003（运行时与 C-ABI）](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004（十行业领域闭合）](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005（MECE 宪法）](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) |

## 诚实工程状态与验证边界

Gift 严格区分当前已验证能力、活跃工程里程碑与根本性的数学边界。实时 crate 数量、Wall-2 指标与定理清单由[系统快照](docs/generated/SYSTEM_SNAPSHOT.md)自动生成；当前进展追踪于[项目状态](docs/i18n/zh-CN/PROJECT_STATUS.md)、[开放缺口](docs/i18n/zh-CN/OPEN_GAPS.md)与[路线图](docs/i18n/zh-CN/ROADMAP.md)。

保证层级遵循严格格 `T0 < L1 < L2 < L2.5 < L3`，规范定义见 [`TRUST_BOUNDARY.md`](docs/i18n/zh-CN/TRUST_BOUNDARY.md)：`T0` 线协议/常量一致性加上三级全信息分形 MECE 验证（`S1`–`S6` 最小正交商集及 [`scripts/check_semantic_mece.py`](scripts/check_semantic_mece.py) 强制的 101/101 `OpCode` 完备覆盖）与 `L2` 实时 `z3 4.8.12 + cvc5 1.0.3` / Wall-2 `GFC3-v1` 检查（配合 [`crates/gift-codegen/src/rust0/`](crates/gift-codegen/src/rust0/) 中的 6 子模块 Rust-0 发射器）已实时通过；`L1`（`97` 个 Lean 4 文件、`1,789` 条定理、`0 sorry`）在外部 CI（[`.github/workflows/lean4-and-mece-ci.yml`](.github/workflows/lean4-and-mece-ci.yml)）中执行实时 `lake build`，本地离线检查将其视为静态基线；`L2.5`/`L3` 提取与认证代码生成仍在 [`GAP-V3-01`](docs/i18n/zh-CN/OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) 下开放。

## 许可协议与贡献

Gift 采用由 [REUSE.toml](REUSE.toml)（REUSE 3.2 规范）强制约束的**分层 MECE 开源许可架构**，完整许可全文存放于 [`LICENSES/`](LICENSES/)：

| 层级 | 覆盖范围 | 许可协议 | 设计考量 |
| :--- | :--- | :--- | :--- |
| **核心工具链与 Wall-2 TCB** | 编译器（除 `gift-runtime` 外的 `crates/*`）、Wall-2 验证器（`tcb/*`、`bin/*`）、自举代码（`compiler/*`）、脚本与机器清单（`scripts/*`、`spec/machine/*`） | **MPL-2.0**（[LICENSE](LICENSE)） | 弱文件级 Copyleft，守住核心语言护城河同时兼容大厂合规使用 |
| **用户产物层** | 标准库（`std/*`）、运行时（`crates/gift-runtime/*`）、`contracts/*`、`examples/*`、`benchmarks/*`、`playground/*` 及编译器生成/弹出的 `rust0` 输出 | **Apache-2.0 WITH LLVM-exception**（[Apache-2.0](LICENSES/Apache-2.0.txt) · [LLVM-exception](LICENSES/LLVM-exception.txt)） | 零传染，商业闭源产品可放心链接与分发编译产物 |
| **形式化证明层** | 机械化 Lean 4 证明套件（`proofs/lean4/*`） | **Apache-2.0**（[Apache-2.0](LICENSES/Apache-2.0.txt)） | 与上游 Lean 4 及 Mathlib 生态 100% 兼容 |
| **文档与规范** | 文档、规范性自然语言标准与架构决策记录（`docs/*`、`spec/*.md`、`*.md`） | **CC-BY-4.0**（[CC-BY-4.0](LICENSES/CC-BY-4.0.txt)）；内嵌代码片段同步豁免适用 **MIT-0**（[MIT-0](LICENSES/MIT-0.txt)） / **Apache-2.0** | 保障文档署名权，同时允许无摩擦复用代码示例 |

所有代码与文档贡献均须签署 [CLA.md](CLA.md) 中的个人（ICLA）或企业（CCLA）贡献者许可协议并遵循 DCO 署名。归属与引用元数据详见 [NOTICE](NOTICE) 与 [CITATION.cff](CITATION.cff)。
