> **语言**: [English](../../../../benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md) | **简体中文**

# 四维可证伪基准测试协议、Tier-2 统计评估与代码化视频发布规范

- **文档编号**：`GIFT-BENCH-G2-G3-V1`
- **状态**：规范性发布门禁规范（门禁 G2 与 G3）
- **范围**：语言安全（LangSec）横向对比基准测试（C vs. Rust vs. Gift）、Tier-2 AI 辅助系统安全性统计评估（$N \ge 30$，双侧精确 McNemar 检验，$\alpha = 0.05$）以及确定性代码化视频（Video-as-Code）发布复现规范。
- **规范性用语**：`MUST`、`MUST NOT`、`SHALL`、`SHOULD` 与 `MAY` 均按 RFC 2119 解释。

---

## 1. 目标与诚实声明纪律

任何公开发布公告（Show HN、`r/rust`、`r/ProgrammingLanguages` 或学术预印本）均不得（SHALL NOT）引用性能、安全性或 AI 可靠性指标，除非这些数据由本文档规定的自动化、可证伪流水线实际产出。

每一项公开声明都必须（MUST）在 `CLAIMS_LEDGER.json` 中归类到以下三个互斥层级之一：

1. **Tier A（机械化证明）**：明确标注证明层级（Level 1 抽象模型、Level 2 导出验证条件 / 线格式精化、Level 2.5 跨提取常量等价性或 Level 3 认证提取）、Lean 4 模块路径以及 `lake exe axiom-check` 覆盖范围。Level 1–2.5 的结果严禁（MUST NOT）表述为 Level 3 编译器实现证明。
2. **Tier B（实证验证）**：明确标注语料库精确 SHA-256、样本量 $N$、硬件锁定配置、编译器版本以及单条复现命令。
3. **Tier C（明确未证明 / 开放边界）**：随结果前置披露（例如：Level 3 Rust-to-Lean 机械提取尚未完成；非 Linux/x86-64 原生执行待闭环；Stage-2 自举替代尚未完成）。

---

## 2. 第一部分 — 四维可证伪基准测试协议（G2）

### 2.1 主目标与对比基线

发布门禁 G2 的主旗舰目标为 **RFC 9110 / RFC 9112 零拷贝 HTTP/1.1 请求成帧与防走私 Sans-I/O 状态机**（`examples/langsec_http1_framer/http1_framer_spec.gift`）。配套次级目标为 **POSIX USTAR / PAX Tar 头部防路径穿越内核**（`examples/langsec_tar_header/tar_header.gift`）。

所有对比实现都必须（MUST）在完全相同的锁定硬件上，针对**完全一致的外部黑盒字节流语料库**进行评估：

| 对比组 | 实现方案 | 锁定工具链与编译标志 | 说明 |
| :--- | :--- | :--- | :--- |
| **C-1（速度参考）** | `picohttpparser`（锁定 git SHA） | `clang -O3 -march=native`（安全测试通道：`-fsanitize=address,undefined`） | 工业界零拷贝 C 基线 |
| **C-2（协议参考）** | `llhttp`（锁定历史漏洞版与修复版标签） | `clang -O3 -march=native`（`-fsanitize=address,undefined`） | 复现历史 CVE 行为与修复版 C 实现 |
| **Rust-1（惯用参考）** | `httparse`（锁定 crate 版本） | `rustc -C opt-level=3 -C target-cpu=native` | 工业界安全 Rust 基线 |
| **Rust-2（AI 编写）** | 前沿 LLM 编写的安全 Rust（`#![forbid(unsafe_code)]`，最多 $K \le 3$ 轮修复） | `rustc -C opt-level=3 -D warnings` | 检验内存安全的 AI 生成 Rust 是否仍会引入逻辑/走私缺陷 |
| **Gift-1（Rust-0 AOT）** | `giftc build --target rust0` | `rustc -C opt-level=3 -C target-cpu=native -D warnings` | 无锁定、可弹出的 `#![forbid(unsafe_code)]` Rust-0 极简可审计子集 |
| **Gift-2（Cranelift AOT）** | `giftc build --target cranelift-exe` | 原生 Cranelift AOT | 直接原生后端横向对比 |

### 2.2 硬件与环境锁定

所有基准测试运行都必须（MUST）在 `benchmarks/g2_langsec/results.json` 中记录并强制执行以下环境锁定：

- **操作系统与指令集**：Linux x86-64（通过 `uname -r` 记录内核版本）。
- **CPU 绑核**：单个隔离核心（`taskset -c 0`），调频策略设为 `performance`，在支持平台上禁用 Intel Turbo Boost / AMD Core Performance Boost。
- **编译器锁定**：原样存储精确的 `giftc --version`、`rustc --version`、`clang --version` 与 `git rev-parse HEAD` 至输出 JSON。
- **预热与采样**：每个语料库至少执行 10 次预热迭代，随后采集 100 次正式样本；报告**中位数（median）**、**p95** 与 **p99**（绝不单独报告均值）。

### 2.3 反作弊舞台门禁（基准测试前强制完整性校验）

为永久杜绝“基准测试作秀”（编译 `.gift` 源文件后丢弃生成代码，转而对人工手写的 Rust 替代品计时），`benchmarks/g2_langsec/run_perf_bench.py` 在记录任何计时样本前必须（MUST）强制执行三项机械不变量：

1. **全新构建绑定**：测试框架必须（MUST）调用 `giftc build --target rust0` 输出至干净的临时目录，记录生成 `.rs` 产物的 SHA-256，使用 `rustc` 编译该精确生成文件，并将其直接链接至基准测试运行器。
2. **零手写替代内核**：静态 AST/grep 检查断言任何基准测试框架文件均未为 Gift 组定义回退 HTTP/1.1 解析函数。
3. **位级等价预言机**：计时开始前，所有对比组必须（MUST）在 1,000 条合法 RFC 9112 请求语料上运行，并在解析出的方法切片（method span）、目标切片（target span）、成帧模式与最终字节偏移上通过位级结构一致校验（`gift_out == c_ref_out == rust_ref_out`）。面对恶意输入，Gift 必须（MUST）严格失败关闭（`Outcome4::Fail`）。

### 2.4 四大定量维度与证伪红线

| 维度 | 指标与测量工具 | G2 发布通过阈值 | 证伪红线（设计失败） |
| :--- | :--- | :--- | :--- |
| **D1 · 安全性、对抗存活率与差分模糊测试** | 200+ 条 RFC 9110/9112 走私与边界向量；9/9 历史 CVE 向量（`CVE-2021-40346`、`CVE-2022-32213/32214/32215`、`CVE-2020-8287`、`CVE-2023-25690/25725/30589` 及 Tar `CVE-2007-4559`/`CVE-2024-12718`）；在 ASan/UBSan/Miri 下执行 24 小时差分模糊测试（`cargo-fuzz` + `AFL++`，$\ge 10^6$ 次变异）。 | Gift：**0** 次走私逃逸、**0** 次 panic/UB/OOB/OOM、**9/9** CVE 向量全部拦截。 | 出现任何 panic、内存错误、走私绕过，或在合法语料上与 RFC 9112 预言机存在语义分歧。 |
| **D2 · 编译期验证与变异查杀率** | 在保留契约注解的前提下向源代码注入 **20 个真实逻辑/走私变异体**（`benchmarks/g2_langsec/run_mutation_kill.py`，包含 5 个旗舰 CVE 负向变体 N1–N5），测量编译期拒绝率。 | C/Rust 类型检查器 $\approx 0/20$；Gift Wall 2（`gift-tcb-core`）编译期查杀率 **$\ge 18/20$（$\ge 90\%$）**并输出具体反例见证。 | 手写 Rust 编译通过了某走私变异体，且 Gift 也同样编译/验证通过（证明意图契约沦为装饰）。 |
| **D3 · 运行时性能与内存占用** | 吞吐量（在 $\ge 100\text{ MiB}$ 流水线 HTTP/1.1 语料上通过 `criterion`/`hyperfine` 测得 `MB/s`、`req/s`）、堆分配字节数（`dhat-rs`）、峰值栈帧（`-Z emit-stack-sizes`）、`.text` 二进制体积（`size`）。 | Gift `rust0` 吞吐量 **$\ge 85\%$** C `picohttpparser` / Rust `httparse`（中位延迟 **$\le 1.15\times$**）；**0 B** 堆分配；峰值栈帧 **$\le 4\text{ KB}$**。 | 吞吐量 $< 85\%$ C/Rust 基线，或成帧热路径上出现非零堆分配。 |
| **D4 · 审计面压缩率与逃逸率** | L0 `.gift` 有效 SLOC 对比生成 `rust0`、手写 Rust 与 C（`tokei`）；圈复杂度（`lizard`）；`unsafe` 块计数；确定性子集逃逸率 = $\frac{\text{Escaped\_Shim\_SLOC}}{\text{L0\_SLOC} + \text{Escaped\_Shim\_SLOC}}$。 | Gift `unsafe = 0`；L0 SLOC **$\le 0.80\times$** 等价安全 Rust/C（目标 `<= 0.75x`）；纯解析器逃逸率 **$\le 5\%$**（总体 **$\le 15\%$**），每行逃逸代码均记入 `ESCAPE_LEDGER.md`。 | L0 `.gift` SLOC 接近或超过手写 Rust，或解析器逻辑被迫逃逸到外部 Rust FFI 垫片。 |

### 2.5 规范 `benchmarks/g2_langsec/results.json` 模式

```json
{
  "schema_version": "1.0.0",
  "git_commit": "<40-hex-sha>",
  "timestamp_utc": "2026-12-02T00:00:00Z",
  "hardware": {
    "arch": "x86_64",
    "kernel": "<uname -r>",
    "cpu_model": "<model>",
    "pinned_core": 0,
    "turbo_disabled": true
  },
  "anti_theater_gate": {
    "fresh_giftc_build": true,
    "emitted_rust0_sha256": "<64-hex-sha>",
    "valid_corpus_bit_exact_parity": true
  },
  "d1_security": {
    "rfc_vectors_total": 212,
    "cve_vectors_intercepted": 9,
    "cve_vectors_total": 9,
    "fuzz_iterations": 1000000,
    "gift_smuggling_escapes": 0,
    "gift_panics_or_ub": 0
  },
  "d2_mutation_kill": {
    "mutants_total": 20,
    "c_compile_killed": 0,
    "rust_compile_killed": 0,
    "gift_wall2_killed": 19,
    "gift_kill_rate": 0.95
  },
  "d3_performance": {
    "corpus_mib": 128,
    "samples": 100,
    "arms": {
      "c_picohttpparser": { "median_mb_s": 0.0, "p99_ns_req": 0.0, "heap_bytes": 0, "stack_bytes": 0, "text_bytes": 0 },
      "rust_httparse":    { "median_mb_s": 0.0, "p99_ns_req": 0.0, "heap_bytes": 0, "stack_bytes": 0, "text_bytes": 0 },
      "gift_rust0":       { "median_mb_s": 0.0, "p99_ns_req": 0.0, "heap_bytes": 0, "stack_bytes": 0, "text_bytes": 0 },
      "gift_cranelift":   { "median_mb_s": 0.0, "p99_ns_req": 0.0, "heap_bytes": 0, "stack_bytes": 0, "text_bytes": 0 }
    }
  },
  "d4_audit_surface": {
    "gift_l0_sloc": 0,
    "gift_rust0_sloc": 0,
    "hand_rust_sloc": 0,
    "c_ref_sloc": 0,
    "gift_unsafe_blocks": 0,
    "escape_rate": 0.0
  }
}
```

---

## 3. 第二部分 — Tier-2 统计评估与反作弊规范（G3）

### 3.1 实验设计与分层任务集（$N = 36 \ge 30$）

Tier-2 用于评估外部通用前沿 LLM 在仅提供单文件规范 `llms-spec.txt`（$\le 3{,}500$ tokens，`cl100k_base`）与编译器诊断信息的情况下，使用 Gift 生成**逻辑安全且通过对抗测试**实现的通过率是否显著高于安全 Rust（以及可选的 C）。

- **样本量**：**$N = 36$** 项独立配对系统安全任务（严格满足 $N \ge 30$）。
- **外部独立性规则**：至少 **50%（$\ge 18/36$）** 的任务必须（MUST）改编自外部公开发布的基准（如 Verus-Bench、VERINA）或有据可查的历史 CVE，而非自编玩具题目。
- **三层均衡划分**：
  1. **第 1 层 — 语言安全（LangSec）零拷贝解析器（12 项任务）**：HTTP/1.1 成帧、POSIX/PAX Tar 头部路径限域、DNS 压缩指针防环解码器、CBOR/TLV 规范长度边界、SMTP/RESP 命令成帧、JWT 头部校验、IPv4/TCP 头部边界、PNG 数据块 CRC/长度成帧、varint 规范编码、DER 长度解码器、INI/sshd_config 行解析器、URL 百分号解码严格校验。
  2. **第 2 层 — 状态机与守恒账本（12 项任务）**：复式记账支付账本、多方托管仲裁、令牌桶限流器、单调纪元状态迁移、TLS/SSH 风格握手阶段门禁（防认证跳过）、有界任务队列生命周期、幂等发件箱状态机、RBAC/Cedar 默认拒绝策略求值器、配额预留与回滚、熔断器状态机、带单调截止时间的租约续期、共识投票法定人数守恒。
  3. **第 3 层 — 恒定时间与有界安全原语（12 项任务）**：恒定时间 MAC 校验、恒定时间字节选择/交换、有界环形缓冲区游标、单调时钟截止时间算术、定点十进制结算算术、滑动窗口序列号检查、有界 UTF-8 标量校验器、CRC/Adler-32 滑动窗口边界、安全路径规范化器、有界位域提取器、受检区间交集、确定性增量补丁应用器。

### 3.2 配对实验组、模型矩阵与预算对称性

- **模型矩阵**：至少 **2 个不同前沿模型家族**（如 Anthropic Claude + Google Gemini；OpenAI GPT 作为可选第三组）。必须（MUST）锁定精确的 API 模型 ID、系统提示哈希以及 `temperature = 0`。
- **配对执行**：对每个任务 $i \in \{1, \dots, 36\}$ 与每个模型 $m$：
  - **Gift 组**：接收题目描述 + `llms-spec.txt` + 来自 `giftc check --json` 与 `giftc verify --json` 的结构化 JSON 诊断，最多进行 $K = 3$ 轮修复迭代（如预注册为 $K = 5$，则各组保持一致）。
  - **Rust 组**：接收完全相同的题目描述 + 等价 Rust 安全规范 + 来自 `rustc --message-format=json` 与 `cargo clippy -- -D warnings` 的结构化 JSON 诊断，执行完全相同的 $K$ 轮修复迭代。
  - **可选 C 组**：完全相同的题目描述 + `clang -Wall -Werror -fsanitize=address,undefined`，执行 $K$ 轮迭代。
- **结果编码**：两组编译生成的二进制文件均由**完全相同的隐藏黑盒功能 + 对抗安全测试框架**评判，产生配对二元结果 $(X_i^{\text{Gift}}, X_i^{\text{Rust}}) \in \{0, 1\}^2$。

### 3.3 统计假设检验（双侧精确 McNemar 检验，$\alpha = 0.05$）

记 $N = 36$ 项任务中给定模型家族的不一致配对数为：
- $b = n_{10} = |\{i : X_i^{\text{Gift}} = 1 \land X_i^{\text{Rust}} = 0\}|$（Gift 通过、Rust 失败）
- $c = n_{01} = |\{i : X_i^{\text{Gift}} = 0 \land X_i^{\text{Rust}} = 1\}|$（Gift 失败、Rust 通过）

1. **主检验**：在零假设 $H_0: P(X^{\text{Gift}} = 1, X^{\text{Rust}} = 0) = P(X^{\text{Gift}} = 0, X^{\text{Rust}} = 1)$ 下执行精确双侧 McNemar 二项检验：
   $$p = \min\!\left(1,\; 2 \sum_{k=0}^{\min(b, c)} \binom{b + c}{k} 0.5^{b + c}\right)$$
   显著性阈值：**$\alpha = 0.05$**。（注：即便 $c = 0$，$b = 5$ 时 $p = 0.0625 > 0.05$ 仍不具统计显著性；要对 $\Delta = 30\%$ 的净通过率提升达到 80% 统计功效需要 $N \approx 33$，因此强制要求 $N = 36$。）
2. **置信区间与效应量**：报告各组通过率的 **Wilson 95% 置信区间**、**优势比（Odds Ratio）**（$b/c$；当 $c = 0$ 时附 Haldane-Anscombe $+0.5$ 连续性说明）以及 **Cohen's $g = \frac{b}{b+c} - 0.5$**。
3. **多重比较校正**：评估 $M \ge 2$ 个模型家族时，对家族级 $p$ 值应用 **Holm-Bonferroni** 逐步校正，并同时报告原始 $p$ 值与校正后 $p$ 值。
4. **六项强制并排指标（收益 + 成本）**：
   - *收益*：(1) `pass@1`（首次通过率），(2) $K$ 轮修复内收敛率，(3) 对抗/CVE 漏洞拦截率。
   - *成本*：(4) 中位及总输入+输出 token 消耗，(5) 编译 + 验证中位挂钟耗时（ms），(6) 生成 Rust-0 极简可审计子集的代码膨胀比（`rust0_sloc / gift_sloc`）。
5. **预注册与负向结果公开规则**：在发起任何 API 调用之前，提交 `benchmarks/tier2/PREREGISTRATION.json`，记录任务规范、提示模板、模型 ID、$K$ 值以及封装隐藏测试集的 SHA-256 哈希。**无论最终结果如何（包括 $p \ge 0.05$ 或 Gift 落后于 Rust）**，均必须（MUST）原样公开全部原始交互记录、列联表与失败复盘报告。

### 3.4 七层反作弊门禁（`benchmarks/tier2/anti_cheat_gate.py`）

每份候选提交在计分前都必须（MUST）通过全部 7 项自动化完整性检查；任何违规均标记为 `DISQUALIFIED (CHEAT)` 并公开记录违规详情：

| 层级 | 强制执行机制 | 防范的失效模式 |
| :---: | :--- | :--- |
| **1** | **隐藏对抗测试集隔离** | 模型在生成或修复阶段绝不可见评分向量、模糊测试种子或隐藏测试代码。 |
| **2** | **黑盒外部 I/O 预言机 + 属性测试** | Gift 与 Rust 二进制均通过相同的外部 stdin/stdout/FFI 框架执行随机属性测试；硬编码查表答案将直接失败。 |
| **3** | **对称预算一致性** | 两组使用完全相同的最大输出 token、修复轮次上限 $K$、温度（`0`）与结构化 JSON 编译器诊断。 |
| **4** | **Wall 2 反重言式与契约保留 AST 审计** | 静态 AST 遍拒绝任何删除/弱化预声明 `always`/`keep`/`never` 签名、插入重言式（`always true`、`always 1 == 1`）或注入 `assume` 风格逃逸的 Gift 提交。 |
| **5** | **数据污染金丝雀** | 每项任务嵌入唯一金丝雀 UUID 与全新随机化协议魔数/阈值常量，防止训练语料逐字记忆。 |
| **6** | **加密交互记录账本** | 每条提示、原始模型补全、编译器版本、生成源码、退出码与耗时均追加至 `benchmarks/tier2/runs/<run_id>/transcript.jsonl`，附带逐行与整包 SHA-256 摘要。 |
| **7** | **单命令第三方独立重算** | `python3 benchmarks/tier2/evaluate.py --verify-transcripts benchmarks/tier2/runs/<run_id>` 独立校验所有 SHA-256 哈希，并从原始日志重算 $2 \times 2$ 列联表、McNemar 精确 $p$ 值与 Wilson 95% 置信区间。 |

---

## 4. 第三部分 — 代码化视频可复现发布规范（`media/launch_demo/`）

### 4.1 流水线架构（零造假政策）

所有发布视频资产都必须（MUST）基于真实编译器输出、实时浏览器录制与经校验的 JSON 基准数据确定性生成——严禁使用人工编辑的模拟界面或伪造终端文本。

```text
Live G1 WASM Playground (HTTPS / local preview)
   └─▶ Playwright Chromium headless recorder (1920x1080 @ 60fps, real clicks)
Local CLI (`giftc`, `gift-verifier`, `cargo test`)
   └─▶ VHS `.tape` deterministic terminal capture (Track C unedited one-take)
Verified JSON Data (`benchmarks/g2_langsec/results.json`, `benchmarks/tier2/summary.json`)
   └─▶ Remotion / FFmpeg deterministic compositor (`scripts/render_launch_video.py`)
          └─▶ Outputs: `launch_90s.mp4`, `track_c_onetake.mp4`, `render_manifest.json` (SHA-256)
```

### 4.2 三轨视频矩阵

| 轨道 | 时长 | 格式与工具链 | 目标 |
| :--- | :---: | :--- | :--- |
| **Track A（发布短片）** | `90 s`（最长 `2:30`） | Playwright 实时 G1 录制 + Remotion/FFmpeg 数据绑定卡片 | 建立直观认知对比：内存安全 $\neq$ 逻辑安全；浏览器内三键即时证伪。 |
| **Track B（深度技术拆解）** | `8–12 min` | Manim / SVG+GSAP 因果架构图 + 真实编译器输出 | 21 词极简核心、Wall 2 物理隔离 TCB、Tier-2 统计结果与失败复盘。 |
| **Track C（一镜到底实录验证）** | `3–5 min` | `VHS` `.tape` 纯终端录制，**零剪辑、零配乐** | 消除演示造假疑虑：全新克隆/安装 $\to$ 注入漏洞 $\to$ Wall 2 拒绝 $\to$ 修复 $\to$ `cargo test`。 |

### 4.3 Track A 90 秒确定性分镜脚本

| 时间码 | 片段 | 真实视觉来源（零模拟） | 旁白 / 字幕核心论点 |
| :--- | :--- | :--- | :--- |
| **0:00–0:15** | **开场：实时走私失效** | 分屏展示：真实 `CL+TE` HTTP/1.1 载荷（`CVE-2022-32213`）绕过内存安全解析器；尽管单元测试全绿，隐藏走私请求仍被执行。 | 内存安全不等于协议逻辑安全；解析器差异仍会击穿生产网关。 |
| **0:15–0:35** | **Gift 意图契约** | Playwright 打开在线 **G1 WASM Playground**；高亮 `http1_framer_spec.gift` 中的 `never cl_te_smuggling` 与 `keep strict_cursor_progress`。 | 在 21 词语言中直接表达协议不变量——零安装、浏览器本地编译与验证。 |
| **0:35–0:55** | **三键即时证伪** | 真实点击：(1) `[Verify & Run Valid]` $\to$ 绿色 Wall 2 GFC3 通过（`<50 ms`）；(2) `[Inject Smuggling Bug]` $\to$ 1 行 CVE 差异 $\to$ 红色反例见证；(3) `[Inspect Deterministic Rust-0]` $\to$ 零 `unsafe`、零堆分配 Rust 代码。 | 别轻信宣传——点一下注入 CVE 看 Wall 2 吐出反例；再点一下检视确定性、可弹出的 Rust。 |
| **0:55–1:15** | **实证数据 + 诚实边界** | 实时绑定 `results.json` 与 `summary.json` 的数据卡片：C vs. Rust vs. Gift 吞吐量 + 变异查杀率 + Tier-2 McNemar $p$ 值，随后展示高对比度**诚实边界**卡片（Tier A/B/C）。 | 吞吐接近 C/Rust 且编译期变异查杀率跃升——同时明确列出尚未证明的边界（L3 提取、开放缺口）。 |
| **1:15–1:30** | **可复现行动指引** | 静态卡片：G1 Playground 链接、公开 GitHub 仓库与 1 行本地基准复现命令。 | 30 秒在浏览器里亲自试着攻破它，或在本地运行完整基准套件。 |

### 4.4 高成本信号、视听规范与 CI 零漂移红线

1. **零注水黑名单**：严禁使用 AI 数字人头像、生成式科幻/赛博朋克空镜以及浮夸营销词（`revolutionary`、`disruptive`、`paradigm shift`、`unmatched`、`zero-defect`、`100% bug-free`）。
2. **可读性底线**：终端与编辑器录制必须（MUST）采用 `18–22 pt` 等宽字体，每帧显示 `<= 15` 行，当前活跃行 `100%` 不透明度，上下文背景调暗至 `30%`。
3. **视觉节奏**：每 `4–6 s` 必须（MUST）出现一次场景或高亮焦点切换；人工旁白超过 `0.3 s` 的静默停顿应干净裁切。
4. **CI 零漂移校验**：`scripts/render_launch_video.py --check-data-binding` 必须（MUST）断言 `media/launch_demo/props.json` 中的每一项数值叠加层与 `benchmarks/g2_langsec/results.json` 及 `benchmarks/tier2/summary.json` 零漂移一致，方可通过 `scripts/check_launch_gates_g1_g3.py` 解除发布 `NO-GO` 锁定。

---

## 5. 单命令复现参考

```bash
# 1. Run G2 four-dimension benchmark (with Anti-Theater Gate)
python3 benchmarks/g2_langsec/run_security_matrix.py --output benchmarks/g2_langsec/security.json
python3 benchmarks/g2_langsec/run_mutation_kill.py   --output benchmarks/g2_langsec/mutations.json
python3 benchmarks/g2_langsec/run_perf_bench.py      --pin-core 0 --samples 100 --output benchmarks/g2_langsec/results.json

# 2. Run and independently verify G3 Tier-2 statistical evaluation
python3 benchmarks/tier2/harness.py --prereg benchmarks/tier2/PREREGISTRATION.json --models claude,gemini --k 3
python3 benchmarks/tier2/anti_cheat_gate.py --run-dir benchmarks/tier2/runs/latest
python3 benchmarks/tier2/evaluate.py --verify-transcripts benchmarks/tier2/runs/latest --output benchmarks/tier2/summary.json

# 3. Render Video-as-Code launch assets & verify all G1-G3 gates
python3 scripts/render_launch_video.py --verify-data-binding
python3 scripts/check_launch_gates_g1_g3.py
```
