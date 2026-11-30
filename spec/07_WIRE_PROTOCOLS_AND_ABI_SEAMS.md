# 07 · 冻结线协议、跨语言 GFABI1 与四大扩展接缝

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-07` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative / Frozen` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 字节序与故障闭环总则

1. **字节序**：除 `GFCBOR1` 遵循 RFC 8949 大端序外，本规范所有固定宽度多字节整数字段（`GFC3-v1 Raw`、`GFI2-GUA`、`GFUPQ1`、`GFTREC01`、`GSP2`、`GFABI1` 与 `S1`–`S4`）`MUST` 采用 **Little-Endian（小端序）**。
2. **故障闭环（Fail-Closed）**：解码器 `MUST` 先校验魔数、版本、精确长度、保留位全零与密码学摘要/MAC，任何未知版本、非零保留位、尾部多余字节或超额消耗 `MUST` 立即拒绝。

## 2. 域分离密码学注册表

| 密码学域 | 强制原语 | 摘要 | 适用协议与对象 | 规范域分离前缀（DST） |
| :--- | :--- | :---: | :--- | :--- |
| **Code / Proof 域** | **SHA-256**（FIPS 180-4） | 32 B | `GFC3-v1 Raw`、`GFUPQ1`、`GFI2-GUA`、`GFI2-PRIV` | `GFC3-v1\0`、`GFC3-VC\0`、`GFUPQ1\0`、`GFI2-GUA-SLOT\0`、`GFI2-GUA-MOD\0`、`GFI2-PRIV\0` |
| **Causal / CAS 域** | **BLAKE3**（256-bit / Keyed MAC） | 32 B | `CausalFrame-M64`、`GSP2`、`GFTREC01`、`GFCAS2-Pkg`/`Build` | `CAUSAL-M64\0`、`GSP2-SM\0`、`GSP2-MAC\0`、`GFTREC01\0`、`GFCAS2-PKG\0`、`GFCAS2-BLD\0` |

严禁跨域混用哈希原语；多个变长子字段送入哈希前 `MUST` 附 `u64` LE 长度前缀。

## 3. 核心冻结线协议精确契约

### 3.1 `GFC3-v1 Raw`（48B 头 + `PrefixVarint-4` + 8 操作码 + `16 * bytes` 配额）

与 `06_VERIFICATION_AND_WALL2_TCB.md` 逐字节对齐，由 **48 字节固定小端头**与线性指令流组成：

| 偏移 | 长度 | 字段名 | 类型 | 规范定义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | `GFC3RAW\0`（`47 46 43 33 52 41 57 00`） |
| `0x08` | 2 B | `version` | `u16` | `0x0001` |
| `0x0A` | 2 B | `flags` | `u16` | Bit 0 `REQ_ANTI_TAUT (0x0001)`；Bits 1..15 保留 `MUST` 为 `0` |
| `0x0C` | 4 B | `payload_len` | `u32` | 指令流精确字节长度（`> 0`，无尾部多余字节） |
| `0x10` | 32 B | `target_sha256` | `[u8; 32]` | `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` |

- **`PrefixVarint-4`（小端 LSB-tag）**：1–4 字节无分支编码（`xxxxxxx1` 1B、`xxxxxx10` 2B、`xxxxx100` 3B、`xxxx1000` 4B，低 4 位全 `0` 非法拒绝），解码长度 `len = (b0.trailing_zeros() + 1) <= 4`，小端拼装后右移 `len` 位，强制最短规范编码（拒绝 Overlong，与 `04` §3.3 `ctz` 逐 bit 统一）。
- **8 类冻结操作码（`tag[7:5]`）**：
  - `0b000` `RUP_ADD`（Hinted-RUP LRAT 子句推导）
  - `0b001` `EQ_CHAIN`（显式等式传递/同余步链）
  - `0b010` `ADT_RULE`（2-Rule ADT：`ADT_DISJOINT` / `ADT_INJECT`）
  - `0b011` `FARKAS_I256`（定宽 `I256` Farkas 正整数线性组合）
  - `0b100` `ANTI_TAUT`（`AntiTautologyWitness` 前件可满足求值）
  - `0b101` `DEL`（显式释放工作槽/子句；重复释放或悬垂引用失败闭环）
  - `0b110` `EXT_CALL`（`S3` 扩展检验器接缝）
  - `0b111` `RES_CONS`（3 比特资源守恒校验：非负下界 / 转移线性守恒 / 预算闭合）
- **3 段线性载荷帧（全部 12 种 Term Tag `0x00..0x0B` 与 8 操作码 `sub5`/操作数逐字段二进制编码见 `machine/wire_protocols_v1.json` `gfc3_v1_raw_sections`）**：48B 头后紧接 **段 1** `term_count: PrefixVarint-4` + 拓扑序 Term DAG（`0-based term_id`，`child_id < node_id`，上限 `262_144`）、**段 2** `input_clause_count: PrefixVarint-4` + 显式长度初始子句表 `[clause_flags:u8 (Bit0=IS_PREMISE)][lit_count:PV4][lit:PV4; lit_count]`（`lit=(term_id<<1)|pol`，上限 `131_072`）、**段 3** 8 操作码证明步流（上限 `524_288`，精确消耗至 `payload_len` 且末尾 `derived_empty_clause == true`）。
- **段 1+2 承诺绑定与 `u64` 配额**：`payload_len` 硬上限 `64 MiB`；执行段 3 前强校验 `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)` 与头部 `target_sha256` 匹配（若 `REQ_ANTI_TAUT` 置位而段 3 无合法 `ANTI_TAUT` 步则报 `E-GFC3-MISSING-ANTI-TAUT`）；每项 `FARKAS_I256` 乘加、每跳 `EQ_CHAIN` 与 `S3 ExtCheckerFn` 内部步均按 `u64` 扣费，总步数 `MUST NOT` 超过 `16u64 * (48u64 + payload_len as u64)`，超限立即返回 `E-GFC3-QUOTA`。

### 3.2 `GFI2-GUA`（256B 模块接口导出摘要与名义断环槽级哈希）

固定 **256 字节**小端头：`0x00` `magic="GFI2GUA\0"` (8B)、`0x08` `format_version=2` (2B)、`0x0A` `abi_epoch=1` (2B)、`0x0C` `flags` (4B)、`0x10` `code_epoch` (8B)、`0x18` `export_slot_count` (4B)、`0x1C` `import_dep_count` (4B)、`0x20` `module_id_sha256` (32B)、`0x40` `nominal_slot_root_sha256` (32B)、`0x60` `abi_layout_root_sha256` (32B)、`0x80` `proof_contract_root_sha256` (32B)、`0xA0` `dep_closure_sha256` (32B)、`0xC0` `reserved_zero` (32B 全 0)、`0xE0` `export_digest_sha256` (32B)。其中 `flags`（Bit0=`HAS_PRIV_TRAILER`, Bit1=`HAS_GFABI1_EXPORTS`, Bit2=`HAS_EPOCH_LENS`）、`export_digest_sha256 = SHA-256("GFI2-GUA-MOD\0" || header[0x00..0xE0])`，紧随其后为 **`export_slot_count × 144B GFI2_slot_entry`**（`slot_kind 1..6`、`visibility 0..3`，归约得出 `nominal_slot_root_sha256`/`abi_layout_root_sha256`/`proof_contract_root_sha256`）与 **`import_dep_count × 64B GFI2_import_entry`**（归约得出 `dep_closure_sha256`）；测试白盒私有摘要另附 **48B `GFI2_PRIV_header`**（全部子结构与枚举逐字节冻结于 `machine/wire_protocols_v1.json`）。名义引用在深度 1 断环，槽键按字典序归约，保障 0/1-hop Early Cutoff。

### 3.3 `GFABI1`（跨语言稳定内存布局与边界契约）

1. **稳定布局与 `ZERO-PAD-INVARIANT`**：严禁字段重排、严禁 niche 压缩；跨边界全部对齐填充字节与未激活联合载荷在控制权移交前 `MUST` 显式清零 `0x00`。
2. **24B `Outcome4`**：`0x00` `tag: u8`（`0=OK, 1=FAIL, 2=CANCEL, 3=HALT`，`>=4` 或入站 `pad0 != [0; 7]` 均按 `HALT` 闭环）、`0x01` `pad0: [u8; 7]`（全 `0x00`）、`0x08` `code_or_meta: u64`、`0x10` `payload_or_ptr: u64`；所有返回 `Outcome4` 的跨 `GFABI1` 及可失败边界函数统一经调用方显式 `OutPtr` 写回。
3. **`ZstImmortal` 1B 哨兵与独立 no-op `VWT`（禁 `ZstLinear` 跨 `GFABI1`）**：仅限 `ZstImmortal` 跨越 `GFABI1`（含独立参/返与导出结构体内部字段）实体化为 1B 哨兵 `0x00`（`size=1, align=1`，例如 `{ a: U32, z: Unit, b: U32 }` 为 `a@0..4, z@4..5=0x00, pad@5..8=0x00, b@8..12, size=12`）并绑定唯一 no-op `VWT`；**严禁裸 `ZstLinear` 跨 `GFABI1` 边界**（`E-ABI-LINEAR-ZST-FORBIDDEN`）。
4. **跨 `.so`/`.dll` 自动降级 `VWT`/`PWT` 字典传参**：跨动态库边界导出的泛型函数自动降级为显式传入 **64B `VWT_v1`**（`abi_version=1, cap_flags` [Bit0=`IS_SEND`, Bit1=`IS_PURE_FROZEN`, Bit2=`IS_TRIVIAL_COPY`, Bit3=`IS_ZST_IMMORTAL`, Bit4=`HAS_LINEAR`(跨边界禁置位), Bit5=`HAS_ARENA`, Bit6=`HAS_INTERIOR_MUT`, Bit7=`HAS_FINALIZER`]`, align, size, stride, type_id, clone_fn, drop_fn, move_fn, zero_pad_fn`）+ **48B `PWT_v1`**（`abi_version=1, flags=0, method_count, super_pwt_count, reserved_zero=0, trait_id, vwt_ptr, methods_ptr, super_pwts_ptr`），逐字节布局与 `VWT_v1_cap_flags_bits` 冻结于 `machine/wire_protocols_v1.json`。
5. **Wasm Component WIT / Canonical ABI** 与 **Panic 防火墙**：`GFABI1` 确定性投影为 WIT/Canonical ABI；所有入口/出口自动插入不可绕过的 Panic 防火墙，拦截任何宿主异常/unwind 并转为 `Outcome4::HALT`。

### 3.4 `GFCBOR1`（RFC 8949 CDE、永久 `#N` 标签与 ZST 防放大）

1. 强制 RFC 8949 §4.2.1 CDE 规范编码（最短整数、禁不定长 `0xFF`、Map 键按规范字节序排序）。
2. 字段键统一使用永久无符号整数 `#N`，废弃字段永久标记 `#k: _` 墓碑严禁复用。
3. **ZST 强制 1B `0xF6` 防放大**：所有 ZST 编码为单字节 CBOR `null`（`0xF6`），阻断 0 字节海量元素放大攻击。
4. **DoS 硬界**：最大嵌套深度 `MAX_DEPTH = 64`，渐进扩容且单消息分配受 `MAX_ALLOC_BYTES = 16 MiB` 约束，拒绝尾部多余字节。

### 3.5 `GFTREC01`（飞行记录仪）与 `GSP2`（64B 小端头 + 32B 尾 MAC）

- **`GFTREC01`**：**32B 文件头**（`0x00 magic="GFTREC01"` 8B、`0x08 version:u16=1`、`0x0A flags:u16=0`、`0x0C reserved_zero:u32=0`、`0x10 trace_id:u128` 16B）+ **48B 帧头**（`0x00 seq_no:u64` 从 `0` 严格 `+1` 单调递增、`0x08 frame_kind:u16` 枚举 `0x0001..0x000C` 见 `wire_protocols_v1.json`、`0x0A flags:u16=0`、`0x0C payload_len:u32`、`0x10 causal_frame_m64:[u8;32]`）+ `GFCBOR1` 载荷 + **32B 尾摘要 `tail_chain_blake3 = H_last`**；链哈希严格覆盖完整 48B 帧头：`H_0 = BLAKE3("GFTREC01\0" || file_hdr_32B)`、`H_n = BLAKE3("GFTREC01\0" || H_{n-1} || frame_hdr[0..48] || payload)`。

### 3.6 `GFUPQ1`（64B 小端文件头 + 10×16B 段目录）

持久化 UPQ 脊柱磁盘格式由 **64B `GFUPQ1_header`**（`magic="GFUPQ1\0\0"`, `version=1`, `flags=0`, `section_count=10`, `spine_epoch`, `fn_def_id`, `content_sha256`）+ **10×16B `GFUPQ1_section_entry`**（`0..=9` 对应 `UpqViewV1` 10 段，段 0 `UpqNode` 强制 `elem_align=16`）+ 对齐载荷区组成；`content_sha256 = SHA-256("GFUPQ1\0" || header[0x00..0x20] || section_dir[0x40..0xE0] || payload[0xE0..file_len])`。
- **`GSP2`**：**64B 固定小端头**（`0x00 magic="GSP2"` 4B、`0x04 version=2` 2B、`0x06 flags=0` 2B、`0x08 epoch_id` 8B、`0x10 fence_token` 8B、`0x18 state_machine_blake3` 32B、`0x38 state_tag` 4B、`0x3C payload_len` 4B）+ `GFCBOR1` 状态载荷 + **32B 尾部 `BLAKE3_Keyed` MAC**，显式覆盖完整头部与载荷：`BLAKE3_keyed(K, "GSP2-MAC\0" || header_64B || payload[0..payload_len])`（先验常时间校验通过后方可解码载荷）。

## 4. Tier 2 热升级协议

1. **静态门禁**：`gift compat-check v1.gfi v2.gfi` 输出 `ABI_COMPATIBLE`、`LENS_REQUIRED` 或 `BREAKING_REJECTED`。
2. **`EpochLens<V1, V2>` 原子 CAS 迁移**：纯函数状态转换器基于 `(epoch_id, fence_token)` 乐观锁原子提交新 `GSP2` 快照。
3. **`IdempotencyKey` 严禁含 `code_epoch`**：静态分析与 `gift compat-check` 硬拦截任何从 `code_epoch` 流向 `IdempotencyKey` 的数据流，防止滚动升级期间重试双扣。
4. **无 Lens 时 `Wasm-Det` 按需冷加载排空**：新建实例走原生 `V2`；存量 `V1` 实例按 `GSP2.state_machine_blake3` 从 `GFCAS2-Pkg` 冷加载 `V1` `Wasm-Det` 模块，经 `S1 GFPORT1` 共享同一单调 `fence_token` 权威与不含 `code_epoch` 的 `IdempotencyKey` 去重表驱动至终态后卸载回收。

## 5. Core 与 Extension 之间的 4 条永久冻结 ABI 接缝（`S1`–`S4`）

| 接缝 | 冻结结构/原语 | 固定尺寸 / 布局 | 核心职责与防篡改约束 |
| :--- | :--- | :---: | :--- |
| **`S1`** | **`GFPORT1`** | **96 B**（`align=8`） | 逐字节冻结于 `machine/wire_protocols_v1.json`：`magic(4)+version(2)+op_flags(2)`（Bit 0 `IDEMPOTENT_RETRY`、Bit 1 `READ_ONLY`、Bit 2 `DETERMINISTIC_REPLAY`、Bits 3..15=`0`）`+port_id(4)+op_id(4)+req_ptr(8)+req_len(4)+resp_cap(4)+resp_ptr(8)+resp_len(4)+budget_count(4)+budget_ptr(8)+causal_seq(8)+Outcome4(24)+reserved_zero(8)=96B`；载荷为 `GFCBOR1` 并受 Panic 防火墙保护 |
| **`S2`** | **`BudgetEntryV1`** | **24 B**（`align=8`） | `resource_kind:u16`（`1=CPU_FUEL, 2=HEAP_BYTES, 3=IO_OPS, 4=IO_BYTES, 5=LOGICAL_TIME_NS, 6=PROOF_STEPS, 7=SPAWN_TASKS, 8=GFTREC_BYTES`, `0x8000..=0xFFFF` 自定义）`+ flags:u16`（Bit 0 `HARD_LIMIT`, Bit 1 `MONOTONIC_STRICT`, Bit 2 `EXT_CUSTOM`, Bit 3 `SOFT_TELEMETRY_ONLY`, Bits 4..15=`0`）`+ pad0:[u8;4]=0 + limit:u64 + consumed:u64`；返回后 Core 强校验 `resource_kind/flags/limit` 未变、`pad0==0` 且 `consumed_before <= consumed_after <= limit` |
| **`S3`** | **`GFC3-v1 Raw EXT_CALL`** | `0b110` 指令帧 | 通过只读依赖注入切片 `&[ExtCheckerFn]` 调度（零 Cargo 反向依赖，默认空表遇之 Fail-Closed）；步数计入 `16 * bytes` 总配额，并向 `gift-verdict-mux` 回传 `invoked_ext_mask: u16`（Bits 0..3 见 `wire_protocols_v1.json::ext_mask_bits`）校验 Profile 允许集 |
| **`S4`** | **`UpqViewV1`** | **208 B**（`align=8`） | 跨 `.so`/`.dll` 固定 `#[repr(C)]` 结构体（逐字节冻结于 `machine/wire_protocols_v1.json`：`magic="UPQV"` + 10 个 16B `UpqSliceRef { ptr:u64, len:u32, elem_stride:u32 }` 覆盖 `nodes`/`ext_operands` 及 8 张 SoA 侧表 + `spine_epoch`），只读零拷贝 |
