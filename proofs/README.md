# Gift 形式化证明

[Lean 工程](lean4/README.md)保存 Clean Spec 和前代模型融合后的证明源码。当前模块和定理目录见[证明注册表](../spec/machine/proof_registry_v1.json)，[定理索引](THEOREM_INDEX.md)保存较早的快照。

## 验证

在 [lean4/](lean4/) 下使用 [lean-toolchain](lean4/lean-toolchain)指定的版本：

```sh
cd proofs/lean4
lake build
lake exe axiom-check
```

[公理审计](lean4/Audit/AxiomCheck.lean)实现声明和模块检查。[CI](../.github/workflows/ci.yml)安装锁定工具链并运行上述命令。仓库根目录的 `python -B spec/machine/check_clean_spec.py` 核对源码与登记信息。其证据为静态检查。

[Lean 黄金向量](lean4/Audit/GoldenVectors.lean)和 [Rust GFC3 向量](../crates/gift-tcb-core/tests/gfc3_golden.rs)分别提供对应工具链的测试入口。对于生产编译路径的证据边界，见[信任边界](../TRUST_BOUNDARY.md)和[开放缺口](../OPEN_GAPS.md)。
