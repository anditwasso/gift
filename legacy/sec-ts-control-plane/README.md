# Legacy TS 控制面、GitHub CI 编排与宿主/环境管理只读归档

> **隔离原则（`ADR-066`）**：本目录完全退出活跃构建、CI 执行与任何 Rust 运行/编译依赖（`RUST_MUST_NOT_DEPEND_ON_TS`）；仅作为后续将完整控制面能力分期迁入纯 Rust crate（`crates/gift-ops`）的只读工程参考。

## 保留的只读归档资产

1. **自托管控制面 / CI 编排 / 宿主环境管理 TS 源码参考（`src/`，共 `1,044` 个文件）**：
   - `src/adapters/self-hosting/` —— `WorkPackage` 调度、`WorkSelection`、滚动计划、托管会话恢复、受管 Git Hook、Windows 控制 CLI；
   - `src/adapters/verification/` —— GitHub Actions API、`repository_dispatch` / `workflow_run` 会话握手、`0700`/`0600` 私有凭证校验、Docker/Linux 运行器；
   - `src/adapters/runtime-state/` —— Linux `flock`/`unlinkat` 原生退役、Windows ACL 与临时根目录预算、依赖代际（`generation-*`）物化隔离；
   - `src/adapters/{repository,providers,toolchain,filesystem,mutation,release,upgrade,workspace}/`、`src/bootstrap/development/`、`src/application/`、`src/execution/`、`src/contracts/`；
   - *当前 Rust 覆盖边界*：`crates/gift-ops`（`1,836` 行）已实现本地原子发布、Worktree CAS、优雅关停与 PITR 原语，完整平台编排能力待后续分期迁入。
2. **原 GitHub Actions 编排工作流归档（`workflows/`，5 份 `.yml`）**：
   - `compiler-pr-validation.yml`、`compiler-release-validation.yml`、`linux-native-retirement.yml`、`merge-gate.yml`、`trusted-bootstrap.yml`（已移出 `.github/workflows/` 以保持活跃 CI 纯净执行 `rust-lean-ci.yml`）。
3. **动态工作选择历史模板（`config-repository/`）**：
   - 原 `active-work-package.md`、`current-state.yaml`、`rolling-plan.md`、`work-selection.md`、`work-packages/`。
4. **测试期保留的最小 Python 夹具（`tools/documentation/`）**：
   - `codec_parameters.py`、`source_inventory.py`、`author_codec_spec.py`（供 `crates/gift-author-kernel/tests/reader.rs` 测试期等价对比）。

*(注：已被 `23.8 万行 Rust` 彻底取代的旧 TS 编译器 `src/compiler/`、`src/semantics/`、`catalog/` 与 TS `tests/` 已从工作区清理，历史完整字节保存于 Git 提交 `2157b750`。)*
