# 06 · 形式化验证引擎与四层可插拔 Wall 2 TCB 规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-06` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | Wall 1 非信任求解器、Wall 2 四层可插拔微核 TCB、零循环信任链与 Tier 2 `profile-crypto-ct`（`Wall 2C v2`） |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 核心安全不变量与双墙物理隔离

1. **双墙物理隔离**：证明搜索侧（Wall 1 / 编译器前端、中端、后端）属于 **0 TCB** 非可信生产层；独立验真侧（Wall 2）与其在进程空间、Crate 依赖图与代码库边界上物理隔离，零共享解析器、AST、IR、算术库或哈希库。
2. **失败关闭（Fail-Closed）**：任何证书解析错误、预算耗尽、微核缺失、摘要失配或未知操作码，Wall 2 `MUST` 立即拒绝裁决。
3. **证据格单调性**：严格全序 $\text{Proven} > \text{Dst} > \text{Trust}$；复合裁决结果 `MUST` 取必选子项下确界，严禁任何形式的证据洗白。
4. **可观测性对称**：Wall 1 的理论归约、预算截断与 MUS 诊断，以及 Wall 2 每项微核签章结果，均 `MUST` 经 `GFTSPAN1` 与 SARIF 2.1.0 透明投影。

## 2. Wall 1 非信任求解器引擎（全链路确定性预算）

### 2.1 严禁墙钟超时铁律

Wall 1 全链路（Tier 1 进程内求解器、Tier 2/3 常驻子进程求解器与 MUS 诊断器）`MUST NOT` 使用系统墙钟时间作为终止或回退判据：
- Tier 1 进程内求解器仅以确定性 `Op-Count`（单元传播、冲突学习、松弛边、单纯形主元步数）作为硬上限（`< 5 ms` 为参考硬件延迟目标）；
- Tier 2/3 常驻外部求解器（Z3 / cvc5）显式锁定 `rlimit` 与 `random_seed = 0`；
- 仅当外部子进程死锁无响应时，宿主管家进程 `MAY` 发送 `SIGKILL` 并将结果标记为基础设施异常 `InfraAbort`（严禁静默降级或缓存）。

### 2.2 Tier 1 进程内求解器与 Tier 2/3 常驻子进程池

| 层级 | 组成引擎 | 确定性硬界与证书桥接 |
| :--- | :--- | :--- |
| **Tier 1（进程内 `<5ms`）** | 预归约器 + `QF_IDL` + 打包 Octagon（**$W_{\max} = 16$**）+ EUF + 2-Rule ADT + AARA $d \le 2$ LP | 遇 `QF_NIA`、量词或超限分量立即 `Escalate`；反例 `Sat` `MUST` 在原始未化简 VC 上完成具体求值核验；成功直接输出 `GFC3-v1 Raw` |
| **Tier 2（常驻子进程池）** | `z3 -in -smt2` / `cvc5 --incremental --lang smt2` + **`carcara`** 证明细化器 | 零 C++ FFI 链接；`cvc5` 导出 Alethe 证明经 `carcara` 细化后降级为 `GFC3-v1 Raw`；严格模式 `MUST NOT` 接受无证书的裸 `unsat` |
| **Tier 3（异步 CLI/CI）** | Z3 Spacer CHC 归纳不变式与活性属性合成 | 合成后的不变式 `MUST` 回填为显式验证条件并导出 `GFC3-v1 Raw` 方可进入 Wall 2 |
| **MUS 诊断器** | `QuickXplain`（单 MUS）+ `MARCO`（多 MUS/MCS） | 硬上限 **`max_mus = 3`**，受独立确定性 `Op-Count`/`rlimit` 预算约束 |

## 3. 四层可插拔微核 Wall 2 TCB 拓扑

Gift Core v1.0 彻底废除单体式验真核架构与 `{syn, sha2}` 旧口径，采用严格分层的 **四层可插拔微核 TCB 拓扑**：

| 层级 | 组件 | SLOC 硬红线 | 安全与依赖属性 | 核心职责 |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0** | `gift-tcb-core` | `~1,480 SLOC`（硬上限 `<= 2,000`；`bin/gift-verifier` CLI 外壳 `<= 400 SLOC`） | `#![no_std]`、`#![forbid(unsafe_code)]`、字面 **0 外部依赖**、内联 FIPS 180-4 SHA-256 | 3 核心验真原语 + `GFC3-v1 Raw` 解码 + `AntiTautologyWitness` |
| **Tier 1** | 12 个独立领域微核 | 单微核最小化受控 | 彼此零横向依赖、`#![forbid(unsafe_code)]`、字面 **0 外部第三方依赖** | 领域结构审计；算术与守恒全部归约至 `GFC3-v1 Raw` 交由 Tier 0 验真 |
| **Tier 2** | `gift-verdict-mux` | `<= 220 SLOC` | `#![no_std]`、`#![forbid(unsafe_code)]`、字面 **0 外部依赖** | 无状态位图签章聚合器，输出 `ProfileVerdict`，严禁证据洗白 |
| **Tier 3** | 编译器 / Wall 1 / 工具链 | 0 TCB | 允许常规白名单依赖 | 编译、求解、`carcara` 细化、LSP、诊断 |

### 3.1 Tier 0：`gift-tcb-core` 永久封闭原语与 `GFC3-v1 Raw` 契约

1. **红线与密码学**：`gift-tcb-core/Cargo.toml` 依赖区必须字面为空（0 外部 crate）；内联纯 Rust FIPS 180-4 SHA-256（约 90 SLOC）；源码规模 `~1,480 SLOC <= 2,000 SLOC`。
2. **3 核心数学原语**：
   - **原语 1：Hinted-RUP LRAT**（`0b000 RUP_ADD` + `0b101 DEL`）——按显式提示序列线性 $O(\sum |\text{hints}|)$ 执行反向单元传播，零回溯搜索；
   - **原语 2：显式 `EqChain` + 2-Rule ADT**（`0b001 EQ_CHAIN` + `0b010 ADT_RULE`）——逐跳比对拓扑排序 Term DAG 节点 ID，零隐式并查集，仅支持 `ADT_DISJOINT` 与 `ADT_INJECT`；
   - **原语 3：`I256` Farkas + `0b111 RES_CONS`**（`0b011 FARKAS_I256` + `0b111 RES_CONS`）——定宽 256 位全检查有符号整数 `[u64; 4]` 核验 Farkas 线性组合及 3 比特资源守恒掩码（Bit 0 非负下界、Bit 1 转移线性守恒、Bit 2 预算闭合；Core 对应 `A09-Core d<=2`，对数势能 `A09-Ext-Log` 经 `S3 EXT_CALL` 调度）。
3. **`GFC3-v1 Raw` 统一线格式（与 `07` §3.1 及 `machine/wire_protocols_v1.json` 逐字节对齐）**：
   - **48 字节固定小端头**（`magic = "GFC3RAW\0"`、`version = 1`、`flags[0] = REQ_ANTI_TAUT`、`flags[1..15] = 0`、`payload_len`、`target_sha256 = SHA256("GFC3-v1\0" || artifact_sha256 || vc_sha256)`）后严格按 3 段无间隙编码：**段 1** `term_count: PrefixVarint-4` + 拓扑序 Term DAG（`child_id < node_id`，上限 `262_144`）；**段 2** `input_clause_count: PrefixVarint-4` + 显式长度初始子句表 `[clause_flags:u8][lit_count:PV4][lit:PV4; lit_count]`（上限 `131_072`，与 `07` §3.1 及 `wire_protocols_v1.json` 一致，废除 `0` 终结防 `lit==0` 碰撞）；**段 3** 8 操作码（`0b000..0b111`）线性证明步流（上限 `524_288`，末尾 `remaining == 0`）；
   - **段 1+2 密码学绑定与 `u64` 配额防溢出**：`payload_len` 硬上限 `64 MiB`，总步数配额按 `u64` 精确计算 `16u64 * (48u64 + payload_len as u64)`；执行段 3 前 `MUST` 校验重算的 `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)` 与头部 `target_sha256` 双重匹配，且若 `flags & REQ_ANTI_TAUT != 0` 则段 3 结束前必见合法 `0b100 ANTI_TAUT`（缺席报 `E-GFC3-MISSING-ANTI-TAUT`）；每次 `FARKAS_I256` 项乘加、每次 `EQ_CHAIN` 跳转与 `S3 ExtCheckerFn(&mut fuel, ...)` 内部步均扣费；
   - **零共享防漂移**：`gift-tcb-core` 与 `gift-ir` 保持零共享独立实现，CI 通过 `machine/upq_spine_v1.json` 与共享黄金二进制向量（`tests/redteam/gfc3_vectors/`）双向校验字节级一致。
4. **`AntiTautologyWitness`（`0b100 ANTI_TAUT`）**：凡含显式前置约束的验证义务 `MUST` 附带具体赋值见证，在扁平 Term DAG 上确定性求值确认前件可满足，杜绝空真证明。

### 3.2 Tier 1：12 个独立零依赖领域微核集群

- **核心管线 6 微核**：
  1. `gift-mk-src-za`（Gate 0，物理独立解析原始 Zone A UTF-8 源码字节流）；
  2. `gift-mk-memir`（Gate 2，审计线性 $\Box_1$ 消费闭环、Perceus 无别名与 Zone A 零 `CowFallback`）；
  3. `gift-mk-mach-rv64`（Gate 3，RV64IMAC 机器码白名单与栈帧完整性）；
  4. `gift-mk-mach-a64`（Gate 3，AArch64 机器码白名单与 ABI 契约）；
  5. `gift-mk-mach-x86`（Gate 3，x86-64 无歧义解码与指令白名单）；
  6. `gift-mk-mach-wasm`（Gate 3，Wasm 2.0 确定性子集与线性内存界）。
- **Tier 2 Profile 专属 6 微核（按需激活）**：
  7. `gift-mk-epoch-lens`（纪元迁移与 Lens 双向守恒）；
  8. `gift-mk-gpu-spirv`（SPIR-V 结构化控制流与屏障一致性）；
  9. `gift-mk-mmio-svd`（按 `gift.lock` 锚定的 SVD 摘要审计 MMIO 基址/位宽/权限）；
  10. `gift-mk-rtic-srp`（SRP 优先级天花板与单栈无死锁闭环）；
  11. `gift-mk-mpk-x86`（扫描可执行段杜绝未授权 `WRPKRU`/`XRSTOR` 字节序列）；
  12. `gift-mk-crypto-ct`（承载 `Wall 2C v2` `G-CT-1..4` 密码学恒定时间机器码审计）。

### 3.3 Tier 2：`gift-verdict-mux` 无状态裁决聚合器

`<= 220 SLOC`、`#![no_std]`、`#![forbid(unsafe_code)]`、0 外部依赖。严格分离两个互不碰撞的 16-bit 位图命名空间（详见 `machine/upq_spine_v1.json`）：**`mk_mask: u16`**（Bit 0 = `gift-tcb-core`，Bits 1..12 = 12 个 Tier 1 领域微核，Bits 13..15 = `0`）与 **`invoked_ext_mask: u16`**（Bits 0..3 = `S3` 扩展域，Bits 4..15 = `0`，强校验为当前 Profile 允许子集，违者报 `E-MUX-EXT-MASK`）。按证据格下确界输出不可伪造 `ProfileVerdict`。

## 4. 零循环信任链证明与六类隐蔽循环破环铁律

Wall 2 信任依赖图 $G_{\text{TCB}}$ 严格满足分层偏序 $E_{\text{TCB}} \subseteq (V_2 \times V_1) \cup (V_2 \times V_0) \cup (V_1 \times V_0)$，**零环路且最大路径深度严格等于 2**；Tier 3 不存在任何来自 $V_{\text{TCB}}$ 的信任入边。

| 编号 | 隐蔽循环风险 | 强制破环铁律 |
| :--- | :--- | :--- |
| **AC-1** | 硬件 SVD 描述漂移循环 | SVD 文件内容 SHA-256 `MUST` 静态锚定于 `gift.lock`，拒绝运行期合成输入 |
| **AC-2** | 前端解析共谋循环 | `gift-mk-src-za`（Gate 0）物理独立读取磁盘原始 UTF-8 字节，零共享 Wall 1 前端 |
| **AC-3** | 自举 Trusting Trust 循环 | Wall 2 发布二进制 `MUST` 通过 3 路异构自举 DDC（并纳入 `09` 号规范 6 路跨架构 DDC CI） |
| **AC-4** | 求解器与证明核共享代数库 | Wall 1 与 Wall 2 零共享 crate，仅通过 `GFC3-v1 Raw` 纯字节流通信 |
| **AC-5** | 证明缓存重放/投毒循环 | Wall 2 完全无状态，不读取 `.gift_cache`；所有输入均从原始工件重算 SHA-256 |
| **AC-6** | 证据格自举洗白循环 | `gift-verdict-mux` 按下确界合成 `ProfileVerdict`，任何 `Dst`/`Trust` 门禁不可被覆盖为 `Proven` |

## 5. Tier 2 `profile-crypto-ct`：`Wall 2C v2` 恒定时间规范

面向 `Direct x86_64-CT` / `AArch64-CT` / `RV64-CT` 落入独立 `.text.gift_ct` 节的密码学机器码，`profile-crypto-ct` 激活 **`Wall 2C v2`** 四门禁（`G-CT-1..4`），其中 `gift-mk-crypto-ct` 复用 `gift-mk-mach-*` 同一指令边界解码摘要并校验与 Gate 0 传递的 `ct_abi_taint_sha256` 严格一致（严禁 CT 与普通代码解码边界错位绕过）：

| 门禁 | 强制机器码审计规则 |
| :--- | :--- |
| **`G-CT-1`** | **禁秘密依赖地址、控制流与间接调用**：任何源自 `Secret<T>` 污点寄存器的值 `MUST NOT` 流入条件跳转条件码、间接跳转目标或任何访存指令基址/变址偏移；`.text.gift_ct` 内严禁不透明间接调用（`E-CT-INDIRECT-CALL`） |
| **`G-CT-2`** | **白名单恒定延迟 ALU 指令集**：秘密污点寄存器仅允许参与目标架构经核准的恒定延迟整数/位运算与无分支条件选择（`cmov`/`csel`/RV64 `Zicond` 或掩码选择），严禁可变周期除法（`div`/`idiv`）与非恒定延迟乘法变体 |
| **`G-CT-3`** | **禁 Red Zone 与严格先清零后退栈顺序**：`Direct x86_64-CT` 强制禁用 Red Zone（`-mno-red-zone`）；CT 尾声 `MUST` 按严格顺序先用 `vpxor`/`eor` 清零触碰过的向量/SIMD（含 x86-64 `vzeroupper`、`AArch64` `V0..V7/V16..V31` 及 `V8..V15` 高 64 位）与 Caller-Saved 通用寄存器及条件标志（`RFLAGS`/`nzcv`），再覆写清零栈帧局部变量槽，最后恢复 Callee-Saved 寄存器并覆写其保存槽后退栈（`ret`） |
| **`G-CT-4`** | **分架构硬件恒定时间门控**：ARM64 [`FEAT_DIT`](https://support.arm.com/documentation/ddi0601/2026-09/AArch64-Registers/DIT--Data-Independent-Timing) 入口 Save-Enable、出口 Restore 旧 `PSTATE.DIT`；x86-64 启动期校验 Intel [`USER_DOITM`](https://www.intel.com/content/www/us/en/content-details/932747/user-doitm-and-sup-doitm-extensions-architecture-specification.html)/内核 `DOITM` 或 AMD 核准恒定延迟微架构白名单；RISC-V [`Zkt`](https://docs.riscv.org/reference/isa/v20260120/unpriv/scalar-crypto.html) 于启动期经 `riscv_hwprobe` 静态校验。缺乏硬件支持时严格模式 Fail-Closed（`E-CT-NO-HW-DIT`），显式配置 `allow_legacy_cpu_ct = true` 则降级裁决为 `Trust` |

- **纵深复核**：在 CI 离线纵深防御层，密码学内核指令选择规则 `SHOULD` 结合 [`VeriISLE`](https://cfallin.org/pubs/oopsla2025_arrival.pdf) 等价性验证与 [`BINSEC/Rel`](https://github.com/binsec/rel) 关系型符号执行进行二次独立复核（均归属 Tier 3/CI，不计入 Wall 2 TCB）。
