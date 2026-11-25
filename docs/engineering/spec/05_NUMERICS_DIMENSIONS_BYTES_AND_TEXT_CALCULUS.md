# Gift Ω 规范 05：数值、量纲、字节与文本演算
## (Numerics, Dimensions, Bytes, and Text Calculus)

> **文档状态**: Gift Ω 正式设计规范（Pure Design Specification）
> **适用范围**: Gift Ω 表面类型系统 (`gift-check`)、中间表示 (`L1-CIR` / `M0-ANF`)、SMT 验证桥 (`QF_LIA` / `GFC1`) 与 Rust 零开销降级 (`gift-codegen-rust`)
> **核心约束**: 0 新增 `@` 属性、0 新增全局关键字、Zone A (`core_m0`) 严格 `#![no_std] -F unsafe_code` 且零堆分配、零 dev/DST/release 语义分歧。

---

## 0. 全局设计不变量与三区映射总览

Gift Ω 将所有标量与序列基础类型统一在五个正交的数学演算之下，彻底根除 C 家族整型位宽污染、物理/金融单位混用、二进制协议越界 panic、Unicode 同形异义字/ReDoS 攻击，以及 IEEE-754 浮点污染形式化证明域这五大历史顽疾。

| 演算域 | 表面核心类型 | 数学语义 | Zone A (`core_m0`, `#![no_std]`) | Zone B (`app_host`) | Zone C (`data_m1` / FFI) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **整数与位宽** | `Int`, `lo..hi`, `lo..=hi` | 数学整数 $\mathbb{Z}$ + 区间精化 | 编译器合成 `u8..i128` + `QF_LIA` 溢出证明 | 合成位宽 + dev/release 全开溢出检查 | 合成位宽 + 显式 `Wrap<U>`/`Sat<U>`/SIMD |
| **位视图** | `Bits<N>` ($1 \le N \le 128$) | 固定位宽布尔向量 $\{0,1\}^N$ | 最小覆盖无符号原语 `u8..u128` 透明包装 | 同左 | 同左 + 显式位掩码/SIMD |
| **量纲与金融** | `unit ...`, `Decimal`, `Duration` | 自由阿贝尔群 $\mathcal{U}$ + 精确十进制 $m \cdot 10^{-s}$ | `i128` 载荷 + `I256` 单次舍入 + 编译期零开销擦除 | 同左 | 同左（跨 Seam 显式量化） |
| **二进制协议** | `Bytes`, `Bytes<N>`, `ByteReader` | 长度索引字节序列 $\{0..255\}^N$ | `[u8; N]` / `BoundedBytes<N>` + `QF_LIA` 零 panic | `&[u8]` / `Vec<u8>` (MVS-2A) | 零拷贝切片 / DMA / 网络缓冲 |
| **文本与正则** | `Text`, `Regex`, `StaticDfa` | Unicode 16.0.0 UTF-8 + 正则语言 $\mathcal{L}_{\text{reg}}$ | `&'static str` / `BoundedStr<N>` + `.rodata` `StaticDfa` | `&str` / `Cow<str>` / `String` + `TaintGate` + $O(n)$ NFA/DFA | 全量 UAX #29 / 本地化排序 (`collate`) |
| **浮点与 SIMD** | `TotalF64`, `FiniteF64`, `f32`/`f64` | IEEE 754-2008 `totalOrder` / 硬件浮点 | **禁止原生浮点算术**（仅允许不透明 `TotalF64` 载荷） | `TotalF64` / `FiniteF64` 确定性全序与编码 | 原生 `f32`/`f64` + `std.simd` + GPU/ML FFI |

---

## 1. 统一数学整数 (`Int`) 与编译器推导机器位宽

### 1.1 历史诊断：为何必须同时淘汰“12 种 C 整型”与“单一 64-bit `Int`”

1. **12 种 C 风格整型 (`i8..i128`, `u8..u128`, `isize`, `usize`) 是过时的硬件抽象泄漏**：
   - 在表面语法中暴露 12 种位宽迫使开发者在业务代码中充斥 `as usize`、`try_into().unwrap()` 与符号位混淆错误（如 `len - 1` 下溢）。
   - 机器位宽（8/16/32/64 位）是**表示层优化目标**，而不是业务逻辑的**值域规约**（端口号不是 `u16`，而是 `0..65536`；百分数不是 `u8`，而是 `0..=100`；月份不是 `u8`，而是 `1..=12`）。
2. **单一 64-bit `Int`（如部分高阶语言）的系统级缺陷**：
   - **内存膨胀高达 8 倍**：像素数组、字节流、紧凑索引表若全部按 `i64` 存储，缓存行命中率暴跌且在嵌入式 `#![no_std]` 与高性能 SoA（Structure-of-Arrays）场景下完全不可接受。
   - **无法表达协议与硬件边界**：缺乏精确值域约束会导致类型系统丢失原本由 `u8`/`u16` 提供的静态范围信息。

**Gift Ω 的解**：表面语言仅提供单一数学整数概念 `Int` 及其**区间精化类型（Range-Refined Types）** `L..U`（半开 $[L, U)$）与 `L..=U`（闭区间 $[L, U]$）。机器位宽由编译器根据精化区间**自动合成**。

### 1.2 表面语法与区间精化类型演算

```gift
// 零关键字区间类型别名：值域即类型，位宽自动推导
type Byte       = 0..256            // 自动合成 u8
type Port       = 0..65536          // 自动合成 u16
type Percent    = 0..=100           // 自动合成 u8 (且 Option<Percent> 仅占 1 字节!)
type BasisPts   = 0..=10_000        // 自动合成 u16
type Celsius    = -273..=10_000     // 自动合成 i16
type ShardId    = 0..1_000_000      // 自动合成 u32

type PacketMeta {
    version:  0..16,                // 合成 u8
    port:     Port,                 // 合成 u16
    payload:  Vec<0..256>,          // 自动特化为 Vec<u8>（零 8x 膨胀）
}
```

#### 形式化语法与子类型规则

设整数区间类型为 $\tau_{\text{int}} ::= \mathsf{Int} \mid [L, U]$（其中语法 `L..U` 脱糖为 $[L, U-1]$，`L..=U` 脱糖为 $[L, U]$，$L, U \in \mathbb{Z}$ 且编译期强制 $L \le U$，空区间直接报错 `E-NUM-EMPTY-RANGE`）。

$$
\frac{L_2 \le L_1 \quad U_1 \le U_2}{\Gamma \vdash [L_1, U_1] <: [L_2, U_2]} \;\text{(Sub-Range)}
\qquad
\frac{}{\Gamma \vdash [L, U] <: \mathsf{Int}} \;\text{(Sub-Int)}
$$

#### 精确区间算术推导规则 (Interval Arithmetic Typing)

对于二元算术运算，类型检查器直接推导出最紧静态区间（在 `QF_LIA` 路径敏感上下文中进一步收紧）：

$$
\frac{\Gamma \vdash e_1 : [L_1, U_1] \quad \Gamma \vdash e_2 : [L_2, U_2]}{\Gamma \vdash e_1 + e_2 : [L_1 + L_2,\; U_1 + U_2]} \;\text{(T-Add)}
$$

$$
\frac{\Gamma \vdash e_1 : [L_1, U_1] \quad \Gamma \vdash e_2 : [L_2, U_2]}{\Gamma \vdash e_1 - e_2 : [L_1 - U_2,\; U_1 - L_2]} \;\text{(T-Sub)}
$$

$$
\frac{\Gamma \vdash e_1 : [L_1, U_1] \quad \Gamma \vdash e_2 : [L_2, U_2] \quad S = \{L_1 L_2, L_1 U_2, U_1 L_2, U_1 U_2\}}{\Gamma \vdash e_1 \times e_2 : [\min S,\; \max S]} \;\text{(T-Mul)}
$$

$$
\frac{\Gamma \vdash e_1 : [L_1, U_1] \quad \Gamma \vdash e_2 : [L_2, U_2] \quad \Gamma \models_{\text{LIA}} e_2 \neq 0}{\Gamma \vdash e_1 / e_2 : [\lfloor \min Q \rfloor,\; \lceil \max Q \rceil]} \;\text{(T-Div)}
$$

#### 路径敏感窄化 (Smart Narrowing)

条件分支 `if`、`match` 与 `when` 守卫自动将线性不等式注入上下文 $\Gamma$，实现零样板的类型收窄：

$$
\frac{\Gamma \vdash x : [L, U] \quad \Gamma, x < k \vdash e_1 : \tau \quad \Gamma, x \ge k \vdash e_2 : \tau}{\Gamma \vdash \mathbf{if}\; x < k \;\{ e_1 \}\; \mathbf{else}\; \{ e_2 \} : \tau} \;\text{(T-Narrow)}
$$

### 1.3 编译器自动位宽合成 (`WidthSynth`) 与紧凑 SoA/数组布局

在 `P3`（布局与表示合成）阶段，编译器对每个区间类型 $[L, U]$ 应用确定性函数 $\mathrm{Repr}([L, U])$ 选择最小兼容的 Rust 机器原生类型：

$$
\mathrm{Repr}([L, U]) =
\begin{cases}
\texttt{u8}   & \text{if } 0 \le L \land U \le 2^8 - 1 \\
\texttt{i8}   & \text{if } -2^7 \le L \land U \le 2^7 - 1 \\
\texttt{u16}  & \text{if } 0 \le L \land U \le 2^{16} - 1 \\
\texttt{i16}  & \text{if } -2^{15} \le L \land U \le 2^{15} - 1 \\
\texttt{u32}  & \text{if } 0 \le L \land U \le 2^{32} - 1 \\
\texttt{i32}  & \text{if } -2^{31} \le L \land U \le 2^{31} - 1 \\
\texttt{u64}  & \text{if } 0 \le L \land U \le 2^{64} - 1 \\
\texttt{i64}  & \text{if } -2^{63} \le L \land U \le 2^{63} - 1 \\
\texttt{u128} & \text{if } 0 \le L \land U \le 2^{128} - 1 \\
\texttt{i128} & \text{if } -2^{127} \le L \land U \le 2^{127} - 1 \\
\texttt{E-NUM-RANGE-EXCEEDS-I128} & \text{otherwise (需显式使用 \texttt{std.math.BigInt})}
\end{cases}
$$

- **未精化 `Int` 降级规则**：默认降级为 `i64`（受各 Zone 溢出语义保护）；若字面量或静态推断超出 `i64` 范围但仍在 `i128` 内，自动提升中间计算至 `i128`。
- **零开销容器与 SoA 自动紧凑化**：
  - `Vec<0..256>` $\rightsquigarrow$ `Vec<u8>`（1 字节/元素，完全等同手写 Rust 字节缓冲）。
  - `[0..65536; 1024]` $\rightsquigarrow$ `[u16; 1024]`（2 KiB 而非 8 KiB）。
  - Zone A `BoundedVec<0..256, 512>` $\rightsquigarrow$ `BoundedVec<u8, 512>`（严格满足 16 KB 栈预算）。
  - **Niche 优化**：当 $[L, U]$ 未占满其底层整数类型的值域（如 `Percent = 0..=100` 映射到 `u8`，空余 `101..=255`），`gift-codegen-rust` 在内部生成带 `NonMaxU8` / 哨兵值布局的透明包装，使 `Percent?` (`Option<Percent>`) 保持 **1 字节**而非 2 字节。
  - **SoA 自动列压缩**：在 `Table<T>` / `SoaVec<T>` 中，每个区间字段独立按 $\mathrm{Repr}([L, U])$ 分配连续列数组，实现零手动位宽标注的缓存最优布局。

### 1.4 跨 Zone 溢出语义（Zero Dev/Release Divergence）

| Zone | 默认 `+ - * / %` 语义 | Rust 降级目标 | 溢出/越界处理方式 |
| :--- | :--- | :--- | :--- |
| **Zone A (`core_m0`)** | 必须经区间推导或 `QF_LIA` (`P6` + `GFC1`) 证明结果 $\in [L_{\text{dst}}, U_{\text{dst}}]$ 且除数 $\neq 0$；未证明即编译报错 `E-NUM-UNPROVEN-OVERFLOW` | `checked_*`（或经 `GFC1` 证明后的无 panic 算术；Wall 2 Gate G1 禁止未验证裸算术） | 用 `when`/`if` 窄化、`.checked_add()? -> T ! ArithError`、或显式 `Wrap<U>` / `Sat<U>` |
| **Zone B (`app_host`)** | **dev 与 release 均启用溢出检查** (`-C overflow-checks=on`)，杜绝测试通过但生产静默回绕 | 原生 `checked_*` / 溢出 trap | 同左；显式 `.checked_*()` 返回 `Result` |
| **Zone C (`data_m1`)** | 默认同 Zone B（保证与 DST 回放一致）；显式 `Wrap<U>` / `Sat<U>` 或 `std.simd` 在 dev/release 中**一致**执行环绕/饱和以解锁 `-O3` 向量化 | `Wrapping<R>` / `saturating_*` / SIMD 指令 | 除零与 `MIN / -1` 在所有 Zone 均严格拒绝或 trap |

### 1.5 位运算的彻底隔离：`Bits<N>` 视图与算术整数解耦

在 Gift Ω 中，**数学整数 `Int` 及其区间精化类型严格禁止任何位运算**（对 `Int` 使用位运算静态报错 `E-NUM-BITOP-ON-INT`）。这彻底消除了：
- 有符号整数右移（算术移位 vs 逻辑移位）的平台未定义行为；
- 移位量 $\ge$ 位宽导致的 UB 或掩码静默截断；
- 将“标志位集合”与“可加减数量”混为一谈的逻辑漏洞。

所有位操作被严格限定在固定位宽视图 **`Bits<N>`**（$1 \le N \le 128$，底层降级为最小覆盖无符号原语 `u8`/`u16`/`u32`/`u64`/`u128` 并保证高位恒为 0）与 `Bytes` 上：

```gift
// Bits<N> 核心安全接口（移位量类型自动精化为 0..N，编译期零移位溢出！）
type Bits<const N: Int>  // 1 <= N <= 128，零开销降级为最小覆盖 u8..u128（高位恒 0）

fn bit_and<N>(a: Bits<N>, b: Bits<N>) -> Bits<N>
fn bit_or<N>(a: Bits<N>, b: Bits<N>) -> Bits<N>
fn bit_xor<N>(a: Bits<N>, b: Bits<N>) -> Bits<N>
fn bit_not<N>(a: Bits<N>) -> Bits<N>                 // 按位取反后自动按 (1<<N)-1 掩码
fn shl<N>(a: Bits<N>, shift: 0..N) -> Bits<N>        // shift 静态证明 < N，绝无 UB
fn shr<N>(a: Bits<N>, shift: 0..N) -> Bits<N>        // 严格逻辑右移（补 0）
fn rotl<N>(a: Bits<N>, shift: 0..N) -> Bits<N>
fn rotr<N>(a: Bits<N>, shift: 0..N) -> Bits<N>
fn bit_at<N>(a: Bits<N>, idx: 0..N) -> Bool
fn slice_bits<N, const LO: Int, const HI: Int>(a: Bits<N>) -> Bits<HI - LO>
    when 0 <= LO and LO < HI and HI <= N             // 零拷贝位域提取（如 Bits<8> -> Bits<4>）
```

#### `Int` $\leftrightarrow$ `Bits<N>` 的显式双射规则

$$
\frac{\Gamma \vdash e : [0, 2^N - 1]}{\Gamma \vdash e.\mathsf{to\_bits}\langle N \rangle() : \mathsf{Bits}\langle N \rangle} \;\text{(T-IntToBits-Unsigned)}
\qquad
\frac{\Gamma \vdash b : \mathsf{Bits}\langle N \rangle}{\Gamma \vdash b.\mathsf{to\_uint}() : [0, 2^N - 1]} \;\text{(T-BitsToInt)}
$$

若需二补码有符号位视图，必须显式调用 `e.to_twos_complement_bits<N>()`（要求 $e : [-2^{N-1}, 2^{N-1}-1]$）。

---

## 2. 零关键字量纲与金融精确演算 (`unit` + `Decimal`)

### 2.1 一行式零关键字量纲声明

无需引入新的全局关键字，`unit` 作为上下文顶层声明（复用类型命名空间），支持基础量纲与派生量纲代数定义：

```gift
// 一行声明多个正交基础量纲（形成自由阿贝尔群的基 B）
unit kg, m, s, USD, EUR

// 派生量纲别名（编译期展开为规范群元素，零运行时开销）
unit N   = kg * m / s^2
unit J   = N * m
unit W   = J / s
unit mps = m / s
```

### 2.2 自由阿贝尔群量纲代数 (Free Abelian Group $\mathcal{U}$)

设基础量纲集合为 $\mathcal{B}$。任意量纲 $u \in \mathcal{U}$ 是从 $\mathcal{B}$ 到 $\mathbb{Z}$ 的有限支撑映射（即自由阿贝尔群 $\bigoplus_{b \in \mathcal{B}} \mathbb{Z} \cdot b$）：

- **规范形式 (Canonical Form)**：每个量纲在类型检查器中规范化为按基符号字典序排列的非零指数列表 $\prod_{i=1}^{k} b_i^{e_i}$（$e_i \in \mathbb{Z} \setminus \{0\}$）。
- **无量纲单位元**：$\mathbf{1} = \emptyset$（所有指数均为 0）。
- **群运算**：
  - 乘法：$(u_1 \cdot u_2)(b) = u_1(b) + u_2(b)$（指数为 0 时自动约去）。
  - 除法：$(u_1 / u_2)(b) = u_1(b) - u_2(b)$。
  - 整数幂：$(u^k)(b) = k \cdot u(b)$（$k \in \mathbb{Z}$）。
- **等价判定**：$u_1 \equiv_{\mathcal{U}} u_2 \iff \forall b \in \mathcal{B},\; u_1(b) = u_2(b)$。判定时间复杂度 $O(|u_1| + |u_2|)$，**完全可判定且编译期完全擦除（0 字节运行时开销）**。

#### 形式化量纲类型规则

设带量纲数值类型为 $\mathsf{Qty}\langle \tau, u \rangle$（表面语法简写为 `Decimal<USD>` 或直接由字面量推导 `100.50 USD`；无量纲 $\mathsf{Qty}\langle \tau, \mathbf{1} \rangle \equiv \tau$）：

$$
\frac{\Gamma \vdash e_1 : \mathsf{Qty}\langle \tau, u_1 \rangle \quad \Gamma \vdash e_2 : \mathsf{Qty}\langle \tau, u_2 \rangle \quad u_1 \equiv_{\mathcal{U}} u_2}{\Gamma \vdash e_1 \oplus e_2 : \mathsf{Qty}\langle \tau, u_1 \rangle} \;\; (\oplus \in \{+, -, <, \le, ==\}) \;\text{(T-Dim-AddCmp)}
$$

$$
\frac{\Gamma \vdash e_1 : \mathsf{Qty}\langle \tau, u_1 \rangle \quad \Gamma \vdash e_2 : \mathsf{Qty}\langle \tau, u_2 \rangle}{\Gamma \vdash e_1 \times e_2 : \mathsf{Qty}\langle \tau, u_1 \cdot u_2 \rangle} \;\text{(T-Dim-Mul)}
\qquad
\frac{\Gamma \vdash e_1 : \mathsf{Qty}\langle \tau, u_1 \rangle \quad \Gamma \vdash e_2 : \mathsf{Qty}\langle \tau, u_2 \rangle}{\Gamma \vdash e_1 / e_2 : \mathsf{Qty}\langle \tau, u_1 / u_2 \rangle} \;\text{(T-Dim-Div)}
$$

**直接静态安全收益**：
- `price_per_kg: Decimal<USD / kg>` 乘以 `weight: Decimal<kg>` 自动约分为 `Decimal<USD>`（`USD * kg^-1 * kg == USD`）。
- `10.00 USD + 5.00 EUR` 静态报错 `E-DIM-MISMATCH: cannot add USD and EUR`。
- **类型安全外汇换算**：定义 `type FxRate<U> { rate: Decimal<U>, quote_id: QuoteId, expires_at: Timestamp }`，仅当乘以经校验的 `fx: FxRate<USD / EUR>` 后，`eur_amount * fx.rate` 才自动归约为 `Decimal<USD>`。

### 2.3 零仪式感精确十进制 (`Decimal`) 与 `I256` 单次舍入引擎

传统金融库（如 `raw_dec<3>().mul_round<2>()`）将标度管理强加给人类，导致代码晦涩且极易引入双重舍入（Double Rounding）漏洞。Gift Ω 采用 **精确标度推断 + `I256` 无损中间态 + 边界显式单次舍入** 三段式架构：

1. **存储表示**：任意落地（非中间）`Decimal` 内部表示为 `(mantissa: i128, scale: S)`，其中值 $v = m \cdot 10^{-S}$，静态标度 $S \in [0, 18]$（擦除为类型级常量，运行时仅占 **16 字节 `i128`**，零 `scale` 运行时字段开销）。
2. **无损中间算术 (`ExactExpr` in `I256`)**：
   - **加/减**：$a \cdot 10^{-s_1} \pm b \cdot 10^{-s_2} \mapsto (a \cdot 10^{\max(s_1,s_2)-s_1} \pm b \cdot 10^{\max(s_1,s_2)-s_2}) \cdot 10^{-\max(s_1,s_2)}$，在 `I256`（`[u64; 4]`）中无损执行。
   - **乘法**：$(a \cdot 10^{-s_1}) \times (b \cdot 10^{-s_2}) \mapsto (a \cdot b) \cdot 10^{-(s_1 + s_2)}$，在 `I256` 中无损保留完整乘积，**不提前舍入**。
   - **有理中间态**：除法 $p / q$ 产生精确有理中间类型 `RationalDec<U>`（存储 `(num: I256, den: I256)`，仅存在于表达式级，禁止跨函数逃逸或持久化），允许连续乘除合并为单次最终舍入：
     $$(a \times b) / c \;\text{仅在最终边界执行一次精确的 } \mathrm{I256}\text{ 带余除法！}$$
3. **显式精度收缩边界 (`round(quantum, mode)`)**：
   - 当表达式的静态标度 $s_{\text{expr}} \le s_{\text{dst}}$ 且能证明不溢出 `i128` 时，**零仪式感直接赋值**（无需写任何 `round`）。
   - 当 $s_{\text{expr}} > s_{\text{dst}}$ 或表达式为 `RationalDec<U>`（发生精度收缩）时，编译器静态拒绝隐式截断（`E-DEC-PRECISION-LOSS-REQUIRES-ROUND`），要求开发者在边界显式声明量子单位与舍入模式：

```gift
// 零仪式感金融计算：中间态在 I256 中无损保留，仅在最终入账边界显式单次舍入
fn calc_invoice_usd(
    qty: Decimal<kg>,
    unit_price: Decimal<EUR / kg>,
    fx: FxRate<USD / EUR>,
    tax_bps: 0..=5_000,
) -> Decimal<USD> {
    let subtotal_usd = qty * unit_price * fx.rate           // 自动约分为 USD，I256 精确无损
    let tax_factor   = 1 + (tax_bps / 10_000)               // 精确有理中间态，无双重舍入
    (subtotal_usd * tax_factor).round(0.01 USD, .HalfEven)  // 唯一一次单步舍入！
}
```

#### 舍入模式与 `conserves` 守恒残差证明

支持 5 种确定性舍入模式：`.HalfEven`（默认银行家舍入）、`.Floor`、`.Ceil`、`.Trunc`、`.HalfUp`。
在 `spec` 的 `conserves` 守恒证明中，将金额 $A$ 按权重拆分给 $n$ 个账户时，单次舍入残差 $\rho = A - \sum_{i=1}^{n} \mathrm{round}_q(a_i)$ 满足精确闭式界：
- `.Floor` / `.Trunc`：$0 \le \rho \le (n - 1) \cdot q$
- `.HalfEven`：$|\rho| \le \lfloor n / 2 \rfloor \cdot q$

标准库提供 `std.fin.split_exact(total, weights, quantum)`（确定性 Hamilton 最大余数法），其后置条件在 `GFC1` 中自带公理化守恒证明 $\sum_i r_i == \text{total}$，或通过显式 `residual_account` 吸收 $\rho$ 实现 0 分钱误差闭环。

### 2.4 SI 时间字面量集成与日历歧义拒绝

SI 物理时间单位作为内置量纲直接并入自由阿贝尔群 $\mathcal{U}$（基准单位 `s`）：

| 字面量后缀 | SI 换算因子（编译期精确有理倍数） | 示例 |
| :--- | :--- | :--- |
| `ns` | $10^{-9}\;\text{s}$ | `500ns` |
| `us` | $10^{-6}\;\text{s}$ | `250us` |
| `ms` | $10^{-3}\;\text{s}$ | `500ms + 1.5s == 2s` |
| `s` | $1\;\text{s}$ | `30s`, `100 m / 10s == 10 m / s` |
| `min` | $60\;\text{s}$ | `5min == 300s` |
| `h` | $3600\;\text{s}$ | `2h == 7200s` |

- **硬性拒绝 `1d` / `1mo` / `1y`**：词法/类型阶段静态报错 `E-DIM-AMBIGUOUS-CALENDAR-UNIT`（并给出修复建议：若指物理 86,400 秒请写 `24h`；若指受 DST 夏令时 23h/25h 与闰年影响的日历周期，请使用 `std.time.CalendarDays(1)` 搭配显式 `TimeZone`）。

---

## 3. 一等 `Bytes` 与安全二进制协议视图

### 3.1 三区统一字节表示

| 表面类型 | Zone A (`core_m0`) 降级 | Zone B / C 降级 | 内存与安全特性 |
| :--- | :--- | :--- | :--- |
| `Bytes<N>`（编译期定长） | `[u8; N]` | `[u8; N]` | 栈/结构体平铺，零堆分配，长度编译期已知 |
| `Bytes`（动态长度 / 带上限） | `BoundedBytes<N>` (`#[repr(C)] { buf: [u8; N], len_plus_one: NonZeroU16 }`) | `Vec<u8>`（MVS-2A 值语义 CoW） | Zone A `N <= 65_534`，`Option` 零字节 niche，尾部 canonical zero-pad |
| `BytesView`（零拷贝切片） | `&[u8]`（受 MVS-2A 生命周期约束） | `&[u8]` | 零拷贝、零分配、不可变视图 |

### 3.2 长度索引类型 (`Bytes<N>`) 与 `QF_LIA` 静态边界消除

Gift Ω 支持类型级长度表达式（线性整数算术 `M + N`, `N - K`, `K * 4`），使二进制协议的拼接、切分与头体分离在编译期经 `QF_LIA` 证明**绝对不越界**：

$$
\frac{\Gamma \vdash a : \mathsf{Bytes}\langle M \rangle \quad \Gamma \vdash b : \mathsf{Bytes}\langle N \rangle}{\Gamma \vdash \mathsf{concat}(a, b) : \mathsf{Bytes}\langle M + N \rangle} \;\text{(T-Bytes-Concat)}
$$

$$
\frac{\Gamma \vdash b : \mathsf{Bytes}\langle N \rangle \quad \Gamma \models_{\text{LIA}} 0 \le K \le N}{\Gamma \vdash b.\mathsf{split\_at}\langle K \rangle() : (\mathsf{Bytes}\langle K \rangle,\; \mathsf{Bytes}\langle N - K \rangle)} \;\text{(T-Bytes-Split)}
$$

$$
\frac{\Gamma \vdash b : \mathsf{Bytes}\langle N \rangle \quad \Gamma \models_{\text{LIA}} 0 \le i < N}{\Gamma \vdash b[i] : 0..256} \;\text{(T-Bytes-Index)}
$$

- **零 `unsafe`、零 panic Rust 降级**：在 Zone A (`-F unsafe_code`) 中，`Bytes<N>` 的定长切分与读取降级为编译期长度匹配的数组解构与 `split_array_ref` / `copy_from_slice`（LLVM 在常量长度下完全消除边界检查分支，且源码层 0 行 `unsafe`）。

### 3.3 强制显式字节序与零拷贝协议读取器 (`ByteReader`)

**硬性禁止隐式本机字节序**（无 `u32_ne` / `from_ne_bytes`，调用报错 `E-BYTES-NO-NATIVE-ENDIAN`），杜绝小端 x86 开发环境掩盖网络大端协议 Bug。所有整数读写必须显式指定 `_be`（Big-Endian）或 `_le`（Little-Endian）：

```gift
// 实战示例：零拷贝、零 unsafe、零 bounds-check panic 的 10 字节二进制网络帧头解析器
// 布局：[0..2] magic: u16_be | [2..3] ver(4b)+flags(4b) | [3..4] reserved | [4..6] payload_len: u16_be | [6..10] seq_no: u32_be
type FrameHeader {
    magic:       0..65536,           // u16
    version:     0..16,              // u8 (高 4 bit)
    flags:       Bits<4>,            // u8 透明包装 (低 4 bit)
    payload_len: 0..65536,           // u16
    seq_no:      0..4_294_967_296,   // u32
}

// 长度索引签名：要求输入至少 10 字节，编译器静态验证所有偏移，零运行时 panic！
fn parse_frame<N>(raw: Bytes<N>) -> (FrameHeader, Bytes<N - 10>) ! FrameErr
    when N >= 10
{
    let (hdr_bytes, body) = raw.split_at<10>()      // QF_LIA 证明 10 <= N，零边界 panic
    let r = ByteReader.from_fixed(hdr_bytes)

    let magic = r.u16_be<0>()                       // 偏移 0..2，静态证明 0 + 2 <= 10
    if magic != 0x4746 { fail .InvalidMagic }

    let ver_flags = r.u8<2>().to_bits<8>()          // 偏移 2..3
    let version   = ver_flags.slice_bits<4, 8>().to_uint()
    let flags     = ver_flags.slice_bits<0, 4>()
    let pay_len   = r.u16_be<4>()                   // 偏移 4..6，静态证明 4 + 2 <= 10
    let seq_no    = r.u32_be<6>()                   // 偏移 6..10，静态证明 6 + 4 <= 10

    (FrameHeader { magic, version, flags, payload_len: pay_len, seq_no }, body)
}
```

> **注**：对于动态长度 `BytesView`（如来自网络 Socket 的变长包），`ByteReader` 提供游标式顺序读取 `r.read_u16_be() -> (0..65536) ! EofErr` 与 `r.read_slice(len) -> BytesView ! EofErr`，所有错误均通过原生 `! EofErr` 显式传播，绝不 panic。

---

## 4. 一等 `Text`（Unicode 16.0.0 NFC + 污点安全 + 零 ReDoS）

### 4.1 三区表示、三轴长度 API 与不可变 Unicode 16.0.0

1. **三区降级与零 `dyn` 格式化**：
   - **Zone A (`core_m0`)**：仅允许 `&'static str` (`StaticStr`) 与编译期长度校验的 `BoundedStr<N>`（`#[repr(C)] { buf: [u8; N], len_plus_one: NonZeroU16 }`，$N \le 65\_534$，尾部零填充）。**严禁在 Zone A 使用堆分配字符串插值**（`E-ZON-TEXT-ALLOC-IN-ZONE-A`）。
   - Zone A 禁用标准 Rust `core::fmt::Display`（避免 `&mut dyn Write` 虚表调用破坏 `M0-ANF` 静态栈上界 `<= 16 KB`），改用单态零虚表 `BoundedFmt::fmt_into<const N>(&self, out: &mut BoundedStr<N>) -> Result<(), FmtOverflow>` 与显式截断 `format_trunc`（使用 $O(1)$ `floor_char_boundary` 最多回退 3 字节，保证 UTF-8 有效且零 `unsafe`）。
   - Zone A 错误载荷采用 24 字节 `Copy` POD `CoreErr { code: ErrorCode(u16), span: SpanId(u32), ctx: [i64; 2] }`，避免堆分配、避免 `Secret<T>` 泄露、避免污染 SMT（不引入不可判定 `QF_S` 字符串理论）。
   - **Zone B / C**：`Text` 由 MVS-2A 自动降级为 `&str` / `Cow<'a, str>` / `String`。
2. **禁止裸 `.len()`（`E-API-AMBIGUOUS-STR-LEN`）— 强制三轴分离**：
   - **字节轴 ($O(1)$, Zone A/B/C)**：`len_bytes()`, `bytes()`, `slice_bytes(lo..hi) -> Text?`（若 `lo`/`hi` 落在 UTF-8 多字节字符中间，返回 `None` 而非 panic）。
   - **标量轴 ($O(n)$, Zone A/B/C)**：`count_scalars()`, `chars()`（遍历有效 Unicode Scalar Values）。
   - **字素簇轴 (UAX #29, 仅限 Zone B/C)**：`std.unicode.graphemes()`, `count_graphemes()`, `truncate_graphemes(max)`；在 Zone A 调用静态报错 `E-ZON-UNICODE-TABLES-IN-ZONE-A`（防止数百 KB Unicode 查表污染 `#![no_std]` 固件镜像）。
   - **核心安全操作**：`concat`, `starts_with`, `ends_with`, `split`, `trim` 均在类型层保证 UTF-8 有效性不变量。`Ord` 严格按 UTF-8 字节/标量字典序；语言区域排序 `std.unicode.collate` 严格限定在 Zone C。
3. **锁定不可变 Unicode 16.0.0**：编译器内置冻结版 `gift-unicode-data`（Unicode 16.0.0），版本号写入 `gift.lock` 与 `GFC1` 证明头 `unicode_ver`，彻底杜绝跨操作系统/跨节点因 Unicode 版本漂移引发的哈希或状态机分歧。

### 4.2 入口 `TaintGate`（NFC/NFKC/UTS#39/防 Bidi/防正规化炸弹）

所有外部输入文本均携带污点类型 `Untrusted<Text>`（Mode 3 完整性格 $\mathcal{I}$），未经对应汇聚点（Sink）的 `TaintGate` 校验与正规化，静态禁止进入业务逻辑、数据库或 Zone A 状态机：

| 目标安全类型 (Sink) | 正规化与安全策略 | 拒绝集 / 附加防御 |
| :--- | :--- | :--- |
| `PolicyVerified<Text>`（通用文本） | **NFC** 正规化 | 拒绝 C0/C1 控制符（`\t\n\r` 除外）、`NUL`、所有 **Bidi 覆盖/隔离符**（`U+202A..=202E`, `U+2066..2069`, `U+200E..200F`, `U+061C`）、非字符 |
| `Safe<Username>` / `Safe<Identifier>` | **NFKC** 正规化 | 拒绝 `Default_Ignorable`（ZWSP/ZWJ/ZWNJ/`U+00AD`）+ **UTS #39 单脚本限制** + 生成 `ConfusableSkeleton` 唯一索引防同形异义字欺骗 |
| `Safe<SqlIdent>` / `Safe<FilePath>` | 严格 ASCII 白名单 | `[A-Za-z0-9_]` / `[A-Za-z0-9._-]`，静态拒绝 `..`、`/`、`\`、`NUL` |
| `Safe<HttpUrl>` | UTS #46 IDNA2008 Punycode | 百分号编码规范化 + 内网/环回地址 SSRF 拦截 |
| `Safe<HtmlText>` / `Safe<HtmlAttr>` | **NFC** + HTML 实体转义 | 拒绝 Bidi 覆盖与控制符 |

- **源码级 Trojan Source 防御**：`P0` 词法器直接拒绝 `.gift` 源码中任何未转义的 Bidi 控制字符（`E-LEX-BIDI-TROJAN-SOURCE`）。
- **正规化炸弹防御 (Normalization Bomb Defense)**：
  1. 强制执行 UAX #15 Stream-Safe 规则：**最多连续 30 个非起始组合标记**，超限立即报 `E-GATE-COMBINING-FLOOD`（保证 $O(n)$ 时间与 $O(1)$ 缓冲区）。
  2. `max_output_bytes` 限额必须在**正规化之后**执行，彻底封堵如 `U+FDFA` 经 NFKC 膨胀 11 倍的缓冲区攻击。
- **Zone A 零表交接**：Zone B `TaintGate` 签发幽灵证明类型 `NfcBoundedStr<N>` 或 `AsciiBoundedStr<N>` 进入 Zone A（Zone A 内部亦可无表执行 $O(n)$ 纯 ASCII 校验）。

### 4.3 线性时间零 ReDoS 正则引擎 (`std.regex` 与 Zone A `StaticDfa`)

1. **彻底封杀回溯引擎**：反向引用（`\1`）、环视（lookahead/lookbehind）、原子组与递归模式在编译期静态拒绝（`E-REGEX-NONREGULAR-FEATURE`）。`std.regex` 仅允许严格正则语言，运行时采用 **Thompson NFA / Lazy-DFA / PikeVM**，数学保证最坏时间复杂度 **$O(n)$**（Wall 2 `gift-verifier` 在 `Cargo.lock` 中禁止引入 `fancy-regex`、`pcre2`、`onig`）。
2. **静态资源与污点预算锁**：
   - `MAX_PATTERN_BYTES = 4_096`、`MAX_REPETITION_BOUND = 1_000`、`MAX_TOTAL_REPETITION_EXPANSION = 10_000`、`MAX_NFA_STATES = 32_768`、`MAX_DFA_CACHE_BYTES = 2 MiB`（缓存满时确定性降级至 PikeVM，绝不 OOM）。
   - `Regex.compile` 静态拒绝 `Untrusted<Text>`（`E-TYP-UNTRUSTED-REGEX`，防止正则注入）。
   - `TaintGate` / `verify()` 强制要求编译期常量模式与全串锚定 `matches_full`（`\A...\z`，未锚定报 `E-REGEX-UNANCHORED-VERIFY`），并在编译器内通过 $O(|Q|)$ DFA 图可达性自动验证非空且非全集（无需调用 Z3）。
3. **Zone A `StaticDfa`**：
   - Zone A 内的常量正则在 `P7` 编译期最小化并直接降级为平坦 `.rodata` 状态转移表（`MAX_ZONE_A_DFA_STATES = 512`，`MAX_ZONE_A_DFA_TABLE_BYTES = 16_384`，仅支持布尔 `is_match`，`gift-core-axioms` 仅 ~25 LOC，**0 堆分配、32 字节固定栈占用**）。超限模式报 `E-REGEX-ZONE-A-DFA-TOO-LARGE`，引导至 Zone B `TaintGate` 预检。

---

## 5. IEEE-754 浮点 (`f32`/`f64`) 与 SIMD 的诚实隔离

### 5.1 为什么 Axiom A1（Rule 34）将原生 IEEE-754 浮点逐出 Zone A 证明域

在核心业务状态机与形式化证明域（Zone A / `core_m0`）中，原生 IEEE-754 浮点破坏了构建确定性可验证系统所需的全部基础公理：

1. **破坏等价与全序公理**：`NaN != NaN` 破坏自反性；`-0.0 == +0.0` 但位表示不同，破坏 `Hash` 一致性与规范字节序列签名（RFC 8949 CBOR / `CausalHash`）。
2. **破坏代数定律与跨平台确定性**：浮点加法不满足结合律 $(a+b)+c \neq a+(b+c)$；不同 CPU 架构（x86 AVX-512 vs ARM NEON）的 FMA 融合乘加、次正规数（subnormal）FTZ/DAZ 标志与编译优化重排会导致同一输入在不同节点产生比特级分歧，直接击穿分布式状态机共识与 DST 比特级确定性回放。
3. **击穿 SMT 求解与 Wall 2 TCB 边界**：`QF_FP` 理论求解复杂度极高（位爆破至 SAT），且无法在 `gift-verifier`（~1,580 LOC 最小可信核）中以 `I256` Farkas 闭环检验。

因此，**Axiom A1 强制规定**：原生 `f32`/`f64` 算术严格禁止出现在 Zone A（静态报错 `E-ZON-FLOAT-IN-ZONE-A`），同时禁止为原生 `f32`/`f64` 派生 `Eq`、`Ord`、`Hash`。

### 5.2 `TotalF64` / `TotalF32` 与 `FiniteF64`：确定性全序包装

对于不需要精确十进制算术、但需要跨节点确定性排序、哈希、缓存键或序列化（如 ML 推理置信度、遥测分位数、搜索排序分）的 Zone B 场景，Gift Ω 提供确定性包装器：

- **`TotalF64` / `TotalF32`**：
  - 底层采用 IEEE 754-2008 `totalOrder` 谓词（Rust 降级为 `f64::total_cmp`）。
  - 构造与算术输出自动执行 **Canonical qNaN 折叠**（所有 NaN 位模式规范化为唯一 Quiet NaN `0x7ff8_0000_0000_0000`）与 `-0.0` 规范化，从而合法实现确定性 `Eq`、`Ord`、`Hash` 与 Canonical CBOR 编码。
- **`FiniteF64`**：
  - 精化不变量 $\neg\mathrm{is\_nan}(x) \land \neg\mathrm{is\_infinite}(x)$，构造返回 `FiniteF64 ! FloatNonFiniteErr`，可安全用于区间夹紧（`clamp`）与确定性向 `Decimal` 量化转换。
- **Zone A 边界**：Zone A 可将 `TotalF64` / `FiniteF64` 作为**不透明只读载荷**传递或比较，但仍禁止在 Zone A 内执行浮点算术。

### 5.3 Zone C Rust / SIMD / GPU 适配架构（ML / 3D / 科学计算无痛共存）

Gift Ω 不假装用定点数替代深度学习或 3D 渲染，而是通过**诚实隔离 + 类型安全 Seam**让高性能数值计算与核心业务证明各司其职：

1. **Zone C (`data_m1`) 全速释放**：允许原生 `f32`/`f64`、显式 `std.simd`（`Simd<f32, 8>`、`Simd<i32, 8>` 等跨平台向量类型）以及零开销 Rust/CUDA/WebGPU/ONNX FFI 适配器，支持 `-O3` 自动向量化。
2. **Seam S1/S2 双向隔离协议**：
   - **进入 Zone C**：Zone A/B 将精确 `Decimal`、`Bytes` 或 `Int` 特征显式投影为 `f32`/`f64` 张量送入 Zone C 计算引擎。
   - **返回 Zone A/B**：Zone C 返回的任何浮点结果在类型上强制标记为 **`Untrusted<TotalF64>`**；必须经过 Zone B 的 `TaintGate` 校验有限性、范围夹紧并量化为精确 `Decimal` 或精化整数区间后，方可驱动 Zone A 的资金/状态转移决策。

```gift
// 端到端示例：Zone C GPU/SIMD 风控推理 -> TaintGate 量化 -> Zone A 精确 USD 审批
effect RiskModel {
    // Zone C 适配器（内部可自由使用 f32 SIMD / ONNX / GPU）
    fn score_tx(amount_cents: Int, features: BytesView) -> Untrusted<TotalF64>
}

// Zone B 边界闸门：将不可信浮点打分安全降污为精化基点 [0..=10_000]
fn verify_risk_score(raw: Untrusted<TotalF64>) -> 0..=10_000 ! RiskGateErr {
    let finite = raw.verify_finite()?                   // 拒绝 NaN / ±Inf
    if finite < TotalF64(0.0) or finite > TotalF64(1.0) {
        fail .ScoreOutOfBounds
    }
    finite.quantize_to_int(10_000, .HalfEven)           // 精确落入 0..=10_000 (合成 u16)
}

// Zone A 核心状态机：100% 零浮点、100% QF_LIA + conserves 可证明
fn approve_limit(base_limit: Decimal<USD>, risk_bps: 0..=10_000) -> Decimal<USD> {
    let retain_bps: 0..=10_000 = 10_000 - risk_bps
    (base_limit * (retain_bps / 10_000)).round(0.01 USD, .Floor)
}
```

---

## 6. 静态诊断码注册表与降级不变量检查表

| 诊断码 | 触发条件 | 所属阶段 | 修复指引 |
| :--- | :--- | :--- | :--- |
| `E-NUM-EMPTY-RANGE` | 区间类型 `L..U` 满足 $L \ge U$ 或 `L..=U` 满足 $L > U$ | `P1` (`gift-check`) | 修正区间上下界 |
| `E-NUM-RANGE-EXCEEDS-I128` | 区间边界超出 `i128` 表示范围 | `P3` (`WidthSynth`) | 改用 `std.math.BigInt` |
| `E-NUM-UNPROVEN-OVERFLOW` | Zone A 整数算术无法由 `QF_LIA` 证明落入目标区间 | `P6` (`gift-verify`) | 添加 `when`/`if` 窄化、`.checked_*()?` 或 `Wrap`/`Sat` |
| `E-NUM-BITOP-ON-INT` | 对 `Int` 或区间整数直接使用位运算 | `P1` (`gift-check`) | 显式转换为 `Bits<N>` 后操作 |
| `E-DIM-MISMATCH` | 对不等价量纲执行加减或比较（如 `USD + EUR`） | `P1` (`gift-check`) | 乘以显式转换因子或 `FxRate<Dst / Src>` |
| `E-DIM-AMBIGUOUS-CALENDAR-UNIT` | 使用模糊时间后缀 `1d` / `1mo` / `1y` | `P0`/`P1` | 物理时长用 `24h`，日历周期用 `std.time.CalendarDays` |
| `E-DEC-PRECISION-LOSS-REQUIRES-ROUND` | `Decimal` 标度收缩或 `RationalDec` 落地未显式舍入 | `P1` (`gift-check`) | 调用 `.round(quantum, mode)` |
| `E-BYTES-NO-NATIVE-ENDIAN` | 尝试使用隐式本机字节序读写二进制流 | `P1` (`gift-check`) | 显式使用 `*_be` 或 `*_le` |
| `E-API-AMBIGUOUS-STR-LEN` | 对 `Text` 或 `BoundedStr<N>` 调用裸 `.len()` | `P1` (`gift-check`) | 明确选择 `.len_bytes()` / `.count_scalars()` / `count_graphemes()` |
| `E-ZON-TEXT-ALLOC-IN-ZONE-A` | Zone A 内使用堆分配 `Text` 或动态插值 | `P1`/`P3` | 改用 `StaticStr`、`BoundedStr<N>` 或 `CoreErr` |
| `E-ZON-UNICODE-TABLES-IN-ZONE-A` | Zone A 内调用 UAX #29 字素簇或本地化排序 | `P1`/`P3` | 将字素簇处理移至 Zone B/C `TaintGate` |
| `E-LEX-BIDI-TROJAN-SOURCE` | `.gift` 源码包含未转义 Bidi 控制字符 | `P0` (`gift-syntax`) | 删除或改为 `\u{...}` 转义 |
| `E-GATE-COMBINING-FLOOD` | 输入包含超过 30 个连续组合标记（正规化炸弹） | 运行时 `TaintGate` | 拒绝恶意输入并记录审计事件 |
| `E-REGEX-NONREGULAR-FEATURE` | 正则包含反向引用、环视或递归等回溯特性 | `P1` (`gift-check`) | 改写为严格正则语法（保证 $O(n)$ 零 ReDoS） |
| `E-REGEX-UNANCHORED-VERIFY` | `TaintGate` / `verify()` 使用未全锚定正则 | `P1` (`gift-check`) | 使用全串匹配 `matches_full` |
| `E-REGEX-ZONE-A-DFA-TOO-LARGE` | Zone A `StaticDfa` 超过 512 状态或 16 KiB 表上限 | `P7` (`gift-codegen`) | 简化模式或移至 Zone B `TaintGate` |
| `E-ZON-FLOAT-IN-ZONE-A` | Zone A 内使用原生 `f32`/`f64` 算术或浮点参与证明 | `P1`/`Wall 2` | 改用 `Decimal` 或将数值计算隔离至 Zone C + `TaintGate` |
