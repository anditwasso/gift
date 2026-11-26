---
id: SPEC-M7
status: frozen
cell: I4,I5->O3,O4/Rust0-TCB+Zero-Alloc
discipline: Compilation/Formal-TCB
axis: Rust0-Wall2-Constitution
---

# Gift `Rust-0` 目标语言语法边界与独立 Wall 2 验证器宪法（`SPEC-M7`）

> **权威定位**：冻结矩阵单元 `I4,I5 -> O3,O4` 规范，精确定义确定性 Rust 2024 子集 `Rust-0` 的目标语法黑白名单、抹除复杂 Rust 特性所需的 6 项底层补偿机制，以及独立极简 **Wall 2 验证器**（`crates/gift-verifier/`）。
> **关联入口**：[宪法与总账](./00_CONSTITUTION_AND_NUMBERS.md) · [系统完备状态表](../MASTER_STATUS_TABLE.md) · [AI 索引](../../llms.txt)

## 一、双墙信任隔离架构（Two-Wall Trust Architecture）

```text
Gift 源码 (.gift)
   │  [Wall 1：不可信前端与 SMT/CHC 求解器 —— crates/gift-v1-frontend/]
   ▼
Rust-0 目标码 (.rs, Rust 2024 子集) + GFC1 v2 证书 (144B 头 + 证明流)
   │  [Wall 2：独立极简 TCB —— crates/gift-verifier/ (< 1,200 行, 仅 {syn, sha2, blake3})]
   │  ├─ 闸门 1：Rust-0 AST 白名单与 strict_core_m0()（E-W2-HEAP-ALLOC）
   │  ├─ 闸门 2：无环调用图 DAG 检查（E-W2-CALL-CYCLE）
   │  ├─ 闸门 3：-O0 静态栈帧 DP <= 16 KiB（E-MEM-STACK-OVERFLOW）
   │  └─ 闸门 4：GFC1 v2 144B 双哈希（SHA-256 + BLAKE3）与证明内核核验
   ▼
rustc --edition 2024 -C overflow-checks=on -F unsafe_code  ──►  已验签原生 / Wasm / MCU 产物
```

## 二、`Rust-0` 精确语法边界（白名单 vs 永久黑名单）

### 2.1 允许白名单
- **模块与属性**：`#![forbid(unsafe_code)]`、`#![no_std]`（`core_m0`）、`#![deny(clippy::indexing_slicing)]`、`#[repr(C)]`、`#[doc = "gift:vc:v2:..."]`。
- **值语义与 ABI**：栈值、显式 move、`Copy` 标量、单层匿名借用（`&T` / `&mut T`）、5 参 `core_m0` 双缓冲 ABI（`&State, &Event, &StepCtx, OneShotLease<StepCap>, &mut StepScratch`）。
- **纯函数与控制流**：`pub fn` / `fn`、平坦 `M0-ANF` 绑定、`if / else`、静态有界循环、带标签 `'__gift_try_<id>` 代码块。
- **ADT 与模式匹配**：`struct`、`enum`、Maranget 穷尽 `match`、只读守卫表达式。
- **常量泛型与确定性集合**：`const N: usize`、`[const { None }; N]`、`DetIndexMap<K, V, const N: usize>`、`BoundedSet<T, const N: usize>`、`BoundedVec<T, const N: usize>`、`BoundedStr<const N: usize>`。
- **代数错误与受检算术**：`Result<T, E>`、`Option<T>`、`checked_*`、`saturating_*`、`Decimal<S>`（`crates/gift-numerics/`）。

### 2.2 严格禁用黑名单
| 禁止构造 | 拦截闸门与错误码 | 根本原因 |
| :--- | :--- | :--- |
| `unsafe` / 裸指针 / `extern "C"` / `union` | `rustc -F unsafe_code` + `E-W2-UNSAFE-FORBIDDEN` | 破坏内存安全公理；FFI 严格隔离在 Zone C 防火墙外 |
| 自定义 `macro_rules!` / 过程宏 | `E-W2-MACRO-FORBIDDEN` | 图灵完备任意代码生成破坏源码级 TCB 审计 |
| 显式生命周期 `'a` / HRTB `for<'a>` | `E-W2-LIFETIME-FORBIDDEN` | 签名传染性污染并阻碍 `PersistedCps` 状态序列化 |
| `dyn Trait` / 虚表动态分派 | `E-W2-DYN-TRAIT-FORBIDDEN` | 破坏静态调用图闭合与 16 KiB 栈帧 DP |
| `HashMap` / `HashSet` / `RandomState` | `E-COL-NONDETERMINISTIC` | 随机哈希迭代序破坏共识与 DST 逐比特重放 |
| `async` / `await` / `Future` / `Pin` | `E-W2-ASYNC-FORBIDDEN` | 导致函数染色及不可序列化不透明 Future 状态 |
| 切片/数组直接下标 `arr[i]` | `E-W2-INDEXING-FORBIDDEN` | 隐式越界 panic 路径破坏全函数全能性保证 |
| `unwrap` / `expect` / `panic!` / `unreachable!` | `E-W2-PANIC-CALL-FORBIDDEN` | 撕裂线性资源令牌消费证明 |
| `core_m0` 堆分配（`alloc`/`Box`/`Vec`/`String`/`Rc`/`Arc`/`BTreeMap`/`format!`） | `strict_core_m0()` → `E-W2-HEAP-ALLOC` | 彻底消除 OOM、分配器锁竞争与尾延迟抖动 |
| 直接/互递归与无界循环 | `E-W2-CALL-CYCLE` / `E-W2-UNBOUNDED-LOOP` | 破坏终止性与 `-O0` 16 KiB 静态栈界可判定性 |

## 三、剪除 Rust 复杂性后的 6 项底层补偿机制

| # | 被剪除特性 | 原始工程代价 | Gift 补偿机制 |
| :-: | :--- | :--- | :--- |
| 1 | `'a` 生命周期与可变别名 | 高频深拷贝 | **Perceus `refcount == 1` 原地复用** + `core_m0` 双缓冲稀疏 `clone_from` |
| 2 | `HashMap` + `core_m0` 堆分配 | 缓存污染与刚性上限 | **`DetIndexMap` SoA 零分配集合**（连续键、Niche 长度、可失败 `try_insert`） |
| 3 | `&'a [T]` / `&'a str` 结构体字段 | 零拷贝切片受阻 | **`SliceRef { base_id, offset, len }` 零生命周期视图** + `CasRef` |
| 4 | `async` / `await` | I/O 阻塞或生态分裂 | **无染色 `PersistedCps<S>`** + Tokio / Embassy / DST 三后端桥接 |
| 5 | `unsafe` + 直接 FFI | 生态隔离或 UB 污染 | **Zone C 自动防火墙**（`Untrusted<T>` + `catch_unwind` + `QuarantineGuard`） |
| 6 | 异常 / 裸 `panic!` | Saga/重试/取消状态损坏 | **四态恢复代数**（`Ok < Fail < Cancel < Halt` + 5 级幂等 + R1–R8） |

## 四、独立 Wall 2 验证器（`crates/gift-verifier/`）

- **极简可信基**：严格 3 个依赖（`{syn, sha2, blake3}`）、`< 1,200 LOC`、`#![forbid(unsafe_code)]`、`#![deny(clippy::indexing_slicing)]`。
- **16 KiB 静态栈 DP**：沿无环调用图执行自底向上保守 `-O0` 栈估测；达 `12 KiB` 告警（`W-MEM-STACK-HIGH`），超 `16,384 B` 硬拒（`E-MEM-STACK-OVERFLOW`）。
- **无环调用图 DAG**：三色 DFS 拒绝直接/互递归（`E-W2-CALL-CYCLE`）与间接调用（`E-W2-INDIRECT-CALL`）。
- **`strict_core_m0()` 堆分配拦截器**：强制 `#![no_std]` 并拦截全部堆分配路径与宏（`E-W2-HEAP-ALLOC`）。
- **`GFC1 v2` 144 字节双哈希证书**：
  - `0..4` 魔数 `b"GFC1"`、`4..6` 版本 `2`、`6..8` 标志、`8..12` `stack_bound_bytes <= 16_384`、`12..16` `proof_payload_len <= 16 MiB`；
  - `16..48` `ast_sha256`（`GIFT:W2:AST:V2\0`）、`48..80` `vc_proof_sha256`（`GIFT:W2:VC:V2\0`）、`80..112` `source_blake3`（`GIFT:TC:SRC:V2\0`）、`112..144` `cert_envelope_blake3`（`GIFT:W2:GFC1:ENV:V2\0`）；
  - 失败关闭退出码：`0` 通过、`10` AST 拒绝、`11` 证书或哈希拒绝、`12` I/O 错误。
