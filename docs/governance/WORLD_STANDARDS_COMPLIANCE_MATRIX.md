# Gift `0.1.0` 国际工程、语言、安全与形式化方法标准合规矩阵

- **文档标识**：`GIFT-GOV-STANDARDS-MATRIX-010`
- **评估基线**：Gift `0.1.0`（以根目录 [`Cargo.toml`](../../Cargo.toml) 与自动生成只读快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 为单一真源）
- **规范性约定**：本文中大写关键词 **MUST**、**MUST NOT**、**SHOULD**、**MAY** 按 RFC 2119 与 RFC 8174 解释。

## 1. 评估范围与诚实边界声明

本矩阵将 Gift `0.1.0` 当前仓库内可核验的规范、源码、测试、CI/发布工作流与形式化证明，逐项对照 **14 项国际工程、语言、安全与形式化方法标准** 进行客观基准评估。

为避免过度宣称，本矩阵严格区分以下三类状态：

- **已落地并可静态核验**：对应规范条款、数据结构、静态门禁或形式化模型已存在于当前仓库并可通过相对路径直接追溯。
- **部分落地（契约/原型就绪）**：数据模型、线协议、策略检查器或局部工作流已落地，但托管环境实机执行、完整密码学原语接入或全协议覆盖尚未闭环。
- **规划演进（`0.2.0+`）**：属于后续版本的明确工程债务与演进目标，在 `0.1.0` 中不作达标宣称。

## 2. 14 项国际标准合规总览

| 序号 | 国际标准 | 领域分类 | `0.1.0` 当前状态 | 核心仓库真源入口 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | ISO/IEC/IEEE 42010:2022 | 系统与软件架构描述 | 已落地（基础框架） | [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) |
| 2 | RFC 2119 / RFC 8174 | 规范性需求关键词 | 已落地（局部待统一） | [`GOVERNANCE.md`](../GOVERNANCE.md) |
| 3 | SemVer 2.0.0 | 语义化版本控制 | 已落地（pre-1.0 基线） | [`Cargo.toml`](../../Cargo.toml) |
| 4 | Keep a Changelog 1.1.0 | 变更日志规范 | 已落地（待补标签链接） | [`CHANGELOG.md`](../../CHANGELOG.md) |
| 5 | SPDX 2.3 & FSFE REUSE 3.2 | 许可证与版权合规 | 部分落地（核心统一） | [`REUSE.toml`](../../REUSE.toml) |
| 6 | SLSA v1.0 & DSSE Provenance | 供应链溯源与签名 | 部分落地（模型与签名工作流就绪） | [`p1_supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs) |
| 7 | OpenSSF Scorecard 18 | 开源安全基线 | 部分落地（多项就绪） | [`deny.toml`](../../deny.toml) |
| 8 | LSP 3.17 | 语言服务器协议 | 部分落地（核心子集） | [`server.rs`](../../crates/gift-cli/src/lsp/server.rs) |
| 9 | W3C TraceContext | 分布式追踪上下文 | 部分落地（24B CPS） | [`p1_debug_pgo_observability.rs`](../../crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs) |
| 10 | OASIS SARIF 2.1.0 & CycloneDX 1.5 | 诊断与 SBOM 交换 | 部分落地（格式与发布流水线就绪） | [`cyclonedx_slsa_sbom.cdx.json`](../generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json) |
| 11 | Unicode 16 UAX #15 / UAX #31 & CVE-2021-42574 | 字符规范化与 Bidi 防护 | 已落地（核心守卫） | [`p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) |
| 12 | IANA `tzdb` / RFC 9557 | 显式时区与时间算术 | 部分落地（零隐式墙钟） | [`p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) |
| 13 | NIST FIPS 203 & FIPS 204 | 混合后量子密码敏捷性 | 部分落地（线协议就绪） | [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) |
| 14 | CompCert / RustBelt / 机械化形式化验证 | 形式化证明与语义保障 | 部分落地（元理论闭环） | [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) |

## 3. 逐项合规细则与 `0.2.0+` 剩余工作

### 3.1 ISO/IEC/IEEE 42010:2022（系统与软件工程——架构描述）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md`](../spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md) 定义四层权威链、利益相关方关注点与架构视点映射关系。
  - [`docs/architecture/ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)（文档标识 `GIFT-STD-ARCH-42010-2026`）与 [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) 固化 11-Crate 依赖拓扑与 24 类只读工程视图投影规约。
  - [`docs/generated/README.md`](../generated/README.md) 物理隔离自动生成只读投影层，[`docs/GOVERNANCE.md`](../GOVERNANCE.md) 与 [`scripts/check_ssot.py`](../../scripts/check_ssot.py) 强制执行 Diátaxis 分层、零断链与单一真源门禁。
- **诚实的 `0.2.0+` 剩余工作**：
  - 补全不同架构视点之间一致性规则（correspondence rules）的机器自动核验，并在 CI 中将 `giftc docs-sync` 投影漂移检查升级为实机阻断门禁。
  - 提供面向外部审计方的可机读 ISO/IEC/IEEE 42010 元模型导出包（JSON/XML 格式）。

### 3.2 RFC 2119 / RFC 8174（规范性需求关键词）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`docs/GOVERNANCE.md`](../GOVERNANCE.md)、[`docs/architecture/ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)（第 1.1 节）、[`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md)、[`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md)、[`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) 与 [`docs/spec/INFORMATION_REPRESENTATION_STANDARD.md`](../spec/INFORMATION_REPRESENTATION_STANDARD.md) 均显式采用 RFC 2119 / RFC 8174 规范性关键词约定。
  - [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md) 建立规范条款、Rust `@spec(...)` 标注与证明模块之间的追溯台账。
- **诚实的 `0.2.0+` 剩余工作**：
  - 对全部早期规范文档补齐 RFC 8174 大小写精确限定声明（部分文档当前仅引用 RFC 2119）。
  - 在静态门禁中引入规范条款 linter，自动核验每条 `MUST`/`SHALL` 条款均绑定唯一需求编号及对应的正向/负向一致性测试用例。

### 3.3 SemVer 2.0.0（语义化版本控制）

- **当前 `0.1.0` 已验证仓库证据**：
  - 根目录 [`Cargo.toml`](../../Cargo.toml) `[workspace.package]` 统一锁定 `version = "0.1.0"`，全部 11 个工作区 Crate 保持诚实的 pre-1.0 初始版本定位，不提前宣称 `1.0.0` API 稳定性。
  - [`editors/vscode-gift/package.json`](../../editors/vscode-gift/package.json) 同步声明 `"version": "0.1.0"`；[`CHANGELOG.md`](../../CHANGELOG.md) 明确声明遵循 SemVer 2.0.0。
- **诚实的 `0.2.0+` 剩余工作**：
  - 整理 [`CHANGELOG.md`](../../CHANGELOG.md) 中遗留的内部单仓收敛过渡条目（例如历史上曾记录的 `0.9.0` 内部基线标号），确保公开版本序列严格单调递增。
  - 接入 `cargo-semver-checks` 及语言 Edition（`E2026 -> E2029`）与 `giftc` CLI/线协议的自动化兼容性检查门禁。

### 3.4 Keep a Changelog 1.1.0（变更日志规范）

- **当前 `0.1.0` 已验证仓库证据**：
  - 根目录 [`CHANGELOG.md`](../../CHANGELOG.md) 显式遵循 Keep a Changelog 1.1.0 格式，包含 `[Unreleased]` 区块、`[0.1.0] - 2026-11-27` ISO 8601 日期发布记录与 `Added`/`Changed`/`Planned` 标准分组，并引用 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 作为指标真源。
- **诚实的 `0.2.0+` 剩余工作**：
  - 补全 [`CHANGELOG.md`](../../CHANGELOG.md) 底部指向 Git 标签的比较链接（`[Unreleased]: ...`、`[0.1.0]: ...`），并同步更新条目中引用到的 Lean 4 实时计数（已由 64 模块 / 1,714 定理演进至 65 模块 / 1,741 定理）。
  - 在发布流水线中增加变更日志格式校验步骤，防止遗漏发布日期、空占位小节或与 `Cargo.toml` 版本失步。

### 3.5 SPDX 2.3 & FSFE REUSE 3.2（许可证与版权合规）

- **当前 `0.1.0` 已验证仓库证据**：
  - 根目录 [`Cargo.toml`](../../Cargo.toml) 统一声明 `license = "MPL-2.0"`，全部 11 个工作区 Crate（`crates/*/Cargo.toml`）均通过 `license.workspace = true` 继承 `MPL-2.0`。
  - 根目录配备 [`LICENSE`](../../LICENSE)、[`NOTICE`](../../NOTICE)、[`LICENSES/MPL-2.0.txt`](../../LICENSES/MPL-2.0.txt)、[`LICENSES/CC-BY-4.0.txt`](../../LICENSES/CC-BY-4.0.txt) 及 [`REUSE.toml`](../../REUSE.toml)（将全仓源码路径标注为 `MPL-2.0`，将 Markdown 文档、[`CITATION.cff`](../../CITATION.cff)、`NOTICE` 与 `docs/**` 标注为 `CC-BY-4.0`）。
  - [`deny.toml`](../../deny.toml) `[licenses]` 段基于 SPDX 标识符对第三方传递依赖执行白名单审核。
- **诚实的 `0.2.0+` 剩余工作**：
  - 将 [`editors/vscode-gift/package.json`](../../editors/vscode-gift/package.json) 当前声明的 `"license": "MIT OR Apache-2.0"` 与全仓 `MPL-2.0` 策略对齐，或在 [`REUSE.toml`](../../REUSE.toml) 中显式界定编辑器扩展的独立许可边界。
  - 在托管 CI 中接入官方 `reuse lint` 阻断门禁，并在每次版本发布时自动产出完整的 SPDX 2.3 JSON/Tag-Value 许可证清单。

### 3.6 SLSA v1.0 & DSSE Provenance（供应链溯源与签名信封）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs) 实现 in-toto Statement v1 / SLSA Provenance v1.0 结构体（`SlsaProvenanceV1`）、DSSE v1.0 信封（`DsseEnvelope`）及规范 PAE（`DSSEv1`）编码，并将域分离 SHA-256 Merkle 源码树摘要、CycloneDX 1.5 SBOM 摘要与 Zone C 零 RCE 构建策略摘要绑定至同一声明载荷。
  - [`crates/gift-security/src/merkle_slsa.rs`](../../crates/gift-security/src/merkle_slsa.rs) 实现与 Lean 4 证明模块 [`Gift44_MerkleTreeBlake3AndSlsaBinding.lean`](../../proofs/lean4/Gift/Security/Gift44_MerkleTreeBlake3AndSlsaBinding.lean) 一一对应的 SLSA Merkle 包含证明；完整规范见 [`docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md)。
  - [`.github/workflows/release.yml`](../../.github/workflows/release.yml) 落地四平台 `--locked` 发布构建、`SHA256SUMS` 校验与 Sigstore Cosign 无密钥 OIDC 产物签名（`cosign sign-blob --bundle *.sigstore.json`）。
- **诚实的 `0.2.0+` 剩余工作**：
  - [`.github/workflows/release.yml`](../../.github/workflows/release.yml) 当前完成 Cosign 制品签名与校验和绑定，但尚未接入托管 SLSA Build Level 3 生成器（如 `actions/attest-build-provenance` 或 SLSA GitHub Generator）以自动签发完整的 in-toto/DSSE 构建溯源证明，且尚未经过首次真实托管发布实机验证。
  - `0.2.0+` 需在托管 CI 补齐 SLSA L3 构建溯源签发、Rekor 透明日志验证指引与双构建器比特级可复现性核验（向 SLSA L4 演进）。

### 3.7 OpenSSF Scorecard 18（开源安全基线评估）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`.github/CODEOWNERS`](../../.github/CODEOWNERS) 明确全仓与分域维护者归属；[`.github/dependabot.yml`](../../.github/dependabot.yml) 为 `cargo` 与 `github-actions` 配置每周分组安全更新；[`.github/SECURITY.md`](../../.github/SECURITY.md) 建立漏洞报告渠道。
  - [`deny.toml`](../../deny.toml) 强制开启 `[graph] all-features = true`、`yanked = "deny"`、`wildcards = "deny"` 与 `unknown-registry = "deny"`，并在 [`.github/workflows/rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml) 中配置依赖审计作业。
  - [`.github/workflows/codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml) 对 `actions` 与 `rust` 启用 CodeQL 静态安全分析，所有 Action 引用均固定至 40 位提交 SHA，顶层权限收紧为 `contents: read` 并关闭 `persist-credentials`。
- **诚实的 `0.2.0+` 剩余工作**：
  - 将 [`.github/workflows/rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml) 与 [`.github/workflows/release.yml`](../../.github/workflows/release.yml) 中仍使用可变标签或分支引用的外部 Action（如 `actions/setup-python@v5`、`dtolnay/rust-toolchain@master`、`Swatinem/rust-cache@v2`、`EmbarkStudios/cargo-deny-action@v2`、`anchore/sbom-action@v0`、`sigstore/cosign-installer@v3`）全部固定为 40 位提交 SHA。
  - 在公开托管仓库配置分支保护规则（强制审查、线性历史、禁止强推），接入 `ossf/scorecard-action` 持续评分，并完善持续模糊测试（Fuzzing）与 OpenSSF Best Practices 认证。

### 3.8 LSP 3.17（Language Server Protocol 3.17）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-cli/src/lsp/server.rs`](../../crates/gift-cli/src/lsp/server.rs) 基于 `lsp-types = "0.97"` 与 `#![forbid(unsafe_code)]` 纯安全 Rust 2024 实现 stdio JSON-RPC 2.0 语言服务器（`giftc lsp`），已支持 `initialize`/`initialized`/`shutdown`/`exit`、`textDocument/didOpen`/`didChange`/`didClose`、`textDocument/publishDiagnostics`、`textDocument/hover`、`textDocument/definition`、`textDocument/completion`、`textDocument/inlayHint` 与 `textDocument/formatting`，并强制 16 MiB 单消息体上限、64 修订历史与 512 打开文档 LRU 有界内存控制。
  - [`editors/vscode-gift/package.json`](../../editors/vscode-gift/package.json)、[`editors/vscode-gift/language-configuration.json`](../../editors/vscode-gift/language-configuration.json) 与 [`editors/vscode-gift/syntaxes/gift.tmLanguage.json`](../../editors/vscode-gift/syntaxes/gift.tmLanguage.json) 提供 VS Code 语法高亮、括号匹配与 `giftc lsp` 启动配置。
- **诚实的 `0.2.0+` 剩余工作**：
  - 补全 LSP 3.17 增量同步（`TextDocumentSyncKind::INCREMENTAL`）、UTF-16 代理对精确位置映射、`textDocument/semanticTokens`、`textDocument/codeAction`（1-Step Fix-It）、`textDocument/rename` 与跨文件工作区符号检索。
  - 完成 [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md) 对应的 TypeScript 客户端桥接实现、自动化端到端 LSP 协议一致性测试及扩展商店打包发布。

### 3.9 W3C TraceContext（分布式追踪上下文传播）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs`](../../crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs) 实现零堆分配、可 `Copy` 的 24 字节追踪标识（`W3cTraceContext`：`trace_id: [u8; 16]` + `span_id: [u8; 8]`，配 1 字节 `trace_flags`），支持 W3C TraceContext v00 `traceparent` 严格解析/格式化与 SQLCommenter 渲染，并通过 36 字节确定性小端序 `GSP2` 帧头实现跨 `PersistedCps` 挂起续体的自动追踪传播（`inject_cps_trace_header`、`extract_cps_trace_header`、`resume_cps_with_child_span`）。
  - [`crates/gift-v1-frontend/src/diagrams/diagrams_industrial_ops.rs`](../../crates/gift-v1-frontend/src/diagrams/diagrams_industrial_ops.rs) 生成配套 W3C TraceContext 与 SIGTERM 优雅排空观测拓扑图。
- **诚实的 `0.2.0+` 剩余工作**：
  - 补全 W3C TraceContext `tracestate` 多厂商键值列表的解析、长度上限裁剪与透传语义，并运行 W3C 官方一致性测试套件。
  - 将 `GSP2` 24B 上下文传播机制与 Zone C HTTP/gRPC 适配器（`reqwest`/`tonic`）及 OpenTelemetry OTLP 导出管线完成端到端运行时联调。

### 3.10 OASIS SARIF 2.1.0 & CycloneDX 1.5（诊断与 SBOM 交换格式）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-cli/src/cmd/core_cmds.rs`](../../crates/gift-cli/src/cmd/core_cmds.rs) 与 [`crates/gift-cli/src/lib.rs`](../../crates/gift-cli/src/lib.rs) 提供 `giftc check <file.gift> --deep --sarif` 输出路径，集成测试 [`crates/gift-cli/tests/integration/atlas_perf_e2e.rs`](../../crates/gift-cli/tests/integration/atlas_perf_e2e.rs) 与 [`crates/gift-cli/tests/integration/workspace_quality_e2e.rs`](../../crates/gift-cli/tests/integration/workspace_quality_e2e.rs) 验证其 SARIF 2.1.0 结构字段完整性。
  - [`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs) 与 [`crates/gift-v1-frontend/src/diagrams/diagrams_industrial_ops.rs`](../../crates/gift-v1-frontend/src/diagrams/diagrams_industrial_ops.rs) 生成规范 CycloneDX 1.5 JSON SBOM，在只读投影层存档示例产物 [`docs/generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json`](../generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json)，且 [`.github/workflows/release.yml`](../../.github/workflows/release.yml) 集成 `anchore/sbom-action` 生成发布期 `.cdx.json` SBOM。
- **诚实的 `0.2.0+` 剩余工作**：
  - 在 CI 中引入官方 OASIS SARIF 2.1.0 与 CycloneDX 1.5 JSON Schema 独立校验器，对实际编译诊断与工作区 SBOM 产物执行严格模式核验。
  - 接入 GitHub Code Scanning SARIF 上传流程，并将 CycloneDX SBOM 扩展至全量传递依赖树（包含 PURL、哈希校验和、许可表达式及 VEX 漏洞可利用性声明）。

### 3.11 Unicode 16 UAX #15（NFC）/ UAX #31 & CVE-2021-42574（Trojan Source Bidi 防护）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) 确立词法物理层 UTF-8 NFC（UAX #15）、Stream-Safe（$K \le 30$）、严格 ASCII 标识符子集（满足 UAX #31 确定性边界）与双向控制字符零宽容防线。
  - [`crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) 基于 `unicode-normalization` 校验标识符 NFC 规范形式并给出精确 NFC 替换建议，同时在源码全局拒止全部 CVE-2021-42574 双向控制字符（`U+202A..=U+202E`、`U+2066..=U+2069`、`U+200E`、`U+200F`、`U+061C`）。
  - [`tests/ui/fail/reject_bidi_trojan.gift`](../../tests/ui/fail/reject_bidi_trojan.gift) 提供专用 Trojan Source 负向回归夹具。
- **诚实的 `0.2.0+` 剩余工作**：
  - 跟踪上游 Unicode 16 数据表更新并引入官方 `NormalizationTest.txt` 回归测试向量，在 CI 中实机验证 Stream-Safe $K \le 30$ 边界。
  - 评估在注释与本地化文档字面量中支持 UTS #39 混淆字符（Confusables）可选审计规则，同时保持代码标识符的确定性安全边界。

### 3.12 IANA `tzdb` / RFC 9557（显式时区时间与零隐式墙钟）

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) 实现 `ExplicitTzdbTime` 与 `TzdbError`，强制要求显式校验后的 IANA 时区标识符、显式 `tzdb` 版本标签（`YYYY[a-z]`）及有界 UTC 偏移，并提供纯整数确定性 RFC 3339 规范化输出，禁止隐式读取宿主墙钟或进程本地时区。
  - 根目录 [`Cargo.toml`](../../Cargo.toml) 锁定 `jiff = "0.1"` 作为 Zone C IANA `tzdb` 与 RFC 9557 日历算术外部依赖，架构归属见 [`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) 与 [`docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)。
- **诚实的 `0.2.0+` 剩余工作**：
  - 将 `ExplicitTzdbTime` 的序列化与解析扩展至完整 RFC 9557 扩展后缀语法（如 `[Asia/Singapore][u-ca=iso8601]`）。
  - 在 `port Clock` 运行时适配器中完成与 `jiff` 内嵌 IANA `tzdb` 的端到端接线，补充夏令时重叠/跳变歧义消解策略测试及跨 `tzdb` 版本升级的确定性回放验证。

### 3.13 NIST FIPS 203（ML-KEM-768）& FIPS 204（ML-DSA-65）混合后量子密码敏捷性

- **当前 `0.1.0` 已验证仓库证据**：
  - [`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs) 与 [`docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) 定义版本化二进制线协议信封 `CryptoAgileEnvelope`（魔数 `GFTAGL01`，version `1`）及不可变 `u16` 算法标识 `AlgId`，明确分配 `MlKem768X25519`（`0x0101`，NIST FIPS 203 ML-KEM-768 + X25519）与 `MlDsa65Ed25519`（`0x0201`，NIST FIPS 204 ML-DSA-65 + Ed25519），并通过 `AlgPolicyRegistry` 强制拒绝已吊销或过期算法以阻断静默降级。
  - [`std/security.gift`](../../std/security.gift) 与 [`crates/gift-security/src/p1_ifc_ct_guard.rs`](../../crates/gift-security/src/p1_ifc_ct_guard.rs) 配合 `subtle = "2.6"` 维护常量时间与机密不变量契约。
- **诚实的 `0.2.0+` 剩余工作**：
  - 如 [`docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) 所述，`0.1.0` 当前仅实现算法策略判定、生命周期防降级与 `GFTAGL01` 线协议编解码，**尚未**在运行时集成真实的 ML-KEM-768 与 ML-DSA-65 密码学原语运算。
  - `0.2.0+` 需在 Zone C 接入经独立安全审计的 FIPS 203 / FIPS 204 密码库实现，通过 NIST ACVP 已知答案测试（KAT）向量，并将混合后量子签名正式接入构建产物与依赖包校验路径。

### 3.14 CompCert / RustBelt / 机械化形式化验证

- **当前 `0.1.0` 已验证仓库证据**：
  - [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) 索引 7 大验证域共 **65 个** Lean 4.36.0 叶子证明模块、**1,741 条**机械化定理（实时快照见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)），配置锁定于 [`proofs/lean4/lean-toolchain`](../../proofs/lean4/lean-toolchain) 与 [`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml)。
  - [`scripts/check_pareto_16cell.py`](../../scripts/check_pareto_16cell.py) 与公理审计入口 [`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 约束全库 `0 sorry`、`0 admit`、`0 custom axiom`。
  - [`Gift59_ParetoOptimalityFoundations.lean`](../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)、[`Gift64_Grand16CellAndParetoMasterTheorem.lean`](../../proofs/lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) 与 [`Gift65_Rust0SpeedPareto.lean`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) 在无限可行语言设计空间（$\forall L$）上基于形式化不可能性下界与选择性控制约束完成帕累托最优性证明。
- **诚实的 `0.2.0+` 剩余工作**：
  - 明确区分“语言元理论与抽象模型的 Lean 4 机械化证明”与 CompCert 式“生产编译器可执行代码到目标机器码的端到端语义保持验证”：`0.1.0` 尚未对 `crates/gift-v1-frontend` 至生成 Rust 源码及 LLVM 后端的完整实现建立机器核验的翻译等价证明（translation validation）。
  - 需在具备完整 Lean 4.36.0 工具链的托管 CI 与本地发布主机上按 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./LOCAL_VERIFICATION_CHECKLIST.md) 持续执行 `lake build` 与 `#print axioms` 全量实机核验，并在 `0.2.0+` 推进核心 IR 降级遍的编译期证明携带（proof-carrying）桥接。
