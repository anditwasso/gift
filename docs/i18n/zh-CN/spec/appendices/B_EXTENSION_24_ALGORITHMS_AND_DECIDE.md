> **语言**: [English](../../../../../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 附录 B · 24 项扩展算法、BiDecomp-Decide、金融量纲代数、元理论锁与合规细则

本附录完整保留历史卷宗中所有**非僵尸、高价值**的语义与扩展工程细则，确保 `Clean Spec v1.0` 信息零丢失且不污染 `00`–`09` 核心文档的精炼结构。

## 1. `decide` 决策洞语义与 `BiDecomp-Decide` 六条确定性分解规则

1. **三态纤维格**：核心语言仅保留单一 `decide` 洞与单调三态纤维格（`OpenIntent ⊑ SynthesizableHole ⊑ Resolved(Proven)` + `Unsat(MUS)`），死洞在洁净子图 $V_{\text{clean}} = V \setminus \mathsf{Cone}(H)$ 外静态擦除（0B / 0 周期开销）。
2. **`BiDecomp-Decide` 严格优先级 `D2 -> D3 -> D4 -> D5 -> D1 -> D6`**：
   - `D2 (Outcome4-Split)`：借效应行与 Octagon 擦除不可达 `Cancel`/`Halt`，发射早退 `check`；
   - `D3 (Elim-ADT)`：展开 `match` 并注入变体不变量剪枝空支；
   - `D4 (Intro-ADT)`：剥离唯一可满足构造子；0 候选报 `E-DECIDE-UNSAT`，$\ge 2$ 候选严禁猜测（转 `D5` 或报 `Ambiguous`）；
   - `D5 (Packed-Octagon Split)`：提取区分超平面生成 `when H*`（受 `max_oct_split_depth` 硬顶约束）；
   - `D1 (Intro-Product)`：记录字段依赖图 Tarjan SCC 拓扑求解；
   - `D6`：叶洞（`size <= 6`）送入底层合成器并导出 `GFC3-v1 Raw` 交 Wall 2 验真。
3. **三类异常终态回退**：`Refuted`（`E-DECIDE-UNSAT` + MARCO MUS）、`Ambiguous`（`--dev` 报 `W-DECIDE-AMBIGUOUS` + 区分输入，`--strict` 报 `E-DECIDE-AMBIGUOUS`）、`Incomplete`（`--strict` 报 `E-DECIDE-FUEL-EXHAUSTED`）。

## 2. `Decimal<S>`、四层定点数域、SI `unit` 量纲代数与无 Panic `Str`

1. **`Decimal<S>`（$0 \le S \le 18$）**：无 NaN/Inf/`-0`；通用 16B `i128` 尾数（跨 `GFABI1` 固定 `{ lo: u64, hi: i64 }` Align 8 消 `__int128` 平台对齐撕裂）；乘除经 256-bit 精确中间值单次欧几里得除法消除双重舍入，无溢出半点判定 `cmp(r, D - r)`；确定性舍入统一经纯函数 `Decimal.div_round` 或 `port RoundPolicy`（零 `round` 关键字，支持 6 种 IEEE 舍入模式）。四层正交定点数域：`Q26.6`（4B UI）、`ScaledI64<S>`（8B Zone A 账本）、`Decimal<S>`（16B 通用/FFI）、`Q63.64`（16B 科学/控制）。
2. **SI `unit` 量纲代数**：编译期 7 维整数指数向量 `DimVec = [I8; 7]`（运行期 0B 擦除），乘除自动加减指数、加减比较强校验指数全等，禁止无显式转换的跨量纲混算。
3. **全函数无 Panic UTF-8 `Str`**：禁止裸字节下标切片（`E-STR-RAW-SLICE`）与裸 `.len()`（`E-API-AMBIGUOUS-STR-LEN`），强制显式区分 `.len_bytes()` / `.count_scalars()` / `.count_graphemes()`；提供 `slice_bytes(s, i, j) -> Str?` 与 $O(1)$ `floor_char_boundary`。
4. **核心标准库契约补充**：`Option<T> = Outcome4<T, Unit>`（零效应行 niche 0B 折叠，`??` 消解 `Fail` 严格透传 `Cancel`/`Halt`）；`UtcInstant` 禁入 `within` 死线（`E-TIME-WALL-IN-DEADLINE`）；`CivilTime` 转 UTC 强制显式消解 `Unique | Ambiguous | NonExistent`；`SpanRing<8>`（36B Root-Pinned）承载 Zone B/C `Outcome4::Fail` 因果传播链；`const_eval` 强制 $\varepsilon = \emptyset$、Kahn 逆拓扑求值直落 `.rodata`（Zero SIOF）；跨平台目标分派采用 `gift.toml [target.<pred>.ports]` + `Typecheck-Before-Prune`（Zero Bitrot）。

## 3. R28 三大形式化元理论健全性锁（`M1` / `M2` / `M3`）与弱内存序硬件陷阱

- **`M1`（多发效应重数缩放）**：恢复重数 $m \in \{1, \mathsf{aff}, \omega\}$ 对捕获帧施加 $m \odot \Gamma_{\text{frame}}$，禁止 `q=1` 线性资源跨 multi-shot 或无清理 abort（`E-EFF-LINEAR-MULTISHOT`）。
- **`M2`（跨 Zone 回调单调捕获）**：$\mathrm{Zone}(\tau_y) \sqsubseteq \zeta_{\text{fn}} \sqsubseteq \zeta_{\text{callee}}$（`E-ZONE-CAPTURE-VIOLATION`）。
- **`M3`（`Secret<T>` 终止敏感非干涉分层）**：Zone A 强保证 **CT-TSNI**（终止敏感），Zone B 显式限定 **TINI**（终止不敏感）并在 `--strict-ifc` 发射 `W-SEC-TERMINATION-CHANNEL`。
- **弱内存序三陷阱硬件封堵**：ARMv8 `fence(Release)` 必须映射 `dmb ish`（严禁 `dmb ishst`）、`SeqCst` 禁 `LDAPR`；RVWMO 强制 Leading-Fence 约定（`CAS(SeqCst)` 前置 `fence rw, rw`）；x86-TSO 共享内存禁 `movnti`/`movntdq`。

## 4. Tier 2 24 项扩展算法全清单（挂载于 `S1`–`S4` 接缝，不污染 Core）

1. **高阶数学与非线性证明（5 项）**：`PolyCone`（DSOS/SDSOS，`clarabel`）、`IntervalCert` + Padé `[7/7]`（经 `S3 EXT_CALL` 导回 `FARKAS_I256`）、`Lyapunov-CBF`（`clarabel`）、`Tier-2 Z3` McCormick 双线性松弛、`DomTiMaskCheck`。
2. **分布式共识、流计算与热迁移（5 项）**：`LightCone-BFT`（$n \ge 3f+1$）、`CMB + LBTS`（Tarjan SCC 消零前瞻环 + 局部因果五元组）、`EpochLens`（PutGet/GetPut/PutPut 三律 + 四阶段热迁移 + 回滚不回退 `fence_token`）、`RelPlan` DBSP（$Z$-集增量求导，`feldera`）、零浮点多租户背压内核（GCRA 三桶 + 整数 CoDel）。
3. **硬件综合、驱动与 Wasm 重写（4 项）**：`Zgift` ORAAT、Driver IPET WCET（`good_lp` + `highs`）、`GFWASM-ZC1`（单遍 `memidx 1` 外部重写，`wasmparser`/`wasm-encoder`）、`TZEC` & `aegraph`。
4. **工具链、PQC 与外部生态（10 项）**：`HSVCS`（三路同伦 pushout）、`GFTREC01`（`rtrb >= 0.3.5`）、`gift-ui-kernel`（脏子树增量布局）、`gift.lock v2` PQC（ML-DSA + RFC 9162 Merkle）、`giftc mcp`（外部 `Wall 0` 客户端语法掩码）、`std.search` RRF、`std.events`（对称 Inbox/Outbox + 分区水印）、`std.auth`（RBAC 恒定时间格）、`std.reconcile`（三方流式对账）、Zone C Host Gateways。
5. **核心算法下界补充**：`A04` 决策树采用“小矩阵（$c\le 8, m\le 16$）精确 DP + 大矩阵 GBS $O(\log m)$ + DAG Hash-Consing”；`A07` 支持 CRK-2019 SIMD $O(k^2)$ 增量 Octagon 与弦图稀疏 Octagon；`A09-Ext-Log`（经 `S3` 接缝挂载，不污染 Core `A09-Core d<=2`）支持 Hofmann-Moser 5 项线性-对数 AARA 基 $\{1, n, \binom{n}{2}, \log_2(n+1), n\log_2(n+1)\}$；`PolyRecCheck` 采用 Tarjan SCC + 取反边权 Bellman-Ford $O(|V|\cdot|E|)$ 拦截正权多态递归环（`E-TYP-POLY-RECURSION`）。

## 5. SLSA L3/L4、6 维可复现构建、OpenTelemetry `port Observe` 与 `GFABI1` 细则

1. **SLSA L3/L4 与双静态门禁**：瞬时隔离 CI Runner + commit-SHA 锁死 + in-toto Statement v1 / DSSE + Sigstore Cosign / RFC 9162 Rekor 离线 Bundle + `cargo deny --locked` & `cargo vet --locked`（TCB/Runtime 要求 `safe-to-deploy`）。
2. **6 维跨 OS 可复现构建消漂**：`SOURCE_DATE_EPOCH=0`、`--remap-path-prefix=/gift-src`、禁 `HashMap`/`HashSet`（`clippy::disallowed_types`）、`CARGO_INCREMENTAL=0` + `LC_ALL=C` + `TZ=UTC`、`--build-id=none`、`gift build --verify-repro` 双 OS 校验全部产物 `BLAKE3` 逐比特全等。
3. **OpenTelemetry `port Observe`**：`--obs=off`（0B/0 指令）/ `--obs=prod`（16,384 无锁环 → OTLP）/ `--obs=sim`；`Secret<T>: !ObsSafe`（`E-OBS-SECRET-LEAK`）、`Untrusted<T>` 截断 `<= 256B`、标签基数硬上限 `16,384` + `"__gift_overflow"` 溢出桶。
4. **`GFABI1` 扩展细则**：16B 无锁抗 ABA 句柄 `GfHandle16 { slot_idx: u32, generation: u32, type_epoch_tag: u64 }`；空 `Slice<T>` 出站 `ptr = alignof(T)`；`catch_unwind` 仅写 `{code, adapter_id, span_id}` 严禁透传 Panic 字符串；`FfiSafe(Secret<T>) = false`（`E-ABI-SECRET-EXPORT`）。
