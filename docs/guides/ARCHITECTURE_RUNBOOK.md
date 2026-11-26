# Gift 架构运行与运维手册

本文档为 Gift 11-Crate 工具链与运行时的日常工程验证、核心二进制入口、Day-2 生产运维灾备及 `SPEC-M6` Wasm 客户端集成提供标准化操作指南。

> **工作区拓扑权威引用**：本手册不重复维护工作区 Crate 清单与依赖图。当前 11-Crate 工作区的机器可读成员定义见根目录 [`Cargo.toml`](../../Cargo.toml)，分层架构与有向无环图（DAG）约束见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)。

## 1. 全量验证、受限容器串行模式与 Windows 打包卫生

### 1.1 标准全量验证流程

```bash
# 1. 快速静态 SSOT 与文档卫生门禁
python3 scripts/check_ssot.py

# 2. 刷新 docs/generated 只读投影并校验 BLAKE3 同步锁
cargo run --offline -p gift-cli --bin giftc -- docs-sync . --out docs/generated
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .

# 3. 一键全量验证（SSOT 静态门禁 + Rust 工作区 + Wasm 体积预算 + Lean 4 证明与公理检查）
just verify
```

### 1.2 受限容器 `--serial` 串行模式

在容器内存受限（如 `<= 4 GiB`）或低核数沙箱环境中，**必须（MUST）** 启用单作业串行限流并复用单一共享构建缓存目录：

```bash
export CARGO_BUILD_JOBS=1
export RUST_TEST_THREADS=1
cargo test --workspace --locked --jobs 1 -- --test-threads=1
```

### 1.3 Windows 打包与跨平台归档卫生

- 所有活跃源码、文档与夹具路径 **必须（MUST）** 为纯 ASCII 字符，规避 Windows 保留设备名（`CON`/`PRN`/`AUX`/`NUL` 等），统一采用 `LF` 换行符（由 `.gitattributes` 强制约束）。
- 分发归档 **严禁（MUST NOT）** 包含 `target/`、`.gift_cache/`、`.DS_Store` 或未追踪临时文件。

## 2. `giftc` 与 `gift-verifier` 运行入口

- **`giftc`（`crates/gift-cli/`）**：统一编译器与工具链入口，支持 `check`、`build`、`run`、`fmt`、`doctor`、`docs-sync` 等子命令（完整参考见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）。
- **`gift-verifier`（`crates/gift-verifier/`）**：独立 Wall 2 最小可信计算基（3 依赖），失效封闭地复核最终 `Rust-0` 源码与 `GFC1` 证明证书；生产 CI 流水线应当将编译阶段与独立复核阶段物理隔离。

## 3. Day-2 `gift-ops` SRE 与灾备原语

- **隔离控制面探针（`control_plane_rt`）**：独立线程池暴露 `/livez`（死锁看门狗）、`/readyz`（配置、纪元兼容、`recovery_gate == 'OPEN'` 与非排空态联合检查）及有界基数 `/metrics`。
- **GDPR 合规 PITR 灾备门禁**：恢复实例默认锁定于 `PENDING_SHRED_REPLAY`，依次经由 `gift ops replay-shred-tombstones`（重放 `GFSHRED1` 防密钥复活）、`gift ops verify-ledger --from-anchor`（校验 `GFAUDIT1`/`GFCAS2` 与守恒律）及 `gift ops open-cluster-gate` 四阶段失效封闭流转后方可开放流量。
- **混沌演练（`gift ops gameday`）**：仅允许作用于 `SYNTHETIC_CANARY` 合成租户，异常场景通过 `gift replay --shrink --to-dst-test` 沉淀为最小 DST 回归用例。

## 4. `SPEC-M6` `< 16 KiB` Wasm 客户端集成规范

- `crates/gift-client-wasm/` 基于 `core_m0` `#![no_std]` 子集编译至 `wasm32-unknown-unknown`（`opt-level = "z"`、`lto = true`、`panic = "abort"`），硬体积上限 `< 16 KiB`（`< 16,384` 字节）。
- 宿主与 Wasm 客体采用规范 `GFCBOR1` 编码交互，执行无环境权威（No Ambient Authority）约束，由 CI 自动化校验体积预算。
