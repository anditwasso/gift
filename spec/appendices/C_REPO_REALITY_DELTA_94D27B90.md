# 附录 C · 现役只读代码仓（`HEAD 94d27b90`）实盘差距审计与 `S1`–`S6` 止血锚点

本附录保留对只读现役代码仓（`HEAD = 94d27b90`，14 Crate、624 `.rs` / `504,749 LOC` + 81 `.lean` / `30,823 LOC` 0 `sorry`）的实盘审计锚点，指导 `09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md` §7 的 `S1`–`S6` 外科手术式落地（原代码仓全程严格只读，未做任何修改）。

| 差距编号 | 现役代码仓位置与实盘问题 | 对应 `S1`–`S6` 止血动作 |
| :--- | :--- | :--- |
| **`GAP-P0-1`** | **假 SMT 证明**：`gift-v1-frontend/.../smt_portfolio.rs:84-289` 未启动 Z3/cvc5 且伪造 `GFC1-V2-ALETHE`；`gift-verifier/src/smt_worker_pool/subprocess.rs` 已有真实子进程池未接入 | `S3`：切断伪造分支，接入真实 Z3/cvc5 + `carcara` 子进程池并导出 `GFC3-v1 Raw` |
| **`GAP-P0-2`** | **Zone A 零堆分配脑裂**：`collections_lowering.rs:146-254` 的 `BoundedVec` 底层仍用堆 `Vec::with_capacity`；`gift-runtime-ledger/src/collections/det_collections.rs` 已有 `no_std` 零堆实现未接入 | `S3`：切换至 `no_std` 零堆静态 SoA 实现并接入 `NoAllocGate` |
| **`GAP-P0-3`** | **后端总冲突**：4 套 `Rust-0` 发射器交织（`~37K LOC`）；Direct-IR 后端（`Wasm-Det`/`RV64IMAC`/`Cranelift`）在全仓为 0 命中 | `S4`：将 `Rust-0` 降级为 `gift bindgen --rust-ffi`，主路径切至 0-`rustc` Direct-IR |
| **`GAP-P0-4`** | **Wall 2 双轨重复与 `syn` 绑定**：`gift-verifier` 与 `gift-kernel-checker` 各自维护 `rust0_ast_verifier.rs` 且依赖 `syn = "3.0.10"` | `S1`：合并并彻底剥离 `syn`/`sha2`，确立 `gift-tcb-core <= 2,000 SLOC` 0 外部依赖孤岛 |
| **`GAP-P0-5`** | **前端 5 套词法器分裂**：`lib.rs` 导出 30 词旧 `core_lexer`；全仓 22 处调用宽容 `unified_lexer::lex(` 放行旧版 `@` 属性注解，严格 `lex_strict_p1(` 调用为 0 | `S2`：收口至单一 21 词（17+2+2）严格 `LL(1)` + `UpqSink`/`RowanSink` 双宿前端 |
| **`GAP-P0-6`** | **核心下界算法 0 命中**：`LexBFS=0`、`Octagon=0`、`AARA=0`、`CEGAR=0`；`perceus_reuse_lower.rs` 仍静默回退 `CowFallback` | `S3`：迁入 R26–R32 已验证零依赖算法核并强制 Zone A `never: CowClone` 门禁 |
| **`GAP-P0-7`** | **OS 生存与标准库 0 命中 + 伪 `zeroize`**：`gift-security/src/lib.rs:272-290` 手写 `black_box` 清零循环，`sota-wheels` 全仓默认关闭 | `S4`/`S5`：启用 `sota-wheels` 商用免费轮子，落地 `SecretArena` 不可消除零化与 `SIGTERM` 双环 |
| **`GAP-P0-8`** | **Lean 4 停在 L1 抽象模型**：71 个叶模块 0 `sorry`，尚无 `L2.5` 源码提取与 `L3` 翻译验证 | `S5`/`S6`：对 `gift-tcb-core` 执行 Charon/Aeneas → Lean 4 `L2.5` 提取并推进 `L3` |

## 4. 机器融合锚点清单（`machine/repo_fused/` 全量索引）
- `machine/repo_fused/stdlib_58_manifest.json`：原仓 58 个 `std/*.gift` 标准库模块（6,342 行）全量签名与哈希索引。
- `machine/repo_fused/contracts_index.json`：原仓 7 份 `contracts/*` 契约索引。
- `machine/repo_fused/repo_diagnostics_crosswalk.json` 保留原仓 231 条诊断的导入状态（`DIRECT_MATCH` 3 / `MAPPED_TO_V1` 111 / `RETIRED_LEGACY` 117）。这些计数覆盖导入记录。诊断语义须按各自版本与触发条件核对。
- `machine/repo_fused/repo_governance_fusion.json`：融合 `TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、`BOUNDARY_MANIFEST.json` 治理快照。
- `machine/repo_fused/repo_extra_anchors.json`：索引 `docs/spec/ref/{stdlib.sig,wire_formats.schema.json,self_host_crucible_manifest.json}`、9 份自举编译器源码 `compiler/zone_*/*.gift` 以及 `GAP-P0-1`/`GAP-P0-2` 修复锚点（`subprocess.rs`、`det_collections.rs`）。
- `machine/proof_registry_v1.json`（schema `2.1`）：索引 93 个统一 Lean 4.36.0 模块 / 1,736 条公开定理（含 4 个标注 `patched_on_fusion: true` 的融合适配文件，实机 `lake build` + `axiom-check` 26,731 条声明 / 83 个模块全绿）。
