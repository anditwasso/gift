# Gift 范本与回归夹具索引

本工作区活跃保留的 `.gift` 源码范本与兼容性测试向量：

| 目录 | 用途说明 | 消费者 |
|---|---|---|
| [`v1_0_programs/`](v1_0_programs/) | 核心独立 `.gift` 程序范本（14 个） | `gift-cli` 门禁测试 `gate41`–`gate48` |
| [`v1_0_spine_suite/`](v1_0_spine_suite/) | 单主干全特性旗舰测试套件（4 个 `.gift`） | `gift-v1-frontend` 与 `gate50`–`gate58` |
| [`v1_0_production_blueprints/`](v1_0_production_blueprints/) | 多币种清算、限流网关与 AI 托管生产蓝图（3 个 `.gift`） | `gift-v1-frontend` `gate61` |
| [`v1_0_workspace_demo/`](v1_0_workspace_demo/) | 多文件 `.gift` 工作区工程（`gift.toml` + 3 个 `.gift`） | `gate49`–`gate51` |
| [`self_host_crucible/`](self_host_crucible/) | 自举试炼场：词法状态机、账本跃迁与风控规则引擎（6 个 `.gift`） | `gate65`–`gate72` |
| [`reference-workspace/`](reference-workspace/) | 有界参考工作区清单（3 个 `.yaml`） | 结构参考夹具 |
| [`第一层作者/names-and-roots/`](第一层作者/names-and-roots/) | 规范化 JSON Schema 读取与绑定测试向量 | `gift-author-kernel/tests/reader.rs` |
