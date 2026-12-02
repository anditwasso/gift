> **语言**: [English](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | **简体中文**

# 安全运维、发布验证与供应链指南

> **精炼现行指南** — 将长期有效的供应链安全契约（`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT`）、运维手册实践（`ARCHITECTURE_RUNBOOK`）以及现行 `gift-ops` / 发布机制与 [`bin/gift-ops/src/main.rs`](../../../../../bin/gift-ops/src/main.rs)、[`.github/workflows/release.yml`](../../../../../.github/workflows/release.yml) 和 [`docs/governance/REPOSITORY_HYGIENE.md`](../governance/REPOSITORY_HYGIENE.md) 对齐整合。

## 1. 发布溯源与安装器验证

Gift 通过 GitHub Releases 发布官方二进制。[发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)记录签名、发布与状态。[发布工作流](../../../../../.github/workflows/release.yml)负责产出候选产物。

- **产物校验**：安装脚本 [`scripts/install.sh`](../../../../../scripts/install.sh) 与 [`scripts/install.ps1`](../../../../../scripts/install.ps1) 要求已认证的 GitHub CLI（`gh`），针对 Linux（`x86_64` / `aarch64`）、macOS（`arm64`）或 Windows（`x86_64`）下载发布资产，并对照 `SHA256SUMS` 校验密码学摘要。
- **软件物料清单（SBOM）**：发布工作流在发布归档旁同步产出 CycloneDX 1.5 SBOM 元数据；本地发布契约不变量由 `python -B scripts/test_gift_release.py` 与 `python -B scripts/check_repository_hygiene.py` 校验。
- **构建信任边界。** 发布作业检出 GitHub 事件固定的版本，并在干净的运行器上构建。签名标签通过源版本核验后，证明作业使用同一次运行中的候选产物。
- **代码扫描。** 主分支保护检查候选提交的 CodeQL 结果。确认误报时，在对应告警中记录经过核实的数据来源和信任边界。[CodeQL 工作流](../../../../../.github/workflows/codeql-analysis.yml)

## 2. 运维生命周期与 `gift-ops` 作用域（`GAP-V3-04`）

精确调用方式请查阅 [`gift-ops` 命令参考](../../../../reference/CLI_REFERENCE.md#gift-ops-commands)。内置示例运行支持以下检查，生产级签收追踪于 [GAP-V3-04](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。

| 运维域 | 内置示例检查 | 生产运行所需证据 |
| :--- | :--- | :--- |
| **包与 Sysroot 完整性** | `pkg`（二阶段 MVS + `GFCAS2-Pkg` 摘要）、`sysroot`（按 ABI 键控的离线摘要）、`sbom`（确定性 SPDX 2.3 / CycloneDX 1.5） | 在进程内演练内置示例工作区/sysroot 注册表；持久化存储集成追踪于 [`GAP-V3-04`](../../../../../OPEN_GAPS.md)。 |
| **溯源、可复现性与隐私** | `ddc` 对比示例摘要；`publish` 计算内容寻址收据摘要；`pitr` 使用墓碑记录过滤内置记录。 | 在真实构建树上执行、验证真实产物存储的持久化写入与回读，并通过发布流程校验每一份发布签名。 |
| **韧性与成本遥测** | `chaos`（确定性 WAL/停机故障场景）、`telemetry`（`prometheus`/`otlp`/`json` 导出）、`calibrate`（`p50`/`p95`/`p99` 纳秒校准） | 产出确定性合成故障场景与遥测指标；真实 OTLP/Prometheus 接收端导出追踪于 `GAP-V3-04`。 |

> 本地 `gift.toml`/`gift.lock` 工作区哈希计算请使用 `giftc pkg init|lock|check`；真实发布产物与 CycloneDX SBOM 发射由 `.github/workflows/release.yml` 执行（[`ROADMAP.md`](../../../../../ROADMAP.md)）。

## 3. 供应链与密码敏捷性安全原则

以下控制措施作用于不同边界，具体实现与签收细节请以链接指向的归属文档为准。

1. **能力作用域**：[编译器 CLI](../../../../reference/CLI_REFERENCE.md#giftc-commands) 在每次运行时显式授予 VM 能力；按依赖项划分的能力限制属于 [Clean Spec §08](../../../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) 下的包策略范畴。
2. **零 RCE 编译器执行模型**：`.gift` 包在编译期禁止执行任意 `build.rs` 或过程宏（[Clean Spec §08](../../../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)）；`Cargo.toml` 中的隔离 Rust 宿主构建保持 `--locked`、特性门控，并可通过 `Cargo.lock` 与锁定 40 位 SHA 的 Action 版本进行审计。
3. **确定性内容寻址与溯源（`GFCAS2-Pkg` / SLSA-DSSE）**：源码树与清单按排序后的 `BTreeMap` 路径使用域分离的 SHA-256 / BLAKE3 叶节点进行哈希，实现逐比特可复现（`SLSA Provenance v1.0` / `DSSEv1` 预认证编码模型）。
4. **失效封闭的密码敏捷性**：若应用采用算法注册表，必须要求稳定标识符（`AlgId`）、显式弃用/日落策略、常量时间域分离完整性校验，并对未知 ID、过期算法或尾随冗余字节执行失效封闭拒绝（`GFTAGL01` 信封设计见 [`spec/07`](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)）。官方发布签名遵循[发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)。
5. **保留与擦除**：生产级加密粉碎（crypto-shredding）要求有界保留期、作用域限定密钥以及经验证的密钥销毁与恢复行为。强制执行四阶段失效封闭恢复锁（`PENDING_SHRED_REPLAY` -> 防止密钥复活的墓碑回放 -> 守恒/锚点校验 -> 打开就绪门控）；当前 `pitr` 示例演练了墓碑过滤逻辑（`GAP-V3-04`，[历史签收义务](../../../../../OPEN_GAPS.md#4-historical-acceptance-obligations)）。

## 4. 生产恢复与优雅停机签收

将任何回放绑定到其检查点、有序输入与效应序列、调度表以及预期回读结果。在需要双时态记录的场景中，保持业务生效时间与记录写入时间严格分离。验证重复提交或重复补偿同一操作均产生预期的幂等结果，并证明擦除操作在抑制恢复明文的同时保留了允许留存的审计链。

[GSP2 线协议契约](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)要求在解码载荷之前先完成认证。[线协议结构](../../../../../crates/gift-ir/src/wire.rs)与[持久化帧编解码器](../../../../../crates/gift-effect/src/persisted_cps.rs)确立了结构行为；生产恢复则需要在 H45-18 与 H45-40 下提供来自真实落盘快照写入器、认证读取器与重启路径的实证。[签收义务](../../../../../OPEN_GAPS.md#historical-obligation-routing)

在基于恢复后的状态开放流量之前，先回放必需的擦除记录，并校验留存状态完整性与访问隔离。在隔离的合成租户上演练故障，并保留复现同一故障的最小化回放。对于优雅停机，须验证就绪探针停止接收新任务、活跃租约在显式预算内排空，且经批准的遥测数据与已提交检查点在进程退出前抵达持久化目的地。应将进程内测试视为模型或夹具证据，并单独确认真实信号、服务与存储行为。[生产运维缺口](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

在宿主边界处，使用稳定的关联标识与有序链路将追踪记录连接到源头请求、效应、决策与留存记录；验证其在每个真实进程与接收端间的传播；在擦除后保持审计关联而不留存禁止保留的明文；对遥测维度设置上限，且仅包含该接收端允许接收的数据。

面对回放事故、影子分歧、契约漂移、SLO 违约或失败的发布门控，须在责任子系统中保留三项产物：可在旧修订版上稳定复现的最小化脱敏复现用例、针对受影响约束或边界的拟议变更，以及每项未决决策的责任人与稳定事故 ID。发布前须明确停止与回滚条件；一旦触发，立即中止推进，选取数据状态兼容的既有签收版本，并验证恢复与流量回读。待已签收约束、精确回归测试、受影响的调用与数据依赖以及生产观测全部满足既定证据要求后，方可关闭事故。
