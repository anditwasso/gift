# 附录 A · 64 向量红队一致性矩阵与 R26–R32 零依赖 Rust 原型实测总账

本附录保留历史卷宗全部非僵尸实测资产，并与 `machine/redteam_64_manifest.json` 保持 1:1 机械同步。

## 1. 可机械验收的 64 向量红队矩阵（`RT-01`–`RT-64`）

全部 64 条向量按 8 域 × 8 向量组织，机读清单见 `machine/redteam_64_manifest.json`，确定性种子统一遵循 `Seed_k = BLAKE3("GIFT:REDTEAM:V1\0" || u16_le(k) || u32_le(profile_epoch))`：

| 域 | 向量区间 | 覆盖对抗场景与预期 Oracle | 落地阶段 |
| :--- | :--- | :--- | :---: |
| **D1 · Star-11 拓扑与 TCB 孤岛** | `RT-01`..`RT-08` | 环路依赖、`gift-tcb-core` 出度>0、`unsafe`、Layer 2 横向耦合、`giftc` 链接 TCB、`GFC3-v1 Raw` 魔数/OOM/域标签与段 1+2 伪造（`O-FAIL-CLOSED`） | `S1` |
| **D2 · 21 词 LL(1) / ASI / 格式化** | `RT-09`..`RT-16` | 10K 深度嵌套、非法 UTF-8/Bidi/`__*`、多行 `|` 和类型、括号内嵌套 `{}`、`_` 墓碑与 `>>` ASI、`gift fmt` 三重门禁、`GFTSPAN1` 与 `gimli` 行号对齐（`O-PASS`/`O-FAIL-CLOSED`） | `S2` |
| **D3 · 类型、可见性、5 轴格与 6 门禁** | `RT-17`..`RT-24` | 3-Zone 越权、证据洗白、`.expose_scoped` `!CPS`、`pc_secret` 持久化、`PureFrozen` 泛型/动态库绕过、`_Type` 私有封装、`GFI2-GUA`/`GFI2-PRIV` 白盒重检（`O-FAIL-CLOSED`） | `S2` |
| **D4 · MVS-2A、线性展开与并发** | `RT-25`..`RT-32` | 静态栈界、`never: CowClone`、嵌套/非 LIFO `FrozenView` `scoped_freeze_cnt`、`ZstLinear` 禁跨 `GFABI1`、Place Trie 部分移动与 `perceus_free_shell`、`rc_word` 32-bit 溢出保护（`O-FAIL-CLOSED`/`O-PASS`） | `S3` |
| **D5 · 完成型 I/O、多核与热升级** | `RT-33`..`RT-40` | `BufLease` 1,000 次早取消 `OrphanDmaTable`、禁 `Tier L-Strict` 持 `IoFlight`、Fork-Join 混合 `Outcome4` 确定性归并与线性清理、Zone A 禁裸原子与固定二叉树归约、`IdempotencyKey` 禁 `code_epoch`、`SIGTERM` `SecretArena` 先零化后 `_exit(0)`（`O-PASS`/`O-FAIL-CLOSED`） | `S3` |
| **D6 · 求解器、反空真与 Wall 2** | `RT-41`..`RT-48` | `AntiTautologyWitness` 防空真、禁墙钟超时 `Op-Count`/`rlimit`、Wall 2A 9/9 重签篡改（负 Farkas / `0b111` 重叠）、`EXT_CALL` 未授权位图拦截、并行求解确定性（`O-FAIL-CLOSED`/`O-DIFF`） | `S3` |
| **D7 · 0-`rustc` 6 后端与 `R-01..R-04`** | `RT-49`..`RT-56` | `CORE-MATH` $\le 0.5\text{ ULP}$ 与 NaN 规范化、`ArithFault 0x0010..0x0015`、128-bit `k==0/64/128` 移位、`Outcome4` 24B + `ZERO-PAD-INVARIANT`、`ChaCha12` 向量、CT 向下克隆与 `G-CT-1..4`、剥离前后 `.text` 全等、`<3,000 LOC` 胶水（`O-DIFF`/`O-PASS`） | `S4` |
| **D8 · 6 路 DDC、供应链与合规** | `RT-57`..`RT-64` | 6 路跨架构 DDC 1-bit 差异拦截、`GFCAS2-Pkg` 四元 `BLAKE3` 与菱形调用边能力衰减、零执行 `EffectManifest`、`gift-verifier` 步数/内存配额与参考硬件 `<1.0 s` SLO、Lean 4 零 `sorry`、SPDX 商用白名单含 `Unicode-3.0`（`O-FAIL-CLOSED`/`O-PASS`） | `S5`/`S6` |

## 2. R26–R32 已验证零依赖 Rust 2024 原型实测总账（非规范性参考基准）

> **诚实标注**：以下均为独立零依赖 Rust 2024 原型在开发机（Xeon 8481C / Linux x86_64）上的实测结果，用于验证算法下界与物理布局可行性，**不替代** `09` §6 的 100K+/1M LOC 真实语料 P2 实测标定。

| 原型模块 | 规模与通过率 | 核心实测指标 |
| :--- | :--- | :--- |
| **R26 `GPQ-SSA` + `0b111 RES_CONS`** | 2,363 LOC · 9/9 PASS | 3-XOR 置换验真 $k=50,000$（149,997 XORs）`25.37 ms`（`169.1 ns/op`）；5 类篡改全部合成 64-bit 反例 |
| **R26 `CausalFrame` + `GFVM1 ≅ Native`** | 2,915 LOC · 7/7 PASS | 1,000 次 `PCT-d` 交错共 34,895 步，`GFVM1` 与 `Native` 100% 逐比特一致；`EpochLens` 活体升级通过 |
| **R26 四大病态前端/中端对抗** | 4/4 PASS | Tarjan UF-DAG vs Robinson `35,440.4×`；Semi-NCA+Euler vs CHK `26.2×`（查询 `1,606.6×`）；Brandner NLL vs HashSet `68.6×–220.0×`；Oppen `flat_width` `fmt` `1,399.4×` |
| **R26 硬化求解器 + `wall2a-gfc3`** | 666 SLOC · 10/10 PASS | Hub-Projection Octagon `89.9×`（填充边 `-100%`）；QuickXplain 查询 `-7.21×`；`wall2a-gfc3` 在 `11.77 MB` DoS 第 128 步精确拦截 |
| **R27 深度融合引擎 + Wall 2B/2C** | 26/26 PASS | `WeightedEGraph` 50K 节点 GVN `87.69 ms`；Single-Spine 5 遍融合 `2.34×` 加速；715B 证书导出 `18 µs` / 验真 `14 µs`（9/9 重签篡改全拦） |
| **R28 `Wasm-Det` / Evidence / `GFCBOR1-SKIP`** | 200+ 测试全过 | 44 节点直出 279B `.wasm` `0.300 µs`（509/509 向量一致）；单态化 Evidence Passing `12.66 ns`（`1.00×` 直调）；`Hybrid-SemiNCA-BLT` 对抗图 `17.71×`；`GFCBOR1-SKIP` `248.4×` |
| **R29 `r29_rv64_direct`** | 4,005 LOC · 5/5 PASS | 573 向量 / 39,815 RV64IMAC 指令 100% bit-exact，`64.08 M insts/s`，5/5 篡改拦截 |
| **R29 `r29_hw_floor`** | 1,606 LOC · 5/5 PASS | BLAKE3 `570.59 ns` vs SHA-256 `3,693.85 ns`（`6.47×`）；Eytzinger-16 较 `BTreeMap` `2.61×–2.70×`（标量下与无分支 `cmov` 二分持平 `0.79×–0.95×`）；SWAR `1,325.85 MB/s`（`1.62×`）；`PrefixVarint-4` `3.94 ns/el`（`1.67×`, `1.11× H_0`） |
| **R29 `r29_e2e_giftc`** | 5,174 LOC · 9/9 PASS | 零 mock 端到端编译+验真+Wasm 执行均值 `45.67 µs`；Perceus 复用堆锁定 `32 B`（`cow=0`） |
| **R30 `r30_frontier_proto`** | 1,693 LOC · 4/4 PASS | 1,000 次早取消 `io_uring` `BufLease`（`UAF=0, Leaks=0, Pin=0`）`858 µs`；`VeriISLE` BV 检验 6/6 证毕 + 2/2 经典 Bug（`2 µs`/`8 µs`） |
| **R31 `r31_edge_cases_proto`** | 2,506 LOC · 14/14 PASS | 线性早退/部分移动 8/8 + `Wall 2C v2` RV64IMAC 侧信道拦截 6/6 |
| **R32 `r32_upq_bitbudget` & `r32_grammar_check`** | 7/7 + 0 冲突 PASS | 16B `UpqNode` 静态断言全过；`within` 升格全局消除 2 处 `FIRST/FIRST` 冲突 |

## 3. `GIFT-BENCH-100` 外围评测基准定位

`GIFT-BENCH-100`（10 层 × 10 题）与 5 大日常业务核（REST/CRUD 订单、超时重试状态机、流式清洗管道、二进制协议解析器、并发工作池）归属 100% 零侵入外围评测套件，用于 `09` §6 的 `P2-4` 真实 MDL 摩擦标定，不进入 Core 语言或运行时依赖树。
