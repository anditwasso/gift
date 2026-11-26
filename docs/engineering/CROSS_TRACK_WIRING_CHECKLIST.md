Gift v2.7 跨 Track 接口对齐与 12-Crate 总线接线清单
Spec Anchor: @spec(SPEC-M5) | Scope: Gift Unified Monorepo v2.7–v2.9 (Tracks 01–12 + Track 06-Fix + Integration 04)
> **现状对齐注记（`ADR-066`）**：本文记录 v2.7 模块化拆解与 12-Crate 目标路线；实际 `Cargo.toml` 当前工作区 12 个 crate 为 `gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`、`gift-ops`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-client-wasm`、`gift-author-kernel`（冻结兼容壳）与 `gift-cli`（SVG 投影与 conformance 套件仍内嵌于 `gift-v1-frontend` / `gift-cli`，拆分为 `gift-diagrams` / `gift-conformance` 属于规划演进）。


________________


一、全部 12 个 Host Workspace Crate 无环依赖拓扑（Strict Acyclic DAG）
1.1 分层拓扑图
Tier 0（独立基础与隔离内核层 — 零内部 Workspace Crate 依赖）:
  [1] gift-numerics          (确定性数值/ScaledI64/BigInt)
  [2] gift-codec             (规范 CBOR/Wire 帧编码)
  [3] gift-security          (IFC/Taint/Secret<T>/安全策略)
  [4] gift-verifier          (Track 03 新增：独立极简 Wall 2 TCB 审计器，仅 syn/sha2/blake3)
  [5] gift-ops               (Track 09 新增：纯 Rust Day-2 运维/原子发布/Worktree/PITR 控制面)


Tier 1（核心内核、确定性 VM 与运行时账本层 — 仅依赖 Tier 0）:
  [6] gift-kernel-checker    (内核校验器 + Track 12 wire_codecs: GFC1/GFI1/GFTSPAN1/GSP2)
  [7] gift-vm                (GFVM1 确定性虚拟机)
  [8] gift-runtime-ledger    (运行时账本 + Track 04/05/11 确定性集合/CPS/双时态/CALM)


Tier 2（单一主干编译器前端核心 — 仅依赖 Tier 0-1，零图表/零 Fuzzer 依赖）:
  [9] gift-v1-frontend       (Track 01/02/04/05/06/07/08：LL(1) 词法/CST/HIR/范式检查/导出器/Bindgen)


Tier 3a（图表、ISO-42010 与 SSOT 文档同步层 — 仅依赖 Tier 0-2）:
  [10] gift-diagrams         (Track 08/10：24 SVG/Mermaid + ssot_sync + migrate_v24 + fmt_and_doctor)


Tier 3b（一致性门禁与 Fuzzer 隔离层 — 依赖 Tier 0-2 + Tier 3a，严禁被生产 CLI 链接）:
  [11] gift-conformance      (Track 08/12：组合 Fuzzer、3-Way Oracle、author_kernel_gates、gate41..gate72)


Tier 4（统一 CLI 交付层 — 依赖 Tier 0-2 + Tier 3a；通过子进程黑盒调用 gift-verifier）:
  [12] gift-cli              (Integration 04：`main_v27_wired.rs` 统一 9 子命令总线，零链接 gift-conformance)

独立 Wasm 侧车目标（Standalone no_std Target — Track 07）： crates/gift-client-wasm（crate-type = ["cdylib", "rlib"]，零依赖、< 16 KiB、#[cfg(all(target_arch = "wasm32", not(test)))] #[panic_handler]）不混入主机 std workspace 默认构建成员，而是通过独立命令 --target wasm32-unknown-unknown --release 编译验收，避免与主机 std 测试的 panic_handler 冲突。 已彻底退役并删除（Track 08）：crates/gift-author-kernel/ 及其 6 个淘汰前端模块（error_recovering_cst.rs、omega_lexer.rs、omega_elaborator.rs、omega_fmt.rs、formatter.rs、surface_desugarer.rs）。
1.2 12-Crate 无环编译顺序与依赖约束矩阵
编译序号
	Crate 名称
	层级
	允许的 Workspace 内部依赖
	严禁依赖
	入口安全约束
	来源 Track
	1
	gift-numerics
	Tier 0
	无
	全部上层 crate
	#![forbid(unsafe_code)]
	Base
	2
	gift-codec
	Tier 0
	无
	全部上层 crate
	#![forbid(unsafe_code)]
	Base
	3
	gift-security
	Tier 0
	无
	全部上层 crate
	#![forbid(unsafe_code)]
	Base
	4
	gift-verifier
	Tier 0
	无（严格独立 TCB）
	全部 workspace crate、serde/tokio/clap
	#![forbid(unsafe_code)]
	Track 03
	5
	gift-ops
	Tier 0
	无（独立控制面）
	全部编译器前端/CLI crate
	#![forbid(unsafe_code)]
	Track 09
	6
	gift-kernel-checker
	Tier 1
	gift-numerics, gift-codec, gift-security
	Tier 2–4
	#![forbid(unsafe_code)]
	Base + Track 12
	7
	gift-vm
	Tier 1
	gift-numerics, gift-codec, gift-kernel-checker
	Tier 2–4
	#![forbid(unsafe_code)]
	Base
	8
	gift-runtime-ledger
	Tier 1
	gift-numerics, gift-codec, gift-security
	Tier 2–4
	#![forbid(unsafe_code)]
	Base + Track 04/05/11
	9
	gift-v1-frontend
	Tier 2
	gift-numerics, gift-codec, gift-security, gift-kernel-checker, gift-vm, gift-runtime-ledger
	gift-diagrams, gift-conformance, gift-cli, gift-author-kernel
	#![forbid(unsafe_code)]
	Base + Track 01/02/04/05/06/07/08
	10
	gift-diagrams
	Tier 3a
	gift-v1-frontend, gift-codec, gift-kernel-checker, gift-runtime-ledger
	gift-conformance, gift-cli
	#![forbid(unsafe_code)]
	Track 08 + Track 10
	11
	gift-conformance
	Tier 3b
	gift-v1-frontend, gift-diagrams, Tier 0–1
	gift-cli（测 CLI 走 Command 黑盒调用）
	#![forbid(unsafe_code)]
	Track 08 + Track 12
	12
	gift-cli
	Tier 4
	gift-v1-frontend, gift-diagrams, Tier 0–1（不含 gift-conformance）
	gift-author-kernel, 生产 [dependencies] 禁引 gift-conformance
	#![forbid(unsafe_code)]
	Integration 04
	

________________


二、各 Crate 模块 pub mod 导出清单
2.1 crates/gift-verifier/src/lib.rs & main.rs（Track 03）
#![forbid(unsafe_code)]
pub mod gfc1_cert;
pub mod rust0_ast_verifier;
// 二进制入口：crates/gift-verifier/src/main.rs
// 集成测试：crates/gift-verifier/tests/wall2_audit_tests.rs
2.2 crates/gift-ops/src/lib.rs（Track 09）
#![forbid(unsafe_code)]
pub mod atomic_publish;
pub mod control_plane_rt;
pub mod pitr_gdpr;
pub mod worktree_settle;
2.3 crates/gift-kernel-checker/src/lib.rs（Base + Track 12）
#![forbid(unsafe_code)]
// 既有内核检查器模块 + v2.7 新增统一 Wire 编解码器：
pub mod wire_codecs; // GFC1 / GFI1 / GFTSPAN1 / GSP2 零 unsafe 确定性编解码
2.4 crates/gift-runtime-ledger/src/lib.rs（Base + Track 04 / 05 / 11）
#![forbid(unsafe_code)]
// Track 04: 确定性集合与静态切片借用
pub mod det_collections;
pub mod slice_ref;
// Track 05: 持久化 CPS 异步桥与恢复代数
pub mod cps_async_bridge;
pub mod recovery_algebra;
// Track 11: 双时态 Chisholm、Schema Lens 与 CALM Epoch
pub mod bitemporal_chisholm;
pub mod calm_epoch;
pub mod schema_lens;
2.5 crates/gift-v1-frontend/src/lib.rs（Track 01 / 02 / 04 / 05 / 06 / 07 / 08）
#![forbid(unsafe_code)]
// Track 01: v2.4+ 冻结 14 关键字单一主干 LL(1) 前端
pub mod unified_lexer;
pub mod unified_cst;
pub mod unified_direct_lower;
// Track 02: 范式检查器、Maranget 穷尽性、8 前缀诊断与 MARCO MUS
pub mod llm_compact_diag;
pub mod final_paradigm_checker;
// Track 04: Perceus 复用降级 Pass
pub mod perceus_reuse_lower;
// Track 05: Zone C FFI/Panic 防火墙检查
pub mod zone_c_firewall;
// Track 06: 形式化导出器（Lean 4.36.0 零 sorry + Quint TLA+）
pub mod lean_exporter;
pub mod quint_exporter;
// Track 07: SPEC-M6 多语言零漂移 SDK 生成器（OpenAPI 3.1 / TS / Wasm WIT）
pub mod polyglot_sdk_bindgen;
// Track 08: 极简兼容契约（替代退役的 gift-author-kernel）
pub mod author_compat;


// 已物理删除的 6 个历史双轨冗余模块（严禁再导出）：
// - error_recovering_cst, omega_lexer, omega_elaborator, omega_fmt, formatter, surface_desugarer
2.6 crates/gift-diagrams/src/lib.rs（Track 08 / 10）
#![forbid(unsafe_code)]
// Track 10: SSOT 强门禁同步、v2.3->v2.4 无损迁移、规范化格式化与一站式体检
pub mod ssot_sync;
pub mod migrate_v24;
pub mod fmt_and_doctor;
// Track 08: 24 个 SVG/Mermaid 架构图生成器与 ISO-42010 投影模块（由 refactor_split_and_purge_legacy.py 自动填充）
2.7 crates/gift-conformance/src/lib.rs（Track 08 / 12）
#![forbid(unsafe_code)]
// Track 08: 原 gift-author-kernel 门禁断言迁移模块
pub mod author_kernel_gates;
// Track 01: 自举试金石测试 -> tests/self_host_crucible_tests.rs
// Track 12: 端到端闭环门禁 -> tests/gate65_to_gate72_complete_e2e.rs（亦可置于 gift-cli/tests/）
2.8 crates/gift-cli/src/main.rs（Integration 04）
* 入口文件：crates/gift-cli/src/main.rs（直接由 main_v27_wired.rs 替换/合入）。
* 导出二进制：[[bin]] name = "giftc"。
* 生产 [dependencies] 仅声明：gift-v1-frontend、gift-diagrams 及 Tier 0–1；零 clap/anyhow/tokio 重依赖。
2.9 独立 Wasm 目标 crates/gift-client-wasm/src/lib.rs（Track 07）
#![cfg_attr(not(test), no_std)]
pub mod stale_view;
pub mod validator;
pub mod wasm_abi;

________________


三、跨 Track @spec 标签与 CLI 接口映射表
SSOT 覆盖率门禁提示（E-SSOT-SPEC-001）：giftc docs-sync --verify-ssot 要求 crates/*/src/*.rs 全部活性源文件 100.00% 包含 // @spec(<ID>) 标记且 ID 已在 docs/spec/ 注册。下表同时标注了「已内置标签」与「合入时需补齐头部标签」的精确 ID。


Track
	文件名
	目标 Crate
	@spec 标签 ID
	标签状态
	核心导出入口函数 / 类型
	下游消费者 / CLI 子命令
	Track 01
	unified_lexer.rs
	gift-v1-frontend
	FE-LEX-001
	合入补齐
	lex(&str) -> LexOutput, GLOBAL_KEYWORDS
	giftc check, build, export-*, bindgen
	Track 01
	unified_cst.rs
	gift-v1-frontend
	FE-CST-001
	合入补齐
	parse(&[Token]) -> CstProgram, GRAMMAR_PRODUCTION_COUNT
	giftc check, build, export-*, bindgen
	Track 01
	unified_direct_lower.rs
	gift-v1-frontend
	FE-LOWER-001
	合入补齐
	lower_program(&CstProgram) -> HirModule, emit_rust0(&HirModule)
	giftc check, giftc build
	Track 02
	llm_compact_diag.rs
	gift-v1-frontend
	DIAG-COMPACT-001
	合入补齐
	render_diagnostics, DiagOutputFormat, MarcoMusFinder
	giftc check --llm-compact | --json
	Track 02
	final_paradigm_checker.rs
	gift-v1-frontend
	PAR-CHECK-001
	合入补齐
	FinalParadigmChecker::check_functions, check_match_exhaustiveness
	giftc check, giftc build
	Track 03
	rust0_ast_verifier.rs
	gift-verifier
	WALL2-AST-001
	合入补齐
	syn Rust-0 AST 零 unsafe 与安全白名单审计
	gift-verifier (由 giftc build 强制拉起)
	Track 03
	gfc1_cert.rs
	gift-verifier
	WALL2-GFC1-001
	合入补齐
	GFC1 v2 证书解析与 SHA-256/BLAKE3 绑定校验
	gift-verifier (由 giftc build 强制拉起)
	Track 04
	perceus_reuse_lower.rs
	gift-v1-frontend
	MEM-PERCEUS-001
	合入补齐
	Perceus 就地复用分析与降级
	Rust-0 代码生成后端
	Track 04
	det_collections.rs
	gift-runtime-ledger
	RT-DETCOL-001
	合入补齐
	确定性有序集合（零 HashMap）
	gift-runtime-ledger / gift-v1-frontend
	Track 04
	slice_ref.rs
	gift-runtime-ledger
	RT-SLICE-001
	合入补齐
	零拷贝有界切片引用
	gift-runtime-ledger / gift-v1-frontend
	Track 05
	cps_async_bridge.rs
	gift-runtime-ledger
	RT-CPS-001
	合入补齐
	持久化 CPS 异步状态机桥接
	gift-runtime-ledger
	Track 05
	recovery_algebra.rs
	gift-runtime-ledger
	RT-RECOVERY-001
	合入补齐
	确定性故障恢复代数
	gift-runtime-ledger
	Track 05
	zone_c_firewall.rs
	gift-v1-frontend
	SEC-ZONEC-001
	合入补齐
	Zone C FFI / Panic 隔离边界检查
	gift-v1-frontend
	Track 06
	lean_exporter.rs
	gift-v1-frontend
	EXPORT-LEAN-001
	合入补齐
	LeanExporter::export_module, ProofStrategy::StrictZeroSorry
	giftc export-lean
	Track 06
	quint_exporter.rs
	gift-v1-frontend
	EXPORT-QUINT-001
	合入补齐
	QuintExporter::export_module, QuintExportConfig
	giftc export-quint
	Track 06/Fix
	Gift14_*.lean, Gift57_*.lean
	proofs/lean4/
	LEAN-PROOF-057
	Lean 门禁
	57 模块 0 sorry/admit/axiom
	giftc docs-sync, verify_lean_zero_sorry.sh
	Track 07
	polyglot_sdk_bindgen.rs
	gift-v1-frontend
	BINDGEN-M6-001
	合入补齐
	SchemaWireManifest::{emit_openapi_3_1_yaml, emit_typescript, emit_wit}
	giftc bindgen
	Track 07
	validator.rs / stale_view
	gift-client-wasm
	WASM-CLIENT-001
	独立 Wasm
	no_std <16 KiB 共享校验器与 StaleView<E>
	前端 Wasm 边界
	Track 08
	author_compat.rs
	gift-v1-frontend
	SPLIT-COMPAT-001
	合入补齐
	退役 gift-author-kernel 的最小契约类型
	gift-v1-frontend
	Track 08
	author_kernel_gates.rs
	gift-conformance
	SPLIT-GATES-001
	合入补齐
	原 author-kernel 门禁断言
	gift-conformance
	Track 09
	atomic_publish.rs 等 4 模块
	gift-ops
	OPS-RT-001
	合入补齐
	原子发布、Git Worktree 结算、控制面探针、GDPR PITR
	Day-2 运维平面
	Track 10
	ssot_sync.rs
	gift-diagrams
	SSOT-SYNC-001
	已内置
	run_ssot_sync(&SsotSyncConfig) -> SsotSyncReport
	giftc docs-sync, giftc doctor
	Track 10
	migrate_v24.rs
	gift-diagrams
	MIGRATE-V24-001
	已内置
	migrate_path(&Path, MigrateOptions), tokenize_lossless
	giftc migrate, fmt_and_doctor
	Track 10
	fmt_and_doctor.rs
	gift-diagrams
	FMT-DOCTOR-001
	已内置
	run_fmt_file, run_doctor, analyze_workspace_crate_dag
	giftc fmt, giftc doctor
	Track 11
	bitemporal_chisholm.rs 等 3 模块
	gift-runtime-ledger
	RT-BITEMP-001
	合入补齐
	双时态 Chisholm、Schema Lens、CALM Epoch
	gift-runtime-ledger
	Track 12
	wire_codecs.rs
	gift-kernel-checker
	WIRE-CODEC-001
	合入补齐
	GFC1/GFI1/GFTSPAN1/GSP2 确定性编解码
	gift-kernel-checker, gate65..72
	Int 04
	main_v27_wired.rs
	gift-cli
	CLI-MAIN-001
	已内置
	giftc 全部 9 子命令统一接线与 Wall 2 Fail-Closed 门禁
	最终用户与 CI 入口
	

________________


四、低内存串行编译与全链路验收命令清单
沙盒防 OOM 铁律：所有编译与测试必须锁定单核构建、单线程执行、关闭 debuginfo 与增量编译，并强制使用 GNU bfd 链接器。
4.1 全局环境变量与 .cargo/config.toml 锁
export CARGO_BUILD_JOBS=1
export RUST_TEST_THREADS=1
export CARGO_INCREMENTAL=0
export RUSTFLAGS="-C debuginfo=0 -C link-arg=-fuse-ld=bfd"
4.2 资源预检与无环 DAG 物理拆分验收
# 1. 磁盘与内存巡检（要求可用磁盘 >= 2 GiB）
df -h . && (command -v free >/dev/null && free -h || true)


# 2. 干跑审计 3-Crate 拆分与 6 文件/author-kernel 清理
python3 scripts/refactor_split_and_purge_legacy.py --repo . --dry-run --strict-dag


# 3. 执行拆分与应用
python3 scripts/refactor_split_and_purge_legacy.py --repo . --apply --verify
4.3 按 12-Crate 拓扑顺序串行编译与单测
# Tier 0（基础内核与独立 TCB / Ops）
for pkg in gift-numerics gift-codec gift-security gift-verifier gift-ops; do
  cargo test --offline -p "$pkg" -- --test-threads=1
done


# Tier 1（内核校验器 + Wire 编解码 + VM + 运行时账本）
for pkg in gift-kernel-checker gift-vm gift-runtime-ledger; do
  cargo test --offline -p "$pkg" -- --test-threads=1
done


# Tier 2（纯编译器前端核心）
cargo test --offline -p gift-v1-frontend -- --test-threads=1


# Tier 3a（图表与 SSOT / Migrate / Doctor）
cargo test --offline -p gift-diagrams -- --test-threads=1


# Tier 3b（一致性门禁与 Fuzzer）
cargo test --offline -p gift-conformance -- --test-threads=1


# Tier 4（构建独立 gift-verifier 与 giftc 生产二进制并跑 CLI 单测）
cargo build --offline -p gift-verifier --bin gift-verifier
cargo build --offline -p gift-cli --bin giftc
cargo test --offline -p gift-cli --bin giftc -- --test-threads=1
4.4 独立 gift-client-wasm <16 KiB 体积门禁（Track 07）
cargo build --offline --manifest-path crates/gift-client-wasm/Cargo.toml \
  --target wasm32-unknown-unknown --release
WASM_BYTES=$(wc -c < crates/gift-client-wasm/target/wasm32-unknown-unknown/release/gift_client_wasm.wasm)
echo "gift_client_wasm.wasm size: ${WASM_BYTES} bytes (limit: 16384)"
test "${WASM_BYTES}" -lt 16384
4.5 giftc 全部 9 大子命令端到端冒烟验收
export PATH="$(pwd)/target/debug:${PATH}"
export GIFT_VERIFIER_BIN="$(pwd)/target/debug/gift-verifier"


# 1. check (--llm-compact 与 --json)
giftc check --llm-compact examples/vault.gift
giftc check --json examples/vault.gift


# 2. build (--strict 强制触发 Wall 2 gift-verifier 门禁)
giftc build --strict -o target/smoke_build examples/vault.gift


# 3. migrate (--dry-run 预览 unified diff)
giftc migrate --dry-run examples/vault.gift


# 4. fmt (--check CI 门禁) 与 doctor (--offline DAG + SSOT + unsafe 体检)
giftc fmt --check examples/vault.gift
giftc doctor --offline .


# 5. docs-sync (先写入锁与投影，再执行 4 大硬门禁只读核验)
giftc docs-sync --write .
giftc docs-sync --verify-ssot .


# 6. export-lean / export-quint / bindgen
giftc export-lean -o target/smoke_build/Vault.lean examples/vault.gift
giftc export-quint --max-domain 10 -o target/smoke_build/Vault.qnt examples/vault.gift
giftc bindgen --target all -o target/smoke_build/sdk examples/vault.gift
4.6 Lean 4 零 sorry 与 Gate 65–72 最终封板验收
# Lean 4 57 模块零 sorry/admit/axiom 审计
bash scripts/verify_lean_zero_sorry.sh


# 一键防崩打包 + wire_codecs + gate65..gate72 全链路验收
bash scripts/verify_and_package_v27.sh
