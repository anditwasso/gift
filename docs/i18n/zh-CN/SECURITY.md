> **语言**: [English](../../../SECURITY.md) | **简体中文**

# 安全策略（Security Policy）

## 受支持版本

Gift 为当前发布线提供积极的安全修复与安全公告维护：

| 版本 | 是否支持 |
| :--- | :--- |
| `0.2.x` | 是 |
| `< 0.2.0` | 否 |

## 报告安全漏洞

对于疑似安全漏洞，**切勿**开启公开 GitHub Issue、Discussion 或 Pull Request。

请通过 GitHub Security Advisories（**Security -> Advisories -> Report a vulnerability**）或仓库简介中列出的维护者安全联系方式进行私密报告。

报告时请尽可能提供以下信息：

- 受影响的 crate、Wall-2 微核或 CLI 二进制（例如 `gift-tcb-core`、`tcb/gift-mk-*`、`tcb/gift-verdict-mux`、`bin/gift-verifier`、`gift-codegen`、`gift-runtime` 或 `bin/gift-ops`）。
- 最小可复现的 `.gift`、`.gfc3` 或二进制输入。
- 观测到的安全影响（例如 Wall-2 绕过、`GFC3-v1` 健全性逃逸、Zone A/B/C 隔离突破、`OsRuntime` 能力提权、SSRF/TOCTOU 逃逸、C-ABI panic 展开或解析器/验真器 DoS）。
- 若已知，可附建议的缓解措施或补丁。

### 响应与修复 SLA

- **分流与确认**：收到后 **48 小时**内回复。
- **严重度评估与修复计划**：确认漏洞后第一时间沟通。
- **补丁目标**：已确认的严重和高危漏洞力争在 **7 天**内发布修复，待补丁版本就绪后进行协调披露。

## 安全范围与信任边界

以下安全类别与不可绕过的架构边界均属于本策略覆盖范围。权威威胁模型、crate 拓扑、Wall 2 硬安全不变量与实时 SLOC 遥测、外部依赖策略与 CLI 能力标志均规范维护于 [`TRUST_BOUNDARY.md`](../../../TRUST_BOUNDARY.md)、[`SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md)、[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)、[`SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md) 与 [`CLI_REFERENCE.md`](../../reference/CLI_REFERENCE.md)：

1. **Wall-2 可信计算基（`GFC3-v1`、微核与 `VerdictMux`）**：
   - 覆盖 `crates/gift-tcb-core`、`tcb/gift-mk-*`、`tcb/gift-verdict-mux` 与 `bin/gift-verifier`。任何绕过 `GFC3-v1` 验真、微核门禁检查、失败关闭聚合、`src/` 零内联测试隔离（[`TEST_CODE_SEPARATION_CONSTITUTION.md`](../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)）或 TCB 依赖/SLOC 隔离（`just dag`、`just sloc`）的缺陷均定级为**严重（critical）**。
2. **`#![forbid(unsafe_code)]`、L0 隔离区与依赖隔离不变量**：
   - 任何破坏活跃工作区 crate 的 `#![forbid(unsafe_code)]`、向 Wall 2 引入未授权依赖边，或在 [`GOVERNANCE.md §4.3`](GOVERNANCE.md#43-宪法底线不可豁免不变量) 之外引入未经审查 Wall 1 依赖的行为。
3. **六层运行时纵深防御、三区制隔离与双污点格**：
   - 任何跨 **Zone A** / **Zone B** / **Zone C** 或 6 层运行时栈（[`SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md)）的提权、环境宿主 I/O 泄漏进 Zone A、`OsRuntime` 能力位掩码提权（`FsRead`/`FsWrite`、`NetLoopback`/`NetEgress`、`ClockMono`/`ClockWall`、`Env`/`Process`）、SSRF 或符号链接/硬链接 TOCTOU 绕过、C-ABI panic 防火墙绕过、`CryptoSecret` 与 `PrivacyPhi` 污点格突破，以及 `.text.gift_ct` / `gift-mk-crypto-ct` 内的秘密依赖分支或时序泄漏。
4. **编译器、词法与供应链加固**：
   - `gift-codegen` 中的安全漏洞或误编译、Trojan Source / Bidi 控制符走私（`gift-syntax`）、针对不可信 `.gift` / `.gfc3` / 线协议输入的无界资源耗尽，以及发布溯源与 SBOM 完整性退化（[`REPOSITORY_HYGIENE.md`](../../governance/REPOSITORY_HYGIENE.md)）。

## 不在范围之内

- 不受支持的 `< 0.2.0` 历史版本中的漏洞。
- 物理接触攻击、微架构瞬态执行侧信道（Spectre/Meltdown）或已被攻陷的操作系统内核与构建宿主机（详见 [`SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md) 中的显式非目标）。
- 非安全类诊断文案、格式化风格选择或理论层面的 SHA-256 原像攻破。
