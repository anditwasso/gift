---
id: SPEC-M4
status: frozen
cell: I1,I3,I4->O1,O2,O3/Safety+Liveness+Hyperproperty
discipline: Verification/TypeTheory-Numerics-Security
axis: Soundness-Honesty
---

# M4 · 静态语义、两相证明、安全与独立 Wall 2 规约（$\text{HIR} \to \text{Verified CoreIR}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，覆盖 `G-08`–`G-18`。

## 1. 两相严格解耦、边界防火墙与参数自由定理
1. **Phase 1（零 SMT 可判定结构合一）**：双向 Rank-1 HM + 效应行 + 结构纯能力约束 `T: { ... }`（与脏 `port` 彻底解耦）+ 禁多态递归 + 禁运行期 `Any`/反射（`E-TYP-NO-RUNTIME-TYPE-INSPECT`，保全雷诺兹免费定理），绝不调用 SMT，保证亚 50ms 响应。
2. **Phase 2（伽罗瓦抽象解释 + Wall 1/2）**：在 Phase 1 定型后的单态 MIR 上运行 `Karr ⊗ Octagon ⊗ Interval`、依赖区间索引擦除（`E-VER-INDEX-UNPROVED`）与 `GFC1 v2` 证明。
3. **`FE-04` 错误半径 $= 1$**：`port` 与导出实体公开签名强制显式类型（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）；唯一变体错误由 `?` 自动上抬，零 `From` 样板。

## 2. 跨特性安全防线（5 大有界半格闭合）
- **作用域闭包非逃逸**：捕获局部 `port`/`bind` 的闭包严禁逃逸出作用域（`E-EFF-CLOSURE-ESCAPE`）；
- **跨挂起 `StaleView` 衰减**：跨越可挂起 `port` 的实体绑定自动衰减为 `StaleView<E>`（`E-TYP-STALE-AFTER-SUSPEND`）；
- **插值污点同态**：`Secret<T>` 严禁进入字符串插值（`E-SEC-SECRET-IN-INTERP`）；`Untrusted<T>` 插值结果自动染毒为 `Untrusted<Text>`；
- **事务不变式原子性与帧规则**：实体变迁一旦开始字段跃迁，在不变式闭合前静态禁绝可观察外部 `port` 与重入调用（`E-VER-INVARIANT-BROKEN-AT-CALL`）；仅重验写足迹相交律法（分离逻辑帧规则）；
- **`match` 守卫只读借用**：`when` 守卫内绑定变量仅授予共享不可变借用，杜绝部分移动。

## 3. 数值、量纲、$N$ 元守恒布局与 `QF_NIA` 诚实边界
- $\mathbb{Z}^k$ 量纲编译期消去；`Decimal` 强制 `I256` 单舍入 `round` 与显式分账余数守恒；
- $N$ 元（$n \ge 3$）守恒自动合成 `u8..i128`，按对齐降序排列实现零内部填充最小 `#[repr(C)]` 体积；Zone A 相对 `schema.lock` 位宽拓宽在 `--strict` 下硬拦截（`E-OWN-LAYOUT-WIDENED`）；
- 非线性越界触发 `HB-01`（`E-VER-NONLINEAR-UNPROVED`），绝不伪造证明。

## 4. `decide` 防洗白与独立 Wall 2 审验最终 `.rs`
- 证据格单调交 $\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap \text{Ev}(g)$ 封死传递 `decide` 洗白（`E-VER-PROOF-LAUNDERING`）；
- 独立极小 Wall 2 验证器（`crates/gift-kernel-checker/src/rust0_ast_verifier.rs`）直接核验最终生成的 Rust-0 `.rs` 文本与 `GFC1 v2` 证书，将前端彻底移出 TCB。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[proves]` $\to$ `proofs/lean4/Gift52_ParadigmSeamAndControlClosure.lean`
- `[proves]` $\to$ `proofs/lean4/Gift53_NoetherFrameAndAtomicityProof.lean`
- `[proves]` $\to$ `proofs/lean4/Gift54_Wall2Rust0AndEvidenceLattice.lean`
- `[refines]` $\to$ `crates/gift-kernel-checker/src/rust0_ast_verifier.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/final_paradigm_checker.rs`
