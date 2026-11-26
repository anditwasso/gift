# Gift 多语言契约与目标接口（`contracts/`）

本目录存放由 Gift 编译器与接口规范生成的跨语言 IDL 与客户端绑定源码，与 `docs/` 规范文档物理隔离：

- `openapi_3_1.json`：OpenAPI 3.1 HTTP 接口规范。
- `service.proto`：Protobuf / gRPC 服务定义。
- `component.wit`：WebAssembly Component Model（WIT）接口定义。
- `client.d.ts` / `client.py`：TypeScript 与 Python 客户端类型/桩绑定。
- `embedded_no_std.rs`：面向嵌入式 `#![no_std]` 目标的静态接口绑定。
