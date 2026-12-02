> **语言**: [English](../../../BENCHMARKS.md) | **简体中文**

# Gift 已验证体积占用与可复现基准测试（`v0.2.0`）

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`BENCHMARKS.md`](../../../BENCHMARKS.md)。如存在表述差异，以规范性英文原件为准。

本文档记录 Gift 工作区**可复现的 `v0.2.0` 二进制体积占用、基线跨目标验证结果与计时命令**。为避免分散冲突的统计表：
- **实时 Crate 拓扑、外部依赖与 Wall-2 TCB SLOC**：自动生成于 [`SYSTEM_SNAPSHOT.md`](../../generated/SYSTEM_SNAPSHOT.md#workspace-topology)。
- **12 遍中端流水线与目标对比**：规范维护于 [`docs/architecture/README.md`](../../architecture/README.md) 与 [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#3-unified-single-entry-passmanager--middle-end-wheels-gift-ir)。

---

## 1. 已记录的 `--no-default-features` 发布版二进制体积

以下为 Wall 1 默认启用工业特性之前的历史体积记录。请使用下方命令测量当前检出版本，并连同修订号、目标平台、构建配置与解析后的特性一并记录。[构建配置](../../reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep)

| 测量产物（`--no-default-features`） | 已记录发布版体积 | 配置说明与权威指针 |
| :--- | ---: | :--- |
| **`target/release/giftc`** | **~1.9 MB** | 历史编译器/运行时/bindgen 基线。[当前工作区快照](../../generated/SYSTEM_SNAPSHOT.md) |
| **`target/release/gift-verifier`** | **~501 KB** | 气隙隔离的 Wall-2 独立可信计算基（TCB）验证器（全配置 `0` 外部 crate；15/15 SLOC 预算；`--self-test` 接入 12 个真实微内核；[`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)）。 |
| **`target/release/gift-ops`** | **~667 KB** | 独立 Day-2 SRE 运维/SBOM/DDC 二进制基线（`GFTREC01`、`/metrics`、`/livez`/`/readyz`、`doctor`；`GAP-V3-04` 范围见 [`CLI_REFERENCE.md`](../../reference/CLI_REFERENCE.md)）。 |

> 默认构建（`cargo build --release --locked -p giftc`）包含 Wall 1 受 feature gate 控制的工业级依赖（`cranelift-*`、`wasm-*`、`egg`、`blake3`、`clap`、`miette`、`serde`、`lsp-types`）；`gift-verifier` 在所有配置下均严格保持零外部依赖。

---

## 2. 已验证基线实时执行与确定性矩阵

- **跨目标示范验证（`scripts/verify_cross_target_live.py`）**：**6/6** `examples/v1_showcase/*.gift`（`01_payment_ledger`、`02_fib_compute`、`03_outcome4_async`、`04_ct_mac`、链接 `std.core.{math,num}` 且含 `9/17` tree-shaking 的 `05_multifile_stdlib_app`、`06_crypto_ledger_e2e`）达成 **61/61 项跨目标实时检查 PASS**，涵盖：
  - 实时原生 Linux x86-64 ELF64 执行、实时 Node Wasm32 `WebAssembly.instantiate` 执行与实时 `rustc -O3 -D warnings` Rust-0 执行；
  - Cranelift ELF64 目标文件、AArch64 ELF64、RISC-V 64 ELF64、Mach-O64 临时 SHA-256 `LC_CODE_SIGNATURE` 与 PE32+ 二进制格式验证；
  - Wall-2 `GFC3-v1` 证书验证 + **`10,168/10,168`** 穷举 1-bit 篡改拒绝。
- **Stage-1/Stage-2 自举（`scripts/verify_bootstrap.py`）**：**10/10** `compiler/**/*.gift` 模块通过 `giftc check`；`compiler/bootstrap_driver.gift` 在原生 `elf64`、`rust0`、Node `wasm` 与 `UpqVm` 四个目标上达成一致的确定性裁决 **`108`**，并在 `elf64`、`wasm`、`gfc3` 与 `rust0` 上实现位精确的 **Pass 1 == Pass 2 SHA-256** 可复现性。
- **Lean 4.36.0 形式化内核（`proofs/lean4/`）**：**95** 个模块、**1,820** 条定理（**1,771** 条公共 + **49** 条私有；`lake build` **193** 项作业，`lake exe axiom-check` **27,337** 条声明，`0 sorry`，`0` 自定义 `axiom`），覆盖 L1 抽象模型 + L2 线协议/IR 精化（`Gfc3WireRefinement.lean`、`BackendBisimulation.lean`）。

---

## 3. 可复现基准测试与检查命令

```sh
# 1. Measure release binary sizes with defaults disabled for the selected packages
cargo build --release --locked --no-default-features -p giftc -p gift-verifier -p gift-ops
ls -lh target/release/giftc* target/release/gift-verifier* target/release/gift-ops*

# 2. Inspect compiler IR and optimization counters, including Wall 1 range records
cargo run --release --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift

# 3. Verify 0-diff optimization equivalence on UpqVm and emit native/wasm/rust0 artifacts
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.out --verify-diff
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm --verify-diff

# 4. Run the full 61/61 live cross-target showcase matrix and Stage-1/Stage-2 bootstrap check
python3 -B scripts/verify_cross_target_live.py
python3 -B scripts/verify_bootstrap.py
```

跨目标机械验证闸门（`--verify-diff`、`audit_rust0_masterpiece == 10_000`、`validate_wasm_binary`）参见 [`MULTI_TARGET_CODEGEN_STANDARD.md §8`](../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md#8-unified-mechanical-verification-gate-matrix) 与 [`scripts/README.md`](../../../scripts/README.md)。

进行性能对比时，须固定修订号、机器与目标平台、编译器及选项、工作负载、预热次数、样本数与统计量；比较速度前须验证最终值并单独记录可观测效应；声明分配、栈占用与产物大小是实测、推导还是夹具输入，并给出单位与方法。手写对照可用于隔离单一设计决策，而编译器性能宣称必须附带生成的产物及所宣称目标上的等价执行证据。[Rust-0 证据边界](../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)
