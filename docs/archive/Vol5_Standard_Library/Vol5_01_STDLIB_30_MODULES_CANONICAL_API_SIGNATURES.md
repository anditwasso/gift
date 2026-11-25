# Vol 5.01 — Gift v1.0 标准库 30 模块唯一权威 API 签名规范（零漂移 SSOT）

> **标准版本**：Pure Unified Gift v1.0（M40 冻结版 · 纯设计规范 · 零 Rust 实现代码）  
> **语法基线**：7 顶层构造（`use` / `type` / `effect` / `fn` / `handle` / `spec` / `design`）· 精确 30 全局关键字 · 零 `@` 属性 · Return-First 签名 `fn f<T>(...) -> R ! E1 | E2 with Eff when Pred` · 扁平 ACI 错误并集 · `UpperIdent`（无 `_`）/ `LowerIdent`（`snake_case`）词法分区  
> **安全与验证基线**：三区隔离 $Z_A <: Z_B <: Z_C$ · Mode 3 接缝（`Untrusted<T>` / `Verified<T>` / `Secret<T>` / `StaleView<T>`）· Rank-2 `'t` 租户能力流 · `SimRuntime` 1:1 DST · Wall 2 `{syn, sha2}` 零增量 TCB

## 0. 宪法约束与 30 模块零漂移总览

1. **零语法漂移**：回调统一 `fn(Args) -> Ret ! E with Eff`；错误并集扁平 ACI `! E1 | E2`（禁括号）；命名实参用 `:`（`=` 仅用于参数默认值与赋值）；关联常量投影 `C::SCALE`；`StaleView<T>` 与 `StaleMetaView<T, M>` 分离（禁默认类型参数）。
2. **三区隔离**：**Zone A**（`core_m0`，`#![no_std]`、零 `alloc`/零 `unsafe`、全函数、`QF_LIA` + `0x08 EuclidScale`）；**Zone B**（`dist_m2`，效应/并发/持久化与 `SimRuntime` 1:1 同构）；**Zone C**（`host_rt`，网络/外部 IO/LLM/FFI 隔离在 `extern effect` 防火墙后）。
3. **30 模块冻结与五域映射**：Gift v1.0 冻结核心严格限定 30 个规范模块；下表给出本卷五域 API 命名空间与 M37/M40 冻结内核（通过 `export use` 门面与 Zone C `extern effect` 边界保持零模块膨胀）的对齐关系：

| 逻辑分组 | 本卷规范模块 | M37/M40 冻结内核归属 / 能力边界 | 所属区 |
| :--- | :--- | :--- | :---: |
| **G0 自动前奏** | `std.prelude` | `std.core` + `std.ops` + `std.num` + `std.err` + `std.crypto.Secret` | Zone A |
| **G1 核心数据与数值** | `std.mem`, `std.collections`, `std.math`, `std.decimal`, `std.units`, `std.text`, `std.bytes`, `std.simd` | `std.ops`, `std.coll`, `std.num`, `std.money`, `std.text`, `std.bytes` | Zone A / B |
| **G2 效应、并发与持久** | `std.sync`, `std.task`, `std.stream`, `std.time`, `std.cron`, `std.cps`, `std.saga` | `std.conc`, `std.stream`, `std.time`, `std.cron`, `std.durable` | Zone A / B |
| **G3 数据、查询与消息** | `std.codec`, `std.db`, `std.events`, `std.search`, `std.analytics`, `std.cdc`, `std.reconcile` | `std.bytes(Codec/SchemaLens)`, `std.db(RelPlan)`, `std.events`, `std.search`, `std.analytics`, `std.cdc`, `std.reconcile`（+ `std.bitemporal`/`std.audit`） | Zone B / C |
| **G4 网络、鉴权与运维** | `std.net`, `std.http`, `std.auth`, `std.crypto`, `std.observe`, `std.env` | Zone C `extern effect`（`Net`/`Http`/`Env`）+ `std.auth`, `std.crypto`, `std.observe`（+ `std.cache`/`std.ratelimit`/`std.flags`） | Zone A / B / C |
| **G5 AI、UI、FFI 与测试** | `std.ai`, `std.ui`, `std.ffi`, `std.test` | `std.ai`, `std.ui`（Pass-5 DAG）, `std.plugin`/`extern effect`, 内建 `spec` + `SimRuntime`（+ `std.reflect`） | Zone A / B / C |

## 1. `std.prelude`（全局自动导入前奏）
- **区域与能力**：Zone A（`core_m0`，`#![no_std]`；`TotalF64` / `TotalF32` 仅限 Zone B/C，`E-TYP-FLOAT-IN-ZONE-A`）。
```gift
export type Unit = ()
export type Never = |
export type Option<T> = | Some(T) | None
export type Result<T, E> = | Ok(T) | Err(E)
export type Ordering = | Less | Equal | Greater
export type Untrusted<T> = opaque T
export type Verified<T> = opaque T
export type Secret<T> = opaque T
export type StaleView<T> = opaque { value: T, captured_at: WallTime }
export type StaleMetaView<T, M> = opaque { value: T, meta: M, captured_at: WallTime }
export type Qty<D: Dimension, const S: U8> = opaque I128 when S <= 38
export type Decimal<const S: U8> = Qty<One, S>
export type TotalF64 = opaque F64
export type Outcome<T, E> = | Ok(T) | Fail(E) | Cancel(U64, CancelReason) | Halt(HaltReason)
export type CoreErr = | UnexpectedNone | VerificationFailed(Str<64>) | StaleSnapshot(WallTime)
export effect Eq<T>: !CPS {
  fn eq(a: T, b: T) -> Bool
  fn ne(a: T, b: T) -> Bool { !Eq.eq(a, b) }
}
export effect Ord<T>: Eq<T> + !CPS { fn cmp(a: T, b: T) -> Ordering }
export effect Hash<T>: Eq<T> + !CPS { fn hash(val: T, var h: Hasher) -> Unit }
export effect Default<T>: !CPS { fn default() -> T }
export effect Into<Src, Dst>: !CPS { fn into(src: Src) -> Dst }
export effect TryInto<Src, Dst, E>: !CPS { fn try_into(src: Src) -> Dst ! E }
export fn unwrap_or<T>(opt: T?, fallback: T) -> T
export fn ok_or<T, E>(opt: T?, err: E) -> T ! E
export fn untrusted_new<T>(raw: T) -> Untrusted<T>
export fn verify_with<T, E>(raw: Untrusted<T>, pred: fn(T) -> Bool ! E) -> Verified<T> ! E | CoreErr
export fn verified_inner<T>(v: Verified<T>) -> T
export fn stale_read<T>(view: StaleView<T>) -> T
```
- **Layer-2 安全与 DST 契约**：静态禁止空洞验证 `forbid verify_with(raw, _ => true)`；`Secret<T>` 携带 `!Persist`/`!Observe`/`!ReflectLayout` 且析构清零（`E-IFC-SECRET-LEAK`）；`TotalF64` 将全部 NaN 规范化为 `+qNaN` 并满足全序 `OpsLaws`。

## 2. Group 1 — 核心数据与数值计算（8 模块）
### 2.1 `std.mem`（值语义交换与编译期布局边界）
- **区域与能力**：Zone A（`core_m0`，零 `alloc`，无需求效应；布局查询仅限 `P3.75 const`）。
```gift
export type LayoutErr = | OpaqueLayoutBlocked | SecretSizeOracleBlocked
export fn swap<T>(var a: T, var b: T) -> Unit
export fn replace<T>(var dst: T, next: T) -> T
export const fn size_of<T>() -> ByteSize ! LayoutErr
```
- **Layer-2 安全与 DST 契约**：`size_of<Secret<T>>()` 静态阻断防长度侧信道（`E-IFC-SECRET-SIZE-LEAK`）；MVS-2A `var` 排他访问消除别名竞争与 `unsafe` 指针。
### 2.2 `std.collections`（定界零分配集合与代际 Arena）
- **区域与能力**：Zone A（`BoundedVec`/`BoundedMap`/`BoundedSet`/`Arena`/`[T; N]`）· Zone B（`Vec`/`Map`/`Set`）；无 IO 效应。
```gift
export type BoundedVec<T, const N: UInt> = opaque { len: U32 }
export type BoundedMap<K: Hash + Eq, V, const N: UInt> = opaque { len: U32 }
export type BoundedSet<T: Hash + Eq, const N: UInt> = opaque { len: U32 }
export type Arena<T, const N: UInt> = opaque { len: U32, gen: U32 }
export type Key<T> = opaque { slot: U32, gen: U32 }
export type CollErr = | CapacityFull(UInt) | IndexOutOfBounds(UInt, UInt) | KeyNotFound | StaleArenaKey
export fn slice<T, const N: UInt, const K: UInt>(v: [T; N], start: UInt) -> [T; K] when start + K <= N
export fn split_at<T, const N: UInt, const K: UInt>(v: [T; N]) -> ([T; K], [T; N - K]) when K <= N
export fn bvec_push<T, const N: UInt>(var v: BoundedVec<T, N>, item: T) -> Unit ! CollErr
export fn bvec_concat<T, const M: UInt, const N: UInt>(a: BoundedVec<T, M>, b: BoundedVec<T, N>) -> BoundedVec<T, M + N>
export fn bmap_insert<K: Hash + Eq, V, const N: UInt>(var m: BoundedMap<K, V, N>, k: K, val: V) -> V? ! CollErr
export fn bset_insert<T: Hash + Eq, const N: UInt>(var s: BoundedSet<T, N>, val: T) -> Bool ! CollErr
export fn arena_alloc<T, const N: UInt>(var a: Arena<T, N>, val: T) -> Key<T> ! CollErr
export fn arena_remove<T, const N: UInt>(var a: Arena<T, N>, k: Key<T>) -> T ! CollErr
export fn fold<T, Acc, const N: UInt>(xs: BoundedVec<T, N>, init: Acc, f: fn(Acc, T) -> Acc) -> Acc
```
- **Layer-2 安全与 DST 契约**：`QF_LIA` 静态消解 `slice`/`split_at`/`bvec_concat` 零越界检查；`Arena`/`Key<T>` 代际防 ABA；哈希种子在 DST 由 `SimRuntime` 固定保证遍历确定性。
### 2.3 `std.math`（三层 Flow-SMT 整数、浮点隔离与矩阵）
- **区域与能力**：Zone A（整数/`Wrap`/`Sat`）· Zone B/C（`F32`/`F64`/`TotalF64`/`Matrix`）；无 IO 效应。
```gift
export type Wrap<U> = opaque U
export type Sat<U> = opaque U
export type Matrix<const R: UInt, const C: UInt> = opaque [[F64; C]; R]
export type Overflow = {}
export type DivByZero = {}
export fn clamp<T: Ord>(val: T, lo: T, hi: T) -> T when lo <= hi
export fn checked_div_i64(a: I64, b: I64) -> I64 ! Overflow | DivByZero
export fn wrap_add<U>(a: Wrap<U>, b: Wrap<U>) -> Wrap<U>
export fn f64_approx_eq(a: F64, b: F64, eps: F64) -> Bool
export fn f64_to_total(x: F64) -> TotalF64
export fn matmul<const M: UInt, const K: UInt, const N: UInt>(a: Matrix<M, K>, b: Matrix<K, N>) -> Matrix<M, N>
```
- **Layer-2 安全与 DST 契约**：原始 `F32`/`F64` 禁 `==`/`<`/作为 `Map` 键（`E-TYP-FLOAT-NOT-TOTAL`）；整数 `+`/`-`/`*` 经 Flow-SMT 证明无溢出或显式用 `+?`/`Wrap`/`Sat`。
### 2.4 `std.decimal`（定点十进制、货币守恒与 `0x08 EuclidScale`）
- **区域与能力**：Zone A（`core_m0`，`I256` 单次舍入）；无 IO 效应。
```gift
export type RoundingMode = | HalfEven | HalfUp | Floor | Ceiling | Truncate
export type ScaledI64 = { mantissa: I64, scale: U8 }
export effect Currency<C>: !CPS {
  const SCALE: U8
  const IsoCode: Str<3>
}
export type Usd = {}
// 其余内置法币：Eur / Gbp / Sgd / Jpy 同构实现 Currency
export type DimCurrency<C: Currency> = {}
export type Money<C: Currency> = Qty<DimCurrency<C>, C::SCALE>
export type FxQuote<Src: Currency, Dst: Currency> = opaque { quote_id: Str<64>, rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8> when self > 0.00000000, valid_until: WallTime }
export type FxLeg<Src: Currency, Dst: Currency> = { sold: Money<Src>, bought: Money<Dst>, rounding_residual: Qty<DimCurrency<Dst>, 8>, quote_valid_until: WallTime }
export type MoneyErr = | ..Overflow | NegativeAmount | AllocationWeightsEmpty
export type FxErr = | InvalidQuoteRate | ExpiredQuote(WallTime) | CurrencyCodeMismatch | InvalidQuoteSignature | ..Overflow
export const fn dec_from_minor<const S: U8>(minor: I128) -> Decimal<S> when S <= 38
export fn dec_rescale<const Sin: U8, const Sout: U8>(d: Decimal<Sin>, mode: RoundingMode) -> Decimal<Sout> ! Overflow when Sout <= 38
export fn allocate<C: Currency, const N: UInt>(total: Money<C>, weights: BoundedVec<U32, N>) -> BoundedVec<Money<C>, N> ! MoneyErr
export fn verify_fx_quote<Src: Currency, Dst: Currency>(raw: Untrusted<Bytes>, now: WallTime) -> FxQuote<Src, Dst> ! FxErr
export fn convert<Src: Currency, Dst: Currency>(amt: Money<Src>, quote: FxQuote<Src, Dst>, now: WallTime) -> FxLeg<Src, Dst> ! FxErr
```
- **Layer-2 安全与 DST 契约**：禁 `Decimal` 直接 `/`（`E-DIM-EXACT-DIV-IMPOSSIBLE`）；跨币种相加静态报错；`allocate` 经 SMT 证得分厘守恒，`verify_fx_quote` 强制验证 `Untrusted` 签名与过期时间。
### 2.5 `std.units`（自由阿贝尔量纲代数与仿射点）
- **区域与能力**：Zone A（`core_m0`，零运行时开销幻影量纲擦除）；无 IO 效应。
```gift
export effect Dimension<D>: !CPS { const SYMBOL: Str<16> }
export type One = {}
export type BpsDim = {}
export type Sec = {}
export type QtyU64<D: Dimension> = opaque U64
export type AffinePoint<Origin, Delta> = opaque I64
export type Rate<N: Dimension, D: Dimension, const S: U8> = Qty<N / D, S>
export type Bps = Qty<BpsDim, 0>
export fn widen_scale<D: Dimension, const Sin: U8, const Sout: U8>(q: Qty<D, Sin>) -> Qty<D, Sout> ! Overflow when Sin <= Sout && Sout <= 38
export fn qty_mul<D1: Dimension, D2: Dimension, const S1: U8, const S2: U8, const Sout: U8>(a: Qty<D1, S1>, b: Qty<D2, S2>, mode: RoundingMode) -> Qty<D1 * D2, Sout> ! Overflow when Sout <= 38
export fn qty_div<D1: Dimension, D2: Dimension, const S1: U8, const S2: U8, const Sout: U8>(a: Qty<D1, S1>, b: Qty<D2, S2>, mode: RoundingMode) -> Qty<D1 / D2, Sout> ! Overflow | DivByZero when Sout <= 38
export fn apply_bps<C: Currency>(amt: Money<C>, fee: Bps, mode: RoundingMode) -> Money<C> ! Overflow
```
- **Layer-2 安全与 DST 契约**：量纲构成自由阿贝尔群 $\mathcal{D}=\mathbb{Z}^{(\mathcal{B})}$，在 $O(k \log k)$ 内无 SMT 判定相等；`AffinePoint` 禁点加点（`E-DIM-AFFINE-ADD`）；`DimCurrency<C>` 满足覆盖类型一致性。
### 2.6 `std.text`（UTF-8、Unicode 16 规范化与零 ReDoS 正则）
- **区域与能力**：Zone A（`Str<N>`/`TextBuf<N>`/`StaticDfa`）· Zone B（`Text` `CowArc`）；无 IO 效应。
```gift
export type Str<const N: UInt> = opaque { len: U32, buf: [U8; N] }
export type Text = opaque { inner: Bytes }
export type StaticDfa = opaque { table_id: U32 }
export type NormForm = | Nfc | Nfkc
export type ConfusablePolicy = | RejectMixedScript | RejectBidiOverride | StrictAscii
export type TextErr = | CapacityExceeded(UInt) | InvalidUtf8 | RegexCompileError(Str<64>) | ConfusableDetected | BidiOverrideDetected
export effect Display<T>: !CPS { fn fmt<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr }
export fn str_from_utf8<const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Verified<Str<N>> ! TextErr
export fn str_concat<const M: UInt, const N: UInt>(a: Str<M>, b: Str<N>) -> Str<M + N>
export fn sanitize_unicode<const N: UInt>(raw: Untrusted<Str<N>>, form: NormForm, policy: ConfusablePolicy) -> Verified<Str<N>> ! TextErr
export const fn compile_dfa(pattern: Str<128>) -> StaticDfa ! TextErr
export fn dfa_is_match<const N: UInt>(dfa: StaticDfa, input: Str<N>) -> Bool
```
- **Layer-2 安全与 DST 契约**：`StaticDfa` 严格线性时间 $O(n)$ 彻底免疫 ReDoS；外部文本经 `str_from_utf8` + UTS#39 `sanitize_unicode` 拦截混合脚本欺骗与 Bidi 覆写字符；`Str<M>`/`Str<N>` 按有效字节一致哈希。
### 2.7 `std.bytes`（定界字节、字节量纲与恒定时间比对）
- **区域与能力**：Zone A（`BoundedBytes<N>`/`ByteSize`/`crc32c`）· Zone B（`Bytes`）；无 IO 效应。
```gift
export type ByteSize = QtyU64<Byte>
export type BoundedBytes<const N: UInt> = opaque { len: U32, data: [U8; N] }
export type Bytes = opaque { len: UInt }
export fn bounded_bytes_new<const N: UInt>(buf: [U8; N], len: UInt) -> BoundedBytes<N> when len <= N
export fn bbytes_concat<const M: UInt, const N: UInt>(a: BoundedBytes<M>, b: BoundedBytes<N>) -> BoundedBytes<M + N>
export fn ct_bytes_eq<const N: UInt>(a: BoundedBytes<N>, b: BoundedBytes<N>) -> Bool
export fn crc32c<const N: UInt>(data: BoundedBytes<N>) -> U32
```
- **Layer-2 安全与 DST 契约**：`ByteSize` 仅接受 IEC 后缀（`B`/`KiB`/`MiB`/`GiB`/`TiB`），所有缓冲与解码受 `ByteSize` 预算限制防放大攻击；`ct_bytes_eq` 保证无分支恒定时间。
### 2.8 `std.simd`（确定性定宽向量原语）
- **区域与能力**：Zone A（整型向量 `SimdU8`/`SimdI64`）· Zone B/C（`SimdF64`，禁非确定性 FMA 收缩）；无 IO 效应。
```gift
export type SimdU8<const W: UInt> = opaque [U8; W] when W == 16 || W == 32 || W == 64
export type SimdI64<const W: UInt> = opaque [I64; W] when W == 2 || W == 4 || W == 8
export type SimdF64<const W: UInt> = opaque [F64; W] when W == 2 || W == 4 || W == 8
export fn simd_add_sat_i64<const W: UInt>(a: SimdI64<W>, b: SimdI64<W>) -> SimdI64<W>
export fn simd_bitmask_u8<const W: UInt>(v: SimdU8<W>) -> U64 when W == 16 || W == 32 || W == 64
export fn simd_dot_f64<const W: UInt>(a: SimdF64<W>, b: SimdF64<W>) -> F64
```
- **Layer-2 安全与 DST 契约**：禁用硬件自动 FMA 与非正规数刷新以保证跨架构逐位一致；`Secret<T>` 不可装入非 CT 向量通道；DST 按标量参考语义逐位对齐。

## 3. Group 2 — 效应、并发与持久工作流（7 模块）
### 3.1 `std.sync`（有界通道与无锁同步原语）
- **区域与能力**：Zone A（`SpscTx`/`SpscRx`）· Zone B（`MpmcTx`/`MpmcRx`）；需求 `with Conc`。
```gift
export type SpscTx<T, const N: UInt> = opaque { cap: UInt }
export type SpscRx<T, const N: UInt> = opaque { cap: UInt }
export type MpmcTx<T> = opaque { channel_id: U64 }
export type MpmcRx<T> = opaque { channel_id: U64 }
export type SyncErr = | ChannelClosed | ChannelFull | ChannelEmpty | DeadlockDetected
export fn spsc_channel<T, const N: UInt>() -> (SpscTx<T, N>, SpscRx<T, N>) when N > 0
export fn spsc_try_send<T, const N: UInt>(var tx: SpscTx<T, N>, item: T) -> Unit ! SyncErr
export fn mpmc_bounded<T>(cap: UInt) -> (MpmcTx<T>, MpmcRx<T>) with Conc when cap > 0
export fn mpmc_send<T>(tx: MpmcTx<T>, item: T) -> Unit ! SyncErr with Conc
```
- **Layer-2 安全与 DST 契约**：严禁无界队列（`cap > 0`）；MVS-2A 值传递消除共享内存数据竞争；DST 由 `SimRuntime` 注入背压与交错调度检测死锁。
### 3.2 `std.task`（零染色结构化并发与取消租约）
- **区域与能力**：Zone B（`dist_m2`，配合语法 `parallel`/`race`）；需求 `with Conc` / `with Clock`。
```gift
export type TaskId = opaque U64
export type ScopeLease = opaque U64
export type CancelReason = | UserRequested | DeadlineExceeded | LeaseRevoked | ParentFailed | RaceLost
export type TaskErr = | Cancelled(CancelReason) | TimedOut(Duration) | ..SyncErr
export effect Conc {
  fn current_task() -> TaskId
  fn yield_now() -> Unit
  fn sleep(dur: Duration) -> Unit ! TaskErr
  fn register_lease(cleanup: fn() -> Unit) -> ScopeLease
}
export fn with_timeout<T, E>(dur: Duration, body: fn() -> T ! E) -> T ! E | TaskErr with Conc + Clock
```
- **Layer-2 安全与 DST 契约**：所有子任务绑定父作用域（禁孤儿任务）；`Cancel` 在 4 态格中支配 `Fail`，`ScopeLease` 按 LIFO 逆序释放；`SimRuntime` 提供可复现确定性调度。
### 3.3 `std.stream`（有界拉取流与 Merkle 内容寻址大文件流）
- **区域与能力**：Zone A（`Stream<T>`/`Yield<T>`）· Zone C（`CasStream` `GFCAS2` 50GB+ $O(1)$ 内存流）；需求 `with CasStream + Tenant`。
```gift
export type Stream<T> = opaque { handle_id: U64 }
export type CasStreamRef = opaque { root_hash: Digest32, total_bytes: ByteSize, chunk_count: U32 }
export type StreamErr = | MerkleVerificationFailed(Digest32) | StreamAborted | MaxBytesExceeded(ByteSize) | UnexpectedEndOfStream
export effect Yield<T> { fn emit(item: T) -> Unit }
export effect CasStream {
  fn open_read(cas_ref: CasStreamRef) -> Stream<Untrusted<Bytes>> ! StreamErr with Tenant
  fn open_write(expected_max_bytes: ByteSize) -> CasStreamRef ! StreamErr with Tenant
  fn write_chunk(cas_ref: CasStreamRef, chunk: Bytes) -> Unit ! StreamErr with Tenant
  fn seal_merkle(cas_ref: CasStreamRef) -> CasStreamRef ! StreamErr with Tenant
}
export fn stream_fold<T, Acc, E>(var s: Stream<T>, init: Acc, max_items: U64, f: fn(Acc, T) -> Acc ! E) -> Acc ! E | StreamErr
```
- **Layer-2 安全与 DST 契约**：`open_read` 返回 `Stream<Untrusted<Bytes>>` 并逐块验证 BLAKE3 Merkle 根；`stream_fold` 强制 `max_items` 上界；DST 支持分块篡改注入测试。
### 3.4 `std.time`（单调/墙钟仿射点、民用历法与固定 TzDb）
- **区域与能力**：Zone A（纯仿射时间算术）· Zone B（`Clock` 效应与锁定版本 IANA `TzDb`）；需求 `with Clock`。
```gift
export type UtcEpoch = {}
export type BootEpoch = {}
export type Duration = QtyU64<NanoSec>
export type WallTime = AffinePoint<UtcEpoch, SignedDuration>
export type MonoTime = AffinePoint<BootEpoch, SignedDuration>
export type TzId = opaque Str<64>
export type Disambiguation = | Compatible | Earlier | Later | RejectAmbiguous
export type CivilDateTime = { year: I32, month: U8, day: U8, hour: U8, minute: U8, second: U8, nano: U32 }
export type TimeErr = | ..Overflow | InvalidTzId(Str<64>) | AmbiguousLocalTime(CivilDateTime) | SkippedLocalTime(CivilDateTime) | InvalidCivilDate
export effect Clock {
  fn now() -> WallTime
  fn now_mono() -> MonoTime
  fn timeout<T, E>(dur: Duration, body: fn() -> T ! E) -> T ! E
}
export fn wall_add(t: WallTime, d: Duration) -> WallTime ! Overflow
export fn mono_elapsed(earlier: MonoTime, later: MonoTime) -> Duration when later >= earlier
export fn to_civil(t: WallTime, tz: TzId) -> CivilDateTime ! TimeErr
export fn resolve_civil(dt: CivilDateTime, tz: TzId, policy: Disambiguation) -> WallTime ! TimeErr
```
- **Layer-2 安全与 DST 契约**：`Duration` 仅许 SI 后缀（`ns`/`us`/`ms`/`s`/`m`/`h`），禁民用后缀；禁直接读宿主时钟，DST 由 `SimClock` 虚拟推进并支持夏令时跳变与时钟回拨测试。
### 3.5 `std.cron`（民用时区周期调度与 CAS 防重）
- **区域与能力**：Zone A（`CivilRecurrence` 纯解析）· Zone B（`Cron` 效应与 CAS 触发键）；需求 `with Cron + Tenant`。
```gift
export type OverlapPolicy = | SkipIfRunning | QueueOne | AllowConcurrent
export type MisfirePolicy = | FireOnce | CatchUpBounded(U32) | SkipMisfired
export type CivilRecurrence = opaque { minute: Str<32>, hour: Str<32>, day_of_month: Str<32>, month: Str<32>, day_of_week: Str<32> }
export type CronSchedule = { name: Str<64>, recurrence: CivilRecurrence, tz: TzId, disambiguation: Disambiguation, overlap: OverlapPolicy, misfire: MisfirePolicy }
export type CronErr = | UtcAnchorForbidden | InvalidCronExpression(Str<64>) | OccurrenceCasConflict(Digest32)
export effect Cron {
  fn schedule(cfg: CronSchedule) -> Str<64> ! CronErr with Tenant
  fn next_fire_time(sched: CronSchedule, after: WallTime) -> WallTime ! CronErr
}
export const fn civil_cron(min: Str<32>, hr: Str<32>, dom: Str<32>, mon: Str<32>, dow: Str<32>) -> CivilRecurrence ! CronErr
export fn occurrence_id(sched_name: Str<64>, nominal_civil: CivilDateTime, tz: TzId) -> Digest32
```
- **Layer-2 安全与 DST 契约**：静态禁止裸 UTC 锚点表达民用周期（`E-CRON-UTC-RECURRENCE`）；`occurrence_id` 生成 BLAKE3 幂等键 CAS 防重；DST 支持 13 个月虚拟日历快进校验。
### 3.6 `std.cps`（持久化续体快照、租户 MAC 与类型状态重入）
- **区域与能力**：Zone B（`PersistedCps<S>` over `GSP2`）；需求 `with Durable + Tenant`。
```gift
export type WorkflowId = opaque Str<64>
export type FenceToken = opaque U64
export type CpsTenantHeader = { tenant_id: Str<64>, principal_id: Str<64>, role_tag: U32, mac_tag: BoundedBytes<32> }
export type DurableLease<out Role> = opaque { workflow_id: WorkflowId, fence_token: FenceToken, header: CpsTenantHeader }
export type CpsErr = | FenceTokenStale(FenceToken) | SignalTimedOut(Str<64>) | LeaseRevoked | CpsMigrationMismatch
export effect Durable {
  fn workflow_id() -> WorkflowId
  fn checkpoint<S: Codec>(label: Str<64>, state: S) -> Unit ! CpsErr
  fn await_signal<T: Codec>(signal_name: Str<64>, within: Duration) -> Untrusted<T> ! CpsErr
}
export fn reverify_lease<Role: RoleSpec>(header: CpsTenantHeader) -> DurableLease<Role> ! CpsErr with Durable
```
- **Layer-2 安全与 DST 契约**：跨挂起点实体状态自动退化为 `StaleView<D<S>>`（`TS-CPS-2`），禁在 `DbTxFrame` 内挂起（`E-CPS-YIELD-IN-TX`）；恢复必验 `CpsTenantHeader` MAC 与单调 `FenceToken`，`Secret<T>` 禁持久化。
### 3.7 `std.saga`（4 态补偿编排、托管配额与弹性组合）
- **区域与能力**：Zone B（`dist_m2`，共享 `Durable` 引擎）；需求 `with Durable + Clock`。
```gift
export type E2Tier = | IdempotentE2 | ReconcilableE2 | OpaqueNonIdempotentE2
export type RetryPolicy = { max_attempts: U32, initial_backoff: Duration, max_backoff: Duration, jitter_seed: U64 }
export type CircuitBreaker = opaque { name: Str<64> }
export type Bulkhead = opaque { name: Str<64>, max_concurrent: U32 }
export type EscrowQuota<C: Currency> = opaque { quota_id: Str<64>, reserved: Money<C> }
export type ResilienceErr = | CircuitOpen(Str<64>) | BulkheadSaturated(Str<64>) | HedgeAllFailed(U32) | RetriesExhausted(U32)
export type SagaErr = | RetryNonIdempotentForbidden | CompensateInTxForbidden | AmbiguousOpaqueHalt | ..ResilienceErr | ..CpsErr
export effect Saga {
  fn retry_with<T, E>(policy: RetryPolicy, tier: E2Tier, op: fn() -> T ! E) -> T ! E | SagaErr
  fn compensate(undo: fn() -> Unit ! SagaErr) -> Unit ! SagaErr
}
export fn retry_exponential<T, E>(max: U32, base: Duration, max_backoff: Duration = 30s, body: fn() -> T ! E) -> T ! E | ResilienceErr with Durable + Clock
export fn circuit_breaker_guard<T, E>(cb: CircuitBreaker, body: fn() -> T ! E) -> T ! E | ResilienceErr with Durable
export fn hedge_after<T, E>(delay: Duration, max_hedges: U32, body: fn() -> T ! E) -> T ! E | ResilienceErr with Durable + Clock
export fn escrow_reserve<C: Currency>(key: Str<64>, amount: Money<C>) -> EscrowQuota<C> ! SagaErr with Durable
export fn escrow_commit<C: Currency>(lease: EscrowQuota<C>, actual: Money<C>) -> Unit ! SagaErr with Durable
```
- **Layer-2 安全与 DST 契约**：`OpaqueNonIdempotentE2` 遇断连禁盲目重试（转 `AmbiguousOpaqueHalt` 触发对账，R1–R8）；事务内禁注册外部补偿；补偿 LIFO 执行并原子落盘 `CommittedOk -> Compensated` 墓碑。

## 4. Group 3 — 数据存储、查询与消息（7 模块）
### 4.1 `std.codec`（规范 `GFCBOR1`、确定性 JSON 与零停机镜头）
- **区域与能力**：Zone A（`GFCBOR1`/`SchemaLens`）· Zone B（确定性 JSON）；无 IO 效应。
```gift
export type Encoder = opaque { pos: UInt }
export type Decoder = opaque { pos: UInt, depth: U8 }
export type CodecErr = | BufferOverflow | UnexpectedEof | NonCanonicalCbor | NestingDepthExceeded(U8) | PreallocCapExceeded(ByteSize) | Crc32cMismatch | JsonSyntaxErr(U32) | LensMigrationRejected(Str<64>)
export effect Codec<T>: !CPS {
  fn encode(val: T, var enc: Encoder) -> Unit ! CodecErr
  fn decode(var dec: Decoder) -> Untrusted<T> ! CodecErr
}
export effect SchemaLens<Old: Codec, New: Codec>: !CPS {
  fn up(old: Old) -> New ! CodecErr
  fn down(new: New) -> Old ! CodecErr
}
export fn cbor_encode<T: Codec, const N: UInt>(val: T) -> BoundedBytes<N> ! CodecErr
export fn cbor_decode<T: Codec, const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Untrusted<T> ! CodecErr
export fn json_decode<T: Codec>(raw: Untrusted<Text>) -> Untrusted<T> ! CodecErr
```
- **Layer-2 安全与 DST 契约**：`decode` 强制返回 `Untrusted<T>` 并执行深度与预分配上限防护；`GFCBOR1` 保证规范确定性字节序列；`SchemaLens` 支撑零停机滚动 Schema 演进。
### 4.2 `std.db`（幂等事务、统一 `RelPlan` 管道与线性类型状态重入）
- **区域与能力**：Zone B（`RelPlan`/`Db.tx`）· Zone C（Postgres `sqlx` + `MemDb` DST）；需求 `with Db + Tenant`。
```gift
export type Postgres = {}
export type Query<Row, B> = opaque { ast_hash: U64 }
export type RelPlan<Row, B> = opaque { ast_hash: U64 }
export type GroupedQuery<Key, Row, B> = opaque { ast_hash: U64 }
export type KeysetCursor<K: Ord + Codec> = opaque { after_key: K?, limit: U32 }
export type KeysetPage<Row> = { items: Vec<Row>, next_cursor: Str<128>?, has_more: Bool }
export type ReenterMode = | StrictVersion | LatestInState
export type StaleState = { entity_id: Str<64>, expected_version: U64, observed_version: U64 }
export type DbErr = | NotFound(Str<64>) | IdempotencyCompensated(Str<64>) | IdempotencyPayloadMismatch(Str<64>) | IdempotencyInProgress(Str<64>) | UniqueViolation(Str<64>) | UnboundedQueryForbidden | RowLevelSecurityViolation | SerializationFailure | ConnectionUnavailable
export effect RelationalBackend<B>: !CPS {}
export coherent handle for RelationalBackend<Postgres> {}
export effect Db {
  fn tx<T, E>(idempotency: Str<64>, cache_err: Bool = false, body: fn() -> T ! E) -> T ! E | DbErr with Tenant
  fn read_snapshot<T, E>(body: fn() -> T ! E) -> T ! E | DbErr with Tenant
  fn exec_plan<Row: Codec, B: RelationalBackend>(plan: RelPlan<Row, B>) -> Vec<Row> ! DbErr with Tenant
  fn exec_keyset<Row: Codec, K: Ord + Codec, B: RelationalBackend>(plan: RelPlan<Row, B>, cursor: KeysetCursor<K>) -> KeysetPage<Row> ! DbErr with Tenant
}
export fn query<Row, B>() -> Query<Row, B>
export fn filter<Row, B>(q: Query<Row, B>, pred: fn(Row) -> Bool) -> Query<Row, B>
export fn join<L, R, K: Eq, B: RelationalBackend>(lhs: Query<L, B>, rhs: Query<R, B>, on_lhs: fn(L) -> K, on_rhs: fn(R) -> K) -> Query<(L, R), B>
export fn group_by<Row, B: RelationalBackend, Key: Eq + Ord>(q: Query<Row, B>, key_fn: fn(Row) -> Key) -> GroupedQuery<Key, Row, B>
export fn agg<Key, Row, B: RelationalBackend, Out>(gq: GroupedQuery<Key, Row, B>, reducer: fn(Key, Vec<Row>) -> Out) -> Query<Out, B>
export fn limit<Row, B>(q: Query<Row, B>, n: U32) -> RelPlan<Row, B> ! DbErr
export fn all<Row: Codec>(plan: RelPlan<Row, Postgres>) -> Vec<Row> ! DbErr with Db + Tenant
```
- **Layer-2 安全与 DST 契约**：零拼接 SQL，强制 `Tenant` RLS 下推（`TEN-REL-2`）与有界 `limit`/`KeysetCursor`；持久实体合成 `D.load<S>`/`D.load_any`/`D.reenter<S>`（线性消费 `StaleView` 且须在 `DbTxFrame` 内）；`cache_err: true` 受 `IDEMP-1.b` 校验。
### 4.3 `std.events`（事务发件箱/收件箱、审批令牌与水位线）
- **区域与能力**：Zone B（Outbox/Inbox）· Zone C（Kafka/NATS/SQS + `SimEventBus`）；需求 `with Events + Db + Tenant`。
```gift
export type EventId = opaque Str<64>
export type TopicName = opaque Str<128>
export type ApprovalToken = opaque { approver_id: Str<64>, approved_at: WallTime }
export type CloudEvent<T: Codec> = { id: EventId, source: Str<128>, event_type: Str<128>, partition_key: Str<64>, schema_fp: U64, occurred_at: WallTime, payload: T }
export type WatermarkTracker = opaque { contiguous_seq: U64 }
export type EventErr = | SchemaGateRejected(U64) | DuplicateEvent(EventId) | ApprovalTimedOut(Str<64>) | ApprovalDenied(Str<64>) | BrokerUnavailable | PayloadTooLargeClaimCheckRequired | WatermarkGap(U64)
export effect Events {
  fn publish_outbox<T: Codec>(topic: TopicName, ev: CloudEvent<T>) -> Unit ! EventErr with Db + Tenant
  fn ack_inbox(id: EventId) -> Bool ! EventErr with Db + Tenant
  fn await_approval(key: Str<64>, within: Duration) -> ApprovalToken ! EventErr with Durable + Tenant
  fn send_dlt(topic: TopicName, raw: Untrusted<Bytes>, reason: Str<128>) -> Unit ! EventErr with Tenant
}
export fn schema_gate_decode<T: Codec>(raw: Untrusted<Bytes>, expected_fp: U64) -> Verified<CloudEvent<T>> ! EventErr
export fn watermark_advance(var w: WatermarkTracker, seq: U64) -> U64
```
- **Layer-2 安全与 DST 契约**：Outbox 与业务写同事务消除双写幽灵；入站强制 `schema_gate_decode` 校验 `X-Gift-Schema-FP` 并由 `ack_inbox` 去重；`SimEventBus` 注入乱序与重复投递。
### 4.4 `std.search`（混合检索、Pre-RRF 租户下推与快照隔离）
- **区域与能力**：Zone B（`RelPlan<Row, Tantivy>`）· Zone C（Tantivy/OpenSearch + `SimSearch`）；需求 `with Search + Tenant`。
```gift
export type Tantivy = {}
export type IndexName = opaque Str<64>
export type HybridHit<Id> = { id: Id, score: ScaledI64 }
export type HybridQuery = { bm25_text: Str<512>, dense_vec: BoundedVec<F32, 1536>?, top_k: U32, rrf_k: U32 }
export type SearchErr = | IndexNotFound(IndexName) | QueryTooComplex | BackendTimeout | TenantFilterMissing
export effect Search {
  fn hybrid<Doc: Codec>(index: IndexName, q: HybridQuery) -> StaleView<Untrusted<Vec<HybridHit<Str<64>>>>> ! SearchErr with Tenant
  fn index_doc<Doc: Codec>(index: IndexName, doc_id: Str<64>, doc: Doc) -> Unit ! SearchErr with Tenant
}
export fn bm25<Row, const F: UInt>(q: Query<Row, Tantivy>, text: Untrusted<Str<512>>, fields: [Str<64>; F]) -> Query<Row, Tantivy>
export fn vector_knn<Row>(q: Query<Row, Tantivy>, embedding: BoundedVec<F32, 1536>, k: U32) -> Query<Row, Tantivy>
export fn rrf_fuse<Row>(q: Query<Row, Tantivy>, k: U32 = 60) -> RelPlan<Row, Tantivy>
export fn search_all<Row: Codec, Id: Codec>(plan: RelPlan<Row, Tantivy>) -> StaleView<Untrusted<Vec<HybridHit<Id>>>> ! SearchErr with Search + Tenant
```
- **Layer-2 安全与 DST 契约**：租户过滤必须在 BM25/KNN 召回前下推（Pre-RRF `TEN-REL-2`，防跨租户分数侧信道）；返回双重包裹 `StaleView<Untrusted<...>>`。
### 4.5 `std.analytics`（DBSP 增量物化视图与 Arrow/DuckDB OLAP）
- **区域与能力**：Zone B（`RelPlan<Row, DuckDb>`）· Zone C（DuckDB / Arrow / DBSP）；需求 `with Analytics + Tenant`。
```gift
export type DuckDb = {}
export coherent handle for RelationalBackend<DuckDb> {}
export type ParquetDataset = opaque Str<128>
export type MaterializedViewId = opaque Str<64>
export type OlapMeta = { snapshot_lsn: U64, scanned_bytes: ByteSize }
export type OlapView<T> = StaleMetaView<Untrusted<T>, OlapMeta>
export type AnalyticsErr = | DatasetNotFound(ParquetDataset) | MemoryBudgetExceeded(ByteSize) | ParquetCorrupt | OlapTimeout
export effect Analytics {
  fn query_olap<Row: Codec>(dataset: ParquetDataset, plan: RelPlan<Row, DuckDb>) -> OlapView<Vec<Row>> ! AnalyticsErr with Tenant
  fn dbsp_step<Row: Codec, Out: Codec>(view: MaterializedViewId, delta: Vec<Row>) -> StaleMetaView<Vec<Out>, OlapMeta> ! AnalyticsErr with Tenant
}
export fn olap_plan_bounded<Row>(q: Query<Row, DuckDb>, max_rows: U32) -> RelPlan<Row, DuckDb> ! AnalyticsErr
```
- **Layer-2 安全与 DST 契约**：共享 `RelationalBackend` 契约无缝跨 Postgres/DuckDB 复用 `|>` 管道；强制 `ByteSize` 内存预算与 `OlapView` 陈旧元信息（含 `snapshot_lsn`）。
### 4.6 `std.cdc`（变更数据捕获与 GDPR 反复活 LSN 栅栏）
- **区域与能力**：Zone B（反复活栅栏）· Zone C（`pgoutput`/Debezium）；需求 `with Cdc + Tenant`。
```gift
export type CdcLsn = opaque U64
export type CdcOp = | Insert | Update | Delete | GdprTombstone
export type CdcRecord<T: Codec> = { lsn: CdcLsn, tenant_id: Str<64>, table_name: Str<64>, op: CdcOp, payload: Untrusted<T>?, occurred_at: WallTime }
export type CdcErr = | ReplicationSlotMissing(Str<64>) | LsnResurrectionBlocked(CdcLsn) | DecodeFailed | StreamDisconnected
export effect Cdc {
  fn poll_batch<T: Codec>(slot: Str<64>, after_lsn: CdcLsn, max_items: U32) -> Vec<CdcRecord<T>> ! CdcErr with Tenant
  fn commit_lsn(slot: Str<64>, lsn: CdcLsn) -> Unit ! CdcErr with Tenant
  fn record_gdpr_fence(entity_id: Str<64>, fence_lsn: CdcLsn) -> Unit ! CdcErr with Db + Tenant
}
export fn is_lsn_fenced(record_lsn: CdcLsn, erasure_fence: CdcLsn) -> Bool
```
- **Layer-2 安全与 DST 契约**：`record_lsn <= erasure_fence` 的迟到变更由 `is_lsn_fenced` 阻断（`LsnResurrectionBlocked`），防止已加密擦除 PII 在下游重放复活。
### 4.7 `std.reconcile`（三方流式对账与 Law #3 漂移闭环）
- **区域与能力**：Zone A（纯 4 类差异分类器）· Zone B（`Durable` 三方对账）· Zone C（`CAMT.053`/`MT940`/`CSV` 流）；需求 `with Reconcile + Tenant`。
```gift
export type ReconcileWindow = { window_start: WallTime, window_end: WallTime, bank_file_sha256: Digest32, ledger_lsn: U64 }
export type SettlementEntry<C: Currency> = { ext_ref: Str<64>, amount: Money<C>, settled_at: WallTime }
export type ReconcileBreak<C: Currency> = | TimingInTransit(Str<64>, Money<C>) | DuplicateCharge(Str<64>, Money<C>) | SilentReversal(Str<64>, Money<C>) | UnexplainedDrift(Str<64>, Money<C>)
export type ReconcileErr = | MalformedBankStatement(U64) | AutoRefundCapExceeded(I128) | SortMergeDiskExhausted | CurrencyMismatchInStatement
export effect Reconcile {
  fn parse_camt053<C: Currency>(cas_ref: CasStreamRef) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
  fn parse_csv<C: Currency>(cas_ref: CasStreamRef) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
}
export fn reconcile_idempotency_key(w: ReconcileWindow) -> Digest32
export fn classify_break<C: Currency>(ledger: Money<C>?, gateway: Money<C>?, bank: Money<C>?, ext_ref: Str<64>) -> ReconcileBreak<C>?
```
- **Layer-2 安全与 DST 契约**：对账单经 `CasStreamRef` 流式接入且逐行标记 `Untrusted`；三方金额一致时 `classify_break` 恒为 `.None`；自动退款受 `AutoRefundCapExceeded` 硬上限保护。

## 5. Group 4 — 网络、鉴权、安全与运维（6 模块）
### 5.1 `std.net`（Zone C 传输边界与 `SimNet` 确定性混沌）
- **区域与能力**：Zone C（`extern effect`，受 `gift.toml` 网络出口白名单约束）；需求 `with Net`。
```gift
export type SocketAddr = opaque { ip: Str<45>, port: U16 }
export type TlsConfig = opaque { min_tls13: Bool, pin_sha256: Digest32? }
export type TcpConn = opaque { conn_id: U64 }
export type NetErr = | ConnectRefused | DnsResolutionFailed(Str<128>) | TlsHandshakeFailed | EgressPolicyDenied(SocketAddr) | PeerReset | TimedOut(Duration)
export extern "host_rt" effect Net {
  fn tcp_connect(addr: SocketAddr, tls: TlsConfig, timeout: Duration) -> TcpConn ! NetErr
  fn tcp_read(conn: TcpConn, max_bytes: ByteSize) -> Untrusted<Bytes> ! NetErr
  fn tcp_write(conn: TcpConn, data: Bytes) -> ByteSize ! NetErr
  fn tcp_close(conn: TcpConn) -> Unit
}
```
- **Layer-2 安全与 DST 契约**：入站字节强制 `Untrusted<Bytes>`，出站受白名单防 SSRF（`EgressPolicyDenied`）；DST 中 `SimNet` 按种子注入丢包、延迟、分区与 RST。
### 5.2 `std.http`（Zone C HTTP/2 边界与 Schema 指纹契约）
- **区域与能力**：Zone C（`extern effect`，后端 `axum`/`reqwest`）；需求 `with Http`。
```gift
export type HttpMethod = | Get | Post | Put | Patch | Delete
export type HttpStatus = opaque U16 when self >= 100 && self <= 599
export type HttpRequest = opaque { method: HttpMethod, path: Str<256>, auth: AuthRequest, schema_fp: U64?, body: Untrusted<Bytes> }
export type HttpResponse = { status: HttpStatus, headers: BoundedVec<(Str<64>, Str<256>), 32>, body: Untrusted<Bytes> }
export type HttpErr = | BadStatus(HttpStatus) | BodyTooLarge(ByteSize) | SchemaFpMismatch(U64, U64) | ..NetErr
export extern "host_rt" effect Http {
  fn send(req: HttpRequest, timeout: Duration) -> HttpResponse ! HttpErr
}
export fn http_req_new(method: HttpMethod, path: Str<256>, body: Bytes, auth: AuthRequest) -> HttpRequest
```
- **Layer-2 安全与 DST 契约**：载荷隔离为 `Untrusted<Bytes>`，支持 `X-Gift-Schema-FP` 契约漂移金丝雀检测；`Authorization` 强制封装为 `Secret<Str<2048>>`。
### 5.3 `std.auth`（Rank-2 `'t` 零仪式多租户与 ReBAC 能力流）
- **区域与能力**：Zone B（Rank-2 `'t` 品牌与角色协变）· Zone C（OIDC / SpiceDB）；需求 `with Session<Role> + Tenant`。
```gift
export effect RoleSpec<R>: !CPS { const RoleLevel: U8 }
export type Guest = {}
export type TenantAdmin = {}
export type SystemAdmin = {}
export coherent handle for RoleSpec<TenantAdmin> {
  const RoleLevel: U8 = 3
}
export type Principal<C> = opaque { subject_id: Str<64>, claims: C }
export type ZedToken = opaque Str<128>
export type AuthzProof<P, R> = opaque { zed_token: ZedToken }
export type AuthRequest = { bearer_token: Secret<Str<2048>>, source_ip: Str<45> }
export type AuthErr = | Unauthenticated | TokenExpired(WallTime) | InsufficientRole(U8, U8) | PermissionDenied(Str<64>) | TenantBrandMismatch | ShadowedTenantForbidden | RoleEscalationForbidden
export effect Session<out Role: RoleSpec> {
  fn principal_id() -> Str<64>
  fn role_level() -> U8
}
export effect Tenant {
  fn tenant_id() -> Str<64>
  fn zed_token() -> ZedToken
}
export fn authenticate<Role: RoleSpec, Out, E>(req: Untrusted<AuthRequest>, body: fn() -> Out ! E with Session<Role> + Tenant) -> Out ! E | AuthErr
export fn impersonate<Out, E>(target_tenant: Str<64>, reason: Str<128>, body: fn() -> Out ! E with Session<SystemAdmin> + Tenant) -> Out ! E | AuthErr with Session<SystemAdmin>
export fn check_rebac<P, R>(principal: Principal<P>, resource: R, relation: Str<32>, token: ZedToken) -> AuthzProof<P, R> ! AuthErr with Tenant
```
- **Layer-2 安全与 DST 契约**：`Tenant` 携带不可伪造 Rank-2 `'t` 品牌，禁嵌套遮蔽（`ShadowedTenantForbidden`）与提权（`RoleEscalationForbidden`）；`ZedToken` 绑定 ReBAC 因果一致性。
### 5.4 `std.crypto`（恒定时间密码学、AEAD、BLAKE3 与 KMS 隔离）
- **区域与能力**：Zone A（`Secret<T>`/`blake3`/`sha2`/`subtle`/`zeroize`）· Zone C（KMS `SecretSink`）；KMS 需求 `with SecretSink`。
```gift
export type Digest32 = opaque [U8; 32]
export type Nonce24 = opaque [U8; 24]
export type AeadCiphertext = opaque { nonce: Nonce24, ciphertext: Bytes }
export type CryptoErr = | AuthenticationTagFailed | InvalidKeyLength | KmsUnavailable | SecretLeakBlocked
export effect SecretSink {
  fn seal_with_kms(key_id: Str<64>, plaintext: Secret<Bytes>) -> Bytes ! CryptoErr
  fn unseal_with_kms(key_id: Str<64>, ciphertext: Untrusted<Bytes>) -> Secret<Bytes> ! CryptoErr
}
export fn secret_ct_eq<const N: UInt>(a: Secret<BoundedBytes<N>>, b: Secret<BoundedBytes<N>>) -> Bool
export fn blake3_hash<const N: UInt>(domain: Str<32>, data: BoundedBytes<N>) -> Digest32
export fn aead_seal(key: Secret<Digest32>, nonce: Nonce24, aad: Bytes, plaintext: Secret<Bytes>) -> AeadCiphertext ! CryptoErr
export fn aead_open(key: Secret<Digest32>, aad: Bytes, box: Untrusted<AeadCiphertext>) -> Secret<Bytes> ! CryptoErr
```
- **Layer-2 安全与 DST 契约**：`secret_ct_eq` 与 AEAD 严格恒定时间非干扰；`blake3_hash` 强制域分离标签；DST 下由 `SimKms` 注入密钥轮换与擦除失败。
### 5.5 `std.observe`（`ObsSafe` 机密防火墙、有界基数与 W3C 追踪）
- **区域与能力**：Zone A（`ObsSafe`/`BoundedCardinality`/无锁环形缓冲）· Zone C（OTel/`GFTREC01`）；需求 `with Observe`。
```gift
export effect ObsSafe<T>: !CPS { fn fmt_obs<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr }
export effect BoundedCardinality<T>: !CPS { const MaxCardinality: U32 }
export type MetricName = opaque Str<64>
export type SpanId = opaque U64
export type TraceContext = { trace_id: [U8; 16], span_id: SpanId, sampled: Bool }
export type LogLevel = | Trace | Debug | Info | Warn | Error
export type ObserveErr = | RingBufferDropped(U64) | SecretLeakBlocked | UnboundedCardinalityBlocked
export effect Observe {
  fn log<T: ObsSafe>(level: LogLevel, msg: Str<128>, fields: T) -> Unit
  fn span<T, E>(name: Str<64>, body: fn() -> T ! E) -> T ! E
  fn current_trace() -> TraceContext
  fn counter_inc<L: BoundedCardinality + ObsSafe>(name: MetricName, labels: L, delta: U64) -> Unit
  fn record_flight_slice(tag: Str<32>) -> SpanId
}
```
- **Layer-2 安全与 DST 契约**：`ObsSafe<T>` 编译期递归校验不含 `Secret<U>`（`E-IFC-SECRET-LEAK`）；`BoundedCardinality` 杜绝高基数指标爆炸；`record_flight_slice` 写入 `GFTREC01` 供离线重放。
### 5.6 `std.env`（启动期只读配置、机密注入与优雅退出信号）
- **区域与能力**：Zone C（仅启动期配置与宿主信号，零全局可变状态）；需求 `with Env`。
```gift
export type ConfigKey = opaque Str<64>
export type ShutdownReason = | SigTerm | SigInt | DrainRequested
export type EnvErr = | MissingVar(ConfigKey) | InvalidFormat(ConfigKey) | SecretKeyRequired(ConfigKey)
export extern "host_rt" effect Env {
  fn get_str(key: ConfigKey) -> Str<256> ! EnvErr
  fn get_secret(key: ConfigKey) -> Secret<Str<2048>> ! EnvErr
  fn await_shutdown() -> ShutdownReason
}
```
- **Layer-2 安全与 DST 契约**：严禁可变全局变量与 `setenv`；凭据配置强制 `get_secret` 包装为 `Secret`；`SimRuntime` 可注入确定性 `SigTerm` 验证无损排空。

## 6. Group 5 — AI、UI、FFI 与测试验证（4 模块）
### 6.1 `std.ai`（不可信智能体提案、气闸校验与 HITL 审批）
- **区域与能力**：Zone A（确定性策略气闸 `AiAirlock`）· Zone C（LLM / MCP / `SimLlm`）；需求 `with Ai + Tenant`。
```gift
export type ModelId = opaque Str<64>
export type PromptText = opaque Str<4096>
export type Confidence = Decimal<4> when self >= 0.0000 && self <= 1.0000
export type ToolCallSpec = { tool_name: Str<64>, args_cbor: Bytes, requires_hitl: Bool }
export type AgentProposal<T> = { proposal_id: Str<64>, model: ModelId, confidence: Confidence, structured: T, tool_calls: Vec<ToolCallSpec> }
export type HitlApproval = opaque { approver_id: Str<64>, approved_at: WallTime }
export type AiErr = | ModelTimeout | StructuredDecodeFailed | PolicyAirlockRejected(Str<64>) | HitlDenied | PromptInjectionDetected
export effect Ai {
  fn propose<T: Codec>(model: ModelId, prompt: PromptText) -> Untrusted<AgentProposal<T>> ! AiErr with Tenant
  fn request_hitl<T>(proposal: Untrusted<AgentProposal<T>>, reason: Str<128>) -> HitlApproval ! AiErr with Session<TenantAdmin> + Tenant
}
export effect AiAirlock: !CPS {
  fn verify_proposal<T, E>(raw: Untrusted<AgentProposal<T>>, min_confidence: Confidence, policy: fn(AgentProposal<T>) -> Bool ! E) -> Verified<AgentProposal<T>> ! E | AiErr
}
```
- **Layer-2 安全与 DST 契约**：所有 LLM 输出强制 `Untrusted<AgentProposal<T>>`，禁直接驱动资金/状态写效应，必经 `AiAirlock` 与 HITL 审批；`SimLlm` 支持 `GFTREC01` 回放与提示词注入模糊测试。
### 6.2 `std.ui`（Pass-5 因果 DAG 声明式响应式视图）
- **区域与能力**：Zone A（纯视图节点与因果依赖图）· Zone C（DOM / Wasm 渲染宿主）；需求 `with Ui`。
```gift
export type SignalId = opaque U64
export type ViewNode = opaque { node_hash: U64 }
export type UiEvent<P> = { target: Str<64>, payload: Untrusted<P> }
export type UiErr = | CausalCycleDetected(SignalId) | RenderBudgetExceeded(Duration)
export effect Ui {
  fn read_signal<T: Eq>(id: SignalId) -> T
  fn dispatch<E: Codec>(ev: E) -> Unit ! UiErr
}
export fn el(tag: Str<32>, children: Vec<ViewNode>) -> ViewNode
export fn sanitize_ui_input<const N: UInt>(ev: UiEvent<Str<N>>) -> Verified<Str<N>> ! TextErr
```
- **Layer-2 安全与 DST 契约**：Pass-5 静态证明信号图无环（`CausalCycleDetected`），禁视图求值期隐式 IO 副作用；所有事件输入包裹 `Untrusted<P>` 且默认转义防 XSS；支持无头 DST 交互重放。
### 6.3 `std.ffi`（Zone C 跨边界防火墙与沙箱插件）
- **区域与能力**：Zone C（`gift_host_firewall` + `GFPLG1`/`wasmtime` 燃料沙箱）；需求 `with Plugin + Tenant` 或声明 `extern "..." effect`。
```gift
export type PluginId = opaque Str<64>
export type FuelBudget = opaque U64
export type PluginManifest = { plugin_id: PluginId, bytecode_sha256: Digest32, fuel_budget: FuelBudget, max_slab_bytes: ByteSize }
export type FfiErr = | ForeignPanicCaught(Str<64>) | AbiVersionMismatch(U32, U32) | FuelExhausted(FuelBudget) | SlabOom(ByteSize) | DigestMismatch(Digest32)
export extern "host_rt" effect Plugin {
  fn invoke<In: Codec, Out: Codec>(manifest: PluginManifest, fn_name: Str<64>, input: In) -> Untrusted<Out> ! FfiErr with Tenant
  fn hot_reload(manifest: PluginManifest, artifact: Untrusted<Bytes>) -> Unit ! FfiErr with Session<TenantAdmin> + Tenant
}
export const fn fuel_budget(units: U64) -> FuelBudget
```
- **Layer-2 安全与 DST 契约**：所有 FFI 经 `extern "..." effect` 防火墙捕获外部 panic（转为 `ForeignPanicCaught`）并隔离生命周期；插件返回强制 `Untrusted<Out>` 且受 `FuelBudget` 与 `ByteSize` 硬限。
### 6.4 `std.test`（零 `@` `spec` 测试原语、属性生成与 DST 混沌）
- **区域与能力**：Zone B（顶层 `spec` 内建 `example`/`property`/`simulate` + `SimRuntime`）；仅测试/验证构建可见。
```gift
export type SimSeed = opaque U64
export type ChaosProfile = { seed: SimSeed, net_drop_bps: Bps, net_reorder_bps: Bps, clock_skew_max: Duration, crash_restart_bps: Bps }
export type FuzzInput = opaque { bytes: Bytes }
export type TestErr = | AssertionFailed(Str<128>) | PropertyCounterexample(SimSeed) | ChaosInvariantBroken(Str<128>)
export effect Arbitrary<T>: !CPS {
  fn sample(var rng: SimRng) -> T
  fn shrink(val: T) -> Vec<T>
}
export effect SimRng {
  fn next_u64() -> U64
  fn range_u64(lo: U64, hi: U64) -> U64 when lo < hi
}
export fn chaos_default(seed: SimSeed) -> ChaosProfile
export fn assert_eq<T: Eq + ObsSafe>(actual: T, expected: T) -> Unit ! TestErr
export fn fuzz_decode<T: Codec>(input: FuzzInput) -> Untrusted<T> ! CodecErr
```
- **Layer-2 安全与 DST 契约**：零 `@test`/`@dst` 属性，测试完全统一于 `spec` 构造；同 `SimSeed` 跨平台 100% 逐事件确定性复现，失败自动落盘 `GFTREC01` 供 `gift replay` 零偏差定位。

## 7. Layer-2 安全与 DST 接缝总契约矩阵

| 接缝维度 | 强制机制与类型载体 | 覆盖模块 | 静态违规诊断码 |
| :--- | :--- | :--- | :--- |
| **外部污点隔离** | 入站载荷封装 `Untrusted<T>`，显式校验升级 `Verified<T>` | `std.text`, `std.codec`, `std.net`, `std.http`, `std.events`, `std.search`, `std.analytics`, `std.cdc`, `std.reconcile`, `std.ai`, `std.ui`, `std.ffi` | `E-SEC-UNTRUSTED-SINK` |
| **机密非干扰（TINI）** | `Secret<T>` 携带 `!Persist`/`!Observe`/`!ReflectLayout` 且析构清零 | `std.prelude`, `std.mem`, `std.crypto`, `std.auth`, `std.observe`, `std.env`, `std.cps` | `E-IFC-SECRET-LEAK`, `E-IFC-SECRET-SIZE-LEAK` |
| **过期快照与线性重入** | 跨 `Durable` 挂起或缓存/检索/OLAP 退化为 `StaleView<T>`，须 `D.reenter<S>` 消费 | `std.prelude`, `std.cps`, `std.db`, `std.search`, `std.analytics` | `E-STATE-STALE-ACROSS-YIELD`, `E-STATE-STALE-CONSUMED` |
| **多租户能力品牌** | Rank-2 `'t` `Tenant` + 协变 `Session<out Role>`，强制下推至 DB/DuckDB/Tantivy | `std.auth`, `std.db`, `std.events`, `std.search`, `std.analytics`, `std.cdc`, `std.ai`, `std.ffi` | `E-AUTH-TENANT-BRAND`, `E-DB-RLS-MISSING` |
| **1:1 确定性仿真（DST）** | 禁直接系统调用；全部 IO/时间/并发/AI/网络经效应注入 `SimRuntime` | Group 2–5 全部效应模块 + `std.test` | `E-ZONE-AMBIENT-IO` |
