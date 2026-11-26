# Gift 核心产品与运行时不变量规范

本文档确立 Gift 编译器控制面、验证定型链路、宿主边界、双时态账本与运行时系统的核心不变量及定量界限。所有 11-Crate 工作区组件（成员真值见根 [`Cargo.toml`](../../Cargo.toml)，分层拓扑见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)）均 **必须（MUST）** 维护下述不变量。

> **历史模块退役说明**：早期兼容核 `gift-author-kernel` 已依据 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 正式退役，不再属于活跃 11-Crate 工作区；其留存的控制面语义与资格约束已完整吸收至本文档与当前统一编译管线。

## 1. 认知权与规范权分离不变量

- 外部启发式推理系统（如 LLM）与核内确定性验证系统严格解耦；只有通过形式化文法、静态类型/效应检查及 Wall 2 证书复核的产物方具备规范效力。
- 展示摘要、文件路径与测试辅助桩不创造权限或验证证据；所有完成声明严格区分设计态、源码态、局部测试、全量门禁与发布状态。

## 2. M0 封闭核心与控制面不变量（`SEC-INV-1`–`SEC-INV-5`）

- **M0 五项不可约控制原语**：状态与不变式、迁移与效应边界、冲突保全与归责（Belnap–Dunn 四值双格 + MUS/MCS）、因果依赖与传递失效、诚实停机与主权升级（`UnresolvedHole`、`ResourceLimit`）。
- **`SEC-INV-1`（权威单一性）**：机器可读清单与核验状态为唯一事实来源，禁止多头权威写入。
- **`SEC-INV-2`（持久化可恢复性）**：所有长流程状态机与账本迁移须具备幂等重放与崩溃前像恢复能力。
- **`SEC-INV-3`（单调栅栏保护）**：跨纪元、租约与外部派发操作必须携带单调递增栅栏令牌（Fencing Token），拒绝陈旧写入。
- **`SEC-INV-4`（失效封闭隔离）**：缺失绑定、证据不足或超预算时必须诚实返回结构化停机码（`NeedsSurfaceBinding` / `ResourceLimit`），禁止静默降级放行。
- **`SEC-INV-5`（零残余安全退役）**：历史组件须在吸收全部有效不变量并验证零活跃消费者后物理退役。

## 3. 定型资格链（`Q0`–`Q7`）、五种完成态与窄原生宿主契约

- **五种完成态**：严格区分 `Designed`（规范已冻结）、`Implemented`（源码已落地）、`LocallyVerified`（本地测试通过）、`GateCertified`（全量静态/编译/证明门禁通过）与 `Released`（已发布归档）。
- **定型资格链（`Q0`–`Q7`）**：从需求结构化（`Q0`）、文法与类型合法性（`Q1`–`Q2`）、Wall 1 求解与 Wall 2 独立复核（`Q3`–`Q4`）、确定性仿真与双时态账本校验（`Q5`–`Q6`）到生产运行态准入（`Q7`）逐级递增，严禁跨级签发。
- **窄原生宿主契约**：Zone C 原生宿主仅通过受控 `HostCall` 端口与 `Untrusted<T>` 污点入口向核心层提供能力，禁止向 `core_m0` 泄漏任意环境权威。

## 4. 双时态账本、运行时与运维控制面不变量

- **双时态与守恒不变量**：`crates/gift-runtime-ledger/` 维护业务时间与记录时间双时态轨迹、`@conservation` 线性守恒与 GDPR 加密销毁墓碑（`GFSHRED1`）不破坏因果哈希链。
- **四路恢复与幂等代数**：强制 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` 偏序与 `CommittedOk -> Compensated` 原子墓碑，防止重试与补偿撕裂外部副作用。
- **确定性执行**：核心运行时禁用非确定性哈希迭代，确保同种子 DST 按位重放一致。

## 5. 需求与证据分离原则

- 规范需求声明（`docs/spec/`）与机械验证证据（`proofs/lean4/`、Rust 源码字面量及测试日志）物理分离并双向锚定（详见 [`INFORMATION_REPRESENTATION_STANDARD.md`](../spec/INFORMATION_REPRESENTATION_STANDARD.md)）。
- 任何尚未落地的条款必须显式登记为开放缺口，不得以规范文本或登记条目冒充实现证据。

## 6. 工程协作、定量界限与打包卫生

- 仅物理/数学/协议定律作为不可变硬边界，全部可调工程阈值收敛于显式配置，杜绝任意魔法数字上限。
- 严格遵守 [`docs/GOVERNANCE.md`](../GOVERNANCE.md) 中的单写者集成、托管 CI 预算、纯 ASCII 路径与零构建残留归档纪律。
