> **语言**: [English](../../../../architecture/WASM_PLAYGROUND_G1_SPEC.md) | **简体中文**

# 零安装浏览器 WASM 演练场 —— 架构规范

- **文档编号**：`GIFT-ARCH-WASM-PLAYGROUND-V1`
- **状态**：规范性架构规格
- **目标部署**：静态 HTTPS 站点（GitHub Pages / Cloudflare Pages），零后端服务器、零遥测。
- **规范用语**：`MUST`、`MUST NOT`、`SHALL`、`SHOULD` 与 `MAY` 依 RFC 2119 解释。
- **关联规范**：[`SECURITY_AND_THREAT_MODEL.md`](../../../../reference/SECURITY_AND_THREAT_MODEL.md) · [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) · [`docs/domains/README.md`](../../../../domains/README.md)

## 1. 设计使命与零模拟原则

浏览器 WASM 演练场旨在消除首次技术访客在看到可证伪证明前不愿安装本地工具链的采用悬崖。演练场 MUST 直接在任意现代浏览器内交付 **<= 15 秒首次证明耗时（Time-to-First-Proof）** 的体验。

**不可妥协的反模拟铁律**：
演练场 MUST 运行编译至 `wasm32-unknown-unknown` 的**真实 Gift 编译器管线（Wall-1）与真实 Wall-2 独立可信计算基（TCB）核验器**。严禁使用客户端 JavaScript 正则预检、硬编码诊断回复或伪造核验徽章。用户对源码或契约的任意修改 MUST 贯通真实 WASM 编译器、真实 VC 生成/核验器以及真实 Wall-2 证书核验器（`T2` 独立核验）。

## 2. 系统与 Crate 拓扑

当经由 Cargo 特性关闭重型原生后端（Tier 0 / Tier 1 气隙配置）时，Gift 核心编译器与 Wall-2 核验器具备零外部 OS 依赖。演练场直接复用该拓扑而不分叉任何编译逻辑：

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ Browser Main Thread (Static HTML + CSS + CodeMirror 6 + 3-Button UI)       │
│   - Zero backend API calls; strict CSP (`connect-src 'none'`)              │
│   - 2,000 ms hard watchdog (`worker.terminate()` + instant respawn)        │
│   - LZ-string URL hash serializer (`#v1=<base64url>`)                      │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ Typed postMessage RPC (request_id, cmd)
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ Dedicated Web Worker (`playground_worker.js`)                              │
│   - Holds compiled `WebAssembly.Module` (reused across respawns)           │
│   - Enforces deterministic `UpqVm` fuel cap (default: 100,000 steps)       │
│   - Thin `wasm-bindgen` JSON/UTF-8 boundary                                │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ wasm32-unknown-unknown
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ `crates/gift-playground-wasm` (opt-level="z", lto="fat", panic="abort")    │
│                                                                            │
│  [Wall 1 — Frontend, Verification, VM, Rust-0 (--no-default-features)]     │
│    gift-ir        (0 external deps)                                        │
│    gift-syntax    (0 external deps)                                        │
│    gift-typeck    (0 external deps)                                        │
│    gift-effect    (0 external deps)                                        │
│    gift-mem       (0 external deps)                                        │
│    gift-verify    (0 external deps; real VC lowering & counterexamples)    │
│    gift-runtime   (feature = "no-os-io"; L1/L4 deterministic `UpqVm`)      │
│    gift-codegen   (feature = "rust0-only"; strips cranelift, object,       │
│                    target-lexicon, wasm-encoder, wasmparser, ELF/PE/MachO) │
│                                                                            │
│  [Wall 2 — Air-Gapped Verifier (#![no_std], #![forbid(unsafe_code)])]      │
│    gift-tcb-core  (0 external deps; independent GFC3-v1 & SHA-256 check)   │
│    gift-verdict-mux                                                        │
└────────────────────────────────────────────────────────────────────────────┘
```

### 2.1 必需的工作区特性卫生

1. **`crates/gift-codegen/Cargo.toml`**：提供显式 `rust0-only` 特性（或依托 `--no-default-features`）以排除 `cranelift-codegen`、`cranelift-frontend`、`cranelift-module`、`cranelift-object`、`target-lexicon`、`object`、`wasm-encoder` 与 `wasmparser`。
2. **`crates/gift-runtime/Cargo.toml`**：提供 `no-os-io` 特性门控 L2 `OsKernelHost` 文件系统/套接字绑定，使 L1/L4 `UpqVm` 依托确定性虚拟 I/O 缓冲区在 `wasm32-unknown-unknown` 上洁净编译。
3. **`crates/gift-playground-wasm/Cargo.toml`**：
   - `crate-type = ["cdylib"]`
   - 构建配置 `[profile.wasm-release]`：`opt-level = "z"`、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"`、`strip = "symbols"`。
   - 构建后优化：`wasm-opt -Oz --strip-debug --enable-bulk-memory`，随后执行 `brotli -q 11`。
4. **诚实前置锁**：在 `GAP-V3-01`（带反例见证的真实 `always`/`keep`/`never` VC 降级）以及 `U8`/`BytesView` 前端降级于 `gift-verify` 与 `gift-syntax` 中生效、从而使默认 HTTP/1.1 成帧目标无桩端到端运行之前，演练场 SHALL NOT 标记为发布就绪。

## 3. 体积与延迟硬预算（CI 强制执行）

每个触及 `crates/gift-playground-wasm/` 或 `web/playground/` 的 PR MUST 通过如下自动化体积与 Playwright 延迟检查；超过任意 **CI 阻断上限** 即构建失败。

| 预算项 | 目标值 | CI 阻断上限 | 度量方式 |
| :--- | ---: | ---: | :--- |
| 未压缩 `gift_playground_bg.wasm` | `<= 1.2 MB` | `<= 2.0 MB` | `wasm-opt -Oz --strip-debug` 后执行 `stat -c%s` |
| Brotli 压缩 `.wasm.br`（网络传输） | **`<= 380 KB`** | **`<= 500 KB`** | `brotli -q 11` |
| 前端静态包（HTML + CSS + CodeMirror 6 + Gift 语法） | `<= 150 KB`（Br） | `<= 200 KB`（Br） | 严禁使用 Monaco Editor（`3+ MB`） |
| 冷启动总网络传输量 | **`<= 530 KB`**（Br） | **`<= 700 KB`**（Br） | Lighthouse / Playwright 网络追踪 |
| 冷 WASM 实例化耗时 | `<= 250 ms` | `<= 500 ms` | Playwright Chromium 无头浏览器 |
| 检查 + Wall-2 核验 + Rust-0 发射（p95，约 300 LOC HTTP/1.1 目标） | **`<= 50 ms`** | **`<= 150 ms`** | 独立 Worker 预热后连续运行 100 次 |

## 4. Web Worker 沙箱与资源隔离协议

### 4.1 安全与内容安全策略（CSP）

静态托管服务 MUST 为演练场下发严格隔离响应头：

```http
Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

- `connect-src 'none'` 在浏览器安全层保证**零用户代码或遥测数据可离开浏览器**。
- WASM 线性内存上限 MUST 约束于 `64 MiB`（`-C link-arg=--max-memory=67108864`）。

### 4.2 双重终止防线（防死循环看门狗）

用户可编辑代码可能包含不终止循环或病态表达式。执行过程由两层独立机制守护：

1. **确定性 VM 燃料上限（内层守卫）**：`UpqVm` 每执行一条指令递减步数计数器，默认在 `100,000` 步（用户最高可调至 `500,000`）时以 `Outcome4::Halt(FuelExhausted)` 洁净中止。
2. **主线程硬看门狗（外层守卫）**：向 Web Worker 派发的每次 RPC 均启动 `2,000 ms` 计时器。若超时未应答：
   - 主线程立即调用 `worker.terminate()`。
   - UI 在不卡死页面的前提下渲染结构化 `TIMEOUT (2000ms watchdog)` 诊断横幅。
   - 主线程拉起全新 Web Worker 并基于缓存的 `WebAssembly.Module` 重新实例化（`< 25 ms` 恢复）。

### 4.3 强类型 `postMessage` Worker RPC 模式

```typescript
// Main Thread -> Web Worker
type WorkerRequest =
  | { id: number; cmd: "init"; wasmUrl: string }
  | { id: number; cmd: "check"; source: string }
  | { id: number; cmd: "verify_run"; source: string; vectors: TestVector[]; fuelCap?: number }
  | { id: number; cmd: "emit_rust0"; source: string }
  | { id: number; cmd: "verify_gfc3_raw"; certBytesHex: string };

// Web Worker -> Main Thread
type WorkerResponse = {
  id: number;
  ok: boolean;
  elapsedMs: number;
  diagnostics: Diagnostic[];        // exact code, severity, span (line/col), message, witness?
  wall2Verdict?: {
    status: "VERIFIED" | "REJECTED";
    certSha256: string;
    contracts: { name: string; kind: "always" | "keep" | "never"; passed: boolean; witness?: string }[];
  };
  vectorResults?: { name: string; expected: string; actual: string; passed: boolean; fuelUsed: number }[];
  rust0Output?: {
    source: string;
    sha256: string;
    sourceMap: { giftLine: number; rustStartLine: number; rustEndLine: number }[];
  };
};
```

## 5. 三键即时证伪漏斗

演练场打开即预载 **HTTP/1.1 成帧参考目标**（`examples/langsec_http1_framer/http1_framer_spec.gift`），并附 `01_payment_ledger.gift`、`04_ct_mac.gift` 与 `tar_header.gift` 预设选择器。无弹窗、无登录墙、无冗长引导文案遮挡编辑器。

### 按钮 1 —— `[Verify & Run Valid]`

- **执行管线**：`gift-syntax` $\to$ `gift-typeck` $\to$ `gift-effect` $\to$ `gift-mem` $\to$ `gift-verify`（真实 VC 消解）$\to$ 发射 `GFC3-v1` 证书 $\to$ **浏览器内 Wall-2 `gift-tcb-core` 独立核验** $\to$ 在 12 个内置测试向量（合法 RFC 9112 请求 + 全部 9 个 CVE 走私载荷）上运行 `UpqVm`。
- **UI 输出**：
  - 绿色 `WALL 2 GFC3 VERIFIED` 徽章与确定性证书 SHA-256 前缀（悬停/点击复制完整 64 位十六进制摘要）。
  - 逐条契约状态列表（`always`、`keep`、`never`），展示每项已证义务。
  - 对抗向量表，确认合法请求通过且全部走私载荷返回 `Outcome4::Fail(SmuggleError::*)`。
  - 精确毫秒级挂钟耗时（目标 `< 50 ms`）。

### 按钮 2 —— `[Inject Smuggling Bug]`

- **执行管线**：将高亮的 1 行 CVE 变异差异直接注入实时 CodeMirror 6 缓冲区（默认 **Variant N1 / CVE-2022-32213** CL.TE 共存；下拉菜单可切换全部 5 个负向变体 N1–N5），并立即运行真实编译器与 Wall-2 核验器。
- **UI 输出**：
  - 红色 `VERIFICATION FAILED` 徽章 + Wall-2 `REJECTED` 裁决。
  - 精确结构化诊断码、违规源码跨度上的红色波浪线以及**具体反例见证**（例如 `st.has_cl = true, st.has_te = false -> next.has_cl = true, next.has_te = true violates never te_cl_smuggling`）。
  - 一键 `[Revert Diff]` 按钮，同时保持缓冲区 100% 自由可编辑，便于质疑者自行构造绕过尝试。

### 按钮 3 —— `[Inspect Deterministic Rust-0]`

- **执行管线**：在当前编辑器缓冲区上调用 `gift-codegen`（`rust0-only`），发射 `#![forbid(unsafe_code)]`、零堆分配、带检查算术的 Rust-0 源码。
- **UI 输出**：
  - 左右分栏视图，经由确定性 `GFTSPAN1` 行映射将左侧每条 Gift 意图契约关联至右侧对应 Rust-0 代码行。
  - 生成 Rust-0 的 SHA-256 指纹（证明重复运行与原生 `giftc` CLI 构建间的逐比特确定性）。
  - 实用控件：`[Copy Rust-0]`、`[Download .rs + .gfc3]` 与 `[Share Permalink]`（以 `#v1=<base64url(lz-string)>` 编码编辑器状态，零服务端存储）。

## 6. 离线确定性与跨目标一致性验证

### 6.1 原生 vs. WASM 逐比特一致性门禁

浏览器 WASM 构建产出与原生 `giftc` CLI **逐比特完全一致**的结果是一项关键信任要求。CI MUST 针对全部预设示例运行 `scripts/test_playground_e2e.py` 并验证：

1. **证书一致性**：在每个合法预设上满足 `SHA256(wasm.gfc3) == SHA256(native_giftc.gfc3)`。
2. **Rust-0 代码生成一致性**：在每个合法预设上满足 `SHA256(wasm.rust0_source) == SHA256(native_giftc.rust0_source)`。
3. **诊断码一致性**：在全部 5 个 CVE 负向变体（N1–N5）上，WASM 构建发射与原生 `giftc verify` 完全一致的诊断码与拒绝状态。
4. **Wall-2 篡改拒绝**：向合法 `GFC3-v1` 证书翻转任意单个比特后调用 `verify_gfc3_raw`，MUST 返回 `wall2Verdict.status === "REJECTED"`。

### 6.2 离线与端到端验收套件（`scripts/test_playground_e2e.py`）

自动化 Playwright Chromium 无头测试 MUST 断言全部 6 项发布条件：

1. **离线运行**：页面首次加载完成后，Playwright 将上下文切换至 `offline = true`；全部 3 个按钮、预设切换与自由编辑 MUST 以 0 次失败网络请求继续运行。
2. **按钮 1 通过**：点击 `[Verify & Run Valid]` 在 `<= 150 ms` 内返回 `WALL 2 GFC3 VERIFIED` 且 12/12 向量通过。
3. **按钮 2 真实拒绝**：点击 `[Inject Smuggling Bug]` 返回 `VERIFICATION FAILED`、Wall-2 `REJECTED` 及非空反例见证。
4. **自由编辑反模拟证明**：程序化修改 `01_payment_ledger.gift` 中一处无关算术表达式（`to_bal + amount` $\to$ `to_bal + amount + 1`），触发真实 `conservation_of_money` 拒绝（证明零硬编码按钮逻辑）。
5. **按钮 3 确定性**：连续两次点击 `[Inspect Deterministic Rust-0]` 产出完全一致的 SHA-256 摘要，与原生 `giftc build --target rust0` 匹配且含零 `unsafe` 词元。
6. **看门狗恢复**：提交故意构造的不终止表达式触发燃料耗尽或 `2,000 ms` 看门狗终止，随后下一次合法编译洁净恢复。
