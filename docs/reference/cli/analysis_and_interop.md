# `giftc` 形式分析、基准验证、跨仓互操作与 CI 集成参考

- **所属总纲**：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)（全局语法、输入限流与标准退出码）
- **姊妹分册**：[`core_commands.md`](./core_commands.md) · [`workspace_and_ops.md`](./workspace_and_ops.md)
- **覆盖子命令（23 项 + CI 集成示例）**：`lift`、`lift-repo`、`compare-repo`、`remap-trace`、`smt-verify`、`smt-check`、`dst`、`dst-1000`、`fuzz`、`audit`、`hygiene`、`self-host`、`perf`、`nostd-check`、`cross-crate`、`bitwidth`、`pareto`、`eval-50`、`mutation-gate`、`ai-skeleton`、`test-doc`、`p1-canonical`、`p1-atlas`

---

## 1. 跨仓语义提升、差分验证与堆栈回映

### 1.1 `giftc lift`（既有契约向 Gift 骨架提升）

将既有 Rust 结构体、SQL DDL、OpenAPI JSON 或 Protobuf 定义提升为符合 ADR-074 规范的 Gift 源码骨架（自动生成端口桩与 `Secret` 敏感字段包装）。

- **用法**：
  ```bash
  giftc lift --from <rust|sql|openapi|proto> [--module <name>] <file>
  ```
- **退出码**：`0`（向 `stdout` 输出 Gift 骨架）、`1`（读取或提升失败）、`2`（不支持的格式或缺少路径）。

---

### 1.2 `giftc lift-repo`（多语言仓库三区扫描与语义提升）

调用 `scan_directory_on_disk` 对外部多语言代码仓库（支持 Rust、Go、TypeScript、Python、C/C++）执行三区分类扫描（Zone A 纯核 / Zone B 端口编排 / Zone C 宿主边界）；当指定 `--out <dir>` 时，通过 `lift_source_to_gift` 将全部 Zone A/B 单元语义提升为 `.gift` 源码文件并统计生成的 `decide` 洞数量。

- **用法**：
  ```bash
  giftc lift-repo <repo_dir> [--out <dir>] [--json]
  ```
- **选项**：
  - `--out <dir>`：可选输出目录；提供时按原相对路径将 Zone A/B 单元写出为 `.gift` 源文件。
  - `--json`：以结构化 JSON 输出扫描报告；省略时向 `stdout` 输出 Markdown 报告。
- **退出码**：`0`（扫描与可选提升完成，或 `-h`/`--help`）、`1`（目录扫描或文件读写失败）、`2`（缺少 `<repo_dir>` 或未知选项）。

---

### 1.3 `giftc compare-repo`（影子差分验证语料评估与记分卡）

读取包含项目名、影子差分用例集与代码度量（LOC、Token 数、分支数）的语料 JSON，调用 `evaluate_shadow_corpus` 核验旧实现与 Gift Rust-0 输出的一致性及静态缺陷拦截情况，并以 Markdown 记分卡或 JSON 格式输出评估结论。

- **用法**：
  ```bash
  giftc compare-repo <corpus_json> [--json]
  ```
- **选项**：
  - `--json`：以结构化 JSON 输出差分评估报告；省略时输出 Markdown 记分卡。
- **退出码**：`0`（`verdict_pass == true`，或 `-h`/`--help`）、`1`（`verdict_pass == false`、文件读取或 JSON 解析失败）、`2`（缺少 `<corpus_json>` 或未知选项）。

---

### 1.4 `giftc remap-trace`（双向源映射堆栈与火焰图回映）

加载 `BidirectionalSourceMap` 双向源映射 JSON 文件，将 Rust-0 运行期 Panic 堆栈（`remap_panic_backtrace`）或性能分析折叠火焰图（`remap_folded_flamegraph`）回映至对应的 `.gift` 源码文件路径与行列跨度。

- **用法**：
  ```bash
  giftc remap-trace --map <sourcemap.json> [--flamegraph] <trace_file>
  ```
- **选项**：
  - `--map <sourcemap.json>`：必填，双向源映射 JSON 文件路径。
  - `--flamegraph`：将 `<trace_file>` 按折叠火焰图格式回映；省略时默认按 Panic 堆栈文本回映。
- **退出码**：`0`（回映结果输出至 `stdout`，或 `-h`/`--help`）、`1`（文件读取或源映射解析失败）、`2`（缺少 `--map`/`<trace_file>` 或未知选项）。

---

## 2. 形式化 SMT 核验、确定性仿真与模糊测试

### 2.1 `giftc smt-verify`（离线 SMT 核验与 Alethe→`GFC1` 证明帧翻译）

通过 `gift_verifier::smt_worker_pool`（支持 `z3` / `cvc5` 及确定性内存回退）执行作用域可满足性检查与 MARCO MUS 提取，并将 Alethe 证明翻译、编码及核验为 Wall 2 `GFC1` 证明帧。

- **用法**：
  ```bash
  giftc smt-verify [<query.smt2>] [--alethe <proof.alethe>] [--solver z3|cvc5] [--timeout-ms <N>] [--strict|--no-strict] [--json]
  ```
- **退出码**：`0`（验证通过）、`1`（查询/翻译/核验失败）、`2`（参数或文件读取错误）。

---

### 2.2 `giftc smt-check`（外部 SMT-LIB2 脚本发射与反例反译）

读取 `SmtQuerySpec` JSON 规范文件，按指定求解器方言（`z3`、`cvc5` 或 `alt-ergo`）调用 `emit_smtlib2_script` 发射标准 SMT-LIB2 查询脚本；若同时传入 `--response <stdout.txt>`，则调用 `translate_smt_response` 将外部求解器标准输出反译为绑定至 `.gift` 源码变量的反例诊断 JSON。

- **用法**：
  ```bash
  giftc smt-check --query <spec.json> [--backend <z3|cvc5|alt-ergo>] [--response <stdout.txt>]
  ```
- **选项**：
  - `--query <spec.json>`：必填，`SmtQuerySpec` JSON 文件路径。
  - `--backend <z3|cvc5|alt-ergo>`：目标 SMT 求解器方言；默认值 `z3`。
  - `--response <stdout.txt>`：可选，外部求解器标准输出文件；提供时输出源级反例反译 JSON，省略时输出 SMT-LIB2 脚本。
- **退出码**：`0`（脚本发射或反例反译成功，或 `-h`/`--help`）、`1`（文件读取或 JSON 解析失败）、`2`（缺少 `--query`、不支持的求解器或参数错误）。

---

### 2.3 `giftc dst`（Wall 2 静态证明 + 5,000 步 `SplitMix64` 确定性仿真测试）

调用 `spine_design_dst_verifier.rs` 对 `.gift` 文件中的全部 `design` 状态机执行**静动态双重不变量核验**：首先通过 Stage 5 活体 Wall 2 `GFC1` 静态证明全部 `spec must`、`spec forbid` 与 N 元守恒律 `spec conserves f1 + f2 + ... + fk;`，随后使用零系统熵 `SplitMix64` 确定性调度器执行默认 `100` 种子 × `50` 步 = **`5,000` 次确定性状态迁移仿真**，确认静动态不变量 100% 一致。

- **用法**：
  ```bash
  giftc dst <file.gift> [--seeds <N>] [--steps <M>]
  ```
- **选项**：
  - `--seeds <N>`：每个 `design` 状态机运行的确定性 `SplitMix64` 随机种子数量（`usize`）；默认值 `100`。
  - `--steps <M>`：每个种子执行的连续状态迁移步数（`usize`）；默认值 `50`（默认总步数 `100 × 50 = 5,000` 步）。
- **退出码**：`0`（Stage 5 Wall 2 静态证明通过且 `all_invariants_held == true`，JSON 报告输出至 `stdout`）、`1`（静态证明失败并给出 WP 反例，或动态仿真发现不变量违例并给出精确可复现种子与迁移轨迹）、`2`（参数或数值解析错误）。
- **多方 N 元守恒 `.gift` 实战示例**：
  ```gift
  // examples/triparty_escrow.gift
  module clearing.triparty;

  design TriPartyEscrow {
      state buyer: Int = 1000;
      state escrow: Int = 0;
      state seller: Int = 0;
      state fee: Int = 0;

      on Lock(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
          buyer = buyer -? amt;
          escrow = escrow +? amt;
      }

      on Settle(payout: Int, commission: Int)
          when if payout >= 0 { if commission >= 0 { payout +? commission <= escrow } else { false } } else { false }
      {
          escrow = escrow -? (payout +? commission);
          seller = seller +? payout;
          fee = fee +? commission;
      }

      spec must buyer >= 0;
      spec must escrow >= 0;
      spec must seller >= 0;
      spec must fee >= 0;
      spec conserves buyer + escrow + seller + fee;
  }
  ```
  ```bash
  giftc dst examples/triparty_escrow.gift --seeds 100 --steps 50
  ```
- **输出 Schema（`SpineDesignDstReport`）**：
  ```json
  {
    "ok": true,
    "designs_simulated": 1,
    "seeds_per_design": 100,
    "steps_per_seed": 50,
    "total_transitions_executed": 5000,
    "all_invariants_held": true,
    "dst_summary": "1 design(s), 5000 transitions, 0 invariant violations"
  }
  ```

---

### 2.4 `giftc dst-1000`（1,000 种子确定性故障注入仿真套件）

调用 `gift_runtime_ledger::dst_1000_harness` 执行大规模多节点确定性故障注入仿真（默认 `1,000` 种子 × `64` 步），校验凭证守恒与零双花不变量并输出确定性轨迹摘要。

- **用法**：
  ```bash
  giftc dst-1000 [--seeds <N>] [--steps <M>] [--nodes <K>] [--json]
  ```
- **退出码**：`0`（全部种子通过）、`1`（发现最小反例或违例）、`2`（参数值非法）。

---

### 2.5 `giftc fuzz`（组合与人体工学 `.gift` 源码模糊测试及 3 路预言机）

执行基于确定性 `SplitMix64` 种子的语法引导 `.gift` 源码组合模糊测试器（`combinatorial_fuzzer.rs`），支持 **1,000–2,000+ 用例规模**，覆盖核心算术/循环/记录/枚举/`design` 状态机与人体工学语法糖（`|>`、`|x|`、`A | B`、`when`、`.Variant`、`{ ..base, f: v }`），并强制检验 **3 路预言机**（零 Panic、非法语料 8 前缀证明级拒绝、解析/VM/原生 Rust-0 逐比特等价）。

- **用法**：
  ```bash
  giftc fuzz [--cases <N>] [--seed <S>]
  ```
- **选项**：
  - `--cases <N>`：待生成的确定性 `.gift` 测试用例总数（`usize`）；CLI 默认值 `100`，CI 常规回归门禁推荐 `1000`，深度回归门禁推荐 `2000`。
  - `--seed <S>`：无符号 64 位整数（`u64`）确定性 `SplitMix64` 初始种子；默认值 `0x2026_1125`（十进制 `539365669`）。相同 `(seed, cases)` 保证跨平台生成逐字节一致的语料。
- **退出码**：`0`（`panics_caught == 0` 且 `failures == 0`）、`1`（捕获任何编译器 panic、漏报非法程序或预言机分歧，报告 JSON 输出至 `stdout`）、`2`（非法参数值）。
- **实战示例**：
  ```bash
  # 1,000 用例回归门禁
  giftc fuzz --cases 1000 --seed 20261125

  # 2,000 用例扩展回归门禁
  giftc fuzz --cases 2000 --seed 20261126
  ```
- **输出 Schema**：
  ```json
  {
    "total_cases": 1000,
    "valid_passed": 400,
    "invalid_rejected_with_diag": 600,
    "panics_caught": 0,
    "failures": 0
  }
  ```

---

## 3. 代码质量审计、性能与嵌入式门禁

### 3.1 `giftc audit`（`10,000 bps` Rust 2024 代码质量审计与 Wall 2 证明擦除检测）

联合驱动 `rust_codegen_quality_auditor.rs`（8 项正交代码质量门禁，满分 `10,000 bps`）与 `spine_proof_erasure_bridge.rs`（Stage 5 Wall 2 `GFC1` 证明驱动的受检算术擦除分析器），输出单一 `.gift` 源文件在 Stage 6A 产物上的定量性能、安全性与零开销证明擦除审计报告。

- **用法**：
  ```bash
  giftc audit <file.gift> [--strict]
  ```
- **选项**：
  - `--strict`：严格 CI 门禁模式。当 `quality_score_bps < 10000` 或 `violations` 非空时强制返回退出码 `1`；不带 `--strict` 时只要源码成功编译且无致命错误即返回 `0` 并在 JSON 中报告详细扣分项。
- **8 项 `1,250 bps` 审计维度**：
  1. `forbid_unsafe_present`（头部强制 `#![forbid(unsafe_code)]`）
  2. `zero_unsafe_blocks`（零 `unsafe` 块/函数）
  3. `zero_heap_alloc_on_hot_path`（热路径零 `Box::new`/`Vec::new`/`String::from`/`format!`）
  4. `zero_redundant_clones`（热路径零冗余 `.clone()`）
  5. `zero_dyn_dispatch`（零 `dyn` 虚表派发，全静态单态化）
  6. `zero_nondeterministic_hash`（零 `HashMap`/`HashSet`，仅 `BTreeMap`/`BTreeSet`）
  7. `cache_line_aligned_designs`（`design` 状态结构具备 `#[repr(C)] #[repr(align(64))]`）
  8. `release_profile_lto_fat`（`Cargo.toml` 具备 `opt-level = 3`、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"`）
- **退出码**：`0`（审计完成，且 `--strict` 模式下满足 `quality_score_bps == 10000`）、`1`（编译失败、`--strict` 审计未满 `10,000 bps` 或检测到 `TrustHole`）、`2`（参数错误）。
- **`.gift` 实战示例**：
  ```gift
  // examples/escrow_vault.gift
  module phase_d.vault;

  design Vault {
      state buyer: Int = 1000;
      state escrow: Int = 0;

      on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
          buyer = buyer -? amt;
          escrow = escrow +? amt;
      }

      spec must buyer >= 0;
      spec must escrow >= 0;
      spec conserves buyer + escrow;
  }
  ```
  ```bash
  giftc audit examples/escrow_vault.gift --strict
  ```
- **输出 Schema**：
  ```json
  {
    "ok": true,
    "quality_score_bps": 10000,
    "forbid_unsafe_present": true,
    "zero_unsafe_blocks": true,
    "zero_heap_alloc_on_hot_path": true,
    "zero_redundant_clones": true,
    "zero_dyn_dispatch": true,
    "zero_nondeterministic_hash": true,
    "cache_line_aligned_designs": true,
    "release_profile_lto_fat": true,
    "violations": [],
    "proof_erasure": {
      "total_arith_sites": 2,
      "erased_sites": 2,
      "retained_checked_sites": 0,
      "wall2_certified_designs": 1,
      "erasure_ratio_bps": 10000
    }
  }
  ```

---

### 3.2 `giftc hygiene`（全程序可达性死代码清理与零 `#[allow]` 卫生 Rust 2024 构建器）

调用 `spine_deadcode_hygiene_pass.rs`（`compile_hygienic_workspace_binary_rust0`）对单个或多个 `.gift` 源文件（或目录）执行 Stages 0–5 拓扑编译，随后以 `--entry`（默认 `main`）及全部 `design` 状态机为根集执行确定性传递闭包可达性分析：自动裁剪不可达私有函数（`FnDecl`）、记录类型（`RecordDecl`）与枚举类型（`EnumDecl`），对作用域内未被引用的局部 `let` 绑定执行 `_` 前缀卫生化，并经 `audit_zero_warning_suppression` 强制核验生成的 Rust 2024 代码头部声明 `#![forbid(unsafe_code)]` 且**零 `#[allow(...)]` / `#![allow(...)]` / `todo!()` / `unimplemented!()`**，确保产物可直接零告警通过 `rustc --edition 2024 -C opt-level=3 -D warnings`。

- **用法**：
  ```bash
  giftc hygiene <dir_or_files...> [--entry main] [--out <dir>]
  ```
- **选项**：
  - `<dir_or_files...>`：一个或多个 `.gift` 源文件路径或包含 `.gift` 文件的目录（按相对 POSIX 路径 `BTreeMap` 字典序规范化加载）。
  - `--entry <fn_name>`：全程序可达性传递闭包的根入口函数名；默认值 `main`。
  - `--out <dir>`, `-o <dir>`：可选输出目录。提供该参数时将卫生化后的 Rust 2024 Cargo crate（`Cargo.toml`、`src/lib.rs`、`src/main.rs`）写入目标目录；省略时仅在内存中完成编译与卫生审计并向 `stdout` 输出 JSON 报告。
- **退出码**：`0`（可达性裁剪与零 `#[allow]` 静态卫生审计全部通过，`zero_allow_attributes_verified == true`）、`1`（前端编译/链接失败、触发 `E-CGN-HYGIENE-AUDIT` 卫生违规或 I/O 错误）、`2`（缺少输入路径或非法选项）。
- **实战示例**：
  ```bash
  # 对多文件工作区执行内存级可达性裁剪与零 #[allow] 卫生审计
  giftc hygiene ws/ --entry main

  # 指定多个 .gift 文件并输出零告警 Rust 2024 工程目录
  giftc hygiene ws/types.gift ws/pricing.gift ws/main.gift --entry main --out target/hygienic_rust0
  ```
- **输出 Schema（`HygienePassReport`）**：
  ```json
  {
    "ok": true,
    "entry": "main",
    "out_dir": "target/hygienic_rust0",
    "reachable_functions": ["currency_bonus", "main", "net_settlement"],
    "pruned_dead_functions": ["unused_legacy_helper"],
    "reachable_records": ["Payment"],
    "pruned_dead_records": ["DeprecatedAuditRow"],
    "reachable_enums": ["Currency"],
    "pruned_dead_enums": ["LegacyStatus"],
    "unused_locals_prefixed": 1,
    "zero_allow_attributes_verified": true
  }
  ```

---

### 3.3 `giftc self-host`（零 I/O 旗舰 `examples/blueprints/` 全链路自举验证）

调用 `spine_self_host_suite.rs`（`run_spine_flagship_self_host_suite`），在**零文件系统 I/O**（全部旗舰 `.gift` 语料通过 `include_str!` 静态内嵌于二进制）条件下，对 `examples/blueprints/` 全部 4 份旗舰规范文件与 1 份 v1.0 人体工学语法糖展示程序执行端到端单主干自检：

1. `01_settlement_engine.gift`：结算引擎 6 阶段单主干编译、`10,000 bps` 代码质量审计、`GFTSPAN1`/`GFI1`/`GFC1` 线协议往返与 `gift-vm` 执行。
2. `02_verified_escrow_design.gift`：托管状态机 Stage 5 活体 Wall 2 `GFC1` 零 `TrustHole` 证明 + **5,000 步**（`100` 种子 × `50` 步）`SplitMix64` DST 仿真 + `10,000 bps` 质量审计 + 线协议往返。
3. `03_effectful_audit_pipeline.gift`：带效应行审计管线全阶段单主干核验、静态证据单态化、`10,000 bps` 质量审计与线协议往返。
4. `ergonomic_pipeline_showcase.gift`：Stage 0 人体工学语法糖（`|>`、`|v|`、`.Basic | .Plus`、`.Enterprise`、`{ ..base, tier: .Enterprise }`）全链路降级、`10,000 bps` 质量审计、线协议往返与 `gift-vm` 执行。
5. `04_adversarial_negatives.gift`：对抗性负例集验证，强制至少 `5` 个非法代码块全部以证明级 `UnifiedDiagnostic` 拒绝且零 panic。

- **用法**：
  ```bash
  giftc self-host
  ```
- **选项**：无参数子命令（零外部文件依赖、零网络/系统熵依赖；传入多余位置参数或未知选项时返回退出码 `2`）。
- **退出码**：`0`（`all_passed == true`：全部正向旗舰程序均达到 `quality_score_bps == 10000`、`wire_bundle_roundtrip_ok == true`、Wall 2 与 5,000 步 DST 零违例，且 `negative_blocks_rejected >= 5`，JSON 报告输出至 `stdout`）、`1`（任一旗舰程序或负例断言未通过，诊断与报告输出至 `stderr`）、`2`（传入了非法参数）。
- **输出 Schema（`SpineSelfHostSuiteReport`）**：
  ```json
  {
    "positive_programs": [
      {
        "file_name": "01_settlement_engine.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0", "stage6b_vm"],
        "quality_score_bps": 10000,
        "vm_result": 1025,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "02_verified_escrow_design.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage5_dst", "stage6a_rust0"],
        "quality_score_bps": 10000,
        "vm_result": null,
        "wall2_designs_verified": 1,
        "dst_transitions_verified": 5000,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "03_effectful_audit_pipeline.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0"],
        "quality_score_bps": 10000,
        "vm_result": null,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "ergonomic_pipeline_showcase.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0", "stage6b_vm"],
        "quality_score_bps": 10000,
        "vm_result": 465,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      }
    ],
    "negative_blocks_rejected": 5,
    "all_passed": true
  }
  ```

---

### 3.4 `giftc perf`（活体 `rustc -O3 -D warnings` 1,000,000 步零分配 `step_in_place` 吞吐与守恒验证器）

调用 `spine_live_perf_verifier.rs`（`run_live_1m_zero_alloc_step_benchmark`），将内置规范 `.gift` `design Vault` 状态机与纯结算逻辑（`VAULT_PERF_GIFT_SOURCE`，初始守恒总额 `DEFAULT_INITIAL_BUYER_BALANCE = 1_000_000_000`）经 6 阶段单主干（`spine_build_source`）编译为 `#![forbid(unsafe_code)]` Rust 2024 产物，静态审计 `step_in_place` 热路径零堆分配禁用词（`Vec::`、`Box::`、`String::`、`.to_string()`、`.to_owned()`、`.clone()`、`format!`、`vec![`），随后在独立 RAII 临时目录中调用活体 **`rustc --edition 2024 -C opt-level=3 -D warnings`** 编译为原生基准二进制并实际执行 `iterations` 次（默认 **`1,000,000`** 步）原地状态迁移（`step_in_place`），机械核验以下 5 项硬指标：

1. **热路径零堆分配**：`hot_path_heap_allocations == 0`（静态词法审计 + 运行期 `!core::mem::needs_drop::<VaultState>()` 与 `!core::mem::needs_drop::<VaultEvent>()` 零堆所有权证明）。
2. **64 字节缓存行对齐**：`core::mem::align_of::<VaultState>() == 64`（`#[repr(C)] #[repr(align(64))]`）。
3. **守恒律逐比特精确保持**：`initial_conserved_total == final_conserved_total == 1_000_000_000`（`buyer + escrow` 零漂移，`conservation_held_bit_exact == true`）。
4. **解析闭式预言机一致**：终态 `(buyer, escrow)` 与理论闭式解逐比特一致。
5. **活体 `rustc` 零告警**：`rustc --edition 2024 -C opt-level=3 -D warnings` 退出码为 `0`（`rustc_zero_warnings == true`）。

- **用法**：
  ```bash
  giftc perf [--iterations <N>]
  ```
- **选项**：
  - `--iterations <N>`：正整数（`u64`，`>= 1`）原地 `step_in_place` 状态迁移迭代次数；默认值 `1000000`（1,000,000 步）。
  - `-h`, `--help`：输出 `giftc perf` 用法并退出（退出码 `0`）。
- **退出码**：`0`（`rustc_zero_warnings == true`、`hot_path_heap_allocations == 0`、`state_align_bytes == 64` 且 `conservation_held_bit_exact == true`，JSON 报告输出至 `stdout`）、`1`（单主干编译失败、热路径静态审计违例、活体 `rustc` 编译/运行失败或守恒律违例，错误输出至 `stderr`）、`2`（未知选项、缺少 `--iterations` 参数值或非正整数）。
- **实战示例**：
  ```bash
  # 执行默认 1,000,000 步活体 rustc -O3 -D warnings 零分配吞吐与守恒验证
  giftc perf

  # 本地快速冒烟测试（100,000 步）
  giftc perf --iterations 100000
  ```
- **输出 Schema（`LiveMillionStepPerfReport`）**：
  ```json
  {
    "iterations_executed": 1000000,
    "elapsed_micros": 1842,
    "state_align_bytes": 64,
    "state_size_bytes": 64,
    "hot_path_heap_allocations": 0,
    "initial_conserved_total": 1000000000,
    "final_conserved_total": 1000000000,
    "conservation_held_bit_exact": true,
    "rustc_zero_warnings": true
  }
  ```

---

### 3.5 `giftc nostd-check`（活体 `rustc -O3 -D warnings` `#![no_std]` + `PTR=4 <= 16 KiB` 栈红线与 Rust-0 库验证器）

调用 `spine_nostd_live_verifier.rs`（`verify_live_nostd_and_rust0_source` / `verify_live_nostd_and_rust0_workspace`），对单个或多个 `.gift` 源文件（或包含 `.gift` 文件的目录，按相对 POSIX 路径 `BTreeMap` 字典序规范化加载）执行单主干多目标发射（`spine_multitarget_emitter`），并在独立 RAII 临时目录中对两份产物**同时**调用活体 **`rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`** 进行零错误、零告警静态库编译核验：

1. **Stage 6A `#![forbid(unsafe_code)]` Rust-0 库（`lib.rs`）**：验证零 `unsafe`、零告警编译通过（`rust0_lib_compiled_clean == true`、`forbid_unsafe_verified == true`）。
2. **嵌入式 `#![no_std]` 核心库（`no_std_core.rs`）**：经 `prepare_nostd_lib_for_live_rustc` 保留根部 `#![no_std]` 与 `#![forbid(unsafe_code)]`（并移除宿主机 `--crate-type lib` 不可用的 `#[panic_handler]`），验证在零 `std`/零 `alloc` 下零告警编译通过（`nostd_lib_compiled_clean == true`、`nostd_attribute_verified == true`）。
3. **16 KiB 硬栈红线**：核验 32 位指针模型（`PTR=4`）下的静态最大栈占用 `max_stack_bytes_ptr4 <= 16_384`（`MAX_PTR4_STACK_BYTES = 16_384`，`within_16kib_stack_budget == true`）。

- **用法**：
  ```bash
  giftc nostd-check <file_or_dir...>
  ```
- **参数与选项**：
  - `<file_or_dir...>`：一个或多个 `.gift` 源文件路径，或包含 `.gift` 源文件的目录路径（目录内按相对 POSIX 路径字典序递归采集 `.gift` 文件）。
  - `-h`, `--help`：输出 `giftc nostd-check` 用法并退出（退出码 `0`）。
- **退出码**：`0`（`rust0_lib_compiled_clean && nostd_lib_compiled_clean && forbid_unsafe_verified && nostd_attribute_verified && within_16kib_stack_budget` 全部为 `true`，JSON 报告输出至 `stdout`）、`1`（前端编译失败、活体 `rustc` 报错或产生告警、缺少 `#![no_std]`/`#![forbid(unsafe_code)]`、栈占用超过 `16,384` 字节或 I/O 失败，报告/错误输出至 `stderr`）、`2`（缺少 `<file_or_dir...>` 参数或传入未知选项）。
- **实战示例**：
  ```bash
  giftc nostd-check examples/escrow_vault.gift
  giftc nostd-check ws/types.gift ws/pricing.gift ws/main.gift
  giftc nostd-check src/
  ```
- **输出 Schema（`LiveNoStdVerifyReport`）**：
  ```json
  {
    "project_name": "escrow_vault",
    "rust0_lib_compiled_clean": true,
    "nostd_lib_compiled_clean": true,
    "forbid_unsafe_verified": true,
    "nostd_attribute_verified": true,
    "max_stack_bytes_ptr4": 128,
    "within_16kib_stack_budget": true,
    "diagnostics": []
  }
  ```

---

### 3.6 `giftc cross-crate`（3 引擎跨 Crate 证明与执行等价验证器）

调用 `spine_cross_crate_kernel_bridge.rs`（`verify_three_engine_cross_crate_closure` / `run_cross_crate_differential_batch`），将核心工具链的 3 个独立工作区 crate 与活体原生 Rust 编译器闭环串联，执行端到端证明与逐比特执行等价验证：

1. **`gift-v1-frontend`（6 阶段单主干与线协议）**：执行 Stages 0–6A 完整编译（`build_and_package_wire_bundle`），完成 `GFTSPAN1`、`GFI1` 与 `GFC1` 二进制线协议封包与往返解码校验（`gfc1_wire_envelope_verified == true`），并经 `spine_stage5_verify::verify_program_spine` 生成守恒律与非负性验证条件。
2. **`gift-kernel-checker`（活体 Wall 2 `GFC1 v2` 证明内核）**：将每个 `design` 状态机与顶层 `spec` 的守恒证明 DAG 送入独立可信计算基 `gift_kernel_checker::verify_gfc1_proof`，严格拒绝任何 `GfcRule::TrustHole`（`wall2_kernel_proofs_verified >= 0`）。
3. **`gift-vm` 寄存器字节码 VM × `spine_stage6_vm` × 活体 `rustc -O3 -D warnings`（3 引擎逐比特等价）**：
   - **引擎 1（`gift-vm` crate）**：通过 `lower_main_to_vm` 构造 `Gfvm1Module` 并在 `gift_vm::vm_run`（加权燃料预算 `100,000`）上求值，得到 `gift_vm_crate_value`。
   - **引擎 2（`spine_stage6_vm`）**：通过 `spine_run_source` 在静态 `wcf_upper` 燃料上界内求值，得到 `spine_vm_value`。
   - **引擎 3（活体原生 `rustc`）**：在独立 RAII 临时目录中调用 `rustc --edition 2024 -C opt-level=3 -D warnings` 编译 Stage 6A `#![forbid(unsafe_code)]` Rust-0 产物并运行原生二进制，得到 `native_rustc_value`。
   - 强制断言 `gift_vm_crate_value == spine_vm_value == native_rustc_value`（`three_engine_bit_exact == true`）。

- **用法**：
  ```bash
  giftc cross-crate [<file.gift> | --batch <N>] [--entry main]
  ```
- **参数与选项**：
  - `<file.gift>`：单文件验证模式。读取指定 `.gift` 源文件并对其执行完整 3 引擎跨 Crate 证明与执行等价验证（与 `--batch` 互斥）。
  - `--batch <N>`：确定性批量差分验证模式。使用固定 `SplitMix64` 种子自动生成 `N`（正整数 `usize`，`>= 1`）个同时包含守恒 `design` 状态机与可执行结算 `fn main() -> Int` 的 `.gift` 程序，并逐一验证 3 引擎闭环等价（与 `<file.gift>` 互斥；省略 `<file.gift>` 与 `--batch` 时默认使用内置基准或批处理门禁）。
  - `--entry <fn_name>`：单文件模式下待比对的入口函数名（合法 ASCII Rust 标识符）；默认值 `main`。
  - `-h`, `--help`：输出 `giftc cross-crate` 用法并退出（退出码 `0`）。
- **退出码**：`0`（单文件模式下 `gfc1_wire_envelope_verified == true` 且 `three_engine_bit_exact == true`，或 `--batch <N>` 模式下 `N/N` 全部逐比特等价且零 Wall 2 失败，JSON 回执输出至 `stdout`）、`1`（前端编译失败、线协议往返失败、Wall 2 `GFC1` 证明核验拒绝、活体 `rustc` 报错/告警或 3 引擎输出分歧，错误输出至 `stderr`）、`2`（`<file.gift>` 与 `--batch` 同时传入、缺少必填参数值、`--batch` 非正整数、`--entry` 非法标识符或未知选项）。
- **实战示例**：
  ```bash
  giftc cross-crate examples/blueprints/settlement_engine.gift
  giftc cross-crate examples/settlement_vault.gift --entry settle_batch
  giftc cross-crate --batch 20
  ```
- **输出 Schema（单文件模式：`CrossCrateVerificationReceipt`）**：
  ```json
  {
    "program_name": "settlement_vault",
    "spine_stages_passed": [
      "stage0_desugar",
      "stage1_2_cst_hir",
      "stage3_thir",
      "stage4_mir",
      "stage5_verify",
      "stage6a_rust0",
      "stage6b_vm"
    ],
    "wall2_kernel_proofs_verified": 1,
    "gfc1_wire_envelope_verified": true,
    "gift_vm_crate_value": 1025,
    "spine_vm_value": 1025,
    "native_rustc_value": 1025,
    "three_engine_bit_exact": true
  }
  ```
- **输出 Schema（批量模式：`--batch <N>`）**：
  ```json
  {
    "ok": true,
    "batch_count": 20,
    "passed_count": 20,
    "all_three_engine_bit_exact": true,
    "total_wall2_kernel_proofs_verified": 20,
    "receipts": [
      {
        "program_name": "cc_batch_20261125_0",
        "spine_stages_passed": [
          "stage0_desugar",
          "stage1_2_cst_hir",
          "stage3_thir",
          "stage4_mir",
          "stage5_verify",
          "stage6a_rust0",
          "stage6b_vm"
        ],
        "wall2_kernel_proofs_verified": 1,
        "gfc1_wire_envelope_verified": true,
        "gift_vm_crate_value": 4812,
        "spine_vm_value": 4812,
        "native_rustc_value": 4812,
        "three_engine_bit_exact": true
      }
    ]
  }
  ```

---

### 3.7 `giftc bitwidth`（N 元紧凑位宽综合与活体 `rustc` 布局核验）

从 `.gift` 源码中的 `always`/`keep`/`never` 区间不变式推导最小精确 Rust 整数位宽（`u8..i128`），发射零填充 `#[repr(C)]` 结构体并调用活体 `rustc -O3 -D warnings` 实测 `size_of` 与内存压缩率。

- **用法**：
  ```bash
  giftc bitwidth <file.gift>
  ```
- **退出码**：`0`（向 `stdout` 输出位宽核验 JSON）、`1`（文件读取或位宽综合/核验失败）、`2`（缺少 `<file.gift>`）。

---

### 3.8 `giftc pareto`（证明级帕累托支配核验）

无参运行规范 P-1 前端（`22` 关键字 `16+4+2` 预算与文法产生式计数）闭环校验与位宽帕累托压缩核验，向 `stdout` 输出结构化 JSON 报告。

- **用法**：
  ```bash
  giftc pareto
  ```
- **退出码**：`0`（核验通过）、`1`（P-1 校验或位宽综合失败）、`2`（传入了多余位置参数）。

---

## 4. 基准评测、P-1 规范检查、图谱与 AI 辅助工具

### 4.1 `giftc eval-50`（Gift-Eval-50 50 题基准清单审计）

读取并验证 `tests/eval/gift_eval_50_manifest.json`（或指定清单路径）的全部 50 题结构元数据、领域配额、DST 种子下限与分层统计。

- **用法**：
  ```bash
  giftc eval-50 [<manifest.json>] [--manifest <path>] [--json]
  ```
- **退出码**：`0`（50 题配额与元数据零错误）、`1`（配额不匹配或元数据缺项）、`2`（参数或 JSON 解析错误）。

---

### 4.2 `giftc mutation-gate`（TCB 针对性变异测试门禁策略）

输出并评估 TCB 针对性变异测试默认规范（85% 击杀率下限）为结构化 JSON。

- **用法**：
  ```bash
  giftc mutation-gate
  ```
- **退出码**：`0`（成功输出策略 JSON）、`1`（序列化失败）。

---

### 4.3 `giftc ai-skeleton`（Token 有界 AI 符号与契约骨架生成）

按 `--max-tokens`（默认 `512`）预算提取 `.gift` 源码的紧凑符号与契约骨架摘要 JSON，供外部 Agent 与 LLM 低成本检索。

- **用法**：
  ```bash
  giftc ai-skeleton [--max-tokens <N>] <file.gift>
  ```
- **退出码**：`0`（生成成功）、`1`（文件读取失败）、`2`（缺少 `<file.gift>`）。

---

### 4.4 `giftc test-doc`（可执行文档测试块提取器）

从 `.gift` 源文件的 `///` 文档注释或 `.md` 文档中的 `gift` 围栏代码块提取可执行文档测试块，以 JSON 输出。

- **用法**：
  ```bash
  giftc test-doc <file.gift|file.md>
  ```
- **退出码**：`0`（提取成功）、`1`（读取或语法解析失败）。

---

### 4.5 `giftc p1-canonical`（规范 P-1 前端端到端检查）

直接调用 `P1CanonicalFrontend` 对文件或 `--inline` 源码执行 P-1 表层校验、词法/CST/HIR/MIR 栈字节统计与 Wall 2 标记核验。

- **用法**：
  ```bash
  giftc p1-canonical <file.gift> [--json]
  giftc p1-canonical --inline <source> [--json]
  ```
- **退出码**：`0`（零诊断通过）、`1`（存在 P-1 诊断错误）、`2`（参数或文件读取错误）。

---

### 4.6 `giftc p1-atlas`（P-1 24 图工程图谱与 HTML5 Atlas 投影）

调用 `project_p1_source_to_engineering_atlas` 将 P-1 源码投影为 24 张工程图 SVG、JSON 索引与自包含 HTML5 Engineering Atlas，并按 Zone A/B/C 汇总分布。

- **用法**：
  ```bash
  giftc p1-atlas <file.gift> [--out <dir> | -o <dir>] [--json]
  giftc p1-atlas --inline <source> [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（投影成功）、`1`（P-1 源码错误）、`2`（参数或 I/O 错误）。

---

## 5. CI/CD 生产集成示例

### 5.1 GitHub Actions 完整安全与合规门禁

```yaml
name: Gift v1.0 Engineering, Codegen Quality & Security Gate

on:
  push:
    branches: [main]
  pull_request:

jobs:
  gift-verify-pipeline:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: 1. Toolchain 7-Crate & Zero-I/O Flagship Self-Host Verification
        run: |
          giftc doctor
          giftc self-host

      - name: 2. Canonical Format & Workspace Lock Check
        run: |
          for f in $(find src examples -name '*.gift' | sort); do
            giftc fmt "$f" --check
          done
          test -f gift.toml && giftc workspace gift.toml || true

      - name: 3. Deep 6-Pass Static Analysis (SARIF 2.1.0) & Multi-File Workspace Check
        run: |
          mkdir -p reports/sarif
          giftc check src/main.gift --deep --sarif > reports/sarif/main.sarif.json
          giftc workspace check src/

      - name: 4. Upload SARIF to GitHub Code Scanning
        if: always()
        uses: github/codeql-action/upload-sarif@v3
        with:
          sarif_file: reports/sarif/main.sarif.json

      - name: 5. 10,000 bps Rust 2024 Codegen Quality & Wall 2 Proof-Erasure Audit
        run: giftc audit src/main.gift --strict

      - name: 6. Wall 2 Static Proof + 5,000-Step Design DST
        run: giftc dst src/main.gift --seeds 100 --steps 50

      - name: 7. 1,000-Case Combinatorial & Ergonomic 3-Way Oracle Fuzz Gate
        run: giftc fuzz --cases 1000 --seed 20261125

      - name: 8. Multi-Target, Live no_std <= 16 KiB, 1M-Step Zero-Alloc Perf & Repro Attestation
        run: |
          giftc multitarget src/main.gift --out target/gift_multitarget
          giftc nostd-check src/
          giftc perf --iterations 1000000
          giftc cross-crate --batch 20
          giftc workspace build src/ --out target/gift_rust0
          giftc hygiene src/ --entry main --out target/gift_hygienic_rust0
          giftc repro . --epoch "${SOURCE_DATE_EPOCH:-1764000000}" > reports/repro_attestation.json

      - name: 9. 24-Diagram Engineering Atlas & Zero-Drift Docs Sync
        run: giftc docs-sync . --out docs/generated
```

### 5.2 本地 Git `pre-commit` 快速门禁钩子

```bash
#!/usr/bin/env bash
set -euo pipefail

STAGED_GIFT=$(git diff --cached --name-only --diff-filter=ACM | grep '\.gift$' || true)
[ -z "$STAGED_GIFT" ] && exit 0

for file in $STAGED_GIFT; do
  giftc fmt "$file" --check
  giftc spine check "$file" >/dev/null
  giftc audit "$file" --strict >/dev/null
done
```

---

## 6. 规范交叉引用

- 返回 CLI 总纲：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)
- 架构与验证规范：[`SINGLE_SPINE_COMPILER_SPEC.md`](../../architecture/SINGLE_SPINE_COMPILER_SPEC.md) · [`ARCHITECTURE_STANDARD.md`](../../architecture/ARCHITECTURE_STANDARD.md)
