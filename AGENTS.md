# AGENTS.md — Gift 单一仓库代理协作规范

本文件定义所有 AI 代理与自动化协作者在 Gift 单一仓库中的强制行为准则。文中的 **MUST**、**MUST NOT**、**SHOULD** 与 **MAY** 均按 RFC 2119 规范解释。

## 1. 仓库内技能目录（`.agents/skills/`）

代理在执行对应任务前 **MUST** 优先加载并遵循 `.agents/skills/` 中对应的技能说明：

| 技能名称 | 路径 | 强制触发条件 |
| :--- | :--- | :--- |
| `gift-compiler-dev` | [`.agents/skills/gift-compiler-dev/SKILL.md`](.agents/skills/gift-compiler-dev/SKILL.md) | 修改 `crates/` 下 Rust 2024 编译器、前端、核查器、运行时或执行工作区测试与重构时。 |
| `gift-lean-proofs` | [`.agents/skills/gift-lean-proofs/SKILL.md`](.agents/skills/gift-lean-proofs/SKILL.md) | 编写或维护 `proofs/lean4/Gift/` 形式化模块、执行 Lake 构建与公理审计时。 |
| `gift-spec-ssot` | [`.agents/skills/gift-spec-ssot/SKILL.md`](.agents/skills/gift-spec-ssot/SKILL.md) | 起草、融合或审计 `docs/spec/`、`docs/adr/` 与 `docs/generated/` 文档时。 |
| `gift-release-hygiene` | [`.agents/skills/gift-release-hygiene/SKILL.md`](.agents/skills/gift-release-hygiene/SKILL.md) | 执行提交、PR、隐私路径清理、许可证合规与干净归档打包时。 |
| `gift-language-author` | [`.agents/skills/gift-language-author/SKILL.md`](.agents/skills/gift-language-author/SKILL.md) | 编写或修复 `.gift` 源码、`examples/` 正例或 `tests/` 负例夹具时。 |

## 2. 单一事实来源（SSOT）与单写者纪律

1. **权威层级**：机器可读制品（`Cargo.toml`、JSON Schema、EBNF、`proofs/lean4/`）**MUST** 优先于 Markdown 散文；每个概念与主表仅允许唯一归属文件。
2. **只读投影保护**：`llms.txt`、`docs/MASTER_STATUS_TABLE.md` 与 `docs/generated/`（含 `views/`、`contracts/` 与 `engineering_manifest.json`）为自动生成只读视图，代理 **MUST NOT** 手工编辑（须通过 `giftc docs-sync . --out docs/generated` 刷新）。
3. **并发隔离与串行落盘**：并发子代理 **MUST** 保持只读纯文本输出；所有文件写入、静态校验与原子提交 **MUST** 由主协调者串行执行。
4. **禁止伪造验证**：代理 **MUST NOT** 编造或推测未实际执行的编译、测试或证明结论；受限环境未运行 `cargo`/`lean` 时必须如实声明并运行 `python3 scripts/check_ssot.py`。
5. **安全与路径卫生**：全工作区维持 `#![forbid(unsafe_code)]`、`Proven > Dst > Trust` 证据格序（禁止空洞证明规避）与零本机路径泄漏；`examples/` 仅留正向程序，负向夹具置于 `tests/`。
