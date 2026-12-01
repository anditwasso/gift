# 08 · 工程工具链、测试模糊测试、百万行 LSP 与包安全规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-08` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 工具链核心架构不变量

1. **零 `@`、零 `rustc`、零 `test_*` 字符串魔法**：测试发现、派生、FFI 隔离、构建缓存与诊断抑制一律不使用 `@` 注解、不使用 `rustc` 主路径、不依赖 `test_*`/`bench_*` 函数名前缀约定。
2. **零构建期任意代码执行**：永久禁止 `build.rs` 与过程宏；外部 Schema 代码生成统一收口至零能力 `Wasm-Det` 纯函数生成器与 `GFCAS2-Build`。
3. **可观测性对称**：所有静态检查、能力衰减、重构与审计输出均 `MUST` 支持 `--format=sarif`（OASIS SARIF 2.1.0）。

## 2. 零 `@` 测试、仿真、属性、模糊与基准测试体系

### 2.1 双正交发现机制（编译域 × 一阶 `port`）

一个顶层函数成为可执行测试/验证入口，当且仅当同时满足：
1. **编译域**：位于 `*_test.gift`、`tests/`、`fuzz/` 或 `benches/`；
2. **一阶 `port`**：签名声明 `port Test`、`port Sim`、`port Prop`、`port Fuzz` 或 `port Bench` 之一。

- 以上 5 个测试端口在类型系统中强制标注 **`TestOnly !ZoneA`**；测试入口函数仅接受 0 个业务参数或框架注入的单一 `port` 测试上下文，且任何 Zone A/B/C 生产构建（`gift build`）`MUST NOT` 编译、链接或引用任何 `TestOnly` 符号或测试编译域（违者报 **`E-TEST-DOMAIN-LEAK`**）。白盒测试文件 `<stem>_test.gift` 严格保持 0 入度（禁止被其他模块导入）并与同目录 `<stem>.gift` 1:1 词干配对（无配对目标报 **`E-TEST-ORPHAN-WHITEBOX`**），运行于 `TestOnly` 域对 `<stem>.gift` 拥有 `private(_)` 白盒权限；`RevDepCSR` 为其维护 `EdgeKind::WhiteBox` 边并订阅 `(GFI2-GUA, GFI2-PRIV)`（48B `GFI2_PRIV_header` 冻结于 `wire_protocols_v1.json`）。

### 2.2 `by Arbitrary`、`ChoiceTape` Shortlex、`ddmin_dst` 与 `tests/regressions/*.gftr`

- 代数类型通过 `by Arbitrary` 零宏合成跨架构确定性生成器，消费有限字节流 `ChoiceTape`。
- `ChoiceTape` 缩减严格沿良基 **Shortlex 序**（先长度更短，等长按无符号字典序更小）单调收敛。
- `port Sim` 捕获失败时，**`ddmin_dst`** 二分剔除无关故障注入事件与空闲时钟片，输出最小因果轨迹。
- 凡由 `port Sim`/`Prop`/`Fuzz` 缩减得到的失败反例，工具链 `MUST` 自动以 **`GFTREC01`** 格式（`frame_kind = 0x000B REPRO_META / 0x000C CHOICE_TAPE`，`port Sim` 事件复用 `0x0002..0x0009`）落盘至 `tests/regressions/<sym16>_<fail16>.gftr` 并绑定对应测试目标符号哈希（孤儿轨迹报 **`E-REGR-ORPHAN`**），且每次 `gift test` `MUST` 默认全量确定性回放。

### 2.3 `b.black_box` 与 Tier 2 `profile-superopt-fuzz`

- **`b.black_box`**：严格作为 `port Bench` 上的普通成员方法定义，严禁扩张 L0 核心原语集；后端将其降级为不透明优化屏障。
- **Tier 2 `profile-superopt-fuzz`**：在 GPQ 优化后挂载 **`GpqCovPass`**（边覆盖位图 + CMP-Log 多字节拆分）并直接链接商用免费 [**`LibAFL`**](https://crates.io/crates/libafl) 驱动多核模糊测试。

## 3. 1M LOC Salsa 2022 增量引擎与 LSP 3.17 重构

1. **百万行增量底座**：
   - 全链路增量 Early Cutoff `MUST` 基于完整 **256-bit `SHA-256`/`BLAKE3`** 摘要（严禁 64-bit 截断）；
   - 依赖图采用增量 **`RevDepCSR`** 反向压缩稀疏行矩阵；
   - 瞬态数据分配于线程局部 **`ScratchGuard`**，跨修订只读数据结构打包为 **`Arc<PackedSlab>`**。
2. **两阶段反向引用查找**：
   - 阶段 1：每包不可变内存映射 **`fst`** 分片导出索引 + 每模块缓存行对齐 **64B `IdentBloom`** 粗筛（未命中零解析、零 I/O）；
   - 阶段 2：仅对命中候选模块按需触发 Salsa 精确语义绑定校验。
3. **LSP 3.17 四项强制重构与不动点 `gift fix`**：
   - **跨包语义 `Rename`**：冲突前置校验 + 同步更新测试域；
   - **`Extract Function`**：自动切片自由变量并经行多态归约推导**最小充分 `port` 行**；
   - **Zone 感知 `Auto-Import`**：按当前光标所在 Zone 与编译域严格过滤候选（Zone A 屏蔽 Zone B/C 与 `TestOnly`）；
   - **不动点 `gift fix` + `SpecImmutableGuard`**：仅自动应用 `MachineApplicable` 补丁直至收敛（上限 16 轮）；落盘前 `SpecImmutableGuard` `MUST` 拦截任何修改、削弱或删除 `always`/`keep`/`never`/`check` 契约、精化谓词、Zone 声明、公开 `port` 边界或 `trusted_native.lock` 的自动修复补丁（用户显式触发的语义 `LSP Rename` 在保持 AST 语义等价的前提下允许同步重命名契约内引用的标识符）。

## 4. 包管理、菱形依赖与 `GFCAS2-Pkg` 防投毒

1. **MVS 最小版本选择**：依赖解析始终选择满足所有下界约束的最小版本，无回溯启发式漂移。
2. **`PkgKey = (Name, MajorCompat, Hash64)` 菱形隔离**：当 `Major >= 1` 时 `MajorCompat = (Major, 0)`，`Major == 0` 时 `MajorCompat = (0, Minor)`（兼容 SemVer 0.x 破坏性变更）；同 `(Name, MajorCompat)` 经 MVS 收敛共享类型与 Coherence，跨主版本完全隔离。`Hash64` 仅作符号修饰短标签（碰撞报 `E-PKG-KEY-COLLISION`），完整校验强制用 256-bit `BLAKE3`。
3. **`GFCAS2-Pkg` 四元 `BLAKE3` 与零执行能力审计**：
   - 绑定四元摘要 `(h_src, h_manifest, h_effect, h_gen)`；
   - 安装期**严格零执行**，纯静态重算 `EffectManifest` 并校验 `h_effect`；
   - **调用边符号级单调衰减与高阶闭包能力闭包（菱形安全闭合）**：对任意跨包调用边 $P \to C::f$，强校验 $\text{Eff}(f) \subseteq B_{\text{eff}}^{\text{path}}(P) \cap B_{P \to C}$（违者报 `E-PKG-CAP-EXCEEDED`）；若传入高阶闭包/端口参数 $\rho_{\text{arg}}$ 至 $C::\text{apply}(f)$，要求 $\text{Eff}_{\text{own}}(C::f) \subseteq B_{P \to C}$、$\theta(\rho_{\text{arg}}) \subseteq B_{\text{eff}}^{\text{path}}(P)$ 且该高阶参数满足 `!Escape(C)`（禁止跨包逃逸或持久化，违者报 **`E-PKG-CAP-ESCAPE`**）。敏感端口永久禁止存入全局静态存储（`!GlobalStatic`）并禁止包级 `init()` 构造器。
4. **零 `build.rs` / 零 proc-macro**：外部 Schema 生成器统一以零能力 `Wasm-Det` 纯函数运行并由 `GFCAS2-Build` 按内容寻址缓存。

## 5. Zone C 分级零妥协 FFI 隔离规范

| 分级 | 隔离后端 | 强制规则与适用场景 |
| :--- | :--- | :--- |
| **Level 0（默认强制）** | [**`RLBox`**](https://rlbox.dev/) / `Wasm-Det`（+ Segue / ColorGuard） | 所有 Zone C 原生依赖默认经软件故障隔离（SFI）沙箱加载；跨边界返回值强制标记 `Untrusted<T>` |
| **Level 1（Tier 2 `profile-hw-isolation`）** | **`MPK + Seccomp`**（x86-64） / **`CHERI`**（能力硬件） | 显式启用 `profile-hw-isolation` 时可用；`MPK` 路径 `MUST` 配合 `gift-mk-mpk-x86` 扫描杜绝未授权 `WRPKRU`/`XRSTOR`。**明令禁止单独使用 ARM MTE 充当安全隔离边界**（MTE 4-bit 标签仅具 1/16 概率碰撞抗性，仅可作调试辅助） |
| **逃生舱（显式审计）** | **`IsolatedPool`**（独立 OS 进程池） / **`trusted_native.lock`** | 极少数无法沙箱化的原生驱动/库：`IsolatedPool` 通过 IPC 隔离进程故障；直接链接需在 `trusted_native.lock` 中逐符号哈希锚定并降级证据等级为 `Trust` |

## 6. 高频标准库商用免费轮子清单

所有标准库高频基础组件均强制采用 100% 商用免费开源许可（MIT / Apache-2.0 / Unicode-3.0 兼容）的成熟轮子，禁止重复造轮子或引入 GPL 依赖：

| 能力领域 | 推荐/冻结轮子 | 确定性与安全契约 |
| :--- | :--- | :--- |
| UTF-8 向量化校验 | `simdutf8` | 线性时间无分支 UTF-8 验证 |
| Unicode 分词与规范化 | `icu_segmenter` / `icu_normalizer`（ICU4X） | 零宿主系统 ICU 依赖、跨平台结果一致 |
| 正则表达式 | `regex-automata` | 强制 $O(M \cdot N)$ 自动机引擎，彻底防御 ReDoS 回溯爆炸 |
| 日期、时间与时区 | `jiff` + `tzdb-bundle-always` | 内嵌确定性时区数据库，消除宿主 `/usr/share/zoneinfo` 漂移 |
| 确定性伪随机数 | `rand_chacha`（锁定 **`ChaCha12`**） | 唯一实现 `port DetRng`，全 6 端逐比特一致 |
| 密码学安全随机源 | `getrandom` | 仅通过 `port CryptoRng` 在 Zone B/C 暴露，Zone A 禁止调用 |

> **原仓诊断与工具链锚点**。历史交叉表 `machine/repo_fused/repo_diagnostics_crosswalk.json` 保留原仓 `94d27b90` 的导入记录，含原样匹配、导入时匹配和退役标记。现行诊断的意义由 `machine/diagnostics_v1.json` 和实际发出诊断的阶段定义。沿用历史处理策略前，须核对原触发条件、现行诊断和实际输出。`stdlib.sig` 与 `wire_formats.schema.json` 的原件摘要保存在 `machine/repo_fused/repo_extra_anchors.json`。
