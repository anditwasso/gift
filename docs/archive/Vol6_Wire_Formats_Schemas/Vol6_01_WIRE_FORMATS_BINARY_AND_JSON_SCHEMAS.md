# Gift v1.0 统一标准 · 卷六：线缆协议与机器可读 Schema 规范（SSOT）

> **文档编号**：`GIFT-STD-V1.0-VOL6-01` · **状态**：规范性冻结（Normative & Frozen） · **目标受众**：编译器（`gift-check`/`gift-codegen-rust`）、LSP/DAP、独立验证器（Wall 2 `gift-verifier`）、`gift-vm`、运行时与多语言绑定工具链  
> **核心保证**：任意遵循本规范的独立实现，对全部 8 套二进制/JSON 协议必须实现**逐字节（Byte-for-Byte）零歧义互操作**；任何非规范编码、越界长度、未清零保留位或未知标签均须**静默前闭环拒绝（Fail-Closed）**。

---

## 0. 全局线缆宪法：字节序、规范变长整数、加密域分离与 DoS 总控

### 0.1 通用基础编码律
1. **字节序（Endianness）**：所有定长头部、节目录（Section Directory）、索引表、指令字、校验和均为 **Little-Endian（LE）**；`GFCBOR1` 负载内部遵循 RFC 8949 §4.2 Big-Endian 网络字节序。
2. **规范变长整数（Canonical LEB128）**：仅允许在 `GFC1 v2` 证明流与 `GFTSPAN` 变长索引中使用：
   - `ULEB128`：最大 10 字节（`u64`）或 5 字节（`u32`）；禁止冗余前导零字节（除 `0x00` 外末字节不得为 `0x00`），且末字节高位溢出位必须为 `0`。
   - `SLEB128`：最大 10 字节（`i64`）；禁止非最短符号扩展（当字节数 `> 1` 时，末字节低 7 位不得全为 `0x00` 且前字节第 6 位为 `0`，亦不得全为 `0x7F` 且前字节第 6 位为 `1`）。
3. **字符串与保留位律**：所有 UTF-8 字符串须通过严格 UTF-8 校验且禁止嵌入 NUL（`0x00`）与未转义 Unicode Bidi 控制字符（`U+202A..U+202E`, `U+2066..U+2069`）；所有 `reserved` 字段与未定义 `flags` 比特位必须为 `0`，解码器见到非零位必须立即拒绝。
4. **信息论预分配律（Anti-OOM）**：任何容器解码前必须执行 `cap = declared_count.min(PREALLOC_CAP).min(remaining_bytes / MIN_ELEM_BYTES)`（默认 `PREALLOC_CAP = 1024`），且每个节/帧结束时必须满足 `remaining == 0`。

### 0.2 全局密码学域分离与校验和分工
为隔离 Wall 2 TCB（仅允许 `{syn, sha2}`，零 `blake3` 依赖）与非 TCB 高吞吐工具链，Gift v1.0 锁定如下单射长度前缀帧编码与哈希分工：

```text
E(D, [f_1, ..., f_k]) = u16_le(|D|) || D || u32_le(k) || concat_{i=1..k}( u8(tag_i) || u32_le(|f_i|) || f_i )
域标签语法：GIFT:<SUBSYSTEM>:<KIND>:V<N>\0   （纯 ASCII 大写 + 冒号 + 尾部 NUL）
```

| 校验/哈希原语 | 算法标准 | 专属管辖范围 | 典型域分离标签 |
| :--- | :--- | :--- | :--- |
| **`CRC32C`** | Castagnoli (`0x1EDC6F41`) | 高频热路径帧、WAL、`GFCBOR1` 帧尾、`GFTREC01` 单帧、`StepScratch` | 无域前缀（LE `u32` 附于帧尾，失败报 `E-INT-CRC-MISMATCH`） |
| **`SHA-256`** | FIPS 180-4（Wall 2 TCB 专用） | `GFC1 v2`、`GFI1 v2`、`ast_fn_sha256`、`vc_sha256`、`seam_freeze`、离线 sysroot | `GIFT:GFC1:FILE:V1\0`, `GIFT:GFI1:FILE:V1\0`, `GIFT:FN:V1\0`, `GIFT:VC:V1\0` |
| **`BLAKE3`** | BLAKE3-256（非 TCB 专用） | `GFTSPAN1/2`、`GSP2`、`GFTREC01`、`GFPLG1/GFVM1`、`GFENV1`、`GFCAS2`、`GFC1` CAS 索引 | `GIFT:SPAN:FILE:V1\0`, `GIFT:GSP2:FRAME:V1\0`, `GIFT:REC:STREAM:V1\0`, `GIFT:GFPLG1:FILE:V1\0` |

### 0.3 全部 8 套协议魔数与硬性 DoS 上限总表

| # | 协议标识 | 魔数（ASCII / Hex） | 版本字节 | 头长 | 完整性校验 | 单对象硬上限 |
| :-: | :--- | :--- | :---: | :---: | :--- | :--- |
| 1 | **`GFC1 v2`** | `GFC1\x02\x00` (`47 46 43 31 02 00`) | `u16=2` | 80 B | 尾 32B `SHA-256` + 可选 `BLAKE3` CAS 根 | `16 MiB` / `16` 节 |
| 2 | **`GFI1 v2`** | `GFI1\x02\x00` (`47 46 49 31 02 00`) | `u16=2` | 208 B | 尾 32B `SHA-256` | `4 MiB` / `16` 节 |
| 3 | **`GFCBOR1`** | `GFCBOR1\x01` (`47 46 43 42 4F 52 31 01`) | `u8=1` | 16 B | 尾 4B `CRC32C` 或 32B `BLAKE3` | Zone A `64 KiB` / Zone C `16 MiB` |
| 4 | **`GFTSPAN1`** | `GFTSPAN1` (`47 46 54 53 50 41 4E 31`) | `u16=1/2` | 52 B | 尾 32B `BLAKE3` | `64 MiB` / `4M` 条目 |
| 5 | **`GSP2`** | `GSP2\x02\x00` (`47 53 50 32 02 00`) | `u16=2` | 64 B | 尾 32B `BLAKE3` | `8 MiB` 快照负载 |
| 6 | **`GFTREC01`** | `GFTREC01` (`47 46 54 52 45 43 30 31`) | `u16=1` | 64 B | 每帧 `CRC32C` + 链式 `BLAKE3` | 单帧 `4 MiB` / 流无上限 |
| 7 | **`GFVM1`/`GFPLG1`** | `GFPLG1\x00\x01` (`47 46 50 4C 47 31 00 01`) | `u16=1` | 64 B | 尾 32B `BLAKE3` + 可选 Ed25519 | `8 MiB` / `262,144` 指令 |
| 8 | **`gift.diag.v1` / `GFENV1`** | NDJSON UTF-8 / `GFENV1\x00\x01` (`47 46 45 4E 56 31 00 01`) | `v1` / `u16=1` | — / 64 B | JSON Schema / 16B AEAD Tag | 单行 `256 KiB` / 密文 `16 MiB` |

---

## 1. `GFC1 v2`：Wall 2 证明证书二进制协议

`GFC1 v2` 是 `gift-verify`（P6）经 `gift-codegen-rust`（P7）向独立验证器 `gift-verifier`（P8，Wall 2 TCB）传递机器可检证明的唯一二进制格式。为彻底杜绝递归解析导致的栈溢出，所有项（Term）与子句必须按**严格拓扑序 DAG**排列。

### 1.1 80 字节定长头部布局（Little-Endian）

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 4 B | `magic` | `[u8; 4]` | `47 46 43 31` (`"GFC1"`)；与 `0x04` 组合构成 5 字节协议前缀 `GFC1\x02` |
| `0x04` | 2 B | `version` | `u16` | 必须为 `0x0002`（v2）；`v1` 不支持 `0x0A..0x19` 扩展操作码 |
| `0x06` | 2 B | `flags` | `u16` | `bit0=HAS_WITNESS`（含反重言式见证）；`bit1=ALLOW_DEV_HOLES`（仅 `--dev` 允许）；`bit2=HAS_BLAKE3_ROOT`；`bit3..15=0` |
| `0x08` | 4 B | `total_len` | `u32` | 完整文件字节数（含头部、节目录、各节与末尾校验），`<= 16,777,216` |
| `0x0C` | 4 B | `section_count` | `u32` | 节目录项数，`1 <= section_count <= 16` |
| `0x10` | 32 B | `ast_fn_sha256` | `[u8; 32]` | 目标 `core_m0` 函数 `syn::ItemFn` 规范 AST 的 `SHA-256("GIFT:FN:V1\0")` |
| `0x30` | 32 B | `vc_sha256` | `[u8; 32]` | 从函数体与 `#[doc = "gift:vc:v1:..."]` 独立重提的 `!VC` 哈希 `SHA-256("GIFT:VC:V1\0")` |

### 1.2 节目录（16 字节/项，按 `section_tag` 严格升序且物理紧密连续无空洞）
每项结构：`tag: u16 | reserved: u16 (=0) | offset: u32 | length: u32 | elem_count: u32`。

| `section_tag` | 节名称 | 必选性 | 内容与结构约束 |
| :---: | :--- | :---: | :--- |
| `0x0001` | `META` | 必选 | `fn_symbol`（`u16` 长 + UTF-8）、`target_ptr_bytes: u8`（4 或 8）、`stack_limit_bytes: u32`（注：依 `HC-07` 不含 `unicode_ver`） |
| `0x0002` | `TERMS` | 必选 | 拓扑排序 DAG 节点表：`node_id = 0..N-1`，任意子节点索引严格满足 `child_id < node_id`（线性单遍解码，零递归） |
| `0x0003` | `CLAUSES` | 必选 | 规范 `ULEB128` 长度 + 严格升序去重文字（Literal：`SLEB128`，正为肯定项，负为否定项） |
| `0x0004` | `STEPS` | 必选 | 证明步序列：`op: u8 | flags: u8 | payload_len: u32 | payload_bytes`；终步必须推出空子句 `EmptyClause` |
| `0x0005` | `WITNESS` | `flags&1` | `AntiTautologyWitness` 满足赋值表 + `pred_ast_sha256`（`GIFT:PRED:V1\0`），防止前提矛盾导致空洞证明 |
| `0x0006` | `CAS_ROOT` | `flags&4` | 非 TCB 索引附加的 32B `blake3_root`（`BLAKE3("GIFT:GFC1:ROOT:V2\0", header||sections)`），供 `GFTPC001` 证明缓存与 `GFCAS2` 去重索引使用；Wall 2 验证器跳过该节哈希校验仅检查长度 `== 32` |

### 1.3 `TERMS` DAG 节点编码与 `STEPS` 规范操作码表（`ver = 2`）
`TERMS` 节点头：`term_kind: u8 | arity: u8 | aux: u16 | args: [ULEB128; arity]`（`0x01 Var`, `0x02 ConstInt(SLEB128)`, `0x03 App(sym_id)`, `0x04 AdtCtor(ctor_id)`, `0x05 MapSelect`, `0x06 MapStore`, `0x07 Eq`, `0x08 Le`, `0x09 Add/Sub/Mul`）。

| 操作码 | 名称 | 理论域 | 证明步负载与 Wall 2 线性检查规则 |
| :---: | :--- | :--- | :--- |
| `0x01` | `Input` | 输入前提 | `clause_id: u32`，必须与 `vc_sha256` 重提的 `!VC` 原始子句一致 |
| `0x02` | `Rup` | 归结 / Resolution | `target_clause_id: u32` + `hint_count: ULEB128` + 单元传播提示子句 ID 序列（反向单元传播） |
| `0x03` | `EqChain` | EUF | `lhs_term`, `rhs_term` + 等式/同余步链（零并查集，O(L) 直接比对） |
| `0x04` | `AdtInj` | ADT 单射 | 构造子 `C(a_1..a_k) = C(b_1..b_k) => a_i = b_i` |
| `0x05` | `AdtDisj` | ADT 互斥 | 不同构造子 `C_1(...) != C_2(...)` 直接导出矛盾 |
| `0x06` | `Farkas` | 线性整数算术 (LIA) | 溢出安全 `I256` 非负乘子 $\lambda_i > 0$ 与不等式 ID，验证 $\sum \lambda_i e_i \equiv (0 \le -c), c > 0$ |
| `0x07` | `SliceLen` | 切片长度 | 切片/数组长度非负与边界公理 |
| `0x08` | `EuclidScale` | 定点/货币缩放 | `Decimal<S>`/`Money<C>` 欧几里得缩放与余数守恒公理 |
| `0x09` | `NonNegMul` | 单调非负乘 | `a >= 0 ∧ b >= 0 => a * b >= 0` |
| `0x0A` | `PolyCone` | 非线性多项式 (NIA) | 盒内安全 `BigInt` 稀疏多项式规范化 + SOS/McCormick 锥组合恒等式 |
| `0x0B` | `IntervalCert` | 区间与超越函数 | 盒内安全 `BigRat` 仿射/Taylor 区间包围证书，误差上界 `<= 1 ULP` |
| `0x0C` | `StackBound` | 静态栈上界 | `call_dag_topo` 每帧保守 `-O0` 栈帧字节与 DP 上界证明 `stack_upper <= target_stack / 4` |
| `0x0D..0x0F` | `RESERVED` | — | 无条件 Fail-Closed 拒绝（`E-TCB-UNKNOWN-OPCODE`） |
| `0x10..0x19` | `Coll/Map/Undo` | 集合与内存 | `0x10 OptExhaust`, `0x11 CollBounds`, `0x12 MapEmpty`, `0x13 MapRoW`, `0x14 MapDel`, `0x15 MapDelta`, `0x16 SetAx`, `0x17 VecPushPop`, `0x18 VecSet`, `0x19 SlabUndoInv` |
| `0x1A..0xFE` | `RESERVED` | — | 无条件 Fail-Closed 拒绝（`E-TCB-UNKNOWN-OPCODE`） |
| `0xFF` | `DevHole` | 开发信任洞 | 仅 `--dev` 且 `flags&2 != 0` 允许；`--strict` / `--release` 一律硬拒绝 |

### 1.4 尾部校验与 Wall 2 抗模糊 DoS 上限
- **尾部 32 字节**：`file_sha256 = SHA-256(E("GIFT:GFC1:FILE:V1\0", bytes[0..total_len-32]))`。
- **硬性上限**：`MAX_GFC1_BYTES = 16 MiB`、`MAX_SECTIONS = 16`、`MAX_TERMS = 262,144`、`MAX_CLAUSES = 131,072`、`MAX_LITS_PER_CLAUSE = 4,096`、`MAX_PROOF_STEPS = 524,288`、`MAX_HINTS_PER_STEP = 1,024`、`MAX_SYM_LEN = 4,096`、`MAX_WITNESS_VARS = 1,024`。

---

## 2. `GFI1 v2`：紧凑 LLM/LSP 接口摘要协议（`.gift_iface`）

`GFI1 v2` 是跨包增量编译（Salsa 2022 Early-Cutoff 防火墙）、LSP 秒级补全、`gift bindgen` 多语言 SDK 生成以及 AI 代理 `gift context --gfi1`（压缩 85–95% Token 且保持 KV-Cache 稳定）的唯一二进制接口契约。所有哈希均按规范排序 UTF-8 名称计算，严格剥离私有函数体、行号、`FileId`、`CirNodeId` 与非文档注释。

### 2.1 208 字节定长头部布局（Little-Endian）

| 偏移 | 长度 | 字段名 | 类型 | 域分离与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 4 B | `magic` | `[u8; 4]` | `47 46 49 31` (`"GFI1"`) |
| `0x04` | 2 B | `version` | `u16` | `0x0002`（v2） |
| `0x06` | 2 B | `flags` | `u16` | `bit0=IS_STDLIB`、`bit1=HAS_CORE_M0`、`bit2=HAS_SCHEMA_WIRE_MANIFEST`、`bit3=HAS_LLM_STUBS`、`bit4..15=0` |
| `0x08` | 4 B | `total_len` | `u32` | 文件总长，`<= 4,194,304`（4 MiB） |
| `0x0C` | 4 B | `section_count` | `u32` | 节数，`1 <= section_count <= 16` |
| `0x10` | 32 B | `type_effect_hash` | `[u8; 32]` | `SHA-256("GIFT:IFACE:TYPE_EFF:V1\0")`：导出类型、泛型约束、Remy 效应行签名哈希 |
| `0x30` | 32 B | `zone_seam_hash` | `[u8; 32]` | `SHA-256("GIFT:IFACE:ZONE_SEAM:V1\0")`：Zone A/B/C 边界与可见性（`export`/`pkg`/`workspace`）哈希 |
| `0x50` | 32 B | `memir_contract_hash` | `[u8; 32]` | `SHA-256("GIFT:IFACE:MEMIR:V1\0")`：MVS-2A 借用/`var`/线性租约与栈上界契约哈希 |
| `0x70` | 32 B | `spec_summary_hash` | `[u8; 32]` | `SHA-256("GIFT:IFACE:SPEC:V1\0")`：9 子句 `spec` 契约摘要与证明状态（`Proven`/`Dst`/`Trust`）哈希 |
| `0x90` | 32 B | `core_m0_surface_hash` | `[u8; 32]` | `SHA-256("GIFT:SEAM:V1\0")`：Zone A 公开表面冻结哈希（无 `core_m0` 时全零） |
| `0xB0` | 32 B | `schema_compat_hash` | `[u8; 32]` | `SHA-256("GIFT:IFACE:SCHEMA:V1\0")`：外部线缆 Schema 兼容指纹（即 `X-Gift-Schema-FP` 源） |

### 2.2 节目录（16B/项，升序紧密连续）与内容契约

| `section_tag` | 节名称 | 内容编码规格 |
| :---: | :--- | :--- |
| `0x0001` | `PKG_META` | 包名、SemVer、`edition`、`unicode_ver`（如 `"16.0.0"`，依 `HC-07` 锁定于此）、依赖 `GFI1` 哈希表 |
| `0x0002` | `EXPORTS` | 按全限定名升序排列的导出符号表：可见性 `u8`（0=export, 1=pkg, 2=workspace）、签名（参数/返回/`! E`/效应行 `with ...`）、`/// Deprecated(since=...)` 结构化元数据 |
| `0x0003` | `SPEC_SUMMARIES` | 每个导出函数的 `requires`/`ensures`/`conserves`/`invariant` 规范化 AST 摘要 + 证据等级 `u8`（`0=Proven`, `1=Dst`, `2=Trust`）+ 对应 `GFC1 v2` `vc_sha256` 与 `by trust` 到期时间戳 |
| `0x0004` | `M0_SURFACE` | 仅 `flags&2 != 0`：Zone A `core_m0` 5 参数 ABI 符号清单与 `StepCtx`/`CoreErr` 布局指纹，供 Wall 2 `seam_freeze` 零 `gift-ir` 独立校验 |
| `0x0005` | `SCHEMA_WIRE_MANIFEST` | 仅 `flags&4 != 0`：导出持久化类型的 3 层线缆标签表（`#N`、自动 `BLAKE3` 标签、墓碑区间、开放枚举标记），直接驱动 `gift bindgen`（TS/Python/Go/Swift/OpenAPI/Protobuf） |

- **尾部 32 字节**：`file_sha256 = SHA-256(E("GIFT:GFI1:FILE:V1\0", bytes[0..total_len-32]))`。
- **DoS 上限**：`MAX_GFI1_BYTES = 4 MiB`、`MAX_EXPORTS = 65,536`、`MAX_SPEC_CLAUSES_PER_FN = 256`、`MAX_TYPE_DEPTH = 32`。

---

## 3. `GFCBOR1`：规范确定性线缆编解码器

`GFCBOR1` 基于 RFC 8949 §4.2 核心确定性编码（Core Deterministic Encoding, CDE），在 `no_std` 侧以 `minicbor`、主机侧以 `ciborium` 为底层内核，外包 ~120 LOC 严格规范与抗 DoS 验证层，确保同一逻辑值在任意架构与语言绑定下产生**唯一字节序列**。

### 3.1 16 字节线缆帧头与校验尾

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic_ver` | `[u8; 8]` | `47 46 43 42 4F 52 31 01` (`"GFCBOR1\x01"`) |
| `0x08` | 2 B | `flags` | `u16` | `bit0=TRAILER_BLAKE3`（`0` 为 4B `CRC32C`，`1` 为 32B `BLAKE3("GIFT:CBOR:FRAME:V1\0")`）；`bit1=ZONE_A_STRICT`；`bit2..15=0` |
| `0x0A` | 2 B | `schema_tag` | `u16` | 可选类型注册表短标签（无注册时为 `0`） |
| `0x0C` | 4 B | `payload_len` | `u32` | 紧随其后的规范 CBOR 负载字节长度 |

### 3.2 严格规范编码律（CDE + 3-Tier Wire Identity）
1. **最短整数编码（Canonical Shortest Integers）**：所有主类型 0/1 整数、数组/Map 长度、标签号必须使用最短附加信息（`0..23` 内联，`24..255` 占 1B，`256..65535` 占 2B，`65536..u32::MAX` 占 4B，其余 8B）；非最短编码立即报 `E-WIRE-NON-CANONICAL`。
2. **禁止不定长项与 Zone A 浮点**：严格禁止 CBOR 不定长字节串/文本/数组/Map（`0x1F` / `0xFF` break）；`ZONE_A_STRICT` 模式下禁止主类型 7 浮点数（`f16`/`f32`/`f64`/`NaN`）。
3. **Map 键严格排序**：Map 键（无论整数标签还是 UTF-8 字符串）按**规范 CBOR 编码后的字节长度升序，长度相等时按无符号字节字典序升序**排列，禁止重复键。
4. **3 层线缆标签与永久墓碑（Wire Tags & Tombstones）**：
   - **Tier 1（内部瞬态类型）**：无显式标签，仅内存使用。
   - **Tier 2（持久化类型默认）**：由 `GFI1 v2` 自动按 `BLAKE3("GIFT:WIRE:FIELD:V1\0", type_wire_name || field_wire_name)` 取低 31 位正整数作为稳定标签（重命名字段通过 `as "old_name"` 保持标签不变）。
   - **Tier 3（紧凑显式标签）**：支持 `1:` / `#1` 紧凑正整数标签（`1..=268_435_455`），编码为 CBOR 无符号整数键。
   - **永久墓碑（Permanent Tombstones）**：源代码中声明的 `3: _` 或 `_ #3` / `_ #5..=6` 墓碑标签永久写入 `SCHEMA_WIRE_MANIFEST`。编码器禁止发出墓碑键；严格解码器遇到墓碑键报 `E-WIRE-TOMBSTONE-RESURRECT`；向前兼容滚动升级期间，未识别的新增非墓碑键仅在开放类型（`| ..` 或 `open`）下允许跳过。

### 3.3 Gift 专属 CBOR 语义标签注册表（`39901..39907`）

| CBOR Tag | Gift 类型 | 规范负载编码 |
| :---: | :--- | :--- |
| `39901` | `Decimal<S>` / `ScaledI64<S>` | `[mantissa: i64/i128_bytes, scale: u8]` |
| `39902` | `Money<C>` | `[iso4217_ascii: text(3), minor_units: i128_bytes, scale: u8]` |
| `39903` | `WallTime` (UTC ns) | `i64`（自 Unix Epoch 纳秒） |
| `39904` | `LogicalMono` | `u64`（单调逻辑时钟） |
| `39905` | `Uuid` / `TenantId` | `bstr(16)`（16 字节定长字节串） |
| `39906` | `StaleView<T>` | `[source_epoch: u64, inner_value: T]` |
| `39907` | `SealedPii<T,S,P>` | `bstr`（完整内嵌 `GFENV1` 加密信封字节流） |

### 3.4 `DecodeCursor` 五重抗 DoS 硬上限
| 维度 | Zone A (`core_m0`) | Zone B/C (`host_rt`) | 违规错误码 |
| :--- | :---: | :---: | :--- |
| 最大嵌套深度 `max_depth` | `16` | `64` | `E-WIRE-MAX-DEPTH` |
| 单帧最大字节 `max_bytes` | `64 KiB` | `16 MiB` | `E-WIRE-BUDGET-EXCEEDED` |
| 单容器最大元素 `max_items` | `4,096` | `131,072` | `E-WIRE-CONTAINER-LIMIT` |
| 单字符串/字节串上限 | `16 KiB` | `4 MiB` | `E-WIRE-STRING-LIMIT` |
| 未知字段跳过字节上限 | `0 B`（Zone A 禁未知键） | `64 KiB` | `E-WIRE-UNKNOWN-OVERFLOW` |

---

## 4. `GFTSPAN1` / `GFTSPAN2`：无损源码跨度与 Trivia 伴随格式

`GFTSPAN1`（及向后兼容扩展版 `GFTSPAN2`，默认路径 `target/gift_spans.bin`，发布时作为 Cosign 签名 OCI 1.1 Referrer 随 Distroless 镜像附带）是源码位置映射、无损 `TriviaMap` 格式化与零泄漏符号化（禁止向用户暴露 `_sN`、`__bb` 或生成 `.rs` 路径）的唯一伴随表。**严禁**与持久化快照 `GSP2` 混用（参见 Erratum `NC-04`）。

### 4.1 52 字节定长头部布局（Little-Endian）

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | `47 46 54 53 50 41 4E 31` (`"GFTSPAN1"`) 或 `...32` (`"GFTSPAN2"`) |
| `0x08` | 2 B | `version` | `u16` | `1`（`GFTSPAN1`）或 `2`（`GFTSPAN2`，启用 `TriviaMap` 与 `DefSym` 扩展） |
| `0x0A` | 2 B | `flags` | `u16` | `bit0=HAS_DEFSYM`、`bit1=HAS_TRIVIA_MAP`、`bit2=HAS_CPS_FRAME_MAP`、`bit3..15=0` |
| `0x0C` | 4 B | `file_count` | `u32` | 文件表项数，`<= 65,536` |
| `0x10` | 4 B | `entry_count` | `u32` | 36 字节跨度项总数，`<= 4,194,304` |
| `0x14` | 32 B | `build_hash` | `[u8; 32]` | 本次构建的 `BLAKE3("GIFT:BUILD:V1\0")`，与二进制内嵌常量严格匹配 |

### 4.2 文件表、36 字节定长 Span 表与 `TriviaMap` 伴随段
1. **文件表（紧接头部）**：按 `file_id = 0..file_count-1` 稠密排列，每项为：
   `file_id: u32 | role: u8 (0=GiftSource, 1=ProfileSugar, 2=GeneratedRust, 3=NativeRustL4) | reserved: u8 (=0) | path_len: u16 | path_utf8: [u8; path_len] | content_blake3: [u8; 32]`（v1 省略 `content_blake3`，v2 必选）。
2. **36 字节定长 Span 条目表**：必须按 `(gen_file_id, gen_byte_lo, gen_byte_hi, ir_node_id, src_file_id, src_byte_lo)` 严格字典序升序排列，支持 $O(\log N)$ 二分查找：

| 偏移 | 长度 | 字段名 | 类型 | 语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 12 B | `gen_file_id / gen_byte_lo / gen_byte_hi` | `u32 × 3` | 生成 Rust 文件 ID 及字节半开区间 `[lo, hi)` |
| `0x0C` | 12 B | `src_file_id / src_byte_lo / src_byte_hi` | `u32 × 3` | 原始 `.gift` 文件 ID 及源码字节区间 `[lo, hi)` |
| `0x18` | 4 B | `ir_node_id` | `u32` | `CirNodeId`；编译器合成节点填 `0xFFFF_FFFF` |
| `0x1C` | 4 B | `sugar_origin` | `u32` | 语法糖展开父跨度索引；直接映射填 `0xFFFF_FFFF` |
| `0x20` | 4 B | `pass_origin / zone / kind / reserved` | `u8 × 4` | `pass_origin` (`P0..P8`), `zone` (`0=A,1=B,2=C`), `kind` (`0=Expr,1=Stmt,2=Spec,3=CpsYield,4=ErrSite`), `reserved=0` |

3. **无损 `TriviaMap` 伴随段（`flags&2 != 0`）**：`trivia_count: u32` 后接按 `(src_file_id, byte_lo)` 排序的 16B 条目：`src_file_id: u32 | byte_lo: u32 | byte_hi: u32 | owner_ir_node: u32 | trivia_kind: u8 (0=LineComment, 1=DocComment, 2=DeprecatedDoc, 3=BlankLine) | attach_side: u8 (0=Leading, 1=Trailing) | reserved: u16 (=0)`。保障 `gift fmt` 与重构工具 100% 保留注释与 `/// Deprecated(since=...)`。
4. **`DefSym` 与 `CpsFrameMap` 扩展段（`flags&1` / `flags&4`）**：记录源级符号名、局部绑定名及 `(state_variant -> src_span_idx, var_slots[])`，供 DAP 时间旅行调试器还原 `GSP2` 帧内变量。
5. **尾部 32 字节**：`file_blake3 = BLAKE3(E("GIFT:SPAN:FILE:V1\0", bytes[0..len-32]))`。DoS 上限：`MAX_SPAN_FILE_BYTES = 64 MiB`、`MAX_TRIVIA_ENTRIES = 8,388,608`。

---

## 5. `GSP2`：持久化 CPS 快照协议、源码级调试映射与 Postgres 持久化 Schema

`GSP2`（`ver = 2`）专用于 `PersistedCps<S>` 长生命周期工作流的跨进程/跨版本挂起帧序列化（Axiom A2 保证跨 Epoch 安全恢复）。源码级调试信息通过 `build_hash` + `state_variant` 关联外部 `GFTSPAN2` 的 `CpsFrameMap`（避免生产快照携带调试符号体积膨胀）。

### 5.1 64 字节定长头部布局（Little-Endian）

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 4 B | `magic` | `[u8; 4]` | `47 53 50 32` (`"GSP2"`) |
| `0x04` | 2 B | `version` | `u16` | `0x0002`（v2） |
| `0x06` | 2 B | `flags` | `u16` | `bit0=HAS_TENANT_MAC`、`bit1=COMPRESSED_ZSTD`（仅对 `>4 KiB` 负载且须先校验解压后上限）、`bit2=HAS_DEBUG_REF`、`bit3..15=0` |
| `0x08` | 8 B | `epoch_id` | `u64` | 写入该快照时的集群滚动演化 Epoch（与 `gift_schema_control` 对齐） |
| `0x10` | 32 B | `schema_hash` | `[u8; 32]` | `BLAKE3("GIFT_CPS_SCHEMA_V1\0", workflow_type || state_machine_sig)` |
| `0x30` | 4 B | `state_variant` | `u32` | CPS 状态机挂起点变体号（同步索引 `GFTSPAN2` `CpsFrameMap` 实现源码级单步调试） |
| `0x34` | 4 B | `payload_len` | `u32` | 紧随其后的 `GFCBOR1` 负载字节数，`<= 8,388,608`（8 MiB） |
| `0x38` | 8 B | `reserved` | `u64` | 必须为 `0x0000_0000_0000_0000` |

### 5.2 规范负载与尾部完整性
- **负载结构（`GFCBOR1` Map，键 `1..6` 升序）**：
  - `1`: `tenant_header`（`{tenant_id: Tag(39905), session_role: u16, mac: bstr(32)}` — `BLAKE3-keyed` 防跨租户重放）
  - `2`: `workflow_id`（`text`）与 `fence_token`（`u64`）
  - `3`: `captured_locals`（按 `state_variant` 声明的 `#N` 字段表编码；所有持久化领域引用自动标记 `Tag(39906) StaleView` 以执行 `TS-CPS-1` 跨挂起衰减律）
  - `4`: `pending_wait`（挂起原因：`Timer(WallTime)` | `Signal(key)` | `E2Outbox(outbox_id)` | `HitlApproval(ticket_id)`）
  - `5`: `debug_ref`（仅 `flags&4 != 0`：`{build_hash: bstr(32), yield_span_id: u32, call_stack: [u32]}`）
- **尾部 32 字节**：`frame_blake3 = BLAKE3(E("GIFT:GSP2:FRAME:V1\0", header || payload))`。
- **DoS 上限**：压缩比上限 `<= 16:1`，解压后严格 `<= 8 MiB`，`call_stack` 深度 `<= 64`。

### 5.3 Postgres 持久化 Schema（强 RLS + 乐观锁 + 4 态幂等表）

```sql
CREATE TABLE gift_schema_control (
  service_name        TEXT PRIMARY KEY,
  min_live_pod_epoch  BIGINT NOT NULL CHECK (min_live_pod_epoch >= 1),
  active_write_epoch  BIGINT NOT NULL CHECK (active_write_epoch >= min_live_pod_epoch),
  updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE gift_cps_snapshots (
  tenant_id           UUID        NOT NULL,
  workflow_id         TEXT        NOT NULL,
  workflow_type       TEXT        NOT NULL,
  data_epoch          BIGINT      NOT NULL,
  state_tag           INTEGER     NOT NULL, -- 对应 GSP2 state_variant
  version             BIGINT      NOT NULL CHECK (version >= 1),
  fence_token         BIGINT      NOT NULL,
  status              SMALLINT    NOT NULL CHECK (status IN (0,1,2,3)), -- 0=Running,1=Parked,2=Completed,3=Halted
  wake_at             TIMESTAMPTZ,
  gsp2_frame          BYTEA       NOT NULL CHECK (octet_length(gsp2_frame) <= 8388704),
  frame_blake3        BYTEA       NOT NULL CHECK (octet_length(frame_blake3) = 32),
  updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, workflow_id)
);
CREATE INDEX idx_gift_cps_wake ON gift_cps_snapshots (wake_at) WHERE status = 1 AND wake_at IS NOT NULL;
ALTER TABLE gift_cps_snapshots ENABLE ROW LEVEL SECURITY;
CREATE POLICY rls_gift_cps_tenant ON gift_cps_snapshots
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid);

CREATE TABLE gift_idempotency (
  tenant_id           UUID        NOT NULL,
  idempotency_key     TEXT        NOT NULL,
  outcome_state       SMALLINT    NOT NULL CHECK (outcome_state IN (1,2,3,4)), -- 1=CommittedOk,2=CommittedFail,3=Compensated,4=Halted
  request_blake3      BYTEA       NOT NULL CHECK (octet_length(request_blake3) = 32),
  response_gfcbor     BYTEA,
  expires_at          TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (tenant_id, idempotency_key)
);
ALTER TABLE gift_idempotency ENABLE ROW LEVEL SECURITY;
CREATE POLICY rls_gift_idemp_tenant ON gift_idempotency
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

---

## 6. `GFTREC01`：生产飞行记录仪与单命令 DST 重放轨迹格式（`*.gftr`）

`GFTREC01` 通过无等待单生产者单消费者环形缓冲（`rtrb`）在生产环境以亚微秒开销持续录制非确定性边界输入（时钟、随机种子、网络/DB/LLM 响应、故障注入），使任意线上 P0 事故均可由单命令 `gift replay incident.gftr` 在本地 `SimRuntime` 与 `gift debug --replay` 中实现 100% 逐比特时间旅行复现。

### 6.1 64 字节定长文件头（Little-Endian）

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | `47 46 54 52 45 43 30 31` (`"GFTREC01"`) |
| `0x08` | 2 B | `version` | `u16` | `0x0001` |
| `0x0A` | 2 B | `flags` | `u16` | `bit0=PII_PSEUDONYMIZED`（生产导出必置 1）、`bit1=ZSTD_FRAMES`、`bit2=HAS_LLM_TRANSCRIPT`、`bit3..15=0` |
| `0x0C` | 4 B | `unicode_ver` | `u32` | 打包版本 `(major << 16) | (minor << 8) | patch`（如 `16.0.0` = `0x0010_0000`） |
| `0x10` | 8 B | `dst_seed` | `u64` | `ChaCha8Rng` 根确定性种子 |
| `0x18` | 8 B | `start_wall_ns` | `i64` | 录制起始 UTC 纳秒时间戳 |
| `0x20` | 32 B | `build_hash` | `[u8; 32]` | 与 `GFTSPAN2` 及可执行文件绑定的 `BLAKE3("GIFT:BUILD:V1\0")` |

### 6.2 流式记录帧布局（24B 帧头 + 负载 + 4B `CRC32C`）

| 偏移 | 长度 | 字段名 | 类型 | 语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `seq_no` | `u64` | 严格单调递增序号（`0, 1, 2, ...`），缺号即判定截断/丢失 |
| `0x08` | 8 B | `logical_mono` | `u64` | 对应 `StepCtx.logical_mono`，驱动 `SimRuntime` `EventPQ` 字典序调度 |
| `0x10` | 2 B | `node_id` | `u16` | 分布式仿真/生产逻辑节点 ID |
| `0x12` | 1 B | `rec_kind` | `u8` | 记录类型（见下表 `0x01..0x09`） |
| `0x13` | 1 B | `frame_flags` | `u8` | `bit0=IS_KEYFRAME`、`bit1=PII_REDACTED`、`bit2..7=0` |
| `0x14` | 4 B | `payload_len` | `u32` | 负载 `GFCBOR1` 字节数，`<= 4,194,304`（4 MiB） |
| `0x18` | `N` B | `payload` | `[u8; N]` | 规范 `GFCBOR1` 事件/响应/快照载荷 |
| `0x18+N` | 4 B | `frame_crc32c` | `u32` | 覆盖 `0x00 .. 0x18+N` 的 Castagnoli `CRC32C` |

| `rec_kind` | 名称 | 载荷内容与重放语义 |
| :---: | :--- | :--- |
| `0x01` | `StepIn` | 入口 `(State_hash, Event_GFCBOR1, StepCtx)`；若 `IS_KEYFRAME=1` 则附完整 `GSP2` 检查点 |
| `0x02` | `StepOut` | `StepDecision`（`Commit`/`Park`/`Reject`）+ `next_state_blake3` + `outbox_len` |
| `0x03` | `HostCall` | Zone B/C 外部调用请求摘要（效应名、方法 ID、`request_blake3`、`fence_token`） |
| `0x04` | `HostReply` | 外部响应（DB 行集、HTTP 状态/体、`SimLlm` 响应或超时错误），重放时直接回注 |
| `0x05` | `ClockSync` | 外部 `WallTime` 跳变观测值，保证重放时时钟零漂移 |
| `0x06` | `FaultInject` | 8 算子故障代数注入事件（丢包、乱序、分区、崩溃重启、时钟偏斜、磁盘满、慢响应、合同漂移） |
| `0x07` | `VmTraceDigest` | 32B `BLAKE3("GIFT:VM:TRACE:V1\0")` 供 Path A (`rustc`) vs Path C (`gift-vm`) DDC 差分比对 |
| `0x08` | `PiiTombstone` | 脱敏/伪匿名化映射声明（替换 `@pii`/`SealedPii` 为确定性 HMAC 假名，禁止明文落盘） |
| `0x09` | `StreamEof` | 尾部锚帧：32B 链式哈希 `H_n = BLAKE3("GIFT:REC:STREAM:V1\0", H_{n-1} || frame_bytes)` |

---

## 7. `GFVM1`：`gift-vm` 16 字节定长类型化寄存器字节码 ISA 与加权燃料表

`GFVM1` 是 `gift-vm`（覆盖 `<50ms` 本地开发、`std.plugin` 热更新多租户规则、Path C 零 `rustc` DDC 差分预言机与 `P3.75 const` 沙箱求值 4 大角色）的字节码指令集，封装于 `GFPLG1` 容器中，与 AOT `rustc` 共享同一份 `#![no_std]` `gift-core-axioms::kernels` 实现零漂移语义等价。

### 7.1 `GFPLG1` 64 字节容器头部与节目录
- **头部（64B LE）**：`0x00 magic="GFPLG1\x00\x01"` (8B) | `0x08 flags: u16` (`bit0=HAS_GFC1`, `bit1=HAS_ED25519_SIG`, `bit2=ZONE_A_PURE`) | `0x0A abi_ver: u16 (=1)` | `0x0C total_len: u32` (`<= 8 MiB`) | `0x10 section_count: u32` (`<= 16`) | `0x14 entry_func_id: u32` | `0x18 wcf_upper_total: u64`（静态最坏燃料上界） | `0x20 iface_hash: [u8; 32]`（绑定 `GFI1 v2` `type_effect_hash`）。
- **节目录（16B/项，升序）**：`0x01 META`, `0x02 TYPES`, `0x03 CONSTS`, `0x04 DFAS`（`StaticDfaView` 自动机表）, `0x05 IMPORTS`, `0x06 FUNCS`, `0x07 CODE`（16B 对齐 `Instr` 数组）, `0x08 SWITCHES`, `0x09 FUEL_WCF`, `0x0A GFC1`（可选内嵌 `GFC1 v2` 证书）, `0x0B SIG`（可选 64B Ed25519 签名）。尾部附 32B `BLAKE3("GIFT:GFPLG1:FILE:V1\0")`。

### 7.2 16 字节定长指令字布局（`#[repr(C)]`, 16B 对齐，$O(1)$ PC 索引）

```text
Offset:  0x00     0x01      0x02..0x03   0x04..0x07   0x08..0x0B   0x0C..0x0F
       +--------+---------+------------+------------+------------+------------+
       | op: u8 |flags: u8|  aux: u16  |  dst: u32  |   a: u32   |   b: u32   |
       +--------+---------+------------+------------+------------+------------+
寄存器寻址：平坦 u32 窗口 regs[reg_base + idx]（彻底消除 256/65535 寄存器上限）
```

**`ValueSlot` 运行时类型标签（安全 Rust `Copy` 枚举）**：`0=Uninit`, `1=Moved`（线性/MVS-2A 消费后置位）, `2=Unit`, `3=Bool`, `4=I64`, `5=U64`, `6=I128`, `7=U128`, `8=ScaledI64{mantissa,scale}`, `9=WallTime(i64)`, `10=LogicalMono(u64)`, `11=StaticStr(u32)`, `12=StaticDfa(u32)`, `13=Lease(LeaseId)`, `14=CoreErr(24B)`, `15=ArenaRef(ArenaHandle)`。

### 7.3 核心操作码与加权燃料计费表（Weighted Fuel Table）

| `op` | 助记符 | 语义与操作数（`dst / a / b / aux`） | 基础燃料 `w(op)` | 额外比例燃料公式 |
| :---: | :--- | :--- | :---: | :--- |
| `0x01` | `LoadConst` | `regs[dst] = CONSTS[a]`（`aux=type_tag`） | `1` | `0` |
| `0x02` | `Move` | `regs[dst] = regs[a]; regs[a] = Moved` | `1` | `0` |
| `0x03` | `Copy` | 标量 $O(1)$ 复制或 Arena 深拷贝 | `1` | Arena 对象：`ceil(bytes / 16)` |
| `0x04..0x06` | `CheckedAdd/Sub/Mul` | 溢出检查整数/`ScaledI64` 运算，溢出跳转或返 `CoreErr` | `2` (`Mul=3`) | `I128/U128`: `+2` |
| `0x07..0x08` | `DivEuclid/RemEuclid` | 除零检查欧几里得除/余 | `5` | `I128/U128`: `+4` |
| `0x09..0x0A` | `Cmp` / `BitOp` | `aux` 指定 `Eq/Ne/Lt/Le/Gt/Ge` 或 `And/Or/Xor/Shl/Shr` | `1` | `0` |
| `0x0B..0x0C` | `Jump` / `Branch` | 无条件跳转 `pc=dst`；条件 `if regs[a] { pc=dst } else { pc=b }` | `1` / `2` | `0` |
| `0x0D` | `SwitchTag` | 查 `SWITCHES[aux]` 稠密/稀疏跳转表（按枚举 tag `regs[a]`） | `3` | 稀疏二分：`ceil(log2(arms))` |
| `0x0E..0x10` | `MakeStruct/GetField/SetField` | 构造或访问结构体字段（`aux=field_idx`） | `2` / `1` / `2` | `MakeStruct`: `field_count` |
| `0x11..0x12` | `MakeEnum/UnwrapEnum` | 构造或解包枚举变体（`aux=variant_tag`） | `2` / `1` | `0` |
| `0x13` | `Call` | 调用 `FUNCS[a]`，实参为连续窗口 `regs[b .. b + aux]` | `8` | `+ arg_count` |
| `0x14` | `IntrinsicCall` | 调 `gift-core-axioms::kernels` 原语（`aux=intrinsic_id`） | `4` | 见下表比例燃料 |
| `0x15` | `BoundedFold` | 规范有序有界折叠循环（`aux=cap_bound`，静态终止保证） | `4` | 迭代前预扣 `iter_cap * body_wcf` |
| `0x16` | `YieldHostCall` | 挂起并返回 `VmStep::YieldHost { import_id: a, args: b..b+aux }` | `12` | `0` |
| `0x17` | `ChargeFuel` | **每个基本块首指令必选**：`fuel = fuel.checked_sub(a)?` | `0`（已预汇总） | `a = C_block(B) = sum_{i in B} w(i)` |
| `0x18..0x19` | `Trap` / `Return` | 立即终止返 `VmStep::Trap(aux)` / 返 `regs[a]` 并回卷 `ArenaMark` | `1` / `4` | `0` |

**比例原语燃料（`IntrinsicCall` 执行前预扣，不足即 `Trap::OutOfFuel`）**：
- `BoundedMap` 插入/删除：`4 + 2 * ceil(log2(len + 1)) + ceil(len / 4)`（SoA 二分 + `rotate_right/left`）
- `StaticDfaView::is_match`：`4 + ceil(input_len_bytes / 2)`（严格线性时间，零 ReDoS）
- `BoundedStr` 格式化/NFC 归一化：`4 + input_len_bytes`
- `GFCBOR1` 编解码：`8 + wire_bytes`

**静态最坏燃料上界 `WCF_upper` 与加载校验**：对 Zone A 无环 `M0-ANF` CFG/调用 DAG 在加载时执行 $O(|V|+|E|)$ 拓扑 DP 验证 `WCF_upper(entry) <= declared_wcf`；当运行时预算 `budget >= WCF_upper(entry)` 时数学保证绝不会发生中途 `OutOfFuel`。加载器硬上限：`MAX_FUNCS = 16,384`、`MAX_INSTRS = 262,144`、`MAX_REG_WINDOW = 65,536`、`MAX_CALL_DEPTH = 128`（均受 `[limits.vm]` Class 2 策略约束）。

---

## 8. `gift check --json`（`gift.diag.v1`）与 `GFENV1` GDPR 加密粉碎信封

### 8.1 `gift check --json`（`gift.diag.v1` NDJSON 诊断 Schema）
`gift check --json` 与 `gift verify --json` 每行输出一个 UTF-8 JSON 对象（NDJSON），面向 AI 代理自愈循环与 IDE/LSP 无缝集成。错误码采用**墓碑永不复用原则**，覆盖全工具链 **466 个统一诊断码注册表**（12 个正交命名空间前缀，按 Pass `P0`–`P8` 唯一归属）：

| 命名空间前缀 | 所属 Pass | 注册容量 | 典型职责与代表码 |
| :--- | :---: | :---: | :--- |
| `E-LEX-*` / `E-SYN-*` | `P0.0` / `P0.5` | `32` / `54` | 词法/Bidi/单位、LL(1) 与 Pratt 解析（`E-LEX-NO-AT`, `E-SYN-NO-TURBOFISH`） |
| `E-TYP-*` / `E-STATE-*` | `P1.0–1.5` / `P2.5` | `64` / `36` | HM 类型、货币/单位、孤儿/重叠、Typestate 生命周期（`E-STATE-STALE-ACROSS-YIELD`） |
| `E-EFF-*` / `E-MVS-*` / `E-MEM-*` | `P2.0–3.0` / `P4` | `48` / `44` | Remy 效应行、Rank-2 租户品牌、MVS-2A 借用与栈上界（`E-MVS-ALIAS-MUT`） |
| `E-REC-*` / `E-WIRE-*` | `P3.0` / `P7` | `32` / `38` | 幂等/补偿/Saga、CBOR 规范化与墓碑保护（`E-REC-COMPENSATE-IN-TX`, `E-WIRE-TOMBSTONE-RESURRECT`） |
| `E-VER-*` / `E-TCB-*` | `P6` / `P8` | `42` / `20` | 证据格、SMT 超时、`MARCO` MUS、Wall 2 拒证（`E-VER-WALL2-REJECT`, `E-TCB-UNKNOWN-OPCODE`） |
| `E-SEC-*` / `E-REFLECT-*` / `E-IFC-*` / `E-INT-*` / `E-SHD-*` | `P3.0–3.75` / RT | `32` | Mode 3 IFC、`Secret` 大小防泄漏、CRC32C 损坏、Shadow 生产 URL 拦截 |
| `W-*` | `P0`–`P7` | `24` | 告警类（`W-MEM-COW-QUADRATIC`, `W-STATE-VACUOUS-TRANSITION`, `W-DEPRECATED`） |

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://gift-lang.org/schemas/gift.diag.v1.json",
  "title": "Gift Diagnostic Wire Record (gift.diag.v1)",
  "type": "object",
  "additionalProperties": false,
  "required": ["schema", "code", "severity", "pass", "message", "primary_span", "spec_immutable", "fix_edits"],
  "properties": {
    "schema": { "const": "gift.diag.v1" },
    "code": {
      "type": "string",
      "pattern": "^(E-(LEX|SYN|TYP|STATE|EFF|MVS|MEM|REC|VER|WIRE|SEC|REFLECT|IFC|TCB|INT|SHD)|W-[A-Z]+)-[A-Z0-9-]+$",
      "description": "466-code orthogonal registry ID (tombstone-only stability)"
    },
    "severity": { "enum": ["error", "warning", "note", "help"] },
    "pass": { "enum": ["P0.0", "P0.5", "P1.0", "P1.5", "P2.0", "P2.5", "P3.0", "P3.75", "P4", "P5", "P6", "P7", "P8"] },
    "message": { "type": "string", "maxLength": 2048 },
    "primary_span": { "$ref": "#/$defs/Span" },
    "secondary_spans": { "type": "array", "maxItems": 32, "items": { "$ref": "#/$defs/LabeledSpan" } },
    "mus_spans": {
      "type": "array",
      "maxItems": 16,
      "description": "MARCO Minimal Unsatisfiable Subset (MUS) spans for P6 SMT failures",
      "items": { "$ref": "#/$defs/LabeledSpan" }
    },
    "counterexample": {
      "type": ["object", "null"],
      "additionalProperties": false,
      "required": ["bindings", "repro_gift_example"],
      "properties": {
        "bindings": { "type": "object", "additionalProperties": { "type": "string" } },
        "repro_gift_example": { "type": "string", "maxLength": 8192 }
      }
    },
    "spec_immutable": {
      "type": "boolean",
      "description": "true locks AI agents from weakening spec clauses to silence P6 failures"
    },
    "fix_edits": {
      "type": "array",
      "maxItems": 16,
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "applicability", "edits"],
        "properties": {
          "title": { "type": "string", "maxLength": 256 },
          "applicability": { "enum": ["MachineApplicable", "MaybeIncorrect", "HasPlaceholders", "Manual"] },
          "edits": {
            "type": "array",
            "minItems": 1,
            "maxItems": 32,
            "items": {
              "type": "object",
              "additionalProperties": false,
              "required": ["file", "byte_lo", "byte_hi", "replacement"],
              "properties": {
                "file": { "type": "string" },
                "byte_lo": { "type": "integer", "minimum": 0 },
                "byte_hi": { "type": "integer", "minimum": 0 },
                "replacement": { "type": "string", "maxLength": 4096 }
              }
            }
          }
        }
      }
    },
    "docs_url": { "type": "string", "format": "uri" }
  },
  "$defs": {
    "Span": {
      "type": "object",
      "additionalProperties": false,
      "required": ["file", "byte_lo", "byte_hi", "line", "col"],
      "properties": {
        "file": { "type": "string" },
        "byte_lo": { "type": "integer", "minimum": 0 },
        "byte_hi": { "type": "integer", "minimum": 0 },
        "line": { "type": "integer", "minimum": 1 },
        "col": { "type": "integer", "minimum": 1 }
      }
    },
    "LabeledSpan": {
      "allOf": [
        { "$ref": "#/$defs/Span" },
        { "type": "object", "required": ["label"], "properties": { "label": { "type": "string", "maxLength": 512 } } }
      ]
    }
  }
}
```

### 8.2 `GFENV1`：GDPR 加密粉碎三层信封协议（`SealedPii<T, S, P>`）
`GFENV1` 为 `std.audit`、`std.bitemporal` 与 `std.cdc` 提供按 `(subject_id, retention_class)` 隔离的 AEAD 信封封装。销毁对应 `SubjectDEK` 并签发 `GFSHRED1` 擦除证书（含 HSM Ed25519 签名与防复活 LSN 栅栏）即可实现 $O(1)$ GDPR 擦除，同时 100% 保持历史 `BLAKE3` 审计链与 `GFCAS2` Merkle 根完整可验。

#### 64 字节定长信封头（Little-Endian）+ 密文 + 16 字节 AEAD 认证标签

| 偏移 | 长度 | 字段名 | 类型 | 规范值与语义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic_ver` | `[u8; 8]` | `47 46 45 4E 56 31 00 01` (`"GFENV1\x00\x01"`) |
| `0x08` | 1 B | `cipher_suite` | `u8` | `0x01 = AES-256-GCM-SIV`（`aws-lc-rs`，默认抗 Nonce 复用）；`0x02 = XChaCha20-Poly1305`；其余拒绝 |
| `0x09` | 1 B | `retention_class` | `u8` | 法定留存分级（`0x01=Ephemeral`, `0x02=Operational`, `0x03=Financial7Y`, `0x04=LegalHold`） |
| `0x0A` | 2 B | `flags` | `u16` | `bit0=SHREDDED_TOMBSTONE`（仅 CDC 投影态置位）、`bit1=COMPRESSED_ZSTD`、`bit2..15=0` |
| `0x0C` | 4 B | `key_epoch` | `u32` | `SubjectDEK` 轮换代次（单调递增） |
| `0x10` | 16 B | `subject_id_hash` | `[u8; 16]` | `BLAKE3("GIFT:ENV:SUBJ:V1\0", tenant_id || subject_id)[0..16]`（防明文主体 ID 泄漏） |
| `0x20` | 24 B | `nonce` | `[u8; 24]` | `XChaCha20-Poly1305` 用全 24B；`AES-256-GCM-SIV` 用前 12B 且后 12B 必须为 `0` |
| `0x38` | 4 B | `aad_len` | `u32` | 紧随头部的额外认证上下文长度（`<= 4,096` B） |
| `0x3C` | 4 B | `ct_len` | `u32` | 密文长度（不含 16B AEAD Tag），`<= 16,777,216`（16 MiB） |

- **密钥派生与 AAD 绑定**：
  - `DEK = BLAKE3::derive_key("GIFT:ENV:DEK:V1\0", KEK_tenant || subject_id || retention_class || u32_le(key_epoch))`
  - AEAD 认证关联数据 `AAD = header[0x00..0x40] || aad_bytes[0..aad_len]`（头部任意 1 比特篡改均触发认证失败 `E-SEC-ENV-AUTH-FAIL`）。
  - 密文解密后必须为规范 `GFCBOR1` 负载；若 `SubjectDEK` 已被销毁，解封返回确定性 `Err(CoreErr::SubjectShredded)` 而非破坏外层账本。

---

## 9. 跨协议互操作一致性校验清单（Conformance Gate）

1. **魔数与版本零歧义**：全部 8 套协议魔数互不重叠；`GSP2` 严禁用于调试符号，`GFTSPAN1/2` 严禁用于 CPS 快照。
2. **哈希域零交叉**：Wall 2（`GFC1 v2`, `GFI1 v2`）内部仅允许 `SHA-256`；运行时与工具链（`GFTSPAN1/2`, `GSP2`, `GFTREC01`, `GFPLG1`, `GFENV1`）统一采用 `BLAKE3` + 热路径 `CRC32C`。
3. **跨实现黄金向量门禁**：任何第三方编译器/LSP/验证器接入前，须通过全部 8 套协议的规范编码黄金向量、非规范 varint/越界长度/非零保留位/未知操作码的 100% Fail-Closed 拒绝测试，以及 `GFCBOR1` 与 `GFVM1` 的 Path A vs Path C 逐比特等价比对。
