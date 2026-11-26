# Gift 统一单仓 `v2.9` 生产架构与 SRE 运维手册

> **路径**：`docs/engineering/ARCHITECTURE_RUNBOOK_V29.md`
> **基线**：Rust 2024 Edition · `#![forbid(unsafe_code)]` · 12-Crate 无环 DAG · 独立 Wall 2（`gift-verifier`）· 纯 Rust 原语（`gift-ops`）· `< 16 KiB` Wasm（`gift-client-wasm`：实测 **6,149 bytes**）· Lean `4.36.0`（`57` 模块，`0 sorry`）

---

## 一、12-Crate 无环 DAG（以 `Cargo.toml` 真实拓扑为准）

- **Tier 0（独立核心 / TCB / 运维原语 / Wasm 侧车）**：
  - `gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`（仅 `{syn, sha2, blake3}` 独立 Wall 2 审计器）、`gift-ops`（`1,836` 行 Day-2 原子发布/Worktree CAS/SIGTERM 优雅退场/PITR 控制面原语）、`gift-client-wasm`（`< 16 KiB` `no_std` 客户端）
- **Tier 1（内核校验、虚拟机与账本）**：
  - `gift-kernel-checker`（`wire_codecs` 22 域）、`gift-vm`（`GFVM1`）、`gift-runtime-ledger`（`det_collections`、`slice_ref`、`cps_async_bridge`、`recovery_algebra`、`bitemporal_chisholm`、`calm_epoch`、`schema_lens`、`workspace_governance`）
- **Tier 2（统一编译器前端核心）**：
  - `gift-v1-frontend`（`14+3+2` 关键词 LL(1) 词法/CST/HIR、范式检查、Perceus、Zone C 防火墙、Lean/Quint 导出、多语言 Bindgen 与 24 SVG 投影）
- **冻结兼容核**：
  - `gift-author-kernel`（`FROZEN_COMPAT_ONLY`：结构化 JSON Schema `/2` Reader 与 M0 `core_closure_lock`）
- **Tier 3（统一 CLI 交付）**：
  - `gift-cli`（`giftc` 二进制；通过子进程黑盒调用 `gift-verifier`）

> *(说明：[`WORKSPACE_MODULARIZATION_BLUEPRINT.md`](./WORKSPACE_MODULARIZATION_BLUEPRINT.md) 中把绘图引擎与一致性套件独立拆成 `gift-diagrams` / `gift-conformance` 的方案属于后续低内存演进规划，当前 `Cargo.toml` 尚未物理拆分；原 TS 自托管控制面完整编排待分期迁入 `gift-ops`，详见 [`LEGACY_SEC_ABSORPTION_LEDGER.md`](./LEGACY_SEC_ABSORPTION_LEDGER.md)。)*

---

## 二、全量校验、受限容器串行模式与 Windows 打包规范

### 默认主机全并行验证
```bash
cargo check --workspace --offline --all-targets
cargo test --workspace --offline
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```

### 低内存容器受限模式（`--serial`）
```bash
bash scripts/verify_and_package_v27.sh --serial
```
在内存受限的 Linux 容器中使用 `--serial` 锁定 `CARGO_BUILD_JOBS=1`、`RUST_TEST_THREADS=1` 与 `CARGO_INCREMENTAL=0`。

### Windows 解压与清洁分发卫生
- **Windows `MAX_PATH` 根目录上限**：面向未开启长路径注册表（`LongPathsEnabled=1`）的 Windows 环境解压时，解压根目录路径长度须 $\le 80$ 字符，以免深层文件路径触发 `260` 字符截断。
- **包外干净导出**：构建源码分发压缩包一律输出到仓库根目录之外（或显式使用 `--package` 输出到已忽略目录 `dist/`），配套校验 `.sha256`，并核查非对象文件不含 `target/`、`node_modules/` 与构建机本机路径泄露。

---

## 三、`giftc` 与 `gift-verifier` 常用入口
- `giftc check [--json | --llm-compact] <file.gift>` —— 全量静态检查与 MARCO MUS 紧凑诊断；
- `giftc build --strict -o <out> <file.gift>` —— 降级生成 Rust-0 并调用独立 `gift-verifier --strict`（拒绝即失败关闭清理）；
- `giftc run [--fuel <N>] <file.gift>` —— `GFVM1` 确定性执行；
- `giftc docs-sync [--verify-ssot] .` —— 纯 Rust BLAKE3 同步/零漂移校验与活跃文档全链路断链扫描；
- `giftc migrate-v24 [--dry-run] <file.gift>` —— `v2.3 → v2.4+` 无损语法迁移；
- `giftc fmt --check <path>` / `giftc doctor` —— 规范格式化检查与全工作区核心健康自检；
- `gift-verifier --rust0 <f.rs> --cert <f.gfc1> --strict --max-stack 16384` —— 退出码：`0` 通过、`10` AST 拒绝、`11` 证书或哈希拒绝、`12` I/O 错误。

---

## 四、Day-2 `gift-ops` SRE 与灾备原语（当前纯 Rust 已落地子集）
- **原子发布（`gift_ops::atomic_publish`）**：同文件系统临时文件写入 → `sync_all()` → 原子 `rename` → 父目录 `fsync` → BLAKE3 密钥清单 `PUBLISH_MANIFEST.json`，切换前恒定时间校验；
- **Worktree CAS 结算（`gift_ops::worktree_settle`）**：工作树洁净门禁 → RAII 隔离工作树 → 确定性 Diff 策略审计（封锁未授权修改 `legacy/`）→ `BaseRefDrifted` 失败关闭；
- **控制面探针与优雅关停（`gift_ops::control_plane_rt`）**：`/livez` 全程 `200`、`/readyz` 在 Phase 1 翻转 `503`、`/metrics` 确定性 Prometheus `0.0.4` 指标及 5 阶段 `SIGTERM` 排空（`25,000 ms` 宽限期）；
- **GDPR PITR 防复活（`gift_ops::pitr_gdpr`）**：恢复历史快照时强制重放全部后续 `shred_tombstones` 并验证 Merkle 根，失败即中断，杜绝已抹除主体复活。

---

## 五、`SPEC-M6` 客户端集成（`< 16 KiB` Wasm）
```bash
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
# 实测产物体积: 6,149 bytes (< 16,384 bytes 预算)
```
轻薄前端封装（`crates/gift-client-wasm/js/gift_client_wasm.ts`）调用 Wasm 校验器与 `StaleView<E>` 4 态机，并在每次写请求附带 `X-Gift-Schema-FP` 与 128 位小写十六进制 `Idempotency-Key`。
