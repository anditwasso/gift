# Rosetta 等价映射表与不可静默丢弃语义清单

本参考手册定义 Rust、Go、TypeScript、Python 与 C/C++ 到 Gift P-1 零重载 22 关键字表层（`16` 全局 + `4` 上下文 + `2` 循环域；禁 `;`、`/*`、`@`、`?.`；禁 `pub`/`let`/`var`/`if`/`while`/`decreases`/`with_lease`/`return`/`as`）的确定性映射规则与不可静默丢弃红线，并遵守 [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节（`L7` 永恒语义命名律 + 10-Pillar 宪法）及 `scripts/check_ssot.py` `28/28`（含 `Check 27–28`）。

## 1. 五语言到 Gift P-1 22 词等价映射表

| 概念类别 | Rust | Go | TypeScript | Python | C / C++ | Gift P-1 等价写法 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **数据结构 / 记录** | `struct Foo { ... }` | `type Foo struct { ... }` | `interface Foo { ... }` | `@dataclass class Foo:` | `struct Foo { ... };` | `type Foo { ... }` |
| **和类型 / 枚举** | `enum E { A(i64), B }` | 接口 + 结构体变体 | 判别联合 `type E = ...` | `Union[A, B]` / `Enum` | `enum` + tagged `union` | `type E = \| A(Int) \| B` |
| **函数声明** | `fn f(x: T) -> R` | `func f(x T) R` | `function f(x: T): R` | `def f(x: T) -> R:` | `R f(T x)` | `fn f(x: T) -> R { ... }` |
| **私有可见性** | 默认私有 / `pub` 公开 | 首字母小写私有 | `private` / 未 `export` | `_helper` 约定 | `static` 内部链接 | 前导下划线 `_name`（默认公开，无 `pub`） |
| **不可变绑定** | `let x = expr;` | `x := expr` | `const x = expr;` | `x = expr` | `const T x = expr;` | `bind x = expr`（无 `let`/`var` 与 `;`） |
| **状态跃迁** | `state.x = v;` / `+=` | `s.x = v` / `+=` | `s.x = v;` | `s.x = v` | `s->x = v;` | 严格 `LValue` 限定的 `<-`、`+=`、`-=` |
| **条件分支** | `if c { a } else { b }` | `if c { ... } else { ... }` | `if (c) { ... } else { ... }` | `if c: ... else: ...` | `if (c) { ... } else { ... }` | `when c { a } else { b }` |
| **前置守卫早退** | `if !c { return Err(e); }` | `if !c { return err }` | `if (!c) return err;` | `if not c: raise/return` | `if (!c) return -1;` | `check c else { fail(e) }` |
| **模式匹配** | `match v { ... }` | `switch v { ... }` | `switch` / 穷尽检查 | `match v: case ...` | `switch (v) { ... }` | `match v { ... }` |
| **有界迭代** | `for x in xs { ... }` | `for _, x := range xs` | `for (const x of xs)` | `for x in xs:` | `for (i = 0; i < n; ++i)` | `for x in xs { ... }` 或 `for cond by rank { ... }` |
| **循环控制** | `break` / `continue` | `break` / `continue` | `break` / `continue` | `break` / `continue` | `break;` / `continue;` | `break` / `continue`（类型 `Never`，仅限有界 `for`） |
| **外部效应边界** | Trait / Async Client | `interface` + `context.Context` | DI Interface / `Promise` | Protocol / Client | 函数指针表 / 回调 | `port Name { fn op(...) -> Outcome<T, E> within 50ms }` |
| **物理量纲 / 货币** | Newtype `struct Ms(u64)` | `type Ms uint64` | Branded type | `NewType` | `typedef` / 宏 | `unit Ms` / `unit Usd`（编译期消去） |
| **安全不变量** | `debug_assert!` / 测试 | 运行期 `if` 检查 | 运行期校验 | `assert` | `assert(...)` | `always` / `keep` / `never` |
| **未决语义空洞** | `todo!()` / `unimplemented!()` | `panic("TODO")` | `throw new Error("TODO")` | `raise NotImplementedError` | `abort()` | `decide("LIFT-HOLE <zone> <reason>")` |
| **单行与文档注释** | `//`, `///`, `//!` | `//` | `//` | `#` | `//` | 仅 `//`、`///`、`//!`（严禁 `/* ... */`） |

## 2. 不可静默丢弃语义清单（Zero Silent Drop）

当源语言出现下列任一语义构造时，提升器与迁移工程师**严禁静默省略、弱化条件或启发式猜写不变量**，必须按表中落点显式发射 `decide("LIFT-HOLE ...")` 洞或隔离至 Zone C：

| 源语言 | 不可静默丢弃的高危语义 | 强制落点与理由码建议 |
| :--- | :--- | :--- |
| **Rust** | `macro_rules!` / 过程宏未展开体、复杂 trait 关联类型与 HRTB（`for<'a>`） | Tier 1 发射 `decide("LIFT-HOLE ZONE-A macro-unexpanded ...")` |
| **Rust** | `unsafe` 块、裸指针、`Pin` 自引用、`UnsafeCell`、`asm!`、自定义 `GlobalAlloc`、`extern "C"` | **Tier 3（Zone C）** 永久隔离为 `port` + `FfiErrorCode` |
| **Go** | `reflect` 动态反射、`interface{}`/`any` 动态类型断言、`defer`/`panic`/`recover` 非局部控制流、`init()` 隐式包初始化序 | Tier 1 发射 `decide("LIFT-HOLE ZONE-B go-nonlocal-or-reflect ...")` |
| **Go** | `goroutine` + `channel` 竞争并发、`unsafe.Pointer`/`uintptr`、`cgo` | 并发编排归 Zone B `port`/CSP；`unsafe`/`cgo` 隔离至 **Tier 3（Zone C）** |
| **TypeScript** | `any`、未受检断言（`as unknown as T`）、隐式类型强制转换、IEEE-754 `NaN`/`-0` | Tier 1 发射 `decide("LIFT-HOLE ZONE-A ts-untyped-or-float ...")` |
| **TypeScript** | `eval`、`new Function`、原型链修改、`Proxy`/`Reflect`、N-API 原生扩展 | **Tier 3（Zone C）** 永久隔离 |
| **Python** | 缺失类型注解的动态分派、可变默认参数、异常驱动控制流、`*args`/`**kwargs` | Tier 1 发射 `decide("LIFT-HOLE ZONE-A py-dynamic-dispatch ...")` |
| **Python** | `eval`/`exec`/`importlib`、元类（metaclass）、`__getattribute__`、C-API/`ctypes`/`cffi` | **Tier 3（Zone C）** 永久隔离 |
| **C / C++** | 预处理器条件编译与宏令牌拼接、C++ 模板元编程、虚函数与异常栈展开 | Tier 1 发射 `decide("LIFT-HOLE ZONE-A cpp-preproc-or-template ...")` |
| **C / C++** | 指针算术、strict-aliasing 违背、有符号溢出/未初始化读 UB、`setjmp`/`longjmp`、位域 ABI | **Tier 3（Zone C）** 永久隔离 |

## 3. P-1 词法与类型硬红线（迁移改写自查）

1. **禁止二进制浮点字面量**：Zone A/B 中严禁保留 `0.1` 式二进制浮点假设，须转换为精确十进制 `DecLit` + 显式 `round(...)`；若业务确需 IEEE-754，隔离至 Zone C 并显式使用 `std.float.TotalF64`。
2. **禁止链式比较**：Python 的 `0 <= x < n` 必须拆写为 `0 <= x && x < n`。
3. **禁止无界循环**：`while cond` 必须赋予显式递减秩 `for cond by rank` 或改写为有限集合遍历 `for item in items`；无法证明终止的外部事件循环须下沉至 Zone B/C 宿主边界。
4. **时长单位规范**：统一使用 `ns`、`us`、`ms`、`s`、`min`、`h`（禁止用 `m` 表示分钟，避免与米制量纲冲突）。
