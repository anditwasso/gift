---
name: gift-spec-ssot
description: 在 Gift 单体仓库中编写、修订或整合规范文档、架构决策记录（ADR）与工程文档时强制应用此技能，以维护四层单向 SSOT 权威链、单归属表纪律、文档结构约束与公开学术中文写作规范。
---

# Gift 规范与文档 SSOT 工程约束

在 Gift 单体仓库中新增、修改或重构任何规范、ADR 或工程文档时，严格执行以下指令。

## 1. 四层单向 SSOT 权威链与目录分层

所有仓库事实服从自顶向下的单向权威链：`Cargo.toml` / `docs/spec/ref/`（`grammar.ebnf`、`stdlib.sig`、`ast.schema.json` 等）/ `contracts/` / Lean 4 > `docs/spec/` 与 `docs/adr/` > `docs/generated/` > 自动生成投影。

- 每个概念注册表、状态台账与拓扑清单在全仓仅允许存在唯一归属文件。
- 禁止跨文档复制粘贴 crate 列表、`LLM-1..10` 条目、`T-01..30` 清单或冻结数值，一律使用相对路径链接引用。
- 遵循 Diataxis 文档分层（`docs/architecture/`、`docs/reference/`、`docs/guides/`、`docs/governance/`），将自动生成工程视图固定输出至 `docs/generated/`，对外发布的跨语言接口契约统一维护在 `contracts/`。
- 合并新结论时，优先深度融合至既有权威文档，禁止新建零散平行副本。

## 2. 文档结构与命名规则

- 所有活跃目录与文件名仅使用纯 ASCII 字符，禁止残留版本号后缀（如 `_V29`、`_v24`）。
- 规范文档正文二级标题必须从 `## 1.` 起连续递增，最后一个二级标题必须为 `## 知识图谱关联边`，其后严禁追加正文。
- 新增或修订 ADR 必须基于 `docs/adr/ADR-000_TEMPLATE.md` 并填写顶部 YAML frontmatter。

## 3. 公开学术中文写作规范

- 规范、ADR 与工程文档统一使用克制、精确、可证伪的学术中文；法律合规文件（`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文。
- 严禁使用自封最高级修辞、口语隐喻、内部冲刺黑话、对话历史引用或本机绝对路径。

## 4. 强制校验门禁

```bash
python3 scripts/check_ssot.py
```

仅当脚本以退出码 `0` 全部通过时，方可提交变更。
