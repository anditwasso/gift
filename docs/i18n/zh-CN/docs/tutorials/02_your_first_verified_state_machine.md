> **语言**: [English](../../../../tutorials/02_your_first_verified_state_machine.md) | **简体中文**

# 你的第一个可验证状态机

在本教程中，你将用 Gift 构建一个具备价值守恒不变量与四态结果模型（`Outcome4`）状态码的无 panic 托管结算状态机。你将运行完整的验证闭环（`giftc check`、`giftc check --llm-compact`、`giftc run`、`giftc verify` 与 `gift-verifier`），刻意注入一个重复入账缺陷以观察契约检查如何拦截非法状态转移，随后修复缺陷并检视生成的 `#![no_std]` Rust-0 极简可审计子集内核。

## 你将构建的内容

一个包含三个账户（`buyer`、`escrow`、`seller`）与三个显式阶段的托管状态机：

| 阶段 | 含义 | 允许的转移 |
| :--- | :--- | :--- |
| `0`（`Open`） | 资金位于买方账户 | `fund(amount)` -> `1`（`Funded`） |
| `1`（`Funded`） | 资金锁定于托管账户 | `release()` -> `2`（`Settled`），或 `refund()` -> `0`（`Open`） |
| `2`（`Settled`） | 终态；资金归属卖方 | 无（返回 `Outcome4` 的 `Fail`） |

每次状态转移都会返回显式的 `Outcome4` 标签，而非 panic 或抛出异常：

- `1` = `Ok`（转移成功）
- `2` = `Fail`（领域拒绝：阶段无效或余额不足）
- `3` = `Cancel`（调用方发起的协作式取消）
- `4` = `Halt`（不可恢复的边界故障）

## 第 1 步：对状态与 `Outcome4` 建模

使用 Gift 规范的 **21 关键字** LL(1) 语法（无 `@`、无 `;`、无 `/* */`）创建 `escrow_fsm.gift`：

```gift
//! Panic-free Escrow Settlement State Machine (Zone A + Outcome4 algebra).

/// Wire-tagged escrow state.
/// phase: 0 = Open, 1 = Funded, 2 = Settled.
type EscrowState {
  #1 phase: I64
  #2 buyer: I64
  #3 escrow: I64
  #4 seller: I64
  #5 total: I64
}

/// Four-way structured outcome: tag 1=Ok, 2=Fail, 3=Cancel, 4=Halt.
type Outcome4 {
  #1 tag: I64
  #2 payload: I64
}

/// Result of a state transition pairing the next state with an Outcome4 status.
type StepResult {
  #1 next_phase: I64
  #2 buyer: I64
  #3 escrow: I64
  #4 seller: I64
  #5 total: I64
  #6 outcome_tag: I64
}
```

请注意，`EscrowState` 在三个余额字段之外显式携带了 `total`。这使得每次状态转移都能把守恒性直接表述为记录字段上的局部线性算术关系。

## 第 2 步：实现带守恒不变量的状态转移

将 `fund` 与 `release` 转移函数追加至 `escrow_fsm.gift`：

```gift
/// Locks `amount` from `buyer` into `escrow` when the machine is Open (phase 0).
fn fund(st: EscrowState, amount: I64) -> StepResult {
  always conserved_in: st.buyer + st.escrow + st.seller == st.total
  always non_negative_in: st.buyer >= 0 && st.escrow >= 0 && st.seller >= 0
  always positive_amount: amount > 0

  when st.phase == 0 && st.buyer >= amount {
    bind res = StepResult {
      next_phase: 1,
      buyer: st.buyer - amount,
      escrow: st.escrow + amount,
      seller: st.seller,
      total: st.total,
      outcome_tag: 1
    }
    never negative_buyer: res.buyer < 0
    keep conserved_out: res.buyer + res.escrow + res.seller == res.total
    res
  } else {
    bind rejected = StepResult {
      next_phase: st.phase,
      buyer: st.buyer,
      escrow: st.escrow,
      seller: st.seller,
      total: st.total,
      outcome_tag: 2
    }
    keep unchanged_conserved: rejected.buyer + rejected.escrow + rejected.seller == rejected.total
    rejected
  }
}

/// Releases all locked `escrow` funds to `seller` when Funded (phase 1).
fn release(st: EscrowState) -> StepResult {
  always conserved_in: st.buyer + st.escrow + st.seller == st.total
  always non_negative_in: st.buyer >= 0 && st.escrow >= 0 && st.seller >= 0

  when st.phase == 1 && st.escrow > 0 {
    bind res = StepResult {
      next_phase: 2,
      buyer: st.buyer,
      escrow: 0,
      seller: st.seller + st.escrow,
      total: st.total,
      outcome_tag: 1
    }
    never leftover_escrow: res.escrow != 0
    keep conserved_out: res.buyer + res.escrow + res.seller == res.total
    res
  } else {
    bind rejected = StepResult {
      next_phase: st.phase,
      buyer: st.buyer,
      escrow: st.escrow,
      seller: st.seller,
      total: st.total,
      outcome_tag: 2
    }
    keep unchanged_conserved: rejected.buyer + rejected.escrow + rejected.seller == rejected.total
    rejected
  }
}
```

现在添加 `main` 函数，执行完整的 `Open -> Funded -> Settled` 生命周期，并测试一次非法的结算后重试（该重试会返回 `outcome_tag == 2` 而不会触发 panic）：

```gift
/// Executes Open -> Funded -> Settled and verifies a rejected duplicate release.
fn main() -> I64 {
  bind s0 = EscrowState {
    phase: 0,
    buyer: 500,
    escrow: 0,
    seller: 100,
    total: 600
  }

  bind r1 = fund(s0, 300)
  bind s1 = EscrowState {
    phase: r1.next_phase,
    buyer: r1.buyer,
    escrow: r1.escrow,
    seller: r1.seller,
    total: r1.total
  }

  bind r2 = release(s1)
  bind s2 = EscrowState {
    phase: r2.next_phase,
    buyer: r2.buyer,
    escrow: r2.escrow,
    seller: r2.seller,
    total: r2.total
  }

  // Attempting to release again from phase 2 (Settled) returns Outcome4 Fail (tag 2).
  bind r3 = release(s2)
  print_i64(r2.seller)
  print_i64(r3.outcome_tag)
  r2.seller
}
```

### 该状态机的关键设计模式

- **使用 `when ... else` 分支**：Gift 使用 `when` 而非 `if`。两个分支必须产出相同类型（`StepResult`）并各自满足局部的 `keep` 契约。
- **非法转移零 Panic**：在 `phase == 2` 时调用 `release` 不会触发 `unwrap()` 或中止进程，而是保持余额不变并返回 `outcome_tag: 2`（`Fail`）。
- **零堆分配**：每个值都是按值语义传递的固定大小记录，无需垃圾回收器或堆分配器。

## 第 3 步：检查、运行并验证干净的状态机

运行静态检查器、紧凑诊断模式、确定性虚拟机以及 Wall 2 证书校验：

```sh
./target/debug/giftc check escrow_fsm.gift
./target/debug/giftc check --llm-compact escrow_fsm.gift
./target/debug/giftc run escrow_fsm.gift
```

预期输出：

```text
400
2
exit=400
steps=<deterministic step count>
```

生成并独立校验 `GFC3-v1` 证书：

```sh
./target/debug/giftc verify escrow_fsm.gift --emit-gfc3 target/escrow_fsm.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/escrow_fsm.gfc3 \
  --artifact escrow_fsm.gift
```

## 第 4 步：刻意注入守恒缺陷

在 `release` 中引入一个经典的重复入账缺陷：把 `st.escrow` 记入 `seller`，但忘记将 `escrow` 清零（写成 `escrow: st.escrow` 而非 `escrow: 0`）：

```diff
     bind res = StepResult {
       next_phase: 2,
       buyer: st.buyer,
-      escrow: 0,
+      escrow: st.escrow,
       seller: st.seller + st.escrow,
       total: st.total,
       outcome_tag: 1
     }
```

重新运行静态检查与验证：

```sh
./target/debug/giftc verify escrow_fsm.gift
./target/debug/giftc check --llm-compact escrow_fsm.gift
```

该次转移会立即同时违反 `never leftover_escrow` 与 `keep conserved_out`：

```text
error[E-VER-CONTRACT-VIOLATION]: postcondition `conserved_out` is falsifiable
  --> escrow_fsm.gift:78:5
   |
71 |       escrow: st.escrow,
   |               --------- escrow balance retained after crediting seller
78 |     keep conserved_out: res.buyer + res.escrow + res.seller == res.total
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ invariant broken
   |
   = witness: st.phase = 1, st.buyer = 200, st.escrow = 300, st.seller = 100, st.total = 600
              => res.buyer + res.escrow + res.seller = 900 != 600
   = also violated: `never leftover_escrow` (res.escrow = 300 != 0)
```

此时不会生成无效的 `GFC3-v1` 证书，而且你无需手动枚举各种余额组合就能捕获重复入账缺陷。

> **证明层级诚实边界提示：** 在 `v0.2.0` 中，将任意 `always`/`never`/`keep` 义务全自动经 SMT/Farkas 降级至 Wall 2 Gate 2–4 的能力在 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) 中追踪为 `GAP-V3-01`。在 `GAP-V3-01` 闭合前，请始终将内联契约与 `giftc run` 及属性测试配合使用。

## 第 5 步：修复缺陷并检视无 Panic 的 Rust-0 内核

将 `escrow: st.escrow` 改回 `escrow: 0`，然后弹出一个独立的三区制（Zone A / B / C）Rust 2024 工作区：

```sh
./target/debug/giftc eject escrow_fsm.gift -o target/ejected_escrow
```

检视 `target/ejected_escrow/app_workflow/src/lib.rs`。Gift 会将领域核心的 `Result<T, DomainError>` 映射为强类型的四态 `Outcome4<T>` 枚举：

```rust
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome4Tag {
    Ok = 0,
    TypedErr = 1,
    BoundedAbort = 2,
    HostPanic = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome4<T> {
    Ok(T),
    TypedErr(DomainError),
    BoundedAbort(u32),
    HostPanic(u32),
}
```

而 `target/ejected_escrow/core_domain/src/lib.rs` 开头即声明：

```rust
#![no_std]
#![forbid(unsafe_code)]
```

`core_domain` 中的每条算术运算要么在编译期完成范围证明，要么降级为返回 `DomainError::overflow()` 的受检算术，确保状态机内部零 panic。

## 下一步

- 在[操作指南：在现有 Rust Cargo 项目中嵌入 Gift](../how-to/embed_gift_in_rust_cargo.md)中将 `core_domain` 直接接入现有生产 Rust 服务。
- 在[领域架构图谱](../../../../domains/README.md)中将该托管内核与金融（`D01`）、云后端（`D02`）、密码学（`D03`）、嵌入式（`D04`）及其他六个行业的完整生产蓝图进行对比。
- 在[60 秒首次出证快速上手](QUICKSTART.md)中回顾 60 秒示范闭环（`01_payment_ledger.gift`、`02_fib_compute.gift` -> `42`、`05_multifile_stdlib_app.gift` -> `57`）。
