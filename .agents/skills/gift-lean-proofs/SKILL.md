---
name: gift-lean-proofs
description: 适用于在 proofs/lean4/ 中编写、重构或审计 Gift Lean 4.36.0 形式化证明套件的工程规范，涵盖按领域分组的 Lake 模块树、严格编译选项、TCB 公理白名单与强制验证命令。
---

# Gift Lean 4 形式化证明工程规范

在 `proofs/lean4/` 中新增、修改或重构任何定理与模块时，严格执行以下规则。

## 1. 工具链与 Lake 严格选项

- 固定 `proofs/lean4/lean-toolchain` 内容为 `leanprover/lean4:v4.36.0`。
- 在 `proofs/lean4/lakefile.toml` 中强制保持 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`。
- 禁止使用 `set_option` 局部关闭上述严格选项或屏蔽编译器告警。

## 2. 按领域分组的 Lake 模块树

禁止在 `proofs/lean4/` 根目录平铺业务证明文件，所有证明模块必须按七大领域组织：

- 顶层伞形入口：`proofs/lean4/Gift.lean`，仅导入七个领域聚合模块。
- 领域聚合模块：`Gift/Core.lean`、`Gift/Frontend.lean`、`Gift/Semantics.lean`、`Gift/Distributed.lean`、`Gift/Security.lean`、`Gift/Wall2.lean`、`Gift/Integration.lean`。
- 领域子目录：`proofs/lean4/Gift/{Core,Frontend,Semantics,Distributed,Security,Wall2,Integration}/`，新增模块须同步导入对应领域聚合文件。
- 公理审计入口：`proofs/lean4/Audit/AxiomCheck.lean`，校验全部导入模块的公理白名单与安全性。

## 3. TCB 公理白名单与证明纪律

- 允许的公理白名单仅限 `propext`、`Classical.choice`、`Quot.sound`。
- 严格执行零逃逸红线：零 `sorry`、零 `admit`、零 `unsafe`、零自定义 `axiom`。

## 4. 强制验证命令与索引同步

```bash
cd proofs/lean4 && lake build
cd proofs/lean4 && lake exe axiom-check
bash scripts/verify_lean_zero_sorry.sh
python3 scripts/check_ssot.py
```

- 每次新增、迁移或修改模块后，同步更新 `proofs/THEOREM_INDEX.md` 与 `proofs/README.md`，确保所有模块相对链接无断链。
- 若运行环境未安装 Lean 工具链，明确声明未执行内核构建，禁止伪造通过结论。
