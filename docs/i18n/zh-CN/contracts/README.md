> **语言**: [English](../../../../contracts/README.md) | **简体中文**

# Gift 跨语言契约

规范性布局请参见 [Clean Spec 线协议与 ABI 章节](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)，版本演进规则请参见[稳定性策略](../STABILITY.md)。集成或迁移真实切片时，请从其当前 Gift 源码生成声明并在接缝两侧验证消费方。[迁移工作流](../docs/guides/POLYGLOT_MIGRATION.md)

## 生成与检查绑定

```sh
giftc bindgen --lang rust examples/v1_showcase/01_payment_ledger.gift
```

[CLI 参考](../docs/reference/CLI_REFERENCE.md#giftc-commands)列出了受支持的绑定语言。HTTP 或 RPC 接口请使用应用自有的模式与兼容性测试。跨进程线协议兼容性、失效处理与提供方回读具有独立的验收证据。[开放义务](../OPEN_GAPS.md#4-历史验收义务路由)

将生成的声明、编码后的值与运行中宿主的配置文件视为三个集成界面。检查生成符号是否存在冲突，在指定宿主中编译或导入声明，然后在契约演进时使用两个受支持的模式版本对真实边界值执行往返测试。按照应用契约核对标签标识、旧字段与未知字段、精确数值表示以及拒绝路径。组件宿主还应在首次调用前验证已声明的导入并绑定预期导出。对于嵌入式状态转移，须断言被拒绝的输入或已满的 outbox 仍能保持已提交状态与外部可见输出不变。[模式与 ABI 契约](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)

## 前代示例

前代 OpenAPI、Protobuf、WIT、TypeScript、Python 与嵌入式 Rust 示例均可从其原始 Git 路径复现。它们属于前代接口及其示例源码。[历史溯源](../docs/archive/README.md#retired-executable-and-interface-examples)
