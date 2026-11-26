---
name: gift-compiler-dev
description: 指导本地 AI 编程代理在 Gift 11-crate Rust 2024 编译器单仓中执行开发、重构与验证任务。凡涉及修改工作区 crate 源码、调整依赖拓扑、新增模块、维护可信计算基边界或运行 Cargo 构建与测试时，必须加载本技能。
---

# Gift 编译器单仓开发规范

本技能规定本地 AI 编程代理在 Gift 11-crate Rust 2024 编译器单仓中的强制工程约束。修改任何源码或构建配置前，先核查机器可读真相源，再执行变更。

## 1. 工作区拓扑与内存安全

- 以根目录 `Cargo.toml` 与 `BOUNDARY_MANIFEST.json` 为 11-crate 无环有向图（DAG）的唯一真相源；新增 crate 间依赖前，先核对这两份文件，禁止引入任何循环依赖或跨层反向依赖。
- 在全部 11 个 crate 根模块中强制保留 `#![forbid(unsafe_code)]`；禁止新增 `unsafe` 代码块、绕过属性或引入隐式放宽安全策略的宏。
- 如需变更 crate 边界，必须同步更新 `Cargo.toml` 与 `BOUNDARY_MANIFEST.json`。

## 2. 领域子目录、测试与生成产物边界

向以下核心 crate 添加或拆分模块时，必须放入对应领域子目录，禁止直接在 `src/` 下新增扁平 `.rs` 文件（仅保留入口 `lib.rs`/`main.rs`）：

- `crates/gift-v1-frontend/src/`：`frontend/`、`spine/`、`analysis/`、`codegen/`、`diagrams/`、`fuzzers/`、`workspace/`。
- `crates/gift-runtime-ledger/src/`：`collections/`、`temporal/`、`schema/`、`distributed/`、`causal/`。
- `crates/gift-cli/src/`：`ssot/`、`lsp/`、`docs/`、`tools/`（且 `main.rs` 严格控制在 400 行以内）。
- **集成测试与夹具隔离**：CLI 集成测试统一聚合至单一二进制入口 `crates/gift-cli/tests/integration/main.rs` 并按领域命名模块，禁止新建按里程碑编号的扁平测试文件；负向诊断回归夹具置于 `tests/ui/fail/`，自举一致性套件置于 `tests/conformance/crucible/`。
- **生成视图与外部契约**：自动生成的工程视图与清单输出至 `docs/generated/`，对外发布的跨语言契约（OpenAPI / Proto / WIT / SDK / `no_std` 桩）维护在 `contracts/`，不与手写规范混放。

## 3. 硬性架构与追溯边界

- **`gift-verifier`（Wall 2 独立 TCB）**：保持与主编译器管线独立，直接依赖上限为 3 个 crate，严格限定在 `{syn, sha2, blake3}` 内。
- **`gift-client-wasm`**：严格维持 `#![no_std]`，产物体积满足 `< 16 KiB` 预算。
- **100% `@spec(...)` 追溯头**：工作区内每个 Rust `src/` 源码文件顶部必须声明合法的 `@spec(...)` 文件头注释。

## 4. 容器串行构建与零伪造验证

- 在受限容器环境中始终设置 `CARGO_BUILD_JOBS=1` 与 `RUST_TEST_THREADS=1`，并固定共享 `CARGO_TARGET_DIR`。
- 变更完成后运行 `python3 scripts/check_ssot.py` 校验工作区拓扑、`@spec(...)` 覆盖率与目录卫生。
- 严格执行零伪造验证：仅报告实际执行并观察到完整退出码的命令结果；若当前环境禁止运行 `cargo`，改做确定性静态核查并给出本地复现命令。
