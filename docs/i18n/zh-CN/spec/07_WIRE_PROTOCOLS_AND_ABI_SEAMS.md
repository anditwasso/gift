> **语言**: [English](../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 07 · 冻结线协议、跨语言 GFABI1 与四大扩展接缝

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-07` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative / Frozen` |
| **机器真源** | [`spec/machine/wire_protocols_v1.json`](../../../../spec/machine/wire_protocols_v1.json) · [`spec/machine/upq_spine_v1.json`](../../../../spec/machine/upq_spine_v1.json) |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 字节序、帧边界与故障闭环总则

1. **字节序**：除 `GFCBOR1` 遵循 RFC 8949 大端序（Big-Endian）外，本规范所有固定宽度多字节整数字段（`GFC3-v1 Raw`、`GFUPQ1`、`GFI2-GUA`、`GFI2-PRIV`、`GFTREC01`、`GSP2`、`GFABI1`、`GFTSPAN1`、`GFCPS1` 与 `S1`–`S4`）`MUST` 采用 **Little-Endian（小端序）**。
2. **先验真、后解码（Verify-Before-Expose）**：所有承载密码学摘要或 MAC 的线协议解码器 `MUST` 在向调用方暴露任何已解码载荷之前，完成魔数、版本、精确长度、保留位全零与常时间摘要/MAC 核验；严禁跳过完整性校验或仅做结构解析。
3. **8 类互斥故障闭环拒绝类别（Fail-Closed Rejection Classes）**：任何线协议解码失败 `MUST` 归入以下 8 类互斥拒绝类别之一并立即中止，严禁静默降级或宽容恢复：
   - **`BadMagic`**：起始魔数字节与协议常量不完全一致。
   - **`UnsupportedVersion`**：`version` / `format_version` / `abi_epoch` / `abi_version` 不等于当前冻结常量。
   - **`NonZeroReserved`**：任意 `reserved_zero`、`pad0`、`reserved_ext` 字节或保留标志位非零。
   - **`LengthOrBoundsViolation`**：长度字段超硬上限（如 `payload_len > 64 MiB`）、截断输入、段越界、段重叠、非对齐偏移、元素步长失配或 Overlong 变长整数。
   - **`TrailingBytes`**：合法帧结构结束之后仍存在未消费的尾部字节（`GFI2-GUA` 仅在 `HAS_PRIV_TRAILER` 置位时允许紧接 `GFI2_PRIV` 尾段）。
   - **`DigestOrMacMismatch`**：SHA-256 摘要、BLAKE3 链摘要或 `BLAKE3_keyed` 32B MAC 常时间比对失败。
   - **`StructuralInvariantViolation`**：标志位互斥冲突（如 `S2` 同时置位 `HARD_LIMIT` 与 `SOFT_TELEMETRY_ONLY`）、越界枚举值、非法 `VWT_v1` 步长/ZST 约束、越界 `term_id`/`clause_id` 或非法 `ext_slot_id`。
   - **`QuotaExceeded`**：证明步数、CBOR 嵌套深度或单消息内存分配超出协议硬上限。

## 2. 12 域分离密码学注册表（SHA-256 与 BLAKE3 严格正交分区）

Gift Core v1.0 将全部 **12 个核心冻结密码学域** 严格正交划分为两大互斥原语分区与三种执行模式（`Sha256Hash`、`Blake3Unkeyed`、`Blake3KeyedMac`），各域分离前缀（DST）以 `\0` 终结且两两无前缀碰撞：

| 序号 | 所属分区 | 强制原语与模式 | 摘要 | 域分离前缀（DST） | 适用协议与精确原像规则 |
| :-: | :--- | :--- | :---: | :--- | :--- |
| 1 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFC3-v1\0` | `GFC3-v1 Raw` 头目标承诺：`SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` |
| 2 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFC3-VC\0` | `GFC3-v1 Raw` 段 1+2 承诺：`SHA-256("GFC3-VC\0" \|\| u64_le(\|sec1\|) \|\| sec1 \|\| u64_le(\|sec2\|) \|\| sec2)` |
| 3 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFUPQ1\0` | `GFUPQ1` 脊柱摘要：`SHA-256("GFUPQ1\0" \|\| header[0x00..0x20] \|\| section_dir[0x40..0xE0] \|\| payload)` |
| 4 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFI2-GUA-SLOT\0` | `GFI2_slot_entry` 单槽摘要：`SHA-256("GFI2-GUA-SLOT\0" \|\| len_prefixed_slot_fields)` |
| 5 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFI2-GUA-MOD\0` | `GFI2-GUA` 模块导出头摘要：`SHA-256("GFI2-GUA-MOD\0" \|\| header[0x00..0xE0])` |
| 6 | **Wall 2 / FIPS / 互操作域** | **SHA-256**（`Sha256Hash`，FIPS 180-4） | 32 B | `GFI2-PRIV\0` | `GFI2_PRIV_header` 私有槽根摘要：`SHA-256("GFI2-PRIV\0" \|\| len_prefixed_priv_slots)` |
| 7 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（`Blake3Unkeyed`，256-bit） | 32 B | `CAUSAL-M64\0` | `CausalFrame-M64` 状态摘要：`BLAKE3("CAUSAL-M64\0" \|\| causal_frame_fields)` |
| 8 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（`Blake3Unkeyed`，256-bit） | 32 B | `GSP2-SM\0` | `GSP2` 状态机标识：`BLAKE3("GSP2-SM\0" \|\| state_machine_ir_bytes)` |
| 9 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（**`Blake3KeyedMac`**，32B 密钥 `K`） | 32 B | `GSP2-MAC\0` | `GSP2` 尾部认证标签：`BLAKE3_keyed(K, "GSP2-MAC\0" \|\| header_64B \|\| payload[0..payload_len])` |
| 10 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（`Blake3Unkeyed`，256-bit） | 32 B | `GFTREC01\0` | `GFTREC01` 飞行记录仪哈希链：`H_0 = BLAKE3("GFTREC01\0" \|\| file_hdr_32B)`，`H_n = BLAKE3("GFTREC01\0" \|\| H_{n-1} \|\| frame_hdr[0..48] \|\| payload)` |
| 11 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（`Blake3Unkeyed`，256-bit） | 32 B | `GFCAS2-PKG\0` | `GFCAS2-Pkg` 包内容寻址：`BLAKE3("GFCAS2-PKG\0" \|\| len_prefixed_pkg_manifest)` |
| 12 | **Wall 1 内容寻址 / 缓存 / 因果域** | **BLAKE3**（`Blake3Unkeyed`，256-bit） | 32 B | `GFCAS2-BLD\0` | `GFCAS2-Bld` 构建产物缓存寻址：`BLAKE3("GFCAS2-BLD\0" \|\| len_prefixed_build_inputs)` |

### 2.1 密码学分区四条不可违背铁律

1. **严禁跨域混用原语**：Wall 2 验真/FIPS/跨语言互操作域（序号 1–6）`MUST` 仅使用 SHA-256；Wall 1 内容寻址/缓存/因果域（序号 7–12，含 `GFTREC01` 与 `GFCAS2-Pkg`）`MUST` 仅使用 BLAKE3。任何组件（包括运维与包管理工具）`MUST NOT` 将 SHA-256 混入 BLAKE3 域或反之。
2. **禁止 `derive_key` 替代无密钥域哈希**：序号 7、8、10、11、12 的无密钥 BLAKE3 计算 `MUST` 执行标准无密钥模式 `BLAKE3(DST || payload)`，`MUST NOT` 使用 `BLAKE3::new_derive_key(DST)`（二者输出逐比特不兼容）。
3. **强制区分无密钥哈希与带密钥 MAC**：序号 9（`GSP2-MAC\0`）`MUST` 仅通过带 32B 密钥 `K` 的 `BLAKE3_keyed(K, ...)` 接口计算并以常时间比对校验；无密钥哈希接口 `MUST` 在编译期或类型层拒绝 `GSP2-MAC\0`。
4. **禁止无依赖构建静默回退 SHA-256**：关闭外部加密加速特性（如 `--no-default-features`）时，BLAKE3 域 `MUST` 切换至逐比特等价的纯 Rust 7 轮 BLAKE3 实现，`MUST NOT` 静默回退至 SHA-256 破坏跨构建确定性。多个变长子字段送入哈希前 `MUST` 附 `u64` LE 长度前缀；任何新增扩展摘要（如范围证书或因果四元组日志）均 `MUST` 登记唯一 `\0` 终结 DST，严禁使用裸无前缀哈希。

## 3. 17 项冻结线格式主注册表与精确契约

以下主注册表完整闭合 [`spec/machine/wire_protocols_v1.json`](../../../../spec/machine/wire_protocols_v1.json) 中的全部 **17 项固定布局结构**，并显式列出其互斥魔数、固定尺寸、对齐、帧上限、密码学域及拒绝类别（配套的 2 项编码器与 2 项侧车/续体容器见第 3.7 节）：

| 编号 | 结构名 | 互斥魔数（ASCII / Hex） | 固定尺寸 | 对齐 | 端序 | 帧与数量硬上限 | 绑定密码学域 | 主要拒绝类别 |
| :-: | :--- | :--- | :---: | :---: | :---: | :--- | :--- | :--- |
| 1 | `GFC3_v1_Raw_header` | `GFC3RAW\0` (`47 46 43 33 52 41 57 00`) | 48 B | 1 | LE | `0 < payload_len <= 64 MiB` | `GFC3-v1\0`、`GFC3-VC\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `QuotaExceeded`, `DigestOrMacMismatch` |
| 2 | `GFUPQ1_header` | `GFUPQ1\0\0` (`47 46 55 50 51 31 00 00`) | 64 B | 8 | LE | `section_count == 10` | `GFUPQ1\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch` |
| 3 | `GFUPQ1_section_entry` | *(隶属 `GFUPQ1`)* | 16 B | 4 | LE | `section_kind in 0..=9` | 归入 `GFUPQ1\0` | `LengthOrBoundsViolation`, `StructuralInvariantViolation` |
| 4 | `GFI2_GUA` | `GFI2GUA\0` (`47 46 49 32 47 55 41 00`) | 256 B | 8 | LE | `flags & 0xFFFF_FFF8 == 0` | `GFI2-GUA-MOD\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 5 | `GFI2_slot_entry` | *(隶属 `GFI2-GUA`)* | 144 B | 8 | LE | `slot_kind in 1..=6`, `visibility in 0..=3` | `GFI2-GUA-SLOT\0` | `NonZeroReserved`, `StructuralInvariantViolation` |
| 6 | `GFI2_import_entry` | *(隶属 `GFI2-GUA`)* | 64 B | 1 | LE | 归约至 `dep_closure_sha256` | `GFI2-GUA-MOD\0` | `LengthOrBoundsViolation`, `DigestOrMacMismatch` |
| 7 | `GFI2_PRIV_header` | `GFI2PRV\0` (`47 46 49 32 50 52 56 00`) | 48 B | 4 | LE | 仅当 `HAS_PRIV_TRAILER=1` 出现 | `GFI2-PRIV\0` | `BadMagic`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 8 | `Outcome4` | *(ABI 信封)* | 24 B | 8 | LE | `tag in 0..=3`, `pad0 == [0; 7]` | *(无)* | `NonZeroReserved`, `StructuralInvariantViolation`（入站非法映射 `HALT`） |
| 9 | `VWT_v1` | *(ABI 描述符)* | 64 B | 8 | LE | `abi_version == 1`, `HAS_LINEAR == 0` | *(无)* | `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |
| 10 | `PWT_v1` | *(ABI 描述符)* | 48 B | 8 | LE | `abi_version == 1`, `flags == 0` | *(无)* | `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |
| 11 | `GFTREC01_file_header` | `GFTREC01` (`47 46 54 52 45 43 30 31`) | 32 B | 1 | LE | `version == 1`, `flags == 0` | `GFTREC01\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch` |
| 12 | `GFTREC01_frame_header` | *(隶属 `GFTREC01`)* | 48 B | 8 | LE | `seq_no` 从 `0` 严格 `+1`；载荷 `<= 16 MiB` | `GFTREC01\0` + `CAUSAL-M64\0` | `LengthOrBoundsViolation`, `StructuralInvariantViolation`, `DigestOrMacMismatch` |
| 13 | `GSP2_header` (+32B MAC) | `GSP2` (`47 53 50 32`) | 64 B (+32 B) | 8 | LE | `version == 2`, `payload_len <= 16 MiB` | `GSP2-SM\0`、`GSP2-MAC\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 14 | `GFPORT1` (`S1`) | `GFP1` (`47 46 50 31`) | 96 B | 8 | LE | `version == 1`, `op_flags & 0xFFF8 == 0` | *(无)* | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `LengthOrBoundsViolation` |
| 15 | `BudgetEntryV1` (`S2`) | *(隶属 `S1`/`S2`)* | 24 B | 8 | LE | `flags & 0xFFF0 == 0`, `pad0 == 0` | *(无)* | `NonZeroReserved`, `StructuralInvariantViolation`, `QuotaExceeded` |
| 16 | `UpqSliceRef` (`S4`) | *(隶属 `UpqViewV1`)* | 16 B | 8 | LE | `elem_stride` 须匹配段表常量 | *(无)* | `LengthOrBoundsViolation`, `StructuralInvariantViolation` |
| 17 | `UpqViewV1` (`S4`) | `UPQV` (`55 50 51 56`) | 208 B | 8 | LE | `version == 1`, `struct_size == 208` | *(无)* | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |

> **魔数互斥性证明**：全部 8 个独立文件/内存结构魔数（`GFC3RAW\0`、`GFUPQ1\0\0`、`GFI2GUA\0`、`GFI2PRV\0`、`GFTREC01`、`GSP2`、`GFP1`、`UPQV`）及第 3.7 节配套魔数（`GFTSPAN1`、`GFCPS1\0\0`）在前 4 字节上两两互不相等，保证任何字节流的首 4 字节即可 $O(1)$ 无歧义分流。

### 3.1 `GFC3-v1 Raw`（48B 头 + `PrefixVarint-4` + 8 操作码 + `16 * bytes` 配额）

与 [`06_VERIFICATION_AND_WALL2_TCB.md`](06_VERIFICATION_AND_WALL2_TCB.md) 逐字节对齐，由 **48 字节固定小端头**与 3 段线性载荷帧组成：

| 偏移 | 长度 | 字段名 | 类型 | 规范定义 |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | `GFC3RAW\0`（`47 46 43 33 52 41 57 00`） |
| `0x08` | 2 B | `version` | `u16` | `0x0001` |
| `0x0A` | 2 B | `flags` | `u16` | Bit 0 `REQ_ANTI_TAUT (0x0001)`；Bits 1..15 保留 `MUST` 为 `0`（违者报 `E-GFC3-BAD-HEADER`） |
| `0x0C` | 4 B | `payload_len` | `u32` | 载荷精确字节长度（`0 < payload_len <= 64 MiB`，严禁尾部多余字节；超限报 `E-GFC3-QUOTA`） |
| `0x10` | 32 B | `target_sha256` | `[u8; 32]` | `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)`（失配报 `E-GFC3-VC-MISMATCH`） |

- **`PrefixVarint-4`（小端 LSB-tag）**：1–4 字节无分支编码（`xxxxxxx1` 1B、`xxxxxx10` 2B、`xxxxx100` 3B、`xxxx1000` 4B，最大可编码值 `268_435_455`；低 4 位全 `0` 非法拒绝），解码长度 `len = (b0.trailing_zeros() + 1) <= 4`，小端拼装后右移 `len` 位，强制最短规范编码（拒绝 Overlong，报 `E-GFC3-OVERLONG-VARINT`）。
- **8 类冻结操作码（`tag[7:5]`）**：
  - `0b000` `RUP_ADD`（Hinted-RUP LRAT 子句推导，`sub5 = 0`）
  - `0b001` `EQ_CHAIN`（显式等式传递/同余步链，`sub5[0] = 0(TRANS)|1(CONG)`，`sub5[4:1] = 0`）
  - `0b010` `ADT_RULE`（2-Rule ADT：`sub5[0] = 0(DISJOINT)|1(INJECT)`，`sub5[4:1] = 0`）
  - `0b011` `FARKAS_I256`（定宽 `I256` Farkas 正整数线性组合，`sub5[0] = 0(DERIVE_EMPTY)|1(DERIVE_LE)`，`sub5[4:1] = 0`；非法乘数符号报 `E-GFC3-FARKAS-SIGN`）
  - `0b100` `ANTI_TAUT`（`AntiTautologyWitness` 前件可满足求值，`sub5 = 0`）
  - `0b101` `DEL`（显式释放工作槽/子句，`sub5 = 0`；重复释放或悬垂引用失败闭环）
  - `0b110` `EXT_CALL`（`S3` 扩展检验器接缝，`sub5 = ext_slot_id`，v1.0 合法域严格锁定为 `0..=3`，`4..=31` 一律失败闭环）
  - `0b111` `RES_CONS`（3 比特资源守恒校验：`sub5[2:0]` 非零，`sub5[4:3] = 0`；失败报 `E-GFC3-RES-CONS`）
- **3 段线性载荷帧与索引界强校**：48B 头后紧接 **段 1** `term_count: PrefixVarint-4` + 拓扑序 Term DAG（12 种 Term Tag `0x00..=0x0B`，`0-based term_id`，`child_id < node_id`，上限 `262_144`）、**段 2** `input_clause_count: PrefixVarint-4` + 显式长度初始子句表 `[clause_flags:u8 (Bit0=IS_PREMISE, Bits1..7=0)][lit_count:PV4][lit:PV4; lit_count]`（`lit=(term_id<<1)|pol`，`1-based clause_id`，上限 `131_072`）、**段 3** 8 操作码证明步流（上限 `524_288`，精确消耗至 `payload_len` 且末尾 `derived_empty_clause == true`）。段 3 内每一条 `ANTI_TAUT` 的 `var_term_id` 以及 `EQ_CHAIN`、`ADT_RULE`、`FARKAS_I256`、`RES_CONS` 引用的所有 `term_id` `MUST` 满足 `< term_count`，所有 `clause_id` `MUST` 指向当前活跃且未 `DEL` 的子句。
- **段 1+2 承诺绑定与 `u64` 配额**：执行段 3 前 `MUST` 校验 `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)` 与头部 `target_sha256` 双重匹配（失配报 `E-GFC3-VC-MISMATCH`）；若 `REQ_ANTI_TAUT` 置位而段 3 结束前未见合法 `ANTI_TAUT` 步则报 `E-GFC3-MISSING-ANTI-TAUT`。每项 `FARKAS_I256` 乘加、每跳 `EQ_CHAIN` 与 `S3 ExtCheckerFn` 内部步均按 `u64` 扣费，总步数 `MUST NOT` 超过 `16u64 * (48u64 + payload_len as u64)`（超限报 `E-GFC3-QUOTA`）。

### 3.2 `GFI2-GUA`（256B 模块导出头、144B 槽表、64B 导入表与 48B `GFI2_PRIV` 尾段）

- **256B `GFI2_GUA` 头**：`0x00` `magic="GFI2GUA\0"` (8B)、`0x08` `format_version=2` (2B)、`0x0A` `abi_epoch=1` (2B)、`0x0C` `flags` (4B：Bit 0 `HAS_PRIV_TRAILER`、Bit 1 `HAS_GFABI1_EXPORTS`、Bit 2 `HAS_EPOCH_LENS`、Bits 3..31 保留全 `0`)、`0x10` `code_epoch` (8B)、`0x18` `export_slot_count` (4B)、`0x1C` `import_dep_count` (4B)、`0x20` `module_id_sha256` (32B)、`0x40` `nominal_slot_root_sha256` (32B)、`0x60` `abi_layout_root_sha256` (32B)、`0x80` `proof_contract_root_sha256` (32B)、`0xA0` `dep_closure_sha256` (32B)、`0xC0` `reserved_zero` (32B 全 `0`)、`0xE0` `export_digest_sha256` (32B)。
- **槽表与导入表**：紧随头部之后为 `export_slot_count × 144B GFI2_slot_entry`（`slot_kind` 严格限定 `1..=6`，`visibility` 严格限定 `1..=3`（`0=Private` 仅限 `GFI2_PRIV`），`flags` 在 v1.0 保留全 `0`）与 `import_dep_count × 64B GFI2_import_entry`。名义引用在深度 1 断环，槽键按字典序归约得出各根摘要，保障 0/1-hop Early Cutoff。
- **可选 `GFI2_PRIV` 尾段与完整性验证**：解码器 `MUST` 先验证 `export_digest_sha256 == SHA-256("GFI2-GUA-MOD\0" || header[0x00..0xE0])`。当 `HAS_PRIV_TRAILER`（Bit 0）为 `0` 时，导出槽表与导入表之后 `MUST` 无任何多余字节（否则按 `TrailingBytes` 拒绝）；当 `HAS_PRIV_TRAILER` 为 `1` 时，其后 `MUST` 紧接 **48B `GFI2_PRIV_header`**（`magic="GFI2PRV\0"`, `priv_slot_count:u32`, `reserved_zero:u32=0`, `priv_root_sha256:[u8;32]`）与 `priv_slot_count × 144B` 私有槽表（每项 `visibility == 0`），解码器 `MUST` 校验 `priv_root_sha256` 匹配 `GFI2-PRIV\0` 归约摘要且其后精确无尾部字节。

### 3.3 `GFABI1`（跨语言稳定内存布局、24B `Outcome4`、1B ZST 哨兵与 `VWT_v1`/`PWT_v1`）

1. **稳定布局模式与 `ZERO-PAD-INVARIANT`**：跨 `GFABI1` 边界的聚合体 `MUST` 启用稳定布局模式（严禁字段重排、严禁 niche 压缩，与内部表示合成的紧凑布局严格分离）。所有非 ZST 字段的对齐值 `MUST` 为非零 2 的幂；所有对齐填充字节与未激活联合载荷在控制权移交前 `MUST` 显式清零 `0x00`。
2. **24B `Outcome4`（`align = 8`）**：
   - 精确布局：`0x00` `tag: u8`（`0=OK, 1=FAIL, 2=CANCEL, 3=HALT`）、`0x01` `pad0: [u8; 7]`（恒为 `[0; 7]`）、`0x08` `code_or_meta: u64`、`0x10` `payload_or_ptr: u64`。
   - **双向零填充与 `OutPtr` 契约**：出站序列化 `MUST` 强制将 `pad0` 写为 `[0; 7]`（不得透传调用方未清零内存）；入站反序列化若观测到 `tag >= 4` 或 `pad0 != [0; 7]`，`MUST` 失败闭环映射为 `Outcome4::HALT`。所有返回 `Outcome4` 的跨 `GFABI1` 及可失败边界函数 `MUST` 经调用方传入的显式 `OutPtr` 写回。
3. **`ZstImmortal` 统一 1B `0x00` 哨兵（严禁 `ZstLinear` 与 `Secret<T>` 跨界）**：
   - 无论作为独立参数/返回值、空结构体还是嵌套于 `GFABI1` 导出结构体内部的字段，每一个 `ZstImmortal` 字段 `MUST` 统一实体化为 **1 字节 `0x00` 哨兵（`size = 1, align = 1`）**，严禁按 `size = 0` 折叠。例如 `{ a: U32, z: Unit, b: U32 }` 的唯一合法 `GFABI1` 布局为：`a@0..4`、`z@4..5 = 0x00`、`pad@5..8 = 0x00`、`b@8..12`，总尺寸 `total_size = 12, align = 4`；空结构体布局为 `total_size = 1, align = 1`（单字节 `0x00` 哨兵）。
   - 严禁裸 `ZstLinear` 跨越 `GFABI1` 边界（报 `E-ABI-LINEAR-ZST-FORBIDDEN`）；严禁 `Secret<T>` 跨越公共/FFI ABI 边界（报 `E-ABI-SECRET-EXPORT`）。
4. **跨 `.so`/`.dll` 字典描述符 `VWT_v1`（64B）与 `PWT_v1`（48B）**：
   - **64B `VWT_v1`（`align = 8`）**：`abi_version=1`, `cap_flags:u16`（Bit 0 `IS_SEND`、Bit 1 `IS_PURE_FROZEN`、Bit 2 `IS_TRIVIAL_COPY`、Bit 3 `IS_ZST_IMMORTAL`、Bit 4 `HAS_LINEAR`［跨 `GFABI1` `MUST` 为 `0`］、Bit 5 `HAS_ARENA`、Bit 6 `HAS_INTERIOR_MUT`、Bit 7 `HAS_FINALIZER`、Bits 8..15 保留全 `0`）, `align:u32`, `size:u64`, `stride:u64`, `type_id:u64`, `clone_fn:u64`, `drop_fn:u64`, `move_fn:u64`, `zero_pad_fn:u64`。
   - **`VWT_v1` 结构不变量**：解码与验证 `MUST` 强制 `align.is_power_of_two()`、`stride >= size`、`stride % (align as u64) == 0`、`(cap_flags & HAS_LINEAR) == 0`；当 `IS_ZST_IMMORTAL` 置位时 `MUST` 满足 `size == 1 && align == 1 && stride == 1` 且绑定唯一只读 no-op `VWT`。
   - **48B `PWT_v1`（`align = 8`）**：`abi_version=1`, `flags=0`, `method_count:u32`, `super_pwt_count:u32`, `reserved_zero=0`, `trait_id:u64`, `vwt_ptr:u64`, `methods_ptr:u64`, `super_pwts_ptr:u64`。
5. **Wasm Component WIT / Canonical ABI 与 Panic 防火墙**：`GFABI1` 确定性投影为 WIT/Canonical ABI；所有边界入口与出口 `MUST` 插入不可绕过的 Panic 防火墙，拦截一切宿主异常/unwind 并转为 `Outcome4::HALT`。

### 3.4 `GFCBOR1`（RFC 8949 CDE、永久 `#N` 标签、规范 `f64` 与 ZST 防放大）

1. **RFC 8949 §4.2.1 CDE 规范编码**：采用大端序最短整数编码，永久禁止不定长编码（`0xFF` break），Map 键按规范字节序严格升序排列且禁止重复键。
2. **永久 `#N` 标签与墓碑**：字段键统一使用永久无符号整数 `#N`，废弃字段永久标记 `#k: _` 墓碑严禁复用；未满足 `Codec` 能力的类型禁止进入 `GFCBOR1` 线边界（报 `E-CAP-NO-CODEC`）。
3. **确定性 `f64` 浮点编码**：允许在 `profile-compute` 载荷中编码 CBOR Major 7 64-bit IEEE 754 `f64`（`ai = 27`）；所有 NaN 在编码前 `MUST` 规范化为唯一 Quiet NaN 位型 `0x7FF8_0000_0000_0000`（与 `05` §3.2 逐比特一致），解码器 `MUST` 拒绝非规范 NaN 载荷及非法简单值。
4. **ZST 强制 1B `0xF6` 防放大**：所有 ZST 编码为单字节 CBOR `null`（`0xF6`），阻断 0 字节海量元素内存放大攻击。
5. **DoS 硬界**：最大嵌套深度 `MAX_DEPTH = 64`，渐进扩容且单消息解码分配受 `MAX_ALLOC_BYTES = 16 MiB` 约束，严禁尾部多余字节（`TrailingBytes`）。

### 3.5 `GFTREC01`（飞行记录仪）与 `GSP2`（持久快照：64B 小端头 + 32B 尾 MAC）

1. **`GFTREC01`（BLAKE3 链式飞行记录仪）**：
   - **32B 文件头**：`0x00 magic="GFTREC01"` (8B)、`0x08 version:u16=1`、`0x0A flags:u16=0`、`0x0C reserved_zero:u32=0`、`0x10 trace_id:u128` (16B)。
   - **48B 帧头 + 载荷**：`0x00 seq_no:u64`（自 `0` 起严格 `+1` 单调递增）、`0x08 frame_kind:u16`（核心枚举 `0x0001..=0x000C`，保留核心区 `0x000D..=0x7FFF` 拒绝，扩展诊断区 `0x8000..=0xFFFF`）、`0x0A flags:u16=0`、`0x0C payload_len:u32`（`<= 16 MiB`）、`0x10 causal_frame_m64:[u8;32]`（由 `CAUSAL-M64\0` 计算）+ `GFCBOR1` 载荷。
   - **32B 尾部哈希链验证**：文件末尾附 `tail_chain_blake3 = H_last`，定义为 `H_0 = BLAKE3("GFTREC01\0" || file_hdr_32B)`、`H_n = BLAKE3("GFTREC01\0" || H_{n-1} || frame_hdr[0..48] || payload)`。解码器 `MUST` 逐帧重算链哈希并常时间比对 `tail_chain_blake3`，同时验证每帧载荷满足 `GFCBOR1` 规范编码。
2. **`GSP2`（64B 小端头 + `GFCBOR1` 载荷 + 32B `BLAKE3_keyed` MAC）**：
   - **64B 固定小端头**：`0x00 magic="GSP2"` (4B)、`0x04 version:u16=2`、`0x06 flags:u16=0`、`0x08 epoch_id:u64`、`0x10 fence_token:u64`、`0x18 state_machine_blake3:[u8;32]`（由 `GSP2-SM\0` 计算）、`0x38 state_tag:u32`、`0x3C payload_len:u32`（`<= 16 MiB`）。
   - **先验 MAC 后解码**：头部后紧接 `payload_len` 字节 `GFCBOR1` 状态载荷及 **32B 尾部 MAC** `BLAKE3_keyed(K, "GSP2-MAC\0" || header_64B || payload[0..payload_len])`。解码器 `MUST` 先以常时间校验该 32B MAC 并确认无尾部多余字节，通过后方可解码 `GFCBOR1` 状态载荷（未满足持久能力的字段报 `E-CAP-NOT-PERSISTED`）。

### 3.6 `GFUPQ1`（64B 小端头 + 10×16B 段目录 + 对齐载荷区）

持久化 UPQ 脊柱磁盘格式由 **64B `GFUPQ1_header`**（`magic="GFUPQ1\0\0"`, `version=1`, `flags=0`, `section_count=10`, `spine_epoch:u64`, `fn_def_id:u64`, `content_sha256:[u8;32]`）+ **10×16B `GFUPQ1_section_entry`**（偏移 `0x40..0xE0`）+ 对齐载荷区（自 `0xE0` 起）组成：

| 段索引 (`section_kind`) | 对应 `UpqViewV1` 字段 | 元素步长 (`elem_stride`) | 强制对齐 (`elem_align`) | 载荷约束 |
| :-: | :--- | :---: | :---: | :--- |
| `0` | `nodes` | 16 B | 16 B | 16B `UpqNode` 数组 |
| `1` | `ext_operands` | 4 B | 4 B | `u32` 扩展操作数池 |
| `2` | `block_spans` | 32 B | 16 B | 基本块跨度与后继索引表 |
| `3` | `types` | 16 B | 4 B | 紧凑类型节点表 |
| `4` | `quant_weights` | 16 B | 4 B | 重数/基数权重稀疏侧表 |
| `5` | `res_cons` | 24 B | 4 B | 资源守恒稀疏侧表 |
| `6` | `debug_spans` | 8 B | 8 B | 裸 8B `DebugSpan { start: u32, end: u32 }`（严禁内嵌 `GFTSPAN1` 16B 头） |
| `7` | `proof_obls` | 24 B | 8 B | 验证义务稀疏侧表 |
| `8` | `unwind_edges` | 16 B | 4 B | 展开补偿边稀疏侧表 |
| `9` | `cov_hooks` | 12 B | 4 B | 覆盖率钩子稀疏侧表 |

- **全量段序列化与解码校验铁律**：编码器 `MUST` 完整写出全部 10 个段（严禁以空切片占位而保留非零 `elem_count`），段间对齐填充字节 `MUST` 显式清零 `0x00`；摘要 `MUST` 严格按域分离原像计算：`content_sha256 = SHA-256("GFUPQ1\0" || header[0x00..0x20] || section_dir[0x40..0xE0] || payload[0xE0..file_len])`。解码器 `MUST` 验证 `content_sha256`、每段 `section_kind == idx`、`elem_align` 与上表一致、`byte_offset >= 0xE0`、`byte_offset % elem_align == 0`、`byte_len == elem_count * elem_stride` 且任意两段区间严格不重叠、无越界。

### 3.7 配套侧车与续体容器（`GFTSPAN1`、`GFCPS1` 与 `GFCAS2` / `CausalFrame-M64`）

为消除跨规范边界缺口，以下配套容器与第 3 节 17 项核心结构协同并共享第 1 节故障闭环与第 2 节密码学域契约：

- **`GFTSPAN1`（源码映射侧车）**：16B 小端头（`magic="GFTSPAN1"` 8B、`version:u16=1`、`flags:u16=0`、`span_count:u32`）后紧接 `span_count × 8B DebugSpan { start: u32, end: u32 }`（半开 UTF-8 字节区间；文件标识 `file_id: u32` 由外部 `Gftspan1Ref` 承载）。
- **`GFCPS1`（零堆持久续体容器）**：32B 小端头（`magic="GFCPS1\0\0"` 8B、`version:u16=1`、`flags:u16=0`、`state_tag:u32`、`epoch_id:u64`、`payload_len:u32`、`crc32_ieee:u32`）后紧接续体帧载荷，供 `PersistedCps` 零堆状态机与跨纪元透镜使用。
- **`CausalFrame-M64` 与 `GFCAS2-Pkg`/`GFCAS2-Bld`**：二者摘要原像均采用小端固定字段 + `u64` LE 长度前缀规范拼接，严格绑定第 2 节 `CAUSAL-M64\0`、`GFCAS2-PKG\0` 与 `GFCAS2-BLD\0` 三个无密钥 BLAKE3 域。

## 4. Tier 2 热升级协议

1. **静态门禁**：`gift compat-check v1.gfi v2.gfi` 输出 `ABI_COMPATIBLE`、`LENS_REQUIRED` 或 `BREAKING_REJECTED`。
2. **`EpochLens<V1, V2>` 原子 CAS 迁移**：纯函数状态转换器基于 `(epoch_id, fence_token)` 乐观锁原子提交新 `GSP2` 快照。
3. **`IdempotencyKey` 严禁含 `code_epoch`**：静态分析与 `gift compat-check` 硬拦截任何从 `code_epoch` 流向 `IdempotencyKey` 的数据流（违者报 `E-UPG-IDEMPOTENCY-EPOCH`），防止滚动升级期间重试双扣。
4. **无 Lens 时 `Wasm-Det` 按需冷加载排空**：新建实例走原生 `V2`；存量 `V1` 实例按 `GSP2.state_machine_blake3` 从 `GFCAS2-Pkg` 冷加载 `V1` `Wasm-Det` 模块，经 `S1 GFPORT1` 共享同一单调 `fence_token` 权威与不含 `code_epoch` 的 `IdempotencyKey` 去重表驱动至终态后卸载回收。

## 5. Core 与 Extension 之间的 4 条永久冻结 ABI 接缝（`S1`–`S4`）

| 接缝 | 冻结结构/原语 | 固定尺寸 / 布局 | 核心职责与防篡改硬约束 |
| :--- | :--- | :---: | :--- |
| **`S1`** | **`GFPORT1`** | **96 B**（`align=8`） | `magic="GFP1"(4)+version=1(2)+op_flags(2)`（Bit 0 `IDEMPOTENT_RETRY`、Bit 1 `READ_ONLY`、Bit 2 `DETERMINISTIC_REPLAY`、Bits 3..15=`0`）`+port_id(4)+op_id(4)+req_ptr(8)+req_len(4)+resp_cap(4)+resp_ptr(8)+resp_len(4)+budget_count(4)+budget_ptr(8)+causal_seq(8)+Outcome4(24)+reserved_zero(8)=96B`；请求/响应载荷为 `GFCBOR1` 并受 Panic 防火墙保护，返回时强校 `resp_len <= resp_cap`、`Outcome4.pad0 == [0;7]` 与 `reserved_zero == 0` |
| **`S2`** | **`BudgetEntryV1`** | **24 B**（`align=8`） | `resource_kind:u16`（核心 `1=CPU_FUEL..8=GFTREC_BYTES`，`0x0009..=0x7FFF` 保留拒绝，`0x8000..=0xFFFF` 自定义）`+ flags:u16`（Bit 0 `HARD_LIMIT`、Bit 1 `MONOTONIC_STRICT`、Bit 2 `EXT_CUSTOM`、Bit 3 `SOFT_TELEMETRY_ONLY`、Bits 4..15=`0`）`+ pad0:[u8;4]=0 + limit:u64 + consumed:u64`；**强制互斥与双射约束**：严禁同时置位 `HARD_LIMIT` 与 `SOFT_TELEMETRY_ONLY`，且 `((flags & EXT_CUSTOM) != 0) <=> (resource_kind >= 0x8000)`；返回后 Core 强校 `resource_kind/flags/limit` 未篡改、`pad0 == 0` 且 `consumed_before <= consumed_after <= limit` |
| **`S3`** | **`GFC3-v1 Raw EXT_CALL`** | `0b110` 指令帧 | 通过只读依赖注入切片 `&[ExtCheckerFn]` 调度（零 Cargo 反向依赖，默认空表遇之 Fail-Closed）；v1.0 中 `sub5 = ext_slot_id` 严格锁定为 **`0..=3`**，与 `invoked_ext_mask: u16` 的 4 个已注册位（Bit 0 `ext-interval-pade`、Bit 1 `ext-polycone-sos`、Bit 2 `ext-lyapunov-cbf`、Bit 3 `ext-aara-log`）一一对应，`ext_slot_id in 4..=31` 一律失败闭环；内部步数计入 `16 * bytes` 总配额，并由 `gift-verdict-mux` 校验 `invoked_ext_mask` 属于当前 Profile 允许子集（违者报 `E-MUX-EXT-MASK`） |
| **`S4`** | **`UpqViewV1`** | **208 B**（`align=8`） | 跨 `.so`/`.dll` 唯一规范 `#[repr(C)]` 结构体（`magic="UPQV"(4)+version=1(2)+flags=0(2)+struct_size=208(4)+reserved_zero=0(4)+spine_epoch(8)+fn_def_id(8)+10 × UpqSliceRef(160)+reserved_ext(16)=208B`），10 个 16B `UpqSliceRef { ptr:u64, len:u32, elem_stride:u32 }` 与第 3.6 节 `GFUPQ1` 10 段一一对应并强校 `elem_stride` 与对齐，只读零拷贝 |
