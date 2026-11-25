# Gift v1.0 统一标准 · 卷三：形式化验证与全栈安全（第 01 篇）
## 双墙验证架构（Wall 1 / Wall 2 · `GFC1 v2`）、Mode 3 信息流控制（IFC）与数据/供应链/FFI/AI 安全规范

> **文档状态**：Normative（规范性标准 · 纯设计冻结）
> **适用范围**：`gift-verify`（Wall 1）、`gift-verifier`（Wall 2 TCB）、`gift-check`（P1/P2/P3）、`gift-pkg`、`core_m0`、`dist_m2` 及 Zone C `app_host` 安全边界
> **形式化背书**：Lean 4 机器检验模块 `Gift02`、`Gift07`、`Gift09`、`Gift13`、`Gift15`、`Gift19`、`Gift20`、`Gift21`、`Gift22`、`Gift27`、`Gift31`、`Gift35`、`Gift44`

---

## 1. 双墙验证架构（Zero-Circular-Trust Two-Wall Architecture）

Gift 的核心安全公理是**零循环信任（Zero-Circular-Trust）**：任何负责搜索、启发式推理、外部调用或 AI 合成的求解器均位于**不可信侧（Wall 1）**；所有进入生产发布与 Zone A `core_m0` 的正确性声明，必须由极简、确定性、线性时间终结的**可信证明核（Wall 2，`gift-verifier`）**独立重演校验。即使 Wall 1 任意求解器存在缺陷、崩溃或被恶意构造，Wall 2 的不可伪造性保证编译产物仍满足数学可靠性（Soundness）。

### 1.1 架构分层与信任边界

```text
+-----------------------------------------------------------------------------+
| Wall 1: Untrusted Multi-Engine Prover Portfolio (gift-verify, P6)           |
|  - Tier 1: In-Process Solver (~1,450 LOC, <5ms, QF_IDL+Iv+EUF+ADT+CDCL(T))  |
|  - Tier 2: Persistent SMT-LIB2 Pool (Z3/cvc5 + Alethe -> GFC1 v2 + MARCO)   |
|  - Tier 3: Async Z3 Spacer CHC (5s-30s, loop invariants / @eventually)      |
|  - Nonlinear: IntervalCert (0x0B) & PolyCone (0x0A) Certificate Synthesis   |
|  - AI CEGIS: Untrusted CandidateLemma Synthesizer (Gift21)                  |
+------------------------------------+----------------------------------------+
                                     | GFC1 v2 Certificate (.gfc1, SHA-256)
                                     | (Zero .gift_cache/proofs.bin trust)
                                     v
+-----------------------------------------------------------------------------+
| Wall 2: Trusted Proof Kernel (gift-verifier, P8, <=2,000 LOC TCB Budget)    |
|  - #![forbid(unsafe_code)], #![deny(clippy::indexing_slicing)]              |
|  - Closed deps: {syn, sha2} ONLY (zero blake3/num-bigint/carcara/serde)     |
|  - AST VC Re-Extraction + Topological-DAG GFC1 v2 Checker (O(|P|))          |
|  - Zero-Z3 AntiTautologyWitness (SAT(spec) && SAT(!spec))                   |
|  - CoreM0CapTable + cap_audit.rs + taint_gate Enforcement                   |
+-----------------------------------------------------------------------------+
```

**信任根最小化原则**：
1. Wall 1（含 P6 编排器、Tier 1 求解器、外部 Z3/cvc5 进程、非线性启发式搜索、AI CEGIS 合成器及 `.gift_cache/proofs.bin` 缓存）整体处于**不可信计算基（Untrusted Computing Base）**。
2. Wall 2（`gift-verifier`）在 P8 阶段直接面对最终生成的 `core_m0` Rust AST、`.gift_iface`（`GFI1 v2`）接口摘要以及 `.gfc1` 证明证书，独立重新提取验证条件（VC），校验 `ast_fn_sha256`、`vc_sha256` 与 `seam_freeze` 一致性，从而切断"编译器前端与求解器共谋说谎"的隐蔽通道。
3. **三路差分编译（Practical DDC）**：为进一步降低编译器后端（`rustc`/LLVM）作为残余 TCB 的单点故障风险，`gift test --diff-backends` 对 `core_m0` 与 `@dst` 语料并行运行三条独立执行路径：
   - **Path A（Prod）**：`rustc` + LLVM（`-C opt-level=3 -C codegen-units=1 -C panic=abort`）。
   - **Path B（Alt-Codegen）**：`rustc` + `rustc_codegen_cranelift`（`-Z codegen-backend=cranelift`）。
   - **Path C（Zero-`rustc` Oracle）**：`gift-vm`（由独立锁定自举工具链编译的 `CirBody` 字节码解释器，跳过 Rust 代码生成）。
   三条路径必须产出逐比特一致的 `BLAKE3(GFCBOR1(StepDecision, State'))` 与 `GSP2` 检查点，任何分歧触发 `E-DIFF-MISMATCH` 并由 `ddmin_dst` 自动缩减反例。

---

### 1.2 Wall 1：不可信多引擎证明组合（Untrusted Multi-Engine Prover Portfolio）

#### 1.2.1 Tier 1 进程内求解器（~1,450 LOC，`<5ms` 硬上限）

Tier 1 专为 LSP 实时反馈与高频常规验证条件（VC）设计，覆盖约 80%–90% 的 Gift 验证义务（包括 P4 `split_at_mut`/切片边界、`OneShotLease`/枚举状态机、`ScaledI64` 溢出边界以及 SSA 替换后的 `@conservation` 守恒律）。规范明确放弃高风险的进程内 `BigRational` Dual Simplex + $\delta$-无穷小 + Gomory/B&B + 完备 Nelson-Oppen DTC（~9,000–12,500 LOC），锁定为严格 5 模块纯 Rust 架构（`gift-verify/src/tier1/`）：

| 模块 | LOC 预算 | 核心职责与算法约束 |
| :--- | :--- | :--- |
| `simplify.rs` | ~220 | `i128` 常量折叠、布尔/ITE 规范化、单次使用线性等式 SSA 代换（`<0.05ms` 将 `a' + b' == a + b` 坍缩为 `0 == 0`），并输出 `FragmentTag`（`PureBool` / `EufAdt` / `DiffLogic` / `IntervalBound` / `NeedsTier2`）。 |
| `sat.rs` | ~350 | 有界 CDCL(T) 核心：`Lit(u32)`、2-Watched Literals、1-UIP 冲突学习、轨迹 `push/pop` 及原生 `GFC1` RUP 证明记录器。硬上限：`MAX_CONFLICTS = 256`、`MAX_DECISIONS = 512`、`deadline = 5ms`（无 VSIDS 堆、无子句 GC、无重启）。 |
| `euf_adt.rs` | ~320 | 支持轨迹回溯的同余闭包（Congruence Closure）与证明森林（直接发射 `GFC1` `EqChain` 步骤），以及 2-规则无环 ADT 理论（构造子不相交 `AdtDisj` 与单射性 `AdtInj`）。向 `idl.rs` 执行单向等式传播（`x = y` $\Rightarrow$ `x - y <= 0 ∧ y - x <= 0`），不做完备凸排列分裂。 |
| `idl.rs` | ~360 | `i128` 权重 `QF_IDL`（`x - y <= c`）+ 区间界（`x - ZERO <= c`, `ZERO - x <= -c`）+ 单变量欧氏除法紧化（`a * x <= b`）。采用带回滚栈的增量 SPFA。**关键证明优势**：负权环 $\sum w_i < 0$ 直接发射为单位权重 `GFC1` `Farkas` 步骤（$\lambda_i = 1$），无需扩展 Wall 2。若任意权重或中间和超过 `i128::MAX / 4`，立即升级至 Tier 2。 |
| `driver.rs` | ~200 | 语法预过滤、理论协调、`RawFlexCert` 打包器，以及具体模型可靠性复核（返回 `Sat` 前强制执行 `eval_vc(!vc, model) == Ok(true)`）。 |

**Sound Incomplete-on-Hard 契约**：Tier 1 返回三元结果：
```text
Tier1Outcome ::= Unsat(RawFlexCert) | Sat(VerifiedModel) | Escalate(EscalateReason)
```
遇到不支持的理论原子（如多变量通用线性不等式、非线性乘法、高阶数组）或触及冲突/决策/时间预算时，在 `<0.1ms` 内无条件返回 `Escalate`，永不猜测或伪造证明。

#### 1.2.2 Tier 2 / Tier 3 持久化 SMT-LIB2 工作进程池

- **无 C++ FFI 隔离传输**：通过 ~250 LOC 异步管道与 S-表达式解析器管理常驻预热子进程池（`z3 -in -smt2` 与 `cvc5 --incremental --lang smt2`），彻底禁止链接 `z3-sys`/`cvc5-sys`，消除漫长 C++ 编译、交叉编译故障及子进程段错误拖垮 LSP 主进程的风险。
- **增量摊销与熔断**：复用 `(push 1)` / `(pop 1)` 将单次查询延迟摊销至 ~3–8ms；工作进程每处理 100 次查询或超时触发 `SIGKILL` 后原子回收重建。
- **Tier 2 覆盖域**：通用多变量 `QF_LIA`（Simplex + B&B）、`QF_NIA` / McCormick 双线性松弛、MARCO MUS/MCS，以及复杂 `verify()` 谓词的 `SAT(spec) && SAT(!spec)` 反重言式见证生成。
- **Tier 2 `GFC1` 证明桥接**：
  - `dev`/LSP 模式可临时接受 Z3 `unsat`（落盘缓存并在证书中标记为 `0xFF` `DevHole`）。
  - `--strict` 与 Zone A 发布模式强制调用 `cvc5 --produce-proofs --proof-format=alethe`，通过确定性转换器将 Alethe 的 `la_generic`（有理数 Farkas 乘子经公分母整数化）、`resolution` 与 `cong` 步骤逐条翻译为 `GFC1 v2` 标准操作码（`0x01..0x09`），确保 Wall 2 保持严格零 `0xFF` 纯净。
- **Tier 3 覆盖域**：异步 Z3 Spacer CHC（`5s–30s`，仅在 CLI/CI 执行并写入 `.gift_cache/proofs.bin`），用于循环不变式合成与 `@eventually` 活性证明（`Gift40`）。

#### 1.2.3 非线性证明证书：`IntervalCert` 与 `PolyCone`（`Gift22`）

针对 `QF_NIA` 非线性算术（复利、双线性费率、几何边界、定点缩放乘积），Wall 1 合成两类可被 Wall 2 线性/低次多项式时间核验的代数证书，形式化可靠性由 `Gift22_NonlinearPolyConeIntervalCert.lean` 完整机证：

1. **`IntervalCert`（操作码 `0x0B`）**：
   - 给定变量闭区间环境 $\Gamma : \text{Var} \to \text{Iv}$（其中 `Iv = [lo, hi]` 且 `lo <= hi`），对任意 `ArithExpr` 递归执行区间算术求值 `ivEval Γ e`。
   - **形式化定理**：基于 `ivSub_sound` 与 `ivMul_sound`，定理 `ivEval_sound` 证明对任意满足 $\forall v.\ \rho(v) \in \Gamma(v)$ 的赋值 $\rho$，均有 `evalExpr ρ e ∈ ivEval Γ e`。若两表达式的区间包络不相交（`ivDisjoint (ivEval Γ e₁) (ivEval Γ e₂) = true`），定理 `intervalCert_eq_unsat` 证得 `e₁ = e₂` 不可满足。
2. **`PolyCone`（操作码 `0x0A`，Positivstellensatz 锥证书）**：
   - 将待反驳的不等式 $p(\vec{x}) < 0$ 转化为恒等式 $p(\vec{x}) = \sum_i c_i \cdot b_i(\vec{x})$，其中每个 `ConeBasis` 基元 $b_i$ 要么是非负前提假设，要么是平方项 $q_i(\vec{x})^2$，且满足 `ConeValid`（系数 $c_i \ge 0$ 且基元求值 $\ge 0$）。
   - **形式化定理**：`coneBasis_nonneg`、`polyCone_nonneg` 与 `polyConeCert_nonneg` 证明在满足 `BasisAssumptions` 时 `coneEval (materializeCone ρ cert) >= 0`；结合 `polyCone_refute_lt_zero` 直接反驳 `< 0` 目标，从而在保持 Wall 2 极简性的同时覆盖非线性多项式义务。

#### 1.2.4 不可信 AI CEGIS 引理合成（`Gift21`）

复杂归纳不变式、循环排名函数或辅助引理可由外部 LLM / 神经合成器通过反例引导归纳合成（CEGIS）提出候选 `CandidateLemma`：

```text
  Goal ──▶ [Untrusted AI Synthesizer] ──▶ CandidateLemma(stmt, draft_proof)
                   ▲                                    │
                   │ Counterexample (Cex)               ▼
                   └─────── Reject ──────── [Wall 2: cegisVerify] ──▶ Accept (Proven)
```

- **零循环信任闭环**：`cegisVerify` 与有界迭代 `cegisLoop` 强制将 AI 提出的每条候选引理及草稿证明交由 Wall 2 独立检验；未通过检验的候选即刻丢弃，并由 Wall 1 提取具体反例 `Cex` 回馈给合成器进入下一轮。
- **形式化定理**：`Gift21` 中的 `ai_cegis_zero_circular_trust`、`ai_cegis_loop_zero_circular_trust` 与 `ai_cegis_no_false_proofs` 严格证明：无论 AI 合成器是随机噪声还是主动对抗模型，CEGIS 回路永远不会向证明环境注入一条未经 Wall 2 核验的假命题。

#### 1.2.5 MARCO MUS 最小反例见证与诊断（`Gift31`）

当 VC 验证失败或规格相互矛盾时，Tier 2 调度 MARCO 算法（基于增量 `(check-sat-assuming)`，资源上限 `MAX_MUS = 3`，LSP `50ms` / CLI `200ms`），同步枚举**最小不可满足子集（MUS）**与**最大可满足子集（MSS）**及具体反例见证模型：

- **双界剪枝可靠性**：`Gift31` 证明了 `growMssAux_subset_union` 与 `growMss_is_mss`（贪心扩张必收敛至真 MSS）、`marco_block_up_sound`（发现 MUS 后封锁其所有超集不遗漏任何未知 MUS）以及 `marco_block_down_sound`（发现 MSS 后封锁其所有子集不遗漏任何未知 MSS）。
- **反例与最小归因精确性**：`counterexample_witness_sound`、`counterexample_witness_antitone_premises`、`not_consequence_iff_exists_witness` 与 `mus_explains_consequence` 保证返回的反例模型在原始前提下严格证伪目标，且 MUS 中的每一条约束均不可删除，精准定位源码级冲突行。

#### 1.2.6 多 `design` 假定-保证、`decide` 空洞、反重言式见证与缓存失效

- **无环模块化假定-保证（Assume-Guarantee）**：
  - `gift-causal` 强制 Zone A 与已验证 Zone B 的 `DesignCallGraph` 严格无环（`E-DESIGN-CYCLE`），彻底消除跨模块重入破坏状态不变式的 unsoundness。
  - 模块间验证仅依赖 `.gift_iface`（`GFI1 v2`，208B LE 文件头 + 5 节目录含 `0x0003 SPEC_SUMMARIES` 与 `0x0005 SCHEMA_WIRE_MANIFEST`）中的 `SpecSummary`（`Requires_B` / `Ensures_B` / `Modifies_B` / `ZoneEffects_B`）及 `SpecSummaryHash`，复杂度锁定 $O(|A| + |\text{Summary}(B)|)$，绝不内联被调 `design` 私有字段。
  - 跨 `design` 关系守恒律（`@conservation`）必须归属于同时持有两子 `design` 的父 `Coordinator`。Zone A 调用 Zone C 时，`Summary(C)` 退化为 `true`，输出强制包装为 `Untrusted<Out>` 并经 `verify()` 门控。
- **`decide` 空洞生命周期**：
  - `dev`/LSP 下 `decide id: T` 降级为全称量化 Skolem `h_id: T`（配合 `gift-causal` 的 `BelnapVal::Unknown` 传播）；若 `forall h_id` 为 UNSAT 则标记为仅驻留内存的 `VerifiedModuloDecide(holes)`（禁止签发 `FlexCert`，禁止写入持久缓存）；若为 SAT 则执行有界 `exists h_id` 检查（UNSAT 报 `E-DECIDE-UNSAT` + MARCO MUS，SAT 报 `W-DECIDE-OPEN`）。
  - `--strict` / `--release` 在 P6（`E-VERIFY-OPEN-DECIDE`）、P7（禁止发射 `decide_halt`）与 P8（Wall 2 硬拒绝任何 `decide_halt` / `#[gift::open_hole]` / `VerifiedModuloDecide`，零 `--allow-tier4` 旁路）实施三道封堵。
- **零 Z3 反重言式见证（`AntiTautologyWitness`）**：
  - 针对封闭纯子集 `CirPred` 编写的 `verify()` 入口谓词，P6 必须在 `GFC1` 的 `0x0005 WITNESS` 节嵌入 `AntiTautologyWitness { vc_id, pred_ast_sha256, sat_model, unsat_model }`。
  - Wall 2（P8，~120 LOC，零 Z3）从 `core_m0` 的 `syn::Expr` 重新提取 `PredAst`，核验 `sha256("GIFT:PRED:V1\0", ast) == #[gift::vc(ast_hash)] == witness.pred_ast_sha256`，并对两模型做类型/边界校验及确定性求值：`eval_pred(ast, sat_model) == Ok(true)` 且 `eval_pred(ast, unsat_model) == Ok(false)`（溢出按 `false` 处理），彻底杜绝恒真/恒假退化校验器。
- **版本化缓存隔离（`.gift_cache/proofs.bin`）**：
  - 64B `ProofCacheHeader`（`magic = "GFTPC001"`）绑定 `cache_schema_ver`、`flexcert_wire_ver`、`toolchain_semver_hash`、`solver_fingerprint` 与 `header_mac`；任意失配即原子清空重建。
  - 每条缓存键为 32B BLAKE3（`GIFT:PCACHE:KEY:V1\0`），覆盖 `flexcert_wire_ver`、`lowering_epoch`、`solver_fingerprint`、`verify_profile`（`LspFast` / `CliDefault` / `StrictRelease`，仅允许高强度命中满足低强度，严禁逆向复用）、`rlimit`/`timeout_ms` 及规范 VC + 被调 `SpecSummaryHash` 列表，并经临时文件 + `fsync` + 原子 `rename` 落盘。**绝对铁律**：Wall 2（P8）从不读取 `.gift_cache/proofs.bin`。

---

### 1.3 Wall 2：可信证明核 `gift-verifier`（≤2,000 LOC TCB 预算）

Wall 2 是整个 Gift 形式化验证链条中唯一需要被信任的软件检查器。

#### 1.3.1 TCB 极简治理与结构性红线

- **LOC 预算与结构治理**：核心证明核设计预算严格控制在 **`<= 2,000 LOC`**（基准实现 `~1,580 LOC`，含 `wire.rs <= 170 LOC`、`flex_cert.rs ~620 LOC`、`taint_gate`、`cap_audit.rs` 与 `AntiTautologyWitness ~120 LOC`），并强制叠加结构性治理红线（防止通过宏、依赖或复杂控制流绕过人工审计）：
  1. 强制 `#![forbid(unsafe_code)]` 与 `#![deny(clippy::indexing_slicing)]`（所有缓冲区读取必须通过 `checked_add` 与 `.get(pos..end)` 完成）。
  2. **封闭依赖集**：仅允许 `{syn, sha2}`，绝对禁止引入 `blake3`、`num-bigint`、`carcara`、`serde`、`toml` 或任何网络/文件/随机数/进程依赖。
  3. **零搜索与零不确定性**：严禁包含 SAT/SMT 搜索、回溯、递归调用或依赖非确定性哈希迭代顺序的逻辑。
  4. **目标派生栈空间上界**：全部解析与核验均为平铺线性循环，严格满足 `<= thread_stack / 4`（16 KiB 级安全余量）。
  5. **双重差分编译（DDC）与零 panic 门禁**：`gift-verifier` 须同时使用 LLVM 与 Cranelift 后端编译，在全部 `GFC1` 语料与 42 个红队对抗向量（`redteam.rs`）上产生完全一致的 `ACCEPT/REJECT` 裁决，并通过 `bolero` 覆盖率引导零 panic 模糊测试门禁。

#### 1.3.2 `GFC1 v2` 线格式、拓扑 DAG 检查器与操作码注册表（`Gift02`）

**`GFC1 v2` 字节级布局**（固定小端序头部/节表 + 证明流内规范变长整数）：

| 区域 | 字节偏移 / 大小 | 字段与严格规范性约束 |
| :--- | :--- | :--- |
| **Header** | `0..80` (80B) | `magic = "GFC1"` (4B), `ver = 2u16`, `flags: u16` (`bit 0 = HAS_WITNESS`, 其余保留位须为 `0`), `total_len: u32`, `section_count: u32`, `ast_fn_sha256: [u8;32]`, `vc_sha256: [u8;32]`。 |
| **Section Dir** | `80..(80+16*N)` | 每项 16B（`tag: u16`, `reserved = 0u16`, `offset: u32`, `len: u32`, `count: u32`）；`tag` 严格升序，区间零间隙紧密连续覆盖至尾部摘要之前。 |
| **Sections** | 变长连续 | `0x0001 META`、`0x0002 TERMS`（拓扑排序 DAG）、`0x0003 CLAUSES`（最小规范 ULEB/SLEB128，文字严格升序）、`0x0004 STEPS`、`0x0005 WITNESS`（仅当 `flags & 1`）。 |
| **Trailer** | 末 32B | `file_sha256`（域分离标签 `"GIFT:GFC1:FILE:V1\0"`，仅 SHA-256）。任何边界解析结束时须满足 `remaining == 0`。 |

**统一 `GFC1 v2` 操作码注册表（`u8`）**：

| 操作码区间 | 分类 | 精确操作码清单与语义约束 |
| :--- | :--- | :--- |
| `0x01`..`0x09` | **Core 核心规则** | `0x01 Input`、`0x02 Rup`（归结/单位传播）、`0x03 EqChain`（自反/对称/传递/同余链）、`0x04 AdtInj`、`0x05 AdtDisj`、`0x06 Farkas`（固定宽 `I256` 线性不等式组合）、`0x07 SliceLen`、`0x08 EuclidScale`（定点欧氏缩放）、`0x09 NonNegMul`。 |
| `0x0A`..`0x0B` | **非线性与区间证书** | `0x0A PolyCone`（核内安全有界 `BigInt`）、`0x0B IntervalCert`（核内安全有界 `BigRat`）。 |
| `0x0C`..`0x0F` | **保留区间** | `RESERVED_FAIL_CLOSED`，解析即拒绝。 |
| `0x10`..`0x19` | **集合公理与撤销日志** | `0x10 OptExhaust`、`0x11 CollBounds`、`0x12 MapEmpty`、`0x13 MapRoW`（McCarthy 读写公理）、`0x14 MapDel`、`0x15 MapDelta`、`0x16 SetAx`、`0x17 VecPushPop`、`0x18 VecSet`、`0x19 SlabUndoInv`。 |
| `0x1A`..`0x1F` | **保留区间** | `RESERVED_FAIL_CLOSED`，解析即拒绝。 |
| `0xFF` | **开发态空洞** | `DevHole`：仅当 `--dev` 且显式置位 `FLAG_ALLOW_DEV_HOLES` 时允许；`--strict`/`--release` 无条件硬拒绝。 |
| `0x00`, `0x20..0xFE` | **非法操作码** | 无条件 Fail-Closed 解析错误（`E-TCB-UNKNOWN-OPCODE`）。 |

**Wall 2 确定性核验流水线（5 步闭环）**：
1. **完整性校验**：验证 `total_len <= MAX_GFC1_BYTES`、尾部 `file_sha256` 与零间隙节目录。
2. **AST 与接口绑定**：解析 `core_m0` Rust AST，重算 `ast_fn_sha256`（`GIFT:FN:V1\0`）与 `vc_sha256`（`GIFT:VC:V1\0`），确认与 `.gfc1` Header 完全一致。
3. **拓扑 DAG 解码**：单趟顺序解码 `TERMS` 与 `CLAUSES`，对每个子引用强制检查 `child_idx < cur_idx`（对应 `Gift02` 引理 `lookupFormula_lt`），从结构上排除环路与递归。
4. **单步重演验证**：按步执行 `verifyStep`，验证 `STEPS` 最终推导出目标公式（或 `bot` 反驳），并校验无违禁 `0xFF`（在 `--strict` 下）。
5. **旁路与能力审计**：核验 `AntiTautologyWitness`、`taint_gate`（确保 `PolicyVerified::__mint_sealed` 仅在 `if __vc_ok` 内调用）以及 `CoreM0CapTable` / `cap_audit.rs`。

**形式化可靠性定理（`Gift02_Wall2Gfc1Kernel.lean`）**：
- `model_consistent` 构造具体标准模型 `stdModel` 证明公理系统一致非空。
- `verifyStep_sound`、`verifySteps_sound`、**`verifyProof_sound`** 与 **`verifyProof_unsat_sound`** 证明：凡被可执行检查器 `verifyProof` 接受的 `GFC1 v2` 证明，在所有满足前提的模型 `M` 中均语义有效；当目标为 `bot` 时前提集合必不可满足。

#### 1.3.3 线性 $O(|P|)$ 终结性、零外部 `BigInt` 与防堆膨胀（DoS Hardening）

- **严格线性步数上界**：`Gift02` 定理 `verifyStepsCount_le_length`、`verifyStepsCount_eq_length_of_some` 与 **`verifyProof_linear_steps`** 证明，`verifyProof` 对长度为 $|P|$ 的证明流最多执行 $|P|$ 次单步校验，单趟平铺扫描、无回溯、必然终结。
- **零外部 BigInt 与零堆膨胀（Zero BigInt / Heap-Bloat）**：
  - 核心算术规则（`0x06 Farkas`、`0x08 EuclidScale`）全程使用栈分配固定宽度 `I256` 运算，零堆分配、零 `num-bigint` 外部依赖。
  - 仅在 `0x0A PolyCone` / `0x0B IntervalCert` 中启用核内自实现、严格受控字节上限的安全 `BigInt`/`BigRat` 切片，防止恶意证书构造指数级位宽膨胀。
  - **对抗性解析硬上限（`wire.rs`）**：`MAX_GFC1_BYTES = 16 MiB`、`MAX_GFI1_BYTES = 4 MiB`、`MAX_SECTIONS = 16`、`MAX_TERMS = 262_144`、`MAX_CLAUSES = 131_072`、`MAX_LITS_PER_CLAUSE = 4_096`、`MAX_PROOF_STEPS = 524_288`、`MAX_HINTS_PER_STEP = 1_024`、`MAX_SYM_LEN = 4_096`、`MAX_WITNESS_VARS = 1_024`；信息论预分配硬顶 `PREALLOC_CAP = 1_024`（每次分配严格限制为 `count.min(PREALLOC_CAP).min(rem / MIN_ELEM)`），杜绝畸形计数触发 OOM。

#### 1.3.4 `dev` 与 `--strict` 渐进证据格（Gradual Evidence Lattice，`Gift15`）

Gift 通过三阶渐进证据格统一敏捷开发与形式化发布，杜绝"静默跳过证明"的安全幻觉：

$$\text{Proven} \;\sqsubset\; \text{RuntimeGuarded} \;\sqsubset\; \text{TimeBombedTrust}$$

| 证据等级 | 语义与编译产物行为 | `dev` 模式 | `--strict` / `--release` |
| :--- | :--- | :--- | :--- |
| **`Proven`** | Wall 2 完整核验 `GFC1 v2` 证书（零 `0xFF`）；编译期彻底擦除运行时检查（`erased_zero_runtime_checks`），零额外开销。 | 允许 | **强制要求（Zone A 唯一合法态）** |
| **`RuntimeGuarded`** | Wall 1 未能在预算内产出证书；编译器**绝不静默伪装为 `Proven`**，而是显式降级为健全动态守卫 `guard(φ)`（运行时失败即安全中止）。 | 允许（显式标注降级诊断） | **无条件硬拒绝**（`Gift15` 定理 A4：`compileObligation .strict ≠ .RuntimeGuarded`） |
| **`TimeBombedTrust`** | 携带不可延期绝对截止时间 `expires_at`（UTC Epoch）与签发责任人的临时信任豁免（用于遗留迁移或外部黑盒契约过渡）；逾期后触发编译期硬错误 `E-VERIFY-TRUST-EXPIRED`。 | 允许（未过期且显式审计标注） | **默认硬拒绝**（Zone A 永不允许；Zone B/C 仅在根工作区显式策略签核且未过期时记录进发布审计清单） |

**形式化保证（`Gift15_FourTracksUnifiedPillar.lean`）**：
- **不可信证明器免疫（Theorem A1 / A2）**：对任意（乃至对抗性）Wall 1 求解器或组合 `P`，`strictCompile P check φ = true → Valid φ`。
- **双模式可靠性（Theorem A3）**：无论 `dev` 或 `--strict`，凡标记为 `Proven` 的义务必满足 `Valid φ`。
- **`dev` 模式透明性（Theorem A6）**：未获 Wall 2 核验的义务在 `dev` 下必标记为 `RuntimeGuarded` 而永不伪装为 `Proven`，执行阶段受动态守卫兜底。

---

## 2. Mode 3 信息流控制（IFC）与密码学边界

Gift 的 Mode 3 安全体系将机密性（Confidentiality）、微架构侧信道免疫（Constant-Time）与遥测防泄漏内建于类型系统、中间表示（IR）与代码生成全链路之中。

### 2.1 TINI 非干扰性安全格（`Gift07`、`Gift13`）

Gift 采用两点安全格（并支持与租户格做直积扩展）：$\mathcal{L} = \{\text{Low}, \text{High}\}$，偏序满足 $\text{Low} \sqsubseteq \text{Low}$、$\text{Low} \sqsubseteq \text{High}$、$\text{High} \sqsubseteq \text{High}$，最小上界算子为 $\sqcup$（`join`，满足交换律、结合律与幂等律）。

**核心类型推导规则（$\Gamma, pc \vdash c$）**：

$$\frac{\text{aexpLevel}(\Gamma, e) \sqcup pc \sqsubseteq \Gamma(x)}{\Gamma, pc \vdash x := e}\;\text{(Assign)} \qquad \frac{\Gamma, pc \sqcup \text{bexpLevel}(\Gamma, b) \vdash c_1 \quad \Gamma, pc \sqcup \text{bexpLevel}(\Gamma, b) \vdash c_2}{\Gamma, pc \vdash \text{if } b \text{ then } c_1 \text{ else } c_2}\;\text{(If)}$$

$$\frac{\Gamma, pc \sqcup \text{bexpLevel}(\Gamma, b) \vdash c}{\Gamma, pc \vdash \text{while } b \text{ do } c}\;\text{(While)} \qquad \frac{\text{bexpLevel}(\Gamma, b) \sqcup \text{aexpLevel}(\Gamma, e_1) \sqcup \text{aexpLevel}(\Gamma, e_2) \sqcup pc \sqsubseteq \Gamma(x)}{\Gamma, pc \vdash x := \text{ct\_select}(b, e_1, e_2)}\;\text{(CtSelect)}$$

- **显式流与隐式流阻断**：`(Assign)` 规则阻止将 `High` 表达式直接写入 `Low` 变量（显式流），也阻止在 $pc = \text{High}$ 分支内修改任何 `Low` 变量（隐式流）。
- **低等价性与 TINI 主定理（`Gift07_SecurityIfcTiniConstantTime.lean`）**：
  - 定义两存储状态低等价 $\sigma_1 \approx_{\Gamma} \sigma_2$（`LowEquiv Γ σ₁ σ₂`）当且仅当 $\forall x.\ \Gamma(x) = \text{Low} \implies \sigma_1(x) = \sigma_2(x)$。
  - `Gift07` 证明了表达式无干扰性（`aexp_noninterference`、`bexp_noninterference`）、高上下文禁闭引理（`confinement_lemma`：$pc = \text{High}$ 执行保持所有 `Low` 变量不变）以及核心定理 **`tini_noninterference`**：若 $\Gamma, pc \vdash c$ 且 $\sigma_1 \approx_{\Gamma} \sigma_2$，则两次终结执行后的终态仍满足 $\sigma_1' \approx_{\Gamma} \sigma_2'$。
- **跨特性联合可靠性（`Gift13_UnifiedCrossFeatureSoundness.lean`）**：针对同时包含堆分配、可变引用、代数效应行（Effect Rows）与安全标签的统一微积分，`Gift13` 证明了 `joint_preservation`、`joint_progress`、`joint_heap_safety`、`joint_pc_confinement`、`joint_pc_confinement_star`、`joint_pure_effect_isolation` 与 `joint_type_soundness`，确保效应处理器、异常或堆变异绝不会绕过 `pc` 禁闭与 IFC 安全格。

### 2.2 恒定时间 IR（Constant-Time IR）与侧信道迹等价

常规 TINI 无法阻止通过分支预测器或缓存行访存模式引发的微架构时间侧信道泄漏。标注 `@ct` 或操作 `Secret<T>` 的密码学路径必须通过更强的恒定时间类型判断 **`CtTyped Γ c`**（`Gift07`）：

1. **分支条件公开性**：`if b then c1 else c2` 与 `while b do c` 强制要求 `bexpLevel Γ b = .low`，严禁对秘密值做控制流分支。
2. **访存地址公开性**：数组索引、表查找与指针偏移表达式强制为 `.low`，严禁秘密相关查表（杜绝缓存计时攻击）。
3. **无分支条件选择原语 `ct_select`**：秘密相关的条件赋值必须使用 `ct_select(cond, a, b)`（Lean 4 `Cmd.ctSelect`），语义上固定顺序求值 `cond`、`a`、`b` 并以位掩码/条件移动选择结果，不产生分支事件。

- **分支与访存迹等价定理（`Gift07`）**：
  - 操作语义在每步求值发射可观测侧信道事件序列 `Trace = List LeakEvent`（包含分支方向 `branch(bool)` 与访存地址 `read(addr)` / `write(addr)`）。
  - 定理 `ctTyped_implies_ifcTyped` 证明 `CtTyped Γ c` 严格强于 `IfcTyped Γ .low c`；核心定理 **`constant_time_trace_equiv`** 证明：若 `CtTyped Γ c` 且 $\sigma_1 \approx_{\Gamma} \sigma_2$，则不仅终态低等价（$\sigma_1' \approx_{\Gamma} \sigma_2'$），且两次执行发射的完整分支与访存事件迹**逐事件全等**（`tr₁ = tr₂`）。
- **后端降级与二进制级 CI 门禁**：
  - P7 代码生成器将 `ct_select` 映射至 `subtle` 条件选择与平台 `cmov` 原语，防止优化器引入秘密依赖跳转。
  - 主 CI 门禁对 LLVM 与 Cranelift 产出的 release ELF 二进制运行 **`BINSEC/Rel`**（经由 `cargo-checkct`）符号验证秘密无关分支、秘密无关访存地址及未被死代码消除（DSE）抹除的 `zeroize`；夜间裸机 CI 运行 `dudect-bencher` Welch's t-test，$|t| > 4.5$ 直接判败。

### 2.3 `Secret<T>` 析构清零与 `ObsSafe` 遥测脱敏（`Gift07`、`Gift35`）

- **`Secret<T>` 封装与不可消除清零**：
  - `Secret<T>` 禁止实现 `Copy`、`Debug`、`Display`、`Serialize` 或隐式解引用，仅允许在受控密码学原语或受 Mode 3 IFC 审计的显式作用域内访问。
  - 离开作用域（含正常返回与错误展开）时强制执行不可被优化消除的易失性清零（`zeroize`）。`Gift07` 定理 `secret_zeroize_size`、`secret_zeroize_all_zero` 与 `secret_zeroize_indistinguishable` 证明：清零保持缓冲区长度且每字节均为 `0`，任意两等长 `Secret<T>` 缓冲区在析构后物理上不可区分。
- **`ObsSafe` 遥测脱敏与指标基数有界性（`Gift35_ObservabilityObsSafeCardinality.lean`）**：
  - 所有结构化日志、追踪（Span）与指标（Metric）字段必须满足 `ObsSafe` 编译期约束。携带 `SecLabel.secret` 的 `TaggedVal` 经 `emitObs` / `emitLog` 时强制抹除为 `None`。
  - 定理 `obsSafe_secret_always_redacted` 与 `obsSafe_noninterference` 证明：对所有公开等价（`PubEquiv`）状态，遥测日志输出严格全等，彻底阻断经由日志、错误堆栈或链路追踪的秘密外泄。
  - 针对高基数标签触发的监控 OOM 攻击，`Gift35` 证明了 `encodeLabel_lt_bound`、`encodeLabel_injective` 与 `bounded_metric_cardinality_sound`：多维标签元组编码单射且严格受限于静态声明的乘积上界 `cardinalityBound(dims) <= maxBudget`。

### 2.4 Zone C 硬件根信任适配器（HSM / KMS / TEE）与全局域分离密码学

- **封闭 `SecretSink` L4 适配器与 `aws-lc-rs`**：
  - 底层加密原语统一复用 FIPS 验证的 **`aws-lc-rs`**（Ed25519、AES-256-GCM-SIV、`GFENV1` 信封加密），严禁业务代码手写密码学算法。
  - 生产级密钥托管于 Zone C 封闭 `SecretSink` 适配器之后，原始私钥永不进入宿主进程明文 RAM：
    - **HSM / KMS**：`Pkcs11Sink` 与 `KmsSignSink` 在硬件安全模块或云 KMS 内部执行签名/解封（含 `GFSHRED1` 加密销毁凭证签名）。
    - **机密计算 TEE**：支持 AWS Nitro Enclaves（`vsock` + AWS KMS `kms:RecipientAttestation:ImageSha384` / `PCR0` 密钥释放策略）、Intel TDX（`TDREPORT`）与 AMD SEV-SNP（启动度量远端证明），由 `ProdConfigHandler` 校验硬件证明后才释放启动机密。
- **存储与线协议防比特翻转/篡改成帧（`GFCBOR1`）**：
  - 热路径线帧、WAL 页与 `StepScratch` 双缓冲提交附加硬件加速 4B `crc32c` 校验尾（失配触发 `E-INT-CRC-MISMATCH`）；持久化快照（`GSP2`）、录制磁带（`GFTREC01`）、`OutboxRecord` 与 `CausalHash` Merkle 链附加 32B 域分离 BLAKE3 摘要，且在 `DecodeCursor` 解析前先验摘要。
- **全局 SHA-256 vs BLAKE3 密码学域分离注册表**：
  - 所有摘要计算统一采用**前缀无关单射长度前缀成帧** $\mathcal{E}(D, f_1, \dots, f_k) = \text{u16\_le}(|D|) \parallel D \parallel \text{u32\_le}(k) \parallel \big\|_{i=1}^{k}(\text{tag}_i \parallel \text{u32\_le}(|f_i|) \parallel f_i)$，域标签严格遵循 `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`，在数学上消除前缀碰撞与 SHA-256 长度扩展歧义：

| 哈希算法 | 适用信任域 | 规范域分离标签与绑定对象 |
| :--- | :--- | :--- |
| **SHA-256 ONLY** | Wall 2 TCB & 离线 Sysroot（零 `blake3`） | `GFC1 v2`（`GIFT:GFC1:FILE:V1\0`）、`GFI1 v2`（`GIFT:GFI1:FILE:V1\0`）、`seam_freeze`（`GIFT:SEAM:V1\0`）、`ast_fn_sha256`（`GIFT:FN:V1\0`）、`vc_sha256`（`GIFT:VC:V1\0`）、`pred_ast_sha256`（`GIFT:PRED:V1\0`）、`$GIFT_HOME/sysroot`（`GIFT:SYSROOT:V1\0`）。 |
| **BLAKE3 ONLY** | 非 TCB 工具链与运行期 | `GFTSPAN2`、`GSP2`（`GIFT:GSP2:FRAME:V1\0`）、`GFTREC01`、`GFPLG1`（+ `aws-lc-rs` Ed25519）、`GFENV1`（KDF/AAD + AES-256-GCM-SIV）、`GFAUDIT1`、`GFSHRED1`、`GFCAS2`、`GFTPC001`、`gift.lock v2`、`CausalHash`、`MonoKey`、`build_hash`、DST 种子/迹。 |

---

## 3. 数据与查询安全（Data & Query Security）

### 3.1 `RelPlan` 编译期强制多租户 RLS 注入（`Gift09`）

在多租户持久化层中，依赖手写 `WHERE tenant_id = ?` 极易因联结、子查询或并集遗漏而发生严重跨租户泄漏。Gift 将关系查询建模为强类型代数计划 `RelPlan`（`Scan` / `Filter` / `MapPayload` / `Union` / `Join`），并在编译期自动实施强制行级安全（Row-Level Security, RLS）重写：

```text
  RelPlan q ──[compile-time injectRls(actor.tenant_id)]──▶ q_rls ──[optimize]──▶ q_opt
       │                                                                            │
       └────── Gift09: ∀ row ∈ eval(q_opt), row.tenant == actor.tenant_id ──────────┘
```

- **强制注入算子 `injectRls(t, q)`**：从调用方不可伪造的 `ActorScope` 提取租户 ID `t`，对 `RelPlan` 递归注入 `TenantOnlyPred` 谓词 `tenantPred(t)`（`row.tenant == t`），覆盖全部叶子扫描与复合节点。
- **查询代数优化守恒与隔离定理（`Gift09_RelPlanQueryAlgebraRls.lean`）**：
  - 优化器规则涵盖谓词融合（`filter_fusion_sound`）、谓词交换（`filter_comm_sound`）、并集下推（`filter_pushdown_union_sound`）与载荷映射下推（`filter_pushdown_mapPayload_sound`），全局满足 **`optimize_sound`**：`eval (optimize q) = eval q`。
  - **强多租户隔离定理**：
    - `rls_tenant_isolation` 与 `rls_no_cross_tenant_leakage`：任意经 `injectRls(t, q)` 重写后的计划，结果集中的每一行必满足 `row.tenant = t`，绝不泄露外租户数据。
    - `rls_optimize_tenant_isolation`：在任意等价查询优化之后，租户隔离不变式依然严格成立。
    - `rls_idempotent` 与 `rls_preserves_own_tenant_rows`：重复注入幂等且完整保留本租户合法记录。
- **向量数据库一致下推**：`PgVectorAdapter`（`sqlx` `<=>`）与 `QdrantAdapter` 强制执行同等 `ActorTenant` 过滤下推，防止 RAG 检索跨租户污染。

### 3.2 Google Zanzibar ReBAC 与 `ZedToken` 防"新敌人"漏洞（`Gift27`）

分布式多副本关系型访问控制（ReBAC）面临经典的**新敌人问题（New Enemy Problem）**：当用户 $u$ 对文档 $d$ 的权限在版本 $r_{\text{rev}}$ 被撤销后，文档在版本 $r_{\text{write}} > r_{\text{rev}}$ 写入新敏感内容；若鉴权副本在陈旧快照 $r_{\text{stale}} < r_{\text{rev}}$ 上评估 ACL，已被撤销权限的攻击者将非法读到新内容。

```text
Timeline:  r_grant ────────▶ r_rev (ACL Revoke) ────────▶ r_write (Sensitive Write)
                                                               │ emits ZedToken(minRev >= r_write)
Stale Read (No Token):   evalRev = r_stale < r_rev  ──▶ ALLOW (New Enemy Breach!)
ZedToken Check:          checkAtLeast(minRev, evalRev) requires evalRev >= minRev >= r_write > r_rev
                                                    ──▶ DENY  (Gift27 Proven)
```

- **关系图与撤销单调性（`Gift27_ZanzibarRebacAndZedToken.lean`）**：
  - 权限判定 `HasPerm(G, u, d)` 定义为 `AclGraph` 上的多跳关系可达性（支持层级继承 `example_multihop_inheritance`）。
  - 撤销算子 `revokeDirect`、`revokeSubject` 与 `revokeObject` 满足单调收缩（`revokeDirect_sub`），定理 `rebac_revoke_removes_direct` 与 `rebac_revoke_subject_denies_all` 证明撤销生效后相关主体权限立即归零。
- **`ZedToken` 因果新鲜度门控**：
  - 每次资源写入或 ACL 变更返回单调递增的不透明因果令牌 `ZedToken`（承载最小快照版本 `minRev`）。
  - 鉴权请求强制调用 `checkAtLeast(store, minRev, evalRev, subj, obj)`，要求评估快照版本满足 `evalRev >= minRev`（`checkAtLeast_freshness`）且满足单调令牌传递（`checkAtLeast_monotone_token`）。
- **防新敌人形式化定理**：
  - `stale_read_allows_new_enemy_witness` 构造具体反例证明：缺乏 `ZedToken` 的陈旧读必然存在新敌人攻击路径。
  - **`zedtoken_prevents_new_enemy`**、**`new_enemy_scenario_always_denies`** 与 **`zedtoken_chain_prevents_new_enemy`** 严格证明：只要写操作与撤销操作沿 `ZedToken` 因果链传递，任意满足 `evalRev >= minRev` 的评估副本在 `NewEnemyScenario` 下必然拒绝已撤销主体的访问。

### 3.3 `Untrusted<T>` $\to$ `Verified<T>` 移动消费校验与污点边界

所有来自网络、文件、数据库、RAG 或 FFI 的外部数据入境时，P2 污点分析强制将其类型锁定为不可隐式解包的 `Untrusted<T>`，并执行**粘性污点传播（Sticky Taint）**：

1. **两阶段移动消费（Move-Consuming）验证流**：
   - **阶段一（语法清洗与规范化）**：`Untrusted<T>` 通过仿射移动语义（Move，销毁原句柄，彻底杜绝校验后复用未清洗原值的 TOCTOU 漏洞）进入清洗器，产出 `SyntaxValidated<T>`。文本输入强制执行 Unicode 16.0.0 NFC/NFKC 规范化与 UTS #39 混淆字符/Bidi 控制符剥离；正则校验强制使用线性时间零 ReDoS 引擎（`std.regex` / Zone A `StaticDfa`）。
   - **阶段二（声明式策略门控）**：`SyntaxValidated<T>` 经 Zone A `verify()` 谓词（受 `AntiTautologyWitness` 保护）校验通过后，由 `gift-core-axioms` 中封闭的 `pub(crate)` 构造子（受 Wall 2 `taint_gate` 审计）铸造为 **`Verified<T>`**（或 `PolicyVerified<T>`）。外部模块无法自行构造。
2. **危险汇聚点类型隔离（`Safe<Sink>`）**：
   - 允许在 `PolicyVerified<Rec>` 内保留字段级 `Untrusted<Text>` 以便存储，但任何危险输出汇聚点均要求对应的汇聚安全新类型（`Safe<SqlParam>`、`Safe<HttpUrl>`、`Safe<HtmlEscaped>`），在编译期彻底消除 SQLi、SSRF、XSS 与命令注入。

---

## 4. 供应链、FFI 与 AI 安全（Supply-Chain, FFI & AI Security）

### 4.1 零 RCE 传递效应预算能力沙箱（`Gift19`）

传统包生态允许依赖在编译/安装期执行任意脚本（`build.rs`、`postinstall`、`proc-macro`），构成高危供应链 RCE 面。Gift 从包格式、编译器与 Wall 2 三层彻底消灭构建期 RCE 与传递权限偷渡：

- **零 RCE 构建模型（`gift-pkg/src/archive_guard.rs`）**：
  - 彻底封禁 `build.rs`、`proc-macro`、安装/预构建钩子（`E-SEC-PKG-EXEC-HOOK`）、非 `.gift` 负载（`.rs`/`.c`/`.sh`/`.so`/`.wasm` 触发 `E-SEC-PKG-NON-GIFT-FILE`）与符号链接（`E-PKG-SYMLINK`）。
  - 所有 `@derive` 与 `@profile` 展开均为可信 `gift` 二进制 P0/P1 内的封闭确定性变换；常规包直接经 `P0–P7` + Wall 2 对离线内容寻址 sysroot（`CARGO_NET_OFFLINE=true`）编译。
  - `Gift19` 定义构建期隔离谓词 `BuildTimeIsolated` 并证明 **`build_time_zero_rce`**：合规依赖图中任何第三方包的构建单元均无法触达网络、磁盘写或子进程执行。
- **单调传递衰减效应预算（Transitive Effect-Budget Sandbox）**：
  - `gift.toml` 为每个依赖显式声明能力上限：`zone = "A" | "B" | "C"`（默认 `"B"`）、`allow_effects = [...]`（默认 `[]` 即纯包）、`allow_zone_a = false`、`allow_ffi = false`。
  - **单调衰减公理**：对依赖图任意有向边 $U \to V$，有效能力预算满足交集单调收缩：
    $$B_{\text{eff}}(U \to V) \;\subseteq\; B_{\text{parent}}(U) \;\cap\; B_{\text{declared}}(U \to V)$$
  - **P2/P3 双层静态校验与菱形依赖隔离**：
    1. 边级可达效应闭包：$E_{\text{reach}}(U \to V) \subseteq B_{\text{eff}}(U \to V)$。
    2. 全包效应天花板：$E_{\text{actual}}(V) \cup E_{\text{trans}}(V) \subseteq B_{\text{root\_ceiling}}(V)$（防止死代码或隐蔽回调偷渡能力）。违规触发 `E-SEC-DEP-EFFECT-ESCALATION` 或 `E-SEC-ZONE-A-EFFECT-VIOLATION`。
    3. 菱形依赖取交集约束由 `Gift19` 定理 **`diamond_dependency_intersection_confinement`** 保证，且布尔检查器满足 `checkGraphWellBudgeted_sound` 与 `checkGraphWellBudgeted_complete`。
    4. 主版本分裂隔离：严格 SemVer 2.0 + MVS（配合 PubGrub 冲突诊断 `E-PKG-CONFLICT`），默认单包单版本；根工作区显式 `allow_major_split` 时以完整 `PkgId = (PkgName, Major)` 隔离命名空间与孤儿规则（`E-COH-OVERLAP`）。
  - **Wall 2 独立终审**：`gift-verifier` 依据 `CoreM0CapTable` 审计 `core_m0::pkg_<name>::*`（`#![no_std]`、`-F unsafe_code`，封禁 `std::net`/`fs`/`env`/`process`/`ffi`/`extern`），并通过 `cap_audit.rs` 审计 `data_m1`/`dist_m2`（`E-TCB-CAP-BREACH`）。

### 4.2 Zone C FFI 恐慌防火墙与三阶 `UnsafeCap`（`Gift20`）

- **Zone A/B 零污染与根级白名单**：`Gift20` 定理 **`zone_ab_zero_ffi_contamination`** 强制 Zone A 与 Zone B 绝对禁止直接调用 FFI；原生 L4/FFI 绑定仅允许在根工作区通过 `[workspace.policy] allow_ffi = true` 与 `trusted_native.lock` 显式引入，严禁传递依赖夹带（`E-SEC-TRANSITIVE-FFI`）。
- **三阶 `UnsafeCap` 能力隔离模型**：
  1. `Sandboxed`：无原生内存指针暴露，仅限受控纯数据交换。
  2. `IsolatedPool`：独立工作进程池 + 共享内存 `shm`（`<0.1%` 跨进程开销），外部库崩溃仅销毁工作进程而不污染主进程内存。
  3. `InProcess`：进程内调用，必须持有 `PinLease`（阻止移动/释放）并在 `trusted_native.lock` 中显式登记。
- **跨边界所有权状态机（`Gift20_ZoneCFfiPanicFirewall.lean`）**：

| 当前状态 (`Owner`) | 合法动作 (`FfiAction`) | 转移后状态 | 形式化安全不变式 |
| :--- | :--- | :--- | :--- |
| `GiftOwned` | `handoffToHost` | `HostOwned` | 移交后 Gift 侧句柄失效（`handoff_reclaim_roundtrip`） |
| `GiftOwned` | `freeByGift` | `Freed` | 仅可释放一次 |
| `HostOwned` | `reclaimFromHost` | `GiftOwned` | 正常返回时收回并附加污点标签 |
| `HostOwned` | `freeByHost` | `Freed` | 宿主释放后进入吸收态 |
| `Freed` | 任意动作 | `None`（拒绝） | `freed_is_absorbing`、`no_use_after_free`、`ffi_zero_double_free`、`ffi_trace_zero_double_free` |

- **恐慌防火墙（`guardedFfiCall`）**：所有 Zone C 外部调用封装于 `gift_host_firewall`（`catch_unwind` + `QuarantineGuard`）。定理 **`guardedFfiCall_panic_quarantines`** 证明外部库 panic 时异常被拦截在 ABI 边界之内且资源槽位立即隔离（`Quarantined`）；正常返回时（`guardedFfiCall_ok_reclaims_and_taints`）收回所有权并强制将结果标记为 `Untrusted<T>`。

### 4.3 SLSA L4 供应链溯源与 BLAKE3 Merkle 密码学绑定（`Gift44`）

- **四制品锁定（4-Artifact Pinning）**：
  1. `gift.lock`（`version = 2`）：对每个依赖锁定 3 项域分离 BLAKE3 摘要——`source_tree_blake3`（`"gift.pkg.tree.v1\0"` 排序 POSIX Merkle 树）、`gfi1_iface_blake3`（`"gift.pkg.gfi1.v1\0"`）与 `effect_budget_blake3`（`"gift.pkg.budget.v1\0"`），外加 `sysroot_blake3`。任何漂移触发 Fail-Closed（`E-LOCK-DRIFT` / `E-LOCK-BUDGET-DRIFT`）；能力升级必须显式执行 `gift lock --audit-caps`。
  2. `Cargo.lock`（`--locked`）+ `cargo-deny`（漏洞/许可证/未知注册表封禁）+ `cargo-vet`（`core_m0`/Wall 2/`gift-runtime` 强制 `safe-to-deploy` 人工审计）。
  3. `std.gift_iface`（`GFI1 v2` SHA-256 锁定）。
  4. 离线 `sysroot` 归档（`rust-toolchain.toml` + SHA-256 锁定）。
- **SLSA L4 跨操作系统可复现构建**：
  - 临时隔离 CI 构建器生成 `in-toto` Statement v1 与 SLSA Build Provenance，经 Sigstore/Cosign（OIDC $\to$ Fulcio $\to$ Rekor）无密钥签名。
  - `gift build --verify-repro` 在两套独立操作系统构建镜像（如 Debian 与 Alpine/Nix）下以 `x86_64-unknown-linux-musl`、`SOURCE_DATE_EPOCH=0`、`--remap-path-prefix`、`codegen-units=1` 与 `BTreeMap` 确定性发射进行构建，要求 `{app_binary, gift_spans.bin, *.gfc1, *.gfi1}` 产出**逐比特一致的 BLAKE3 摘要**，方可签发双方背书的 SLSA L4 可复现证明。
- **Merkle 与内容寻址绑定定理（`Gift44_MerkleTreeBlake3AndSlsaBinding.lean`）**：
  - 定理 `merkle_proof_complete`、`merkle_proof_sound`、`merkle_proof_verify_sound`、`merkle_tamper_rejected` 与 `merkle_update_changes_root` 证明在抗碰撞哈希模型（`symbolicHash_collisionResistant`）下，任意源码或产物叶节点篡改均必改变根摘要并被拒绝。
  - 定理 **`slsa_provenance_binding`**、**`slsa_artifact_inclusion_sound`** 与 **`gfcas2_cas_binding`** 证明 `SlsaProvenance.digest` 与 `Gfcas2Store` 唯一密码学绑定构建输入、构建参数与目标产物。

### 4.4 AI `Untrusted<AgentProposal>` 零绕过策略与强制 HITL 门控（`Gift21`）

面向 LLM 智能体与工具调用，Gift 将全部 AI 输出视为**对抗性不可信输入**，实施严格的 **Zone C $\to$ Zone A $\to$ Zone B 气闸隔离（Airlock）**：

- **强制污点边界与零直接 `E2` 能力**：
  - 所有 LLM 结构化输出（`Untrusted<AgentProposal<Tool>>`）、RAG 检索片段（`Untrusted<ContextChunk>`）及 MCP 工具目录/返回（`Untrusted<McpToolCatalog>`、`Untrusted<McpResult>`）入境即锁定 `Untrusted<T>`。即使间接提示词注入劫持模型，粘性污点确保提案不可隐式降级。
  - `effect Llm`、`effect VectorStore` 与只读 `McpClient` 永不持有任何副作用 `E2` 能力（`Db.Tx`、`Payment`、`Http`、`Email`）。所有副作用执行器 `executeAction` 在类型层面**仅接受 `VerifiedAction` / `PolicyVerified<AuthorizedToolCall>`**（私有构造子仅可由 Zone A `PolicyGate` 签发）。
- **四层 Zone A 策略门控（`PolicyGate`）**：
  1. **语法与汇聚清洗**：严格 JSON Schema Draft 2020-12（`additionalProperties: false`）解码为强类型 ADT，通过 `SyntaxValidated` 与 `Safe<HttpUrl>`/`Safe<SqlParam>` 清洗。
  2. **SMT 证明的预算与守恒律**：在 `ScaledI64` 上强制满足 `@conservation`（`spent + reserved + remaining == cap`、`0 <= amount`、`spent <= cap`，由 P6 + `FlexCert` 证明）。
  3. **主体绑定 RBAC**：从调用方安全上下文（而非 LLM 输出）提取 `ActorScope`，强制 `proposal.tenantId == actor.tenantId`，彻底阻断混淆代理人（Confused Deputy）越权。
  4. **风险分级强制人工审批（HITL）**：超过阈值的提案返回 `GateDecision::RequireApproval { approval_id, proposal_digest, expires_at }`，将 Zone B 的 `PersistedCps<S>` 协程以零常驻内存挂起至持久化存储，直至收到密码学签名且匹配 `proposal_digest` 与单调 `FencingToken` 的 `ApprovalEvent` 后方可恢复，并经 `IdempotentE2` 发件箱（幂等键 `blake3(session_id || step_seq || proposal_digest)`）与 Saga `CompensateFrame` 原子执行。
- **形式化安全定理（`Gift21_AiAgentUntrustedPolicyGate.lean`）**：
  - **`ai_zero_bypass_policy`** 与 **`ai_zero_bypass_under_prompt_injection`**：无论提示词如何构造、LLM 预言机如何恶意输出，任何未通过 `PolicyGate` 的提案均无法驱动状态机执行。
  - **`ai_hitl_mandatory_above_threshold`**、`ai_hitl_rejects_missing_token`、`ai_hitl_rejects_unapproved_token` 与 `ai_hitl_rejects_token_replay`：超阈值操作强制要求合法且未重放的人工审批令牌。
  - `ai_tenant_isolation_rejects_foreign_tenant`、`ai_rejects_negative_amount`、`ai_rejects_over_budget`、`ai_ledger_bounds_preserved`、`ai_ledger_conservation` 与 **`ai_pipeline_end_to_end_safe`**：端到端严格保持租户隔离、非负金额与账本守恒。
- **确定性提示词注入模糊测试（`SimLlm` + `GFTREC01`）**：在 `gift test --dst` 下，`SimLlm` 支持 `GFTREC01` 磁带回放与对抗 `FuzzLlm`（结合 `ChaCha8Rng`、`InjectionCorpus` 与 8 算子故障代数），以零 API 成本对 RAG 投毒、MCP 地毯拉扯、预算耗尽与重复审批执行确定性压测，且对 `core_m0` 与 Wall 2 贡献 **0 LOC TCB 膨胀**。

---

## 5. 规范性安全不变式、诊断错误码与 Lean 4 证明追溯总表

### 5.1 Fail-Closed 安全与验证诊断错误码表

| 错误码 | 触发阶段 | 规范性触发条件与处置契约 |
| :--- | :--- | :--- |
| `E-TCB-UNKNOWN-OPCODE` | P8 (`gift-verifier`) | `GFC1 v2` 含未知或保留操作码（`0x00`, `0x0C..0x0F`, `0x1A..0xFE`），立即拒绝。 |
| `E-TCB-CAP-BREACH` | P8 (`gift-verifier`) | `core_m0`/`data_m1`/`dist_m2` 违反 `CoreM0CapTable` 或调用封禁系统模块。 |
| `E-VERIFY-OPEN-DECIDE` | P6 / P7 / P8 | `--strict`/`--release` 构建中存在未闭合 `decide` 空洞或 `0xFF` `DevHole`。 |
| `E-VERIFY-TRUST-EXPIRED` | P6 / P8 | `TimeBombedTrust` 豁免项已超过其 UTC `expires_at` 绝对截止时间。 |
| `E-DESIGN-CYCLE` | P5 (`gift-causal`) | Zone A 或已验证 Zone B 的 `DesignCallGraph` 存在循环调用。 |
| `E-DECIDE-UNSAT` | P6 (`gift-verify`) | `decide` 空洞在 `exists h_id` 检验下无可行解（附带 MARCO MUS）。 |
| `E-SEC-PKG-EXEC-HOOK` | `gift-pkg` | 第三方包包含 `build.rs`、`proc-macro` 或构建/安装执行钩子。 |
| `E-SEC-PKG-NON-GIFT-FILE` | `gift-pkg` | 第三方包归档内含 `.rs`/`.c`/`.sh`/`.so`/`.wasm` 等非 `.gift` 负载。 |
| `E-SEC-DEP-EFFECT-ESCALATION` | P2 / P3 | 依赖可达效应闭包超出 `B_eff(U -> V)` 或全包天花板 `B_root_ceiling(V)`。 |
| `E-SEC-ZONE-A-EFFECT-VIOLATION` | P3 | Zone A 代码直接引用宿主副作用能力或未授权外部效应。 |
| `E-SEC-TRANSITIVE-FFI` | `gift-pkg` / P3 | 非根工作区传递依赖企图拉入原生 FFI 绑定。 |
| `E-LOCK-DRIFT` / `E-LOCK-BUDGET-DRIFT` | `gift-pkg` | `gift.lock v2` 三重 BLAKE3 摘要或能力预算与源码/清单不一致。 |
| `E-DIFF-MISMATCH` | CI (`--diff-backends`) | LLVM / Cranelift / `gift-vm` 三路差分编译状态哈希不一致。 |
| `E-INT-CRC-MISMATCH` | 运行期 (`GFCBOR1`) | 热路径线帧、WAL 或双缓冲 `crc32c` 完整性校验失败，立即熔断。 |

### 5.2 Lean 4 机器证明追溯总表

| 安全域 | 核心规范标识 / 机制 | 关键错误码 / 门禁 | Lean 4 机器证明模块与核心定理 |
| :--- | :--- | :--- | :--- |
| Wall 2 证明核 | `GFC1 v2` 拓扑 DAG、`O(\|P\|)` 线性校验 | `E-TCB-UNKNOWN-OPCODE` | `Gift02`: `verifyProof_sound`, `verifyProof_unsat_sound`, `verifyProof_linear_steps` |
| 渐进证据格 | `Proven` / `RuntimeGuarded` / `TimeBombedTrust` | `E-VERIFY-OPEN-DECIDE`, `E-VERIFY-TRUST-EXPIRED` | `Gift15`: Theorem A1–A6 (`strictCompile`), `erased_zero_runtime_checks` |
| 非线性证书 | `PolyCone` (`0x0A`) / `IntervalCert` (`0x0B`) | Wall 2 核内有界算术 | `Gift22`: `ivEval_sound`, `intervalCert_eq_unsat`, `polyConeCert_nonneg` |
| 最小反例归因 | MARCO MUS / MSS 见证 | `MAX_MUS=3` (`50ms`/`200ms`) | `Gift31`: `marco_block_up_sound`, `counterexample_witness_sound`, `mus_explains_consequence` |
| Mode 3 IFC & CT | TINI 格、`ct_select`、`Secret<T>` 清零 | `BINSEC/Rel`, `dudect` (`\|t\|<=4.5`) | `Gift07`: `tini_noninterference`, `constant_time_trace_equiv`, `secret_zeroize_all_zero`; `Gift13`: `joint_pc_confinement_star` |
| 遥测防泄漏 | `ObsSafe` 自动脱敏、指标基数上界 | `ObsSafe` 编译期约束 | `Gift35`: `obsSafe_noninterference`, `obsSafe_secret_always_redacted`, `bounded_metric_cardinality_sound` |
| 多租户查询安全 | `RelPlan` 编译期强制 `injectRls` | 静态查询代数重写 | `Gift09`: `optimize_sound`, `rls_tenant_isolation`, `rls_optimize_tenant_isolation` |
| 细粒度 ReBAC | Zanzibar 图 + `ZedToken` 因果新鲜度 | `evalRev >= minRev` | `Gift27`: `rebac_revoke_subject_denies_all`, `zedtoken_prevents_new_enemy`, `zedtoken_chain_prevents_new_enemy` |
| 供应链能力沙箱 | 零 RCE 构建、单调衰减效应预算 | `E-SEC-PKG-EXEC-HOOK`, `E-TCB-CAP-BREACH` | `Gift19`: `build_time_zero_rce`, `diamond_dependency_intersection_confinement`, `checkGraphWellBudgeted_sound` |
| Zone C FFI 隔离 | 三阶 `UnsafeCap`、`guardedFfiCall` 防火墙 | `E-SEC-TRANSITIVE-FFI` | `Gift20`: `ffi_zero_double_free`, `no_use_after_free`, `guardedFfiCall_panic_quarantines`, `zone_ab_zero_ffi_contamination` |
| SLSA L4 溯源 | `gift.lock v2` 三重 BLAKE3、`--verify-repro` | `E-LOCK-DRIFT`, `E-LOCK-BUDGET-DRIFT` | `Gift44`: `merkle_tamper_rejected`, `slsa_provenance_binding`, `gfcas2_cas_binding` |
| AI 代理安全 | `Untrusted<AgentProposal>` + 四层 `PolicyGate` + HITL | 封闭 `VerifiedAction` 构造子 | `Gift21`: `ai_zero_bypass_under_prompt_injection`, `ai_hitl_mandatory_above_threshold`, `ai_cegis_zero_circular_trust` |

---

## 6. 残余信任边界与诚实工程声明（Residual TCB & Honest Boundary Statement）

为杜绝形式化安全文档中的过度承诺，Gift 标准明确界定经双墙架构、Mode 3 IFC 与 SLSA L4 防御纵深收敛后的**不可消除残余信任计算基（Residual TCB）**与数学/物理边界：

1. **不可判定性边界（Halting / Rice / 通用 `QF_NIA`）**：
   - Wall 1 组合求解器对一般停机问题、高次多变量非线性算术及任意递归不变式不保证完备性（Incomplete-on-Hard）。
   - **工程收敛**：通过 `dev` 态显式 `RuntimeGuarded` 降级、`--strict` 硬门控、`IntervalCert`/`PolyCone` 证书子集以及人工辅助引理/AI CEGIS 闭环，确保"宁可拒绝或显式守卫，绝不静默伪造 `Proven`"。
2. **规格到意图鸿沟（Spec-to-Intent Gap）**：
   - Wall 2 仅证明实现严格满足形式化规格（`ast_fn_sha256` 与 `vc_sha256` 一致），无法判断人类编写的业务规格本身是否符合真实商业意图。
   - **工程收敛**：通过 `AntiTautologyWitness`（`SAT(spec) && SAT(!spec)`）拦截退化谓词，结合 MARCO MUS 最小冲突归因与 `@dst` / `SimLlm` 确定性场景回放暴露规格盲区。
3. **硬件微架构、操作系统与编译器前端残余 TCB**：
   - 即使 `core_m0` 经过三路差分编译（LLVM / Cranelift / `gift-vm`）且 `gift-verifier` 经过双后端 DDC 与 `BINSEC/Rel` 二进制审计，以下底层组件仍属于残余 TCB：
     - CPU 硅片、微码与 TEE 厂商远端证明根证书（AWS Nitro / Intel TDX / AMD SEV-SNP）；
     - 非 HSM 宿主机上的物理电磁/功耗侧信道；
     - Zone B / Zone C 超出 `core_m0` 边界的共享 `rustc` 前端与宿主操作系统内核。
4. **外部预言机漂移与分布式共识物理界（CAP / FLP / Two Generals）**：
   - Zone C 外部 API、LLM 响应与上游数据源均视为不可信预言机，强制经由 `Untrusted<T>` $\to$ `Verified<T>` 移动消费校验与 Zone A `PolicyGate` 隔离；跨系统外部副作用则依托 `IdempotentE2` 发件箱与 Saga 补偿契约收敛，不在规范中虚构超越物理极限的"零假设绝对安全"。
