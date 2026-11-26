---
id: SPEC-M7
status: frozen
cell: I4,I5->O3,O4/Rust0-TCB+Zero-Alloc
discipline: Compilation/Formal-TCB
axis: Rust0-Wall2-Constitution
owns_goals: [G-13, G-14, G-15, G-16, G-19]
covers_goals: [G-06, G-12, G-13, G-14, G-15, G-16, G-19]
---

# Gift `Rust-0` 目标语言语法边界与独立 Wall 2 验证器宪法（`SPEC-M7`）

> **权威定位**：冻结矩阵单元 `I4,I5 -> O3,O4` 规范，精确定义确定性 Rust 2024 子集 `Rust-0` 的目标语法黑白名单、抹除复杂 Rust 特性所需的 6 项底层补偿机制，以及独立极简 **Wall 2 验证器**（`crates/gift-verifier/`）。
> **关联入口**：[宪法与总账](./00_CONSTITUTION_AND_NUMBERS.md) · [系统完备状态表](../MASTER_STATUS_TABLE.md) · [AI 索引](../../llms.txt)
> **标的归属**：主责第 4 跳 $C \to M$ 全四公理 `G-13`–`G-16` 与元闭环 `G-19`（`decide` 待决洞与 `Untrusted<Proposal>` 的 Wall 2 独立核验），协覆盖 `G-06`（`GFC1` 无环信任）与 `G-12`（零开销效应与通道等价）。契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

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

## 6. `Rust-0` 工程权衡、6+6 吸收边界、Zone C 职责与三层分工（90% / 9% / 1%）

### 6.1 裁剪约 70% 完整 Rust 复杂度的 10 项诚实权衡

| # | 被裁剪特性 | 真实工程代价 | 核心缓解与边界 |
| :-: | :--- | :--- | :--- |
| 1 | `unsafe` / SIMD / 内联汇编 | 极限热点可能慢 10%–50%，无法写侵入式无锁结构 | 经压测证实的热点下沉至 Zone C 纯算子 |
| 2 | `dyn Trait` 与动态插件 | 单态化代码膨胀；无 `dlopen` 运行期插件 | 核心控制泛型扇出；动态插件隔离于 Zone C |
| 3 | `HashMap`（全用 `BTree`） | 百万级点查慢 2–4× | 吸收确定性固定种子 `DetIndexMap` 填平性能差 |
| 4 | 显式生命周期 `'a` | 无法在结构体中直接持 `&'a str` 零拷贝视图 | 吸收 `(buf, start, len)` `SliceRef` + 区间擦除 |
| 5 | `Rc`/`Mutex`/带环对象图 | 一般有向图需改写为 Arena + 整数下标 | Arena + Perceus `rc==1` 原地复用 |
| 6 | 原生 `async fn`/`Pin` | 需桥接 Tokio；扁平状态机帧可能略大 | 编译器在 Zone B↔C 边界自动生成 `impl Future` 桥接 |
| 7 | `wrapping_*` 回绕算术 | 无法手写 SHA-256/BLAKE3/LZ4 等回绕原语 | 统一交由 Zone C 已审计密码学/压缩库 |
| 8 | 裸 `f32`/`f64` 浮点 | 无法直接利用硬件 FMA/向量化浮点流水线 | 金融用 `Decimal`/`I256`；AI/GPU/DSP 归 Zone C |
| 9 | 过程宏与 `macro_rules!` | 丧失用户自定义内部 DSL | 封闭类型宇宙编译器内置结构归纳合成（零 `@` 宏） |
| 10 | 后端复杂度转移 | 借用/卫生/布局复杂度 100% 转移至编译器后端 | 锁定在单一可审计后端 + 3 依赖独立 `gift-verifier` |

### 6.2 6+6 机制边界：6 项核心吸收 vs 6 项永久 Zone C

- **必须吸收进 Gift / `Rust-0`（6 项）**：① 确定性 `DetIndexMap`；② 零拷贝 `(buf, start, len)` `SliceRef` + 区间擦除；③ Perceus `rc == 1` 原地复用；④ 边界自动 `impl Future` 异步桥接；⑤ Zone C 自动防火墙（`catch_unwind` + `Untrusted<T>` + `within`）；⑥ 纯 Rust `crates/gift-ops/` 控制面原语。
- **永久留在 Zone C、严禁吸收入 `Rust-0`（6 项）**：① `unsafe`/裸指针/SIMD/内联汇编；② `wrapping_*` 密码学与压缩底层；③ 裸 IEEE-754 浮点与 GPU/CUDA 核；④ `dyn Trait`/`dlopen` 动态插件；⑤ 重型外部基础设施驱动（Postgres/HTTP/gRPC/Kafka/S3）；⑥ 过程宏与 `build.rs` 任意构建期代码执行。

### 6.3 Zone C 五大合法用途、三层语言分工与 L4–L8 后验补丁

- **Zone C 原生 Rust 五大合法用途**：① Anti-NIH 外部生态驱动薄封装（~60%）；② OS 持久性与系统调用（`O_DIRECT` + `fsync`、`mlock`、`SIGTERM`、HSM/KMS）；③ `wrapping_*` 密码学与压缩原语；④ 经剖析证实的 SIMD/GPU 热点（~15%）；⑤ Brownfield 存量系统渐进接入。**铁律红线**：Zone C 严禁承载任何业务逻辑、状态机流转或资金守恒裁决。
- **三层语言分工**：**~90% Gift（`Rust-0` 核心业务与状态机）** / **~9% Zone C Safe Rust（生态驱动与 OS 边界）** / **~1% Zone C C/Zig/ASM/CUDA（极限硅片算子）**。
- **三道 L4–L8 低成本后验补丁**：① L4–L5：LLVM / Cranelift / `gift-vm` 三路 DDC + `zeroize` + `dudect` 常量时间检测；② L6：ELF `.stack_sizes` 硬核验 $\le 16\text{ KiB}$ + `--remap-path-prefix` 逐字节可复现构建；③ L7–L8：`O_DIRECT` + `fsync` 真落盘 + CRC32C / BLAKE3 端到端防介质静默坏数据。
