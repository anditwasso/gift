> **语言**: [English](../../../../../examples/langsec_http1_framer/README.md) | **简体中文**

# 语言安全（LangSec）HTTP/1.1 请求成帧器规约（`examples/langsec_http1_framer/`）

[`http1_framer_spec.gift`](../../../../../examples/langsec_http1_framer/http1_framer_spec.gift) 是 Gift 的旗舰语言安全（LangSec）规约目标（发布门禁 G2）。它定义了一个符合 RFC 9110 与 RFC 9112 的 **Zone A（硬实时/零分配核区）**（纯计算、全函数、零堆分配、零系统调用）、零拷贝、Sans-I/O HTTP/1.1 请求成帧与反走私状态机。

## 诚实边界声明（规约目标状态）

`http1_framer_spec.gift` 是一份前瞻性规约目标，而非当前编译器表层下可直接运行的 `v1_showcase` 程序。编译并机械化消解该文件中的全部契约需要以下三项前置编译器与验证器能力：

1. **定宽无符号标量与零拷贝切片**：`U8`、`U16`、`U64` 以及只读 `BytesView`（降级为 Rust-0 `&[u8]` 与 Cranelift `(ptr: *const u8, len: usize)`）。
2. **编译期范围证明（`VerifiedRangeCert`）**：静态消解 `0 <= i < buf.len` 证明义务，使按索引读取字节（`buf[i]`）在编译后无需运行时越界 panic 检查。
3. **非平凡验证条件（VC）降级（`GAP-V3-01` 闭合）**：将 `always` / `keep` / `never` 子句完整降级为交由 Wall-2 独立可信计算基（TCB）（`gift-tcb-core`）校验的独立验证义务。

## 状态机架构与硬边界

每次调用 `step_frame(buf, st)` 均在零堆分配、零 I/O 的前提下推进一步有界转移，返回四态 `Outcome4<FrameStep, SmuggleError>`（`#1 Ok`、`#2 Fail`、`#3 Cancel`、`#4 Halt`）。任何 `Outcome4.Fail(SmuggleError)` 均表示协议违规或走私企图；调用方**必须**立即关闭连接。

### 硬 DoS 与协议上限

| 常量 | 数值 | 用途 |
| --- | :---: | --- |
| `MAX_HEADER_COUNT` | `128` | 单个请求允许的头部与尾部行硬上限 |
| `MAX_LINE_BYTES` | `8192` | CRLF 之前允许的最大单行字节长度 |
| `MAX_BODY_BYTES` | `1073741824`（1 GiB） | `Content-Length` 与分块大小的受检上限 |
| `MAX_CHUNK_HEX_DIGITS` | `8` | 分块大小行允许的最大十六进制位数 |

### 核心代数类型

- **`FramerPhase`**：七个显式阶段（`ExpectRequestLine`、`ExpectHeaders`、`ExpectFixedBody(U64)`、`ExpectChunkSize`、`ExpectChunkData(U64)`、`ExpectChunkTrailers`、`FrameComplete`）。
- **`FramingMode`**：互斥的消息体成帧模式（`NoBody`、`ContentLength(U64)`、`Chunked`）。
- **`SmuggleError`**：穷尽的 13 变体拒绝分类法（`#1 BareCrOrLf` 至 `#13 InvalidHeaderValueCtl`），逐条映射到 RFC 9110/9112 规则。
- **`ByteSpan` / `RequestLineSpans`**：锚定于调用方不可变 `BytesView` 内部的零拷贝 `(start, len)` 偏移区间。

## RFC 9110 / RFC 9112 反走私不变量

`http1_framer_spec.gift` 中的每次状态转移均由内联 `always`、`keep` 与 `never` 子句护航，执行失效即关闭的解析规则：

| 不变量 | RFC 参考 | 强制规则与契约 | 拒绝变体 |
| --- | --- | --- | --- |
| 严格 CRLF 分隔符 | RFC 9112 §2.2 | 拒绝裸 CR（未紧跟 `\n` 的 `\r`）与裸 LF（前面无 `\r` 的 `\n`）；强制 `keep crlf_strict_advance: next_offset == start + line_span.len + 2` | `BareCrOrLf` |
| 严格请求行语法 | RFC 9112 §3 | 要求 `tchar` 方法名、仅含可打印 `VCHAR` 的请求目标（禁止内嵌 SP/CTL/CR/LF），以及精确的 8 字节 `HTTP/1.1` 版本后缀 | `InvalidRequestLine` |
| 禁止 `obs-fold` 续行 | RFC 9112 §5.2 | 拒绝任何以 `SP`（`0x20`）或 `HTAB`（`0x09`）开头的头部行 | `ObsFoldHeader` |
| 严格字段名与字段值字节 | RFC 9110 §5.6.2、RFC 9112 §5.1 | 拒绝空字段名（`: value`）、冒号前空白、非 `tchar` 名称字节，以及字段值中禁止的 C0/DEL 控制字节 | `EmptyHeaderName`、`SpaceBeforeColon`、`InvalidHeaderValueCtl` |
| CL / TE 互斥 | RFC 9112 §6.3 | 拒绝 `Content-Length` 与 `Transfer-Encoding` 的任何共存（`never cl_te_smuggling: next.has_cl && next.has_te`、`never te_cl_smuggling`） | `ClTeCoexistence` |
| 受检 `Content-Length` | RFC 9110 §8.6 | 仅接受非空 ASCII 十进制数字并附带乘前溢出保护（`never parsed_cl_overflow: acc > MAX_BODY_BYTES`）；拒绝相互冲突的重复值 | `ConflictingContentLength`、`LengthOverflow` |
| 严格 `Transfer-Encoding` | RFC 9112 §6.3、§7.1 | 拒绝重复的 `Transfer-Encoding` 头部以及除精确去空白 `chunked` 外的任何值；强制有界十六进制分块大小与严格 CRLF 分块终止符 | `DuplicateOrInvalidTe`、`InvalidChunkHeader` |
| 资源上限与游标推进 | RFC 9112 §2.2 | 强制 `offset <= buf.len`、`header_count <= MAX_HEADER_COUNT`、`line_len < MAX_LINE_BYTES` 以及严格单调推进（`next.offset > st.offset`） | `HeaderLimitExceeded`、`LineLengthExceeded` |

## 覆盖的历史 CVE 类别

该状态机规则直接根除了八类真实世界的 HTTP/1.1 解析器差分与请求走私 CVE：

- **CVE-2021-40346（HAProxy）**：`Content-Length` 整数溢出。
- **CVE-2022-32213（Node.js llhttp）**：`CL.TE` 共存与畸形 `Transfer-Encoding` 回退。
- **CVE-2022-32214（Node.js llhttp）**：宽松 CRLF 分隔符与 `obs-fold` 解析。
- **CVE-2022-32215（Node.js llhttp）**：多行头部续行（`obs-fold`）。
- **CVE-2020-8287（Node.js llhttp）**：重复 `Transfer-Encoding`（`TE.TE`）。
- **CVE-2023-25690（Apache httpd）**：`request-target` 中的 CR/LF 注入。
- **CVE-2023-25725（HAProxy）**：空头部字段名（`: value`）。
- **CVE-2023-30589（Node.js llhttp）**：将裸 CR（不含 `\n` 的 `\r`）接受为行终止符。

## 五项刻意注入的 CVE 负向变异规约

`http1_framer_spec.gift` 第 7 节定义了五项单行安全缺陷变异（`N1`–`N5`），供发布门禁 G1/G2 的变异查杀套件使用。每项变异仅移除或削弱一处安全检查，同时保留周围的 `always` / `keep` / `never` 契约不变。合规的 Gift 编译器与 Wall 2 验证器**必须**在编译/验证期拒绝全部五项变异并给出具体反例见证。

| 变异 | CVE 类别 | 目标位置与注入变异 | 违反的契约 | 预期裁决 |
| :---: | --- | --- | --- | --- |
| **N1** | CVE-2022-32213（`CL.TE` / `TE.CL` 共存） | `step_header_line`（`is_transfer_encoding_name`）：移除 `when st.has_cl` 拒绝逻辑并设置 `has_cl: st.has_cl, has_te: true` | `never te_cl_smuggling: next.has_cl && next.has_te` | Wall 2 REJECT（`V2003`） |
| **N2** | CVE-2023-30589（裸 CR 行拆分） | `scan_strict_crlf`（`when b == BYTE_CR`）：以 `next_offset = i + 1` 接受裸 CR 而非报错 | `keep crlf_strict_advance: next_offset == start + line_span.len + 2` | Wall 2 REJECT（`V2004`） |
| **N3** | CVE-2022-32214 / CVE-2022-32215（`obs-fold` 续行） | `step_header_line`（`first_b` 守卫）：删除前导 `SP`/`HTAB` 检查并在冒号扫描中允许前导空白 | `always non_empty_tchar_name`（`is_tchar(buf[line.start])`） | Wall 2 REJECT（`V2005`） |
| **N4** | CVE-2021-40346（`Content-Length` 溢出） | `parse_content_length_strict`：删除乘前溢出保护并执行未检查的 `acc = (acc * 10) + d` | `never parsed_cl_overflow: acc > MAX_BODY_BYTES` 与 Zone A 溢出义务 | Wall 2 REJECT（`V2003` / `E4012`） |
| **N5** | CVE-2023-25725（空头部字段名） | `step_header_line`（冒号守卫）：将 `colon_pos == line.start \|\| colon_pos == line_end` 削弱为 `colon_pos == line_end` | `always non_empty_field_name: name_span.len >= 1` | Wall 2 REJECT（`V2003`） |

### 对抗线协议向量与反例见证

- **N1（`CVE-2022-32213`）**：
  - 反例见证：`st.has_cl = true, st.has_te = false, next.has_cl = true, next.has_te = true`
  - 线协议向量：`"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"`
- **N2（`CVE-2023-30589`）**：
  - 反例见证：`start = 0, i = 10, buf[10] = 13, buf[11] = 88, line_span.len = 10, next_offset = 11 != 12`
  - 线协议向量：`"GET / HTTP/1.1\r\nHost: a\rX-Smuggled: 1\r\n\r\n"`
- **N3（`CVE-2022-32214` / `CVE-2022-32215`）**：
  - 反例见证：`line.start = 16, buf[16] = 32 (SP), is_tchar(32) = false`
  - 线协议向量：`"POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding:\r\n chunked\r\n\r\n0\r\n\r\n"`
- **N4（`CVE-2021-40346`）**：
  - 反例见证：`acc = 107374183, d = 0 => next_acc = 1073741830 > 1073741824 (MAX_BODY_BYTES)`
  - 线协议向量：`"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 18446744073709551620\r\n\r\n"`
- **N5（`CVE-2023-25725`）**：
  - 反例见证：`line.start = 16, colon_pos = 16 => name_span.len = 0 < 1`
  - 线协议向量：`"GET / HTTP/1.1\r\nHost: a\r\n: smuggled-header\r\n\r\n"`
