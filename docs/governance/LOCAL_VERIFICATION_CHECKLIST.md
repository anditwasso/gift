# 本地实机验证执行指南

本指南用于离线解压或下一会话启动后的本地实机编译、全量测试、`docs/generated` 只读投影刷新、Lean 4.36.0 内核公理审计与静态 SSOT 校验。按顺序依次执行下列步骤即可完成闭环验证。

## 1. 运行静态 SSOT 与仓库卫生门禁

```bash
python3 scripts/check_ssot.py
```

确认全部 13 项检查返回 `PASS`（验证 11-Crate 清单一致、无陈旧路径或本机路径泄漏、无断链、100% Rust `@spec(...)` 追溯与目录结构规范）。

## 2. 执行 Rust 2024 工作区编译与测试

```bash
cargo test --workspace --locked
```

在内存或核数受限环境中，改用串行模式并配合格式与静态检查：

```bash
just test-serial
just lint
```

## 3. 刷新 `docs/generated` 投影与 BLAKE3 同步锁

```bash
cargo run --offline -p gift-cli --bin giftc -- docs-sync . --out docs/generated
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
```

如本地已安装 `giftc` 二进制，亦可直接运行 `giftc docs-sync . --out docs/generated`。

## 4. 构建 Lean 4.36.0 证明工程并执行零公理审计

```bash
cd proofs/lean4
lake build
lake exe axiom-check
cd ../..
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```

确认全部 57 个 Lean 4.36.0 模块保持 `0 sorry`、`0 admit` 与 `0 custom axiom`。

## 5. 执行一键全量端到端验证

```bash
just verify
```

该入口顺序执行 `python3 scripts/check_ssot.py` 与 `bash scripts/verify_all.sh`（覆盖工作区测试、`< 16 KiB` Wasm 体积预算、`giftc doctor`、`docs-sync --verify-ssot` 与 Lean 4 零 `sorry` 门禁）。
