# Gift 信任边界与复核手册

Wall 1 负责解析、编译、执行和运维，可以引入工作区外依赖。Wall 2 独立核验证书和领域证据，由 `gift-tcb-core`、`tcb/` 的微内核与裁决汇聚器以及 `gift-verifier` 组成。当前成员与依赖以各 [Cargo 清单](Cargo.toml)为准，核验模型见[验证规范](spec/06_VERIFICATION_AND_WALL2_TCB.md)。

## 1. 依赖与预算

- `just dag` 检查工作区依赖图无环、Wall 1 到 Wall 2 不可达、`gift-tcb-core` 出度为零，以及 Wall 2 不含第三方依赖。检查器同时验证 Wall 2 crate 的 `#![forbid(unsafe_code)]` 和 Wall 2 库的 `#![no_std]`。见 [DAG 检查器](scripts/check_star11_dag.py)。
- `just sloc` 对 `gift-tcb-core`、裁决汇聚器、验证器以及每个微内核分别执行 SLOC 预算。限值和计数规则见 [SLOC 检查器](scripts/check_tcb_sloc.py)。

## 2. 证书与独立验证

使用[快速上手](docs/guides/QUICKSTART_HUMAN_5MIN.md)中的命令复现证书生成、Gate 1 核验和四门自测。当前 `giftc verify` 提取演示义务并输出布尔证明，证书承诺绑定 Gift 源文件字节。向 `gift-verifier --verify-gfc3` 显式传递 `--artifact` 或 `--artifact-sha256`，可将核验绑定到调用者提供的输入。

`gift-verifier --self-test` 用内置证据演练四道关卡。编译产物与源码契约的端到端证明仍由[开放缺口](OPEN_GAPS.md)跟踪。`giftc build --verify-diff` 比较优化前后的 VM 执行结果，其证据范围由[编译器命令实现](bin/giftc/src/main.rs)决定。独立命令的验收路径见[验证器实现](bin/gift-verifier/src/main.rs)。

## 3. 形式化模型与静态规范检查

`python -B spec/machine/check_clean_spec.py` 进行静态规范、注册表和证明源码一致性检查。Lean 内核构建与公理审计使用 [Lean 工程入口](proofs/lean4/README.md)中的 `lake build` 和 `lake exe axiom-check`，由 [CI](.github/workflows/ci.yml)运行。

报告安全问题时，使用[私密披露渠道](SECURITY.md)。
