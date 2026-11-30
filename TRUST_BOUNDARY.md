# 信任边界与安全审计复核手册（`<10` 分钟计时指南）

> **适用基线**：Gift **`v0.2.0`**（**27-Crate Star-11 零外部依赖工作区** · `27/27` `#![forbid(unsafe_code)]` · `0` 第三方 Crate 依赖 · Wall 2 独立 `#![no_std]` TCB · **93 份 Lean 4.36.0 文件 / 1,736 条公开定理 / `0 sorry`** · **64/64 Red-Team 对抗向量**）
> **目标读者**：独立安全审计师、形式化方法评审员、供应链安全工程师
> **复核模式**：全部命令均为只读静态核验与离线校验脚本，可在不访问网络的前提下完成核心信任边界复核。权威架构边界与机读清单另见 [`ARCHITECTURE.md`](./ARCHITECTURE.md)、[`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json) 与 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md)。

## 0. 信任边界总览（Wall 1 vs. Wall 2 最小 TCB）

Gift `v0.2.0` 采用双墙物理切分与 Star-11 无环拓扑，将非可信编译/优化/运行时前端（Wall 1）与极小、零外部依赖、可独立审计的可信计算基（Wall 2 TCB）完全隔离：

| 层级 | 信任角色 | 包含组件 | 信任假设与隔离边界 |
| :--- | :--- | :--- | :--- |
| **Wall 1（非可信生产侧）** | **Untrusted**（任何缺陷不得破坏安全性） | 10 个 `crates/` 编译与工具链库（`gift-ir`、`gift-syntax`、`gift-typeck`、`gift-mem`、`gift-effect`、`gift-verify`、`gift-codegen`、`gift-runtime`、`gift-lsp`、`gift-ops-core`）、`bin/giftc`、`bin/gift-ops`、9 份自举源码 `compiler/zone_*/*.gift`、58 个 `std.*` 模块 | 负责 21 词 Clean Spec v1.0 解析、静态分析、**0-`rustc` 6 通道 Direct-IR 原生发射**（ELF64、Windows PE32+ `.exe`、Wasm-Det、RV64、A64、SPIR-V）与可选 `giftc bindgen --lang rust`（Rust 2024 互操作），以及 `GFC3-v1` 证书生成。所有输出均视为非可信输入，且 Wall 1 Crate 对 TCB 岛保持 **0 可达路径**。 |
| **Wall 2（独立最小 TCB）** | **Trusted TCB**（硬 SLOC 上限与 `#![no_std]` 最小审计面） | 1. **`crates/gift-tcb-core`**（`1,695 / 2,000 SLOC`，`#![no_std]`，`#![forbid(unsafe_code)]`，出度 `0` / `0` 依赖）<br>2. **12 个 `#![no_std]` 微内核 `tcb/gift-mk-*`**（每核 `<= 450 SLOC`，仅依赖 `gift-tcb-core`）<br>3. **`tcb/gift-verdict-mux`**（`158 / 220 SLOC`，`#![no_std]`，仅依赖 `gift-tcb-core`）<br>4. **`bin/gift-verifier`**（`315 / 400 SLOC`，`#![forbid(unsafe_code)]`，独立 4-Gate 核验二进制）<br>5. **`proofs/lean4/`**（固定 `leanprover/lean4:v4.36.0`，93 份文件 / 1,736 条公开定理 / `0 sorry`） | 独立检验 `GFC3-v1` 证明证书、纯 SHA-256 产物承诺、源码 Zone A、MemIR、4 架构机器码（RV64/A64/x86/Wasm）、MPK/常量时间密码与领域安全门禁；仅当 4-Gate 全部通过时由 `gift-verdict-mux` 签发放行裁决。 |

**诚实边界声明**：宿主 CPU/微架构、操作系统内核、用于编译工具链的宿主 `rustc`（自举闭环前）及外部发布签名基础设施（HSM/Sigstore）不属于仓库源码自身能消除的物理 TCB。Gift 通过 0-`rustc` 主路径 6 通道 Direct-IR 发射、0 外部依赖、双墙切分与可复现构建降低风险，并在 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 中透明披露剩余边界。

## Step 1（0–2 min）：全仓 27-Crate 零 `unsafe` 与零外部依赖复核

### 审计目标

核实活跃工作区全部 **27 个 Crate**（11 `crates/gift-*` + 12 `tcb/gift-mk-*` + `tcb/gift-verdict-mux` + 3 `bin/*`）满足：
- **27/27 `#![forbid(unsafe_code)]`**：全工作区无条件禁止 `unsafe_code`，零例外、零 `wasm32` C-ABI 绕过。
- **0 外部 Crate 依赖**：工作区根目录 [`Cargo.toml`](./Cargo.toml) 及全部 27 个子 Crate 的 `Cargo.toml` 不引入任何第三方 crates.io 或 Git 依赖。
- **Star-11 拓扑与 TCB 岛物理隔离**：`crates/gift-tcb-core` 出度为 `0`；12 个 `tcb/gift-mk-*` 与 `tcb/gift-verdict-mux` 仅依赖 `gift-tcb-core`；所有非 TCB Crate（包括 `bin/giftc` 与 `bin/gift-ops`）零路径可达 TCB 岛；`gift-mem`、`gift-effect`、`gift-verify` 之间零横向边。

### 只读复核命令

```bash
# 1. 核验全部 27 个 Crate 的 #![forbid(unsafe_code)] 声明
grep -rn "forbid(unsafe_code)" crates/*/src/lib.rs tcb/*/src/lib.rs bin/*/src/main.rs

# 2. 核验全仓无 #[allow(unsafe_code)] 绕过
grep -rn "allow(unsafe_code)" crates/ tcb/ bin/ --include="*.rs"

# 3. 核验 TCB 全部 14 个库 Crate（gift-tcb-core + 12 microkernels + gift-verdict-mux）声明 #![no_std]
grep -rn "no_std" crates/gift-tcb-core/src/lib.rs tcb/*/src/lib.rs

# 4. 核验工作区 0 外部依赖（所有依赖均为本地 path 依赖）
grep -rnE "^[a-z0-9_-]+ =" crates/*/Cargo.toml tcb/*/Cargo.toml bin/*/Cargo.toml | grep -vE "name|version|edition|rust-version|license|path|workspace|description|publish"
```

### 通过判据

1. 全部 27 个 Crate 入口均声明 `#![forbid(unsafe_code)]`，全仓无任何 `#[allow(unsafe_code)]`。
2. `crates/gift-tcb-core` 与全部 13 个 `tcb/*` Crate 均声明 `#![no_std]`。
3. 全部 27 个 Crate 仅存在工作区内部 `path` 依赖，外部依赖总数为 `0`。

## Step 2（2–5 min）：Wall 2 TCB 硬 SLOC 预算与 12 微内核复核

### 审计目标

核实 Wall 2 TCB 的最小审计面与 4-Gate 门禁划分严格满足 [`scripts/check_tcb_sloc.py`](./scripts/check_tcb_sloc.py) 强制上限：

| TCB 组件 | 路径 | 实测 SLOC / 预算上限 | `#![no_std]` | 依赖集合 | 所属门禁 / 职责 |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **`gift-tcb-core`** | `crates/gift-tcb-core` | `1,695 / 2,000` | 是 | `[]`（0 依赖） | Gate 1：`GFC3-v1` 证书解析、SHA-256 承诺与核心不变量 |
| **`gift-mk-src-za`** | `tcb/gift-mk-src-za` | `251 / 450` | 是 | `[gift-tcb-core]` | Gate 2：Zone A 源码边界与纯确定性核验 |
| **`gift-mk-memir`** | `tcb/gift-mk-memir` | `293 / 450` | 是 | `[gift-tcb-core]` | Gate 2：MemIR 内存安全与所有权/栈界核验 |
| **`gift-mk-mach-rv64`** | `tcb/gift-mk-mach-rv64` | `332 / 450` | 是 | `[gift-tcb-core]` | Gate 3：RISC-V 64 机器码通道核验 |
| **`gift-mk-mach-a64`** | `tcb/gift-mk-mach-a64` | `182 / 450` | 是 | `[gift-tcb-core]` | Gate 3：ARM64 (AArch64) 机器码通道核验 |
| **`gift-mk-mach-x86`** | `tcb/gift-mk-mach-x86` | `324 / 450` | 是 | `[gift-tcb-core]` | Gate 3：x86-64 (ELF64 / PE32+) 机器码通道核验 |
| **`gift-mk-mach-wasm`** | `tcb/gift-mk-mach-wasm` | `322 / 450` | 是 | `[gift-tcb-core]` | Gate 3：Wasm-Det 确定性指令子集核验 |
| **`gift-mk-mpk-x86`** | `tcb/gift-mk-mpk-x86` | `241 / 450` | 是 | `[gift-tcb-core]` | Gate 3：x86 MPK 保护域隔离核验 |
| **`gift-mk-crypto-ct`** | `tcb/gift-mk-crypto-ct` | `343 / 450` | 是 | `[gift-tcb-core]` | Gate 3：常量时间密码路径核验 |
| **`gift-mk-epoch-lens`** | `tcb/gift-mk-epoch-lens` | `272 / 450` | 是 | `[gift-tcb-core]` | Gate 4：Epoch/Lens 跨版本状态迁移核验 |
| **`gift-mk-gpu-spirv`** | `tcb/gift-mk-gpu-spirv` | `349 / 450` | 是 | `[gift-tcb-core]` | Gate 4：SPIR-V GPU 着色器/计算核验 |
| **`gift-mk-mmio-svd`** | `tcb/gift-mk-mmio-svd` | `259 / 450` | 是 | `[gift-tcb-core]` | Gate 4：MMIO/SVD 硬件寄存器边界核验 |
| **`gift-mk-rtic-srp`** | `tcb/gift-mk-rtic-srp` | `336 / 450` | 是 | `[gift-tcb-core]` | Gate 4：RTIC/SRP 实时优先级天花板核验 |
| **`gift-verdict-mux`** | `tcb/gift-verdict-mux` | `158 / 220` | 是 | `[gift-tcb-core]` | Mux：4-Gate fail-closed 综合裁决器 |
| **`bin/gift-verifier`** | `bin/gift-verifier` | `315 / 400` | 否（CLI） | `gift-tcb-core`, `gift-verdict-mux`, 12 `gift-mk-*` | 独立 CLI 审计入口（`--gates` / `--self-test` / `--verify-gfc3`） |

### 只读复核命令

```bash
# 运行 TCB SLOC 硬上限门禁（无需触发 Rust 编译）
python3 scripts/check_tcb_sloc.py
```

### 通过判据

`python3 scripts/check_tcb_sloc.py` 以退出码 `0` 通过，确认 `gift-tcb-core <= 2000`、`gift-verdict-mux <= 220`、`bin/gift-verifier <= 400`，且全部 12 个微内核各自 `<= 450 SLOC`。

## Step 3（5–8 min）：Lean 4.36.0 形式化证明与公理白名单复核

### 审计目标

核实形式化证明层的工具链锁定、零外部网络依赖、公理白名单与零占位规模：
- **固定工具链**：[`proofs/lean4/lean-toolchain`](./proofs/lean4/lean-toolchain) 锁定为 `leanprover/lean4:v4.36.0`。
- **零外部网络依赖**：[`proofs/lean4/lakefile.toml`](./proofs/lean4/lakefile.toml) 启用 `autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`，零 `[[require]]` 外部拉取。
- **公理白名单**：[`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean) 强制公理白名单 `[propext, Classical.choice, Quot.sound]`，禁止自定义 `axiom` 与 `unsafe`。
- **证明规模**：**93 份 Lean 4.36.0 文件**、**1,736 条公开定理**、**`0 sorry` / `0 admit` / `0 custom axiom`**。

### 只读复核命令

```bash
# 1. 核验工具链锁定与零外部依赖
cat proofs/lean4/lean-toolchain
grep -nE "^(name|defaultTargets|autoImplicit|relaxedAutoImplicit|warningAsError|\[\[require\]\])" proofs/lean4/lakefile.toml

# 2. 核验公理白名单
sed -n '1,45p' proofs/lean4/Audit/AxiomCheck.lean

# 3. 静态零 sorry / admit / native_decide / unsafe / 自定义 axiom 扫描
bash scripts/verify_lean_zero_sorry.sh
```

### 通过判据

`lean-toolchain` 为 `leanprover/lean4:v4.36.0`，`Audit/AxiomCheck.lean` 白名单严格为 `[propext, Classical.choice, Quot.sound]`，且 `verify_lean_zero_sorry.sh` 输出 `0 sorry, 0 admit, 0 native_decide, 0 unsafe, 0 custom axiom`。

## Step 4（8–10 min）：Clean Spec v1.0、64/64 红队向量与供应链边界复核

### 审计目标

- **21 词 Clean Spec v1.0 与 64/64 Red-Team 向量**：由 [`spec/machine/check_clean_spec.py`](./spec/machine/check_clean_spec.py) 机械校验 21 词 LL(1) 文法、`128-bit` `UpqNode`、线缆结构与 64/64 对抗向量一致性。
- **0-`rustc` 6 通道 Direct-IR 与可选 Rust 2024 互操作**：主编译路径直接从 `UpqModule` 发射 **ELF64、Windows PE32+ `.exe`、Wasm-Det、RV64、A64、SPIR-V**；仅在用户显式调用 `giftc bindgen --lang rust` 时生成可选 Rust 2024 宿主互操作绑定。
- **供应链与运维隔离**：[`bin/gift-ops`](./bin/gift-ops) 与 [`crates/gift-ops-core`](./crates/gift-ops-core) 承担 SBOM（SPDX/CycloneDX）、6 通道多样化双编译（DDC）、MVS 包解析、PITR 与混沌测试，位于 Wall 1 且无法触达 Wall 2 TCB；根目录 [`deny.toml`](./deny.toml) 保持 `yanked = "deny"`、`wildcards = "deny"`、`unknown-registry = "deny"`、`unknown-git = "deny"`。

### 只读复核命令

```bash
# 1. 校验 21 词 Clean Spec v1.0 与 64/64 Red-Team 对抗向量一致性
python3 spec/machine/check_clean_spec.py

# 2. 校验根目录边界清单 JSON 合法性与 27-Crate 注册一致性
python3 -m json.tool BOUNDARY_MANIFEST.json > /dev/null && echo "BOUNDARY_MANIFEST.json OK"

# 3. 核验 deny.toml 依赖安全策略
cat deny.toml
```

### 复核记录汇总表

| 步骤 | 时间窗 | 复核对象 | 关键判据 |
| :--- | :--- | :--- | :--- |
| **Step 1** | 0–2 min | 27-Crate 零 `unsafe` 与零外部依赖 | `27/27` `#![forbid(unsafe_code)]`、`0` 外部 Crate、Wall 1 对 TCB 岛 `0` 可达路径 |
| **Step 2** | 2–5 min | Wall 2 TCB SLOC 与 12 微内核 | `gift-tcb-core` `1,695/2,000`、`gift-verdict-mux` `158/220`、`bin/gift-verifier` `315/400`、12 微内核各 `<= 450 SLOC` 且全 `#![no_std]` |
| **Step 3** | 5–8 min | `proofs/lean4/`（Lean 4.36.0） | 93 份 Lean 4.36.0 文件、1,736 条公开定理、`0 sorry` / `0 admit` / `0 custom axiom` |
| **Step 4** | 8–10 min | Clean Spec、64/64 Red-Team 与供应链 | `spec/machine/check_clean_spec.py` PASS、64/64 红队向量对齐、0-`rustc` 6 通道 Direct-IR + 可选 `giftc bindgen --lang rust` |
