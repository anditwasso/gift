# Gift 文档

[Clean Spec v1.0](../spec/README.md)定义语言、线格式、后端和验证模型。实际命令以各二进制的帮助及实现为准，工作区以 [Cargo 清单](../Cargo.toml)为准。[项目状态](../PROJECT_STATUS.md)和[开放缺口](../OPEN_GAPS.md)记录当前实现与待验证项。

[边界清单](../BOUNDARY_MANIFEST.json)保留早期拓扑说明，其中工作区零外部依赖的描述早于 Wall 1 引入第三方组件。当前隔离要求和核验范围见[信任边界](../TRUST_BOUNDARY.md)。边界清单本身的变更须走[治理流程](../GOVERNANCE.md#42-substantive-language-tcb-proof-and-architecture-changes)。

## 开发与使用

| 任务 | 入口 |
| --- | --- |
| 构建与运行第一个程序 | [快速上手](guides/QUICKSTART_HUMAN_5MIN.md)、[示例](../examples/README.md) |
| 查询编译、验证与运维命令 | [命令参考](reference/TOOLCHAIN.md) |
| 开发与提交改动 | [贡献指南](../CONTRIBUTING.md)、[本地验证](../scripts/README.md)、[CI](../.github/workflows/ci.yml) |
| 查阅架构和信任边界 | [架构](../ARCHITECTURE.md)、[信任边界](../TRUST_BOUNDARY.md)、[接口稳定性](../STABILITY.md) |
| 查阅标准库、证明与自举资产 | [标准库](../std/README.md)、[形式化证明](../proofs/README.md)、[自举](../compiler/README.md)、[接口契约](../contracts/README.md) |
| 使用编辑器和离线演练工具 | [VS Code](../editors/vscode-gift/README.md)、[浏览器演练场](../playground/README.md) |
| 维护仓库和私有发行 | [治理章程](../GOVERNANCE.md)、[仓库收口与发布流程](governance/REPOSITORY_HYGIENE.md)、[安全披露](../SECURITY.md)、[RFC](../rfcs/README.md) |

## 文档维护

- 规范行为改动更新 [Clean Spec](../spec/README.md) 及对应的机读条目。实现与规范之间的证据缺口记录在 [OPEN_GAPS.md](../OPEN_GAPS.md)。
- 命令、参数、成员、依赖与验证范围链接到各自的实现或清单。新增文档应从本页或对应子索引可达。本地用 `just docs-check` 验证导航和仓内链接。
- 历史资料保留原有正文及出处。引用已退役文件时使用经 Git 对象核实的固定提交链接。旧生成物保留原始来源，生命周期见[历史投影](generated/README.md)。

## 历史设计与工程记录

- [文档整理前原件](archive/DOCUMENTATION_BASELINE.md)逐项保留被改写文档的原始内容、引用与本地恢复方式。
- [架构研究和工业后端演进](architecture/README.md)、[ADR 谱系](adr/README.md)、[早期规范](spec/README.md)和[旧工具链参考](reference/CLI_REFERENCE.md)。
- [研究与历史指南](guides/README.md)、[历史工程路线图](governance/ENGINEERING_ROADMAP_45_CLOSURE.md)、[历史验证清单](governance/LOCAL_VERIFICATION_CHECKLIST.md)、[需求追踪矩阵](governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)和[历史标准矩阵](governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)。
- [历史状态总表](MASTER_STATUS_TABLE.md)、[历史域归属注册表](DOMAIN_OWNERSHIP.toml)、[投影目录](generated/README.md)和[归档台账](archive/00_ARCHIVE_INDEX.md)。
- 旧导航地址见[索引指针](INDEX.md)与[治理指针](GOVERNANCE.md)。
