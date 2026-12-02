> **语言**: [English](../../../../std/README.md) | **简体中文**

# Gift 标准库（`std/`）

[MANIFEST.json](../../../../std/MANIFEST.json) 是所有嵌入式 `std.*` 模块、其磁盘路径、三区制（Zone A / B / C）层级（`ZoneA` / `ZoneB` / `ZoneC`）、能力需求与说明的唯一真实来源。实时模块数量请参见 [SYSTEM_SNAPSHOT.md](../docs/generated/SYSTEM_SNAPSHOT.md)。

## 模块族

| 目录 | 职责 |
| --- | --- |
| [`core/`](../../../../std/core/) | 核心标识/序关系原语、option/result/outcome 类型、数值、单位、切片 |
| [`data/`](../../../../std/data/) | 集合、规范编码、标识符与确定性时间工具 |
| [`sys/`](../../../../std/sys/) | 面向文件系统、网络、进程、时钟与同步的能力门控宿主端口 |
| [`dist/`](../../../../std/dist/) | 分布式工作流、托管/CRDT 状态、限流器、遥测与事务辅助器 |

语言规则位于 [Clean Spec v1.0](../spec/README.md)；可运行程序位于 [examples/](../examples/README.md)；CLI 命令位于 [TOOLCHAIN.md](../docs/reference/TOOLCHAIN.md)。

## 行为验收

新增库操作时，请将其签名、效应与能力需求绑定到单一归属契约。当某个内建原语有多种实现时，请对照该契约评估每个真实消费方，包括失效行为与指定的单操作燃料消耗。分别对比编码值与有序外部效应轨迹。按符号以及受支持的提供方或后端追踪覆盖率。源码清单与成功解析所覆盖的性质不同于跨后端或提供方执行。[继承的验收义务](../OPEN_GAPS.md#historical-obligation-routing)
