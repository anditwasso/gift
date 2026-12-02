> **语言**: [English](../../../../how-to/embed_gift_in_rust_cargo.md) | **简体中文**

# 操作指南：在现有 Rust Cargo 项目中嵌入 Gift 内核

本指南说明如何以**零运行时锁定**的方式在现有 Rust 应用中渐进式引入 Gift。你只需用 `.gift` 编写纯领域内核，检查契约并消解所有 `decide` 空洞，将其弹出为 `#![no_std]`、`#![forbid(unsafe_code)]` 且零依赖的 Rust 2024 crate，然后像引入普通库一样导入现有 Cargo 工作区。

即便你的团队将来停止使用 Gift，弹出的 Rust crate 依然是可读性良好的纯 Rust 2024 源码，对 `giftc`、`gift-runtime` 或任何 Gift crate 均无依赖。

## 前置条件

- 一个现有的 Rust Cargo 项目（兼容 [`rust-toolchain.toml`](../../../../../rust-toolchain.toml) 规定的 Rust 2024 版本与工具链）。
- 已构建的 `giftc` 可执行文件（以及用于独立 Wall 2 证书校验的 `gift-verifier`）。
- 一个 `.gift` 领域模块（本指南使用 [5 分钟快速上手](../tutorials/01_five_minute_quickstart.md) 中的 `ledger.gift`）。

## 第 1 步：检查契约、消解 `decide` 空洞并弹出三区工作区

在弹出前，运行 `giftc check --llm-compact`，以紧凑、机器可解析的诊断流验证类型、效应、双重污点边界与契约（参见 [`llms-spec.txt`](../../../../../llms-spec.txt)）：

```sh
giftc check ledger.gift --llm-compact
```

如果 `ledger.gift` 中包含未消解的 `decide` 空洞，请先在构建或弹出前完成消解（生产模式的 `giftc build` 与 `giftc eject` 遇到未消解空洞会失效即关闭）。当约束发生冲突时，`giftc check` 会报告映射到精确 `GFTSPAN1` 源码区间的 MARCO 最小不可满足子集（MUS）与最小修正子集（MCS，`M|mus=[...]|mcs=[...]`）；若空洞存在唯一解，则可通过 `giftc fix --fill-decide ledger.gift` 自动填充。

检查通过后，弹出自包含的三 crate Rust 2024 工作区：

```sh
giftc eject ledger.gift -o crates/ledger-kernel
```

`giftc eject` 会生成如下确定性目录布局：

```text
crates/ledger-kernel/
├── Cargo.toml                 # Workspace root (resolver = "3", release LTO profile)
├── core_domain/               # Zone A: #![no_std], #![forbid(unsafe_code)], 0 dependencies
│   ├── Cargo.toml
│   └── src/lib.rs             # Pure domain structs, functions, and #[repr(u8)] DomainError
├── app_workflow/              # Zone B: #![forbid(unsafe_code)], depends only on core_domain
│   ├── Cargo.toml
│   └── src/lib.rs             # Outcome4<T, DomainError>, Outcome4Tag, and workflow entrypoints
└── host_runtime/              # Zone C (ZoneC-Safe): #![forbid(unsafe_code)], std host wrapper
    ├── Cargo.toml
    └── src/main.rs            # Untrusted<T> ingress validation and catch_unwind panic firewall
```

> **单文件替代方案：** 如果你只需要一个可通过 `mod` 引入的单 `.rs` 模块，可运行 `giftc build ledger.gift --target rust0 -o src/generated/ledger_core.rs`。当你希望借助 Cargo 强制隔离 crate 边界（`core_domain` + `app_workflow`）时，请使用 `giftc eject`。

## 第 2 步：将 `core_domain`（及 `app_workflow`）加入现有 `Cargo.toml`

你**无需**采用 `host_runtime/src/main.rs`——现有的 Rust 服务本身即充当 Zone C（显式不安全/FFI 边界区）。请将 Zone C 边界清晰划分为两个子层：

- **`ZoneC-Safe`**：安全 Rust（`#![forbid(unsafe_code)]`）编写的 HTTP/RPC 处理器、序列化适配器、`Untrusted<T>` 输入校验器以及 `std::panic::catch_unwind` panic 防火墙。
- **`ZoneC-UnsafeFFI`**：任何 `unsafe` C 库、操作系统系统调用或裸硬件 FFI 垫片，严格隔离在强类型 `port` 适配器（或进程外 / RLBox / Wasm-Det 沙箱）之后，确保裸指针绝不越界进入 `app_workflow` 或 `core_domain`。

在你的服务的 `Cargo.toml` 中将 `core_domain`（以及用于 `Outcome4` 的 `app_workflow`，可选）添加为路径依赖：

```toml
[dependencies]
core_domain = { path = "crates/ledger-kernel/core_domain" }
app_workflow = { path = "crates/ledger-kernel/app_workflow" }
```

由于 `core_domain/Cargo.toml` 的 `[dependencies]` 表为空且标注了 `#![no_std]`，它不会向你的 `Cargo.lock` 引入任何传递依赖，并且可同样无缝运行在 `no_std` 嵌入式固件、WebAssembly 或 Tokio/Axum 后端服务中。

## 第 3 步：跨越清晰的宿主与污点边界调用内核

在 `ZoneC-Safe` 边界校验外部输入、强制执行双重污点隔离、调用纯内核（Zone A/B），并对规范的 0 索引 `Outcome4` 半格（`Ok(0) < Fail(1) < Cancel(2) < Halt(3)`）执行穷尽匹配：

```rust
use app_workflow::{Outcome4, run_domain_workflow};
use core_domain::DomainError;

/// Example ZoneC-Safe HTTP/RPC handler boundary in your existing Rust service.
pub fn handle_settlement_request() -> Result<i64, String> {
    match run_domain_workflow() {
        Outcome4::Ok(settled_balance) => Ok(settled_balance),
        Outcome4::Fail(err) => Err(map_domain_error(err)),
        Outcome4::Cancel(reason) => Err(format!("cancelled cleanly ({reason:?})")),
        Outcome4::Halt(fault) => Err(format!("contained deterministic halt ({fault:?})")),
    }
}

fn map_domain_error(err: DomainError) -> String {
    match err {
        DomainError::ArithmeticOverflow => "422 arithmetic overflow".to_string(),
        DomainError::DivisionByZero => "422 division by zero".to_string(),
        DomainError::InvalidInput => "400 invalid domain input".to_string(),
        DomainError::ContractViolation => "409 contract invariant violated".to_string(),
    }
}
```

### 边界保障与双重污点纪律

- **`Outcome4` 与 `UnwindTier` 正交**：`Outcome4`（`Ok`、`Fail`、`Cancel`、`Halt`）刻画运行时退出严重度，而静态回滚策略（`Strict`、`Iso`、`Adj`、`HostPanic`）是栈帧与宿主 panic 防火墙的正交编译期属性。
- **Zone C 处的双重污点格（信息流控制（IFC））**：
  - **完整性（`Untrusted` vs. `Clean`）**：将所有网络、文件与 FFI 输入视为 `Untrusted`；在 `ZoneC-Safe` 边界完成范围、UTF-8 与线协议标签校验后，再将 `Clean` 值传入 `core_domain`。
  - **机密性（`CryptoSecret` vs. `PrivacyPhi`）**：将密码学材料（`CryptoSecret`）限定在恒定时间、自动清零的 `.expose_scoped` 作用域内，严禁记入日志或持久化；对受监管的个人或健康字段（`PrivacyPhi`），在遥测或对外导出前必须经过显式脱敏与策略门控。
- **`core_domain` 零 `unsafe` 且零 panic**：`core_domain` 强制 `#![forbid(unsafe_code)]`，使用受检算术返回 `Result<T, DomainError>`，并生成不依赖 `std` 即实现 `core::fmt::Display` 与 `core::error::Error` 的紧凑 `#[repr(u8)]` 错误枚举。

## 第 4 步：在 CI 中验证零漂移、证明层级（`T0`–`T3`）与跨层因果四元组

在 CI 中加入以下流水线，校验零弹出漂移、运行 Clippy、导出 `gift.causal_quadruple.v1` 审计记录（[`spec/causal_quadruple.schema.json`](../../../../../spec/causal_quadruple.schema.json)），并通过 Wall 2 校验 `GFC3-v1` 证书：

```sh
# 1. Compact static & contract check (fails closed on unresolved decide holes)
giftc check ledger.gift --llm-compact

# 2. Re-eject to a temporary directory and verify zero drift against checked-in Rust-0
giftc eject ledger.gift -o target/ci_eject_check
diff -ru crates/ledger-kernel/core_domain/src/lib.rs \
         target/ci_eject_check/core_domain/src/lib.rs

# 3. Enforce clean compilation and Clippy on the ejected kernel
cargo clippy --manifest-path crates/ledger-kernel/core_domain/Cargo.toml \
  --all-targets -- -D warnings

# 4. Export content-addressed causal quadruple (L0-L3 + GFTSPAN1 + MARCO MUS)
giftc inspect ledger.gift \
  --export-causal-quadruple target/ledger.causal.jsonl \
  --with-proofs --strict-span-audit

# 5. Verify the GFC3-v1 certificate with the isolated Wall 2 verifier
giftc verify ledger.gift --emit-gfc3 target/ledger.gfc3
gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact ledger.gift
```

遵循证明层级诚实原则，在发布清单中如实记录保障等级（参见 [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) 与 [`CLI_REFERENCE.md`](../../../../reference/CLI_REFERENCE.md)）：

| 证明层级 | 对嵌入式 Crate 的含义 |
| :--- | :--- |
| **`T0_UNPROVED`** | 未验证或标注为信任边界的代码（例如 `ZoneC-UnsafeFFI` 适配器）。 |
| **`T1_RUNTIME_CHECKED`** | 经由单元测试、属性测试、确定性仿真测试（DST）与运行时断言（`core_domain` 受检算术）检验。 |
| **`T2_WALL2_CERTIFIED`** | 由 `gift-verifier`（`GFC3-v1` + Wall 2 微内核）独立见证，并附带哈希绑定的产物回执。 |
| **`T3_LEAN4_EXTRACTED`** | 从源码到生成代码的端到端 Lean 4 机械化提取与精化证明（开放工作，见 [`GAP-V3-01`](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)）。 |

由于 `giftc` 确定性地排序符号（`BTreeMap`/`BTreeSet`）且不在生成的 Rust-0 文件中嵌入时间戳，`diff -ru` 在不同机器间保持逐字节稳定。

## 第 5 步：永久弹出（退出策略）

你可以在任意时刻将 Gift 从代码仓库中彻底移除：

1. 删除 `ledger.gift` 以及 CI 中的 `giftc` / `gift-verifier` 步骤。
2. 将 `crates/ledger-kernel/core_domain`（以及按需使用的 `app_workflow`）保留为工作区中的普通手工维护 Rust crate。

整个过程不遗留任何垫片 crate、运行时库或过程宏需要清理。
