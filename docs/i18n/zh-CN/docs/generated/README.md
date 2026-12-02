> **语言**: [English](../../../../generated/README.md) | **简体中文**

# Gift 自动生成投影

本指南是以下自动生成文件的入口页面。使用 `just docs-sync` 重新生成，并使用 `just docs-check` 校验内容。检查器会针对生成器核验投影清单。[Git 历史溯源](../../../../archive/README.md)记录了已退役的静态视图。

## 实时自动同步投影

| 投影文件 | 生成器命令 | 已验证源范围 |
| :--- | :--- | :--- |
| [**`SYSTEM_SNAPSHOT.md`**](SYSTEM_SNAPSHOT.md) | `just docs-sync` (`sync_docs.py`) | 来自清单与源码的工作区拓扑、锁文件计数、特性开关、实测 SLOC 与 CLI 清单。 |
| [**`proofs/THEOREM_INDEX.md`**](../../proofs/THEOREM_INDEX.md) | `just docs-sync` (`sync_docs.py`) | 来自 Lean 源码的定理与模块清单。[证明门禁](../../proofs/README.md)定义了内核与公理证据边界。 |

- **实时多语言与 `GFABI1` 交换契约**：权威维护于 [`contracts/README.md`](../../contracts/README.md)（平面 1/2），此处不再重复。
