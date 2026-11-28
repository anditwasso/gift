# 45 条主规则到自动化门禁的 1:1 映射与阻断条件

本参考表将 [`docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../../../../docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)（`SPEC-RULEBOOK-01`）冻结的 **45 条强制规则**逐条映射至自动化检查脚本、编译器/验证器门禁与发布阻断条件（含 Stage 2 唯一发布闸门 `giftc evidence-gate`、30 份负向固件基线、`scripts/check_ssot.py` `28/28` 门禁含 `Check 27–28`，以及 [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节 `L1`–`L7` 代码布局与永恒语义命名律 + 10-Pillar 宪法）。

## 1. 表层文法与词法规则（`R-SURF-01`..`R-SURF-08`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-SURF-01` | P-1 22 词零重载（`16+4+2`）与 9 冗余词清零 | `scripts/check_ll1_grammar.py`、`scripts/check_examples_p1.py`、`crates/gift-v1-frontend/src/frontend/unified_lexer.rs` | 词表越界、出现 `pub`/`let`/`var`/`if`/`while`/`return`/`as` |
| `R-SURF-02` | 物理清零 `;`、`/*`、`@`、`?.` 四类禁用记号 | `scripts/check_examples_p1.py`、`scripts/check_ll1_grammar.py`、`crates/gift-v1-frontend/src/frontend/unified_lexer.rs` | 任意正向 `.gift` 或文法出现禁用记号 |
| `R-SURF-03` | Trojan Source Bidi 控制字符零容忍 | `scripts/check_examples_p1.py`、`crates/gift-v1-frontend/src/frontend/unified_lexer.rs` | 源码或注释命中 `U+202A..202E`/`U+2066..2069` 等控制符 |
| `R-SURF-04` | 禁止链式比较运算符（`a < b < c`） | `crates/gift-v1-frontend/src/frontend/unified_cst/mod.rs`（单测 `rejects_chained_comparison_operators_per_adr074`） | Pratt 比较级解析接受连续关系运算 |
| `R-SURF-05` | Zone A/B 禁二进制浮点字面量；时长后缀 `ns..h` | `crates/gift-v1-frontend/src/frontend/unified_lexer.rs`、`docs/spec/ref/tokens.json` | 出现未标注精度二进制浮点或非法时长后缀 `m` |
| `R-SURF-06` | 闭合 LL(1) 0 FIRST/FIRST 与 0 FIRST/FOLLOW 冲突 | `scripts/check_ll1_grammar.py`（`preflight.py` Gate 2） | 任意产生式出现 LL(1) 冲突 |
| `R-SURF-07` | 词法输入 `16 MiB` / CLI `4 MiB` 硬上限 | `crates/gift-v1-frontend/src/frontend/unified_lexer.rs`、`crates/gift-cli/src/lib.rs` | 超限输入未被失效封闭拒绝 |
| `R-SURF-08` | 语法嵌套深度 `MAX_PARSE_DEPTH = 128` 与 0-panic 恢复 | `crates/gift-v1-frontend/src/frontend/unified_cst/mod.rs` | 深度超限栈溢出或含 `ErrorNode` 流入代码生成 |

## 2. 内核类型、内存与 Wall 2 TCB 规则（`R-WALL2-01`..`R-WALL2-08`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-WALL2-01` | 全工作区 `11/11` 零 panic crate 与 Rust-0 产物 `#![forbid(unsafe_code)]` | `scripts/check_rust0_codegen_quality.py`、`rust0_ast_verifier.rs`、`scripts/check_ssot.py`（Check 25） | 出现 `unsafe`、裸指针、`union`、`extern "C"` 或缺失零 panic lint |
| `R-WALL2-02` | `gift-verifier` 独立 2 依赖 TCB（`{syn, sha2}` 纯 SHA-256，零 `blake3`） | `crates/gift-verifier/Cargo.toml`、`scripts/check_ssot.py`（Check 21） | 引入 `blake3`/`serde`/`tokio`/`clap`/`anyhow` 等外围依赖 |
| `R-WALL2-03` | `giftc build` 强制过 Wall 2 复验且无跳过开关 | `crates/gift-cli/src/cmd/core_cmds.rs`、`verify_wall2_bundle` | 绕过 Wall 2 写出 Rust-0 产物 |
| `R-WALL2-04` | 禁 `while`/`loop` 与自由/方法调用递归环 | `crates/gift-verifier/src/rust0_ast_verifier.rs` | 命中 `E-W2-UNBOUNDED-LOOP` 或 `E-W2-CALL-CYCLE` |
| `R-WALL2-05` | 禁 `HashMap`/宏/`'a`/`dyn`/裸下标/`unwrap` | `scripts/check_rust0_codegen_quality.py`、`rust0_ast_verifier.rs` | 命中任一黑名单 AST 节点 |
| `R-WALL2-06` | Zone A `-O0` 目标派生栈界（`<= target.thread_stack_bytes / 4`，`gift.toml [limits.core_m0]`，默认 `16 KiB` 上限） | `rust0_ast_verifier.rs`（`TargetStackPolicy`）、`scripts/check_ssot.py`（Check 23） | 最坏调用路径栈帧超过目标派生栈界 |
| `R-WALL2-07` | 未知外部类型失效封闭（禁静默计 0 字节） | `rust0_ast_verifier.rs`（`E-W2-UNKNOWN-TYPE-SIZE`） | 未知类型未被硬拒绝 |
| `R-WALL2-08` | 燃料有界停机与四级证据格单调交汇（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`） | `giftc evidence-gate`、`crates/gift-vm/`、`crates/gift-verifier/src/gfc1_cert.rs` | 出现 `E-VER-PROOF-LAUNDERING`、未闭合 `decide(...)` 或低于分区证据底线 |

## 3. 全生命周期单源工程规则（`R-SYSIR-01`..`R-SYSIR-06`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-SYSIR-01` | 10 平面统一投影自单一 `SystemSpecIR` | `crates/gift-ops/`、`projection_replay_cmds.rs` | 存在脱离 `SystemSpecIR` 的平行配置副本 |
| `R-SYSIR-02` | 领域逻辑、`port` 契约与持久化模式演化闭合 | `giftc check`、`giftc bindgen`、`crates/gift-runtime-ledger/` | 线缆标签冲突或破坏单调墓碑演化规则 |
| `R-SYSIR-03` | IFC 污点格、`Outcome` 四态恢复与 `within d` 超时 | `crates/gift-security/`、`tests/ui/fail/reject_non_idempotent_retry.gift` | 对 `Cancel`/`Halt` 自动重试或秘密降级外泄 |
| `R-SYSIR-04` | 指标基数上界与 `GFCP` 24B TraceContext | `tests/ui/fail/reject_metric_cardinality.gift`、`crates/gift-ops/` | 自由 `Text` 作为指标标签或缺失 `GFCP` 头 |
| `R-SYSIR-05` | 部署/SLO 配额、`gift.toml`/`gift.lock` v2 供应链与 `evidence-gate` 准入 | `giftc evidence-gate`、`giftc pkg-resolve`、`giftc nostd-check`、`preflight_and_package.py` | Wasm `>= 16 KiB`、锁文件哈希不匹配或未通过 `evidence-gate` |
| `R-SYSIR-06` | `HostPortAdapter` 装配根与 `GFTREC01` 重放 | `giftc compose-root`、`giftc replay`、`giftc emit-targets` | `port` 未一一闭合绑定或重放分歧 |

## 4. 二进制线格式、错误码与 CLI 契约规则（`R-WIRE-01`..`R-WIRE-05`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-WIRE-01` | 10 种活跃/辅助 + 1 种预留冻结线格式魔数与 22 域分离标签 | `docs/spec/ref/wire_formats.schema.json`、`crates/gift-codec/` | 引入未登记私有二进制魔数 |
| `R-WIRE-02` | 解码 DoS 上限（如 `16 MiB`）与规范唯一编码 | `crates/gift-codec/`、`gfc1_cert.rs`、`wire_codecs.rs` | 接受超限载荷、非规范编码或重复键 |
| `R-WIRE-03` | 统一 `diagnostics.json` 结构化错误码真源（`0` pending） | `docs/spec/ref/diagnostics.json`、`crates/gift-v1-frontend/src/frontend/diagnostic_repair_engine.rs`、`scripts/check_ssot.py`（Check 26） | 发射未登记裸字符串诊断或残留未闭合诊断码 |
| `R-WIRE-04` | `giftc explain <CODE>` 离线确定性解释 | `crates/gift-cli/`、`docs/spec/ref/diagnostics.json` | 未知码返回退出码 `0` 或静默回退 |
| `R-WIRE-05` | `giftc`（`0/1/2`）与 `gift-verifier`（`0/2/10/11/12`）退出码 | `crates/gift-cli/src/main.rs`、`crates/gift-verifier/src/main.rs` | 退出码语义违背或机器输出污染 `stderr` |

## 5. 专业测试与基准门禁规则（`R-TEST-01`..`R-TEST-06`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-TEST-01` | 禁止纯 `.contains()` 代码生成断言 | `crates/gift-cli/tests/integration/`、代码审查门禁 | 仅用子串匹配替代 AST/Wall 2/活体执行校验 |
| `R-TEST-02` | 禁止盲 `.is_err()` 负向断言 | `crates/*/src/` 单测、`crates/gift-cli/tests/integration/` | 未断言精确错误码或错误枚举变体 |
| `R-TEST-03` | 30 份负例 `//~ ERROR` 固件与 `examples/` 严格隔离 | `scripts/check_ssot.py`（Check 10）、`tests/ui/fail/`、`check_gift_surface.py` | 负例混入 `examples/` 或缺少已注册错误码断言 |
| `R-TEST-04` | 四大底层 crate 内联对抗单测与 `>= 85%` 变异击杀率 | `gift-verifier`/`gift-vm`/`gift-codec`/`gift-numerics`、`giftc mutation-gate` | 对抗单测缺失或变异击杀率跌破阈值 |
| `R-TEST-05` | 真实编译器驱动 `perf`/`nostd-check`/`cross-crate` 基准 | `crates/gift-cli/src/cmd/audit_ops_cmds.rs`、`tests/conformance/crucible/` | 硬编码伪基准或 3 引擎对拍不一致 |
| `R-TEST-06` | `scripts/preflight.py` 单一薄预检入口与 `giftc evidence-gate` 唯一发布闸门 | `scripts/preflight.py`、`preflight_and_package.py`、`giftc evidence-gate` | CI 绕过 `preflight.py`/`evidence-gate` 或以废弃脚本作为发布门禁 |

## 6. 形式化证明与反编译器诚实边界规则（`R-FORMAL-01`..`R-FORMAL-06`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-FORMAL-01` | Lean 4.36.0 全量模块（`-35.6%` 精简后 `1,434` 条实质定理、68 个叶模块、0 `sorry`）与 `warningAsError = true` | `scripts/gen_ssot_projections.py --check`、`proofs/lean4/lakefile.toml` | 投影漂移或关闭 `autoImplicit = false` |
| `R-FORMAL-02` | 零 `sorry`/`sorryAx`/`admit`/`native_decide`/`opaque`/`partial`/`unsafe` 与三公理白名单 | `scripts/verify_lean_zero_sorry.sh`、`proofs/lean4/Audit/AxiomCheck.lean`、`audit_lean_quality.py` | 出现任意逃逸关键字或自定义公理 |
| `R-FORMAL-03` | Lean 7 域严格无环 DAG | `scripts/check_ssot.py`（Check 14 Part A）、`audit_lean_quality.py` | Tarjan 检测发现跨域强连通环 |
| `R-FORMAL-04` | `AxiomCheck` 声明数下限 `>= 1700` 与 `GoldenVectors.lean` 防空跑 | `proofs/lean4/Audit/AxiomCheck.lean`、`proofs/lean4/Audit/GoldenVectors.lean` | 实检声明数低于 `1700` 返回退出码 `1` |
| `R-FORMAL-05` | 抽象元理论 vs 端到端认证编译诚实界限 | `scripts/check_ssot.py`（Check 6）、文档审查 | 将抽象元理论越界宣称为全 Rust 源码 CompCert 级提取 |
| `R-FORMAL-06` | 反编译器 Tier 0–3 证据格（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）、CWE-22/`O_NOFOLLOW` 与 5 项 DoS 配额 | `triage_lift_holes.py`、`crates/gift-v1-frontend/src/codegen/lifter/repo_lifter_scanner.rs`、`crates/gift-v1-frontend/src/codegen/opt/differential_shadow_oracle.rs` | `Dst` 伪升 `Proven`、路径穿越或冲突未降级 |

## 7. 开源治理与工程卫生规则（`R-OSS-01`..`R-OSS-06`）

| 规则编号 | 核心约束 | 自动化门禁 / 脚本落点 | 阻断条件 |
| :--- | :--- | :--- | :--- |
| `R-OSS-01` | `0.1.0` 单一工作区版本真源与 11 crate 一致 | `scripts/check_ssot.py`（Check 1, 2）、`preflight_and_package.py`（11-crate 校验） | 子 crate 版本漂移或与 `BOUNDARY_MANIFEST.json` 不符 |
| `R-OSS-02` | `gift-lang/gift` 单一公开仓库身份 | `scripts/check_ssot.py`（Check 15c） | 残留历史仓库 URL |
| `R-OSS-03` | `MPL-2.0` + `REUSE.toml` / `LICENSES/` 合规 | `preflight_and_package.py`（`reuse_spdx`）、`Cargo.toml` | 缺失 `REUSE.toml` 或 `LICENSES/*.txt` 许可全文 |
| `R-OSS-04` | 双语入口、零断链与从 `docs/README.md` 零孤儿可达 | `scripts/check_ssot.py`（Check 3, 7, 14 Part B）、`sync_and_verify_ssot.py` | 任意相对断链、孤儿文档或五文档指标漂移 |
| `R-OSS-05` | 源码纯英文注释、纯 ASCII 路径、100% `@spec(...)` 与 `L1`–`L7` 代码布局/永恒语义命名 | `scripts/check_ssot.py`（`28/28`：Check 8, 9, 11, 13, 16, 27–28） | 非 ASCII 路径、缺 `@spec(...)`、回流 `p1_`/`v27_`/`v1_` 前缀或违反 `L1`–`L7` |
| `R-OSS-06` | Check 15/27–28 零残留、10-Pillar 合规、零 `.pyc`/`__pycache__`、Actions SHA 锁定与跨平台可复现 ZIP | `scripts/check_ssot.py`（`28/28`：Check 5, 6, 15, 25, 27–28）、`preflight_and_package.py` | 发现本机路径、禁用营销词、`.pyc` 碎片、未锁定 Actions SHA 或未归一化 ZIP 权限 |
