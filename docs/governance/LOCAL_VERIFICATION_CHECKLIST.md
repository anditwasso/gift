# v0.1 本地验证清单

> 本文保存早期验证流程与命令。当前分支的验证入口见[脚本说明](../../scripts/README.md)和 [CI](../../.github/workflows/ci.yml)。

本指南用于离线解压或重型容器会话启动后的静态 Python 门禁核查、Rust 2024 工作区全量编译与测试、`docs/generated` 只读投影刷新、Lean 4.36.0 内核构建与公理审计，以及 6 份 Golden Crucibles 的 Wall 2 严格核验。状态映射以 [`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 为准。

## 1. 运行静态 Python 门禁（零编译依赖，轻量环境可执行）

仓库 `scripts/` 目录提供 5 项仅依赖 Python 3.8+ 标准库的静态门禁脚本（含新增的 `scripts/check_examples_p1.py`），可在不调用 `cargo` 或 `lake` 的环境下直接执行：

| 序号 | 脚本路径 | 核查内容 |
| :---: | :--- | :--- |
| 1 | [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) | 13 项 SSOT 与仓库卫生门禁（11-Crate 清单一致、零本机路径泄漏、零断链、100% Rust `@spec(...)` 追溯与目录树规范） |
| 2 | [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py) | `docs/spec/ref/grammar.ebnf` 机械化 LL(1) 文法分析（0 FIRST/FIRST 与 0 FIRST/FOLLOW 冲突、0 禁用 `;`） |
| 3 | [`scripts/check_pareto_16cell.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_pareto_16cell.py) | 64 个 Lean 4 叶模块（1,714 条定理）零逃逸扫描与 16 格证明矩阵导入连通性核验 |
| 4 | [`scripts/gen_ssot_projections.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/gen_ssot_projections.py) | 重新生成 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 并确认投影零漂移 |
| 5 | `scripts/check_examples_p1.py` | 校验 `examples/` 19 份正向示例与 `tests/conformance/crucible/` 6 份 Golden Crucibles 严格对齐 P-1 22 词语法 |

依次执行全部 5 项静态门禁与 `llms.txt` 词数预算检查（`<= 450` 词）：

```bash
python3 scripts/check_ssot.py
python3 scripts/check_ll1_grammar.py
python3 scripts/check_pareto_16cell.py
python3 scripts/gen_ssot_projections.py
python3 scripts/check_examples_p1.py
bash scripts/verify_lean_zero_sorry.sh
wc -w llms.txt
```

确认上述脚本均以退出码 `0` 返回，`wc -w llms.txt` 严格不大于 `450`，且 `git diff --exit-code` 无未提交的派生投影漂移。

## 2. 重型容器实机执行：Rust 2024 工作区编译与全量测试

> 以下第 2–5 节需在具备完整 Rust 2024 与 Lean 4.36.0 工具链的重型容器或 CI 环境中执行。

- [ ] **执行 11-Crate 工作区检查、全量测试与 Wasm 体积门禁（`< 16 KiB`）**：

```bash
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo build -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client --locked
```

在内存或核数受限容器中，改用串行模式并配合格式与静态 lint 检查（对应 [`justfile`](../../justfile)）：

```bash
just test-serial
just lint
```

## 3. 重型容器实机执行：刷新 `docs/generated` 投影与 `giftc doctor` 自检

- [ ] **运行 `giftc doctor` 与 BLAKE3 同步锁核验**：

```bash
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync . --out docs/generated
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
```

如本地已安装 `giftc` 二进制，亦可直接运行 `giftc docs-sync . --out docs/generated` 与 `giftc docs-sync --verify-ssot .`。

## 4. 重型容器实机执行：Lean 4.36.0 构建与 `AxiomCheck` 公理审计

- [ ] **执行 64 模块 1,714 条定理全量内核构建与公理白名单审计**：

```bash
REQUIRE_LAKE=1 bash scripts/verify_lean_zero_sorry.sh
# 等价直接执行：
cd proofs/lean4 && lake build && lake exe axiom-check && cd ../..
```

确认全部 64 个 Lean 4.36.0 叶证明模块（共 73 个 `.lean` 文件、1,714 条定理）零警告通过 `lake build`（`warningAsError = true`），且 `lake exe axiom-check` 报告 `0 sorry`、`0 admit`、`0 unsafe`、`0 custom axiom`，公理依赖严格收敛于 `[propext, Classical.choice, Quot.sound]`。

## 5. 重型容器实机执行：6 份 Golden Crucibles 端到端与 Wall 2 严格核验

- [ ] **编译并核验 `tests/conformance/crucible/` 全部 6 份黄金坩埚样例**：

```bash
for f in tests/conformance/crucible/*.gift; do
  cargo run -p gift-cli --bin giftc --locked -- spine build "$f"
done

# 对生成的 Rust-0 源码与 GFC1 v2 证书逐项执行 Wall 2 严格核验：
cargo run -p gift-verifier --bin gift-verifier --locked -- \
  --rust0 <out.rs> \
  --cert <out.gfc1> \
  --gift-src <crucible.gift> \
  --strict \
  --max-stack 16384
```

确认 6/6 样例全部输出 `WALL2 PASS: ... cert_verified=true` 且退出码为 `0`。

## 6. 一键全量端到端验证入口

在重型容器中可通过 [`justfile`](../../justfile) 或 [`scripts/verify_all.sh`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/verify_all.sh) 串联全量门禁：

```bash
# 完整静态门禁 + 重型容器全量工具链验证
python3 scripts/check_ssot.py \
  && python3 scripts/check_ll1_grammar.py \
  && python3 scripts/check_pareto_16cell.py \
  && python3 scripts/gen_ssot_projections.py \
  && python3 scripts/check_examples_p1.py \
  && REQUIRE_LAKE=1 just verify
```

其中 `just verify` 顺序调用 `python3 scripts/check_ssot.py` 与 `bash scripts/verify_all.sh`（覆盖 11-Crate 工作区测试、`< 16 KiB` Wasm 体积门禁、`giftc doctor`、`docs-sync --verify-ssot` 与 Lean 4 零 `sorry` 审计）。
