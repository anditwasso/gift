# 本地实机验证清单

本清单用于离线解压后的一次性本地实机编译、测试、投影刷新与 Lean 4 内核公理验证。

## 1. 静态 SSOT 门禁（秒级）

```bash
python3 scripts/check_ssot.py
```

## 2. Rust 2024 工作区编译与全量测试

```bash
# 受限内存环境使用串行模式
just test-serial

# 或标准并行模式
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## 3. 刷新自动生成的 BLAKE3 同步锁与只读投影

```bash
cargo run --offline -p gift-cli --bin giftc -- docs-sync .
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
```

## 4. Lean 4.36.0 分域 Lake 构建与内核公理审计

```bash
cd proofs/lean4
lake build
lake exe axiom-check
cd ../..
bash scripts/verify_lean_zero_sorry.sh
```
