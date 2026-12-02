> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md)

# Four-Dimension Falsifiable Benchmark Protocol, Tier-2 Statistical Evaluation, and Video-as-Code Specification

- **Document ID**: `GIFT-BENCH-G2-G3-V1`
- **Status**: Normative Release Gate Specification (Gates G2 & G3)
- **Scope**: Comparative LangSec benchmarking (C vs. Rust vs. Gift), Tier-2 statistical AI-assisted systems-safety evaluation ($N \ge 30$, two-sided exact McNemar test at $\alpha = 0.05$), and deterministic Video-as-Code launch reproducibility.
- **Normative Language**: `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, and `MAY` are interpreted per RFC 2119.

---

## 1. Purpose and Honest-Claim Discipline

No public release announcement (Show HN, `r/rust`, `r/ProgrammingLanguages`, or academic preprint) SHALL cite performance, safety, or AI-reliability numbers unless those numbers are produced by the automated, falsifiable pipelines specified in this document.

Every published claim MUST be classified in `CLAIMS_LEDGER.json` under one of three mutually exclusive tiers:

1. **Tier A (Mechanically Proven)**: Cites exact proof tier (Level 1 abstract model, Level 2 exported VC / wire refinement, Level 2.5 cross-extracted constant equivalence, or Level 3 certified extraction), Lean 4 module paths, and `lake exe axiom-check` coverage. Level 1–2.5 results MUST NOT be presented as Level 3 compiler-implementation proofs.
2. **Tier B (Empirically Verified)**: Cites exact corpus SHA-256, sample size $N$, hardware pinning, compiler versions, and a single reproduction command.
3. **Tier C (Explicitly Unproven / Open Boundary)**: Disclosed upfront alongside results (e.g., Level 3 mechanical Rust-to-Lean extraction not yet complete; non-Linux/x86-64 native execution pending; Stage-2 self-hosting replacement pending).

---

## 2. Part I — Four-Dimension Falsifiable Benchmark Protocol (G2)

### 2.1 Primary Target and Baselines

The primary flagship target for Release Gate G2 is the **RFC 9110 / RFC 9112 Zero-Copy HTTP/1.1 Request Framing and Anti-Smuggling Sans-I/O State Machine** (`examples/langsec_http1_framer/http1_framer_spec.gift`). The companion secondary target is the **POSIX USTAR / PAX Tar Header Anti-Traversal Kernel** (`examples/langsec_tar_header/tar_header.gift`).

All competing implementations MUST be evaluated against the **exact same external black-box byte-stream corpus** on identical pinned hardware:

| Arm | Implementation | Pinned Toolchain & Build Flags | Notes |
| :--- | :--- | :--- | :--- |
| **C-1 (Speed Ref)** | `picohttpparser` (pinned git SHA) | `clang -O3 -march=native` (safety pass: `-fsanitize=address,undefined`) | Industry zero-copy C baseline |
| **C-2 (Protocol Ref)** | `llhttp` (pinned vulnerable + patched tags) | `clang -O3 -march=native` (`-fsanitize=address,undefined`) | Reproduces historical CVE behavior vs. patched C |
| **Rust-1 (Idiomatic Ref)** | `httparse` (pinned crate version) | `rustc -C opt-level=3 -C target-cpu=native` | Industry Safe Rust baseline |
| **Rust-2 (AI-Authored)** | Frontier LLM Safe Rust (`#![forbid(unsafe_code)]`, $K \le 3$ repair rounds) | `rustc -C opt-level=3 -D warnings` | Tests whether memory-safe AI Rust still emits logic/smuggling bugs |
| **Gift-1 (Rust-0 AOT)** | `giftc build --target rust0` | `rustc -C opt-level=3 -C target-cpu=native -D warnings` | Zero-lock-in ejectable `#![forbid(unsafe_code)]` Rust-0 |
| **Gift-2 (Cranelift AOT)** | `giftc build --target cranelift-exe` | Native Cranelift AOT | Direct native backend comparison |

### 2.2 Hardware & Environment Pinning

All benchmark runs MUST record and enforce the following environment lock in `benchmarks/g2_langsec/results.json`:

- **OS & ISA**: Linux x86-64 (kernel version recorded via `uname -r`).
- **CPU Pinning**: Single isolated core (`taskset -c 0`), governor set to `performance`, Intel Turbo Boost / AMD Core Performance Boost disabled where supported.
- **Compiler Pinning**: Exact `giftc --version`, `rustc --version`, `clang --version`, and `git rev-parse HEAD` stored verbatim in the output JSON.
- **Warmup & Sampling**: Minimum 10 warmup iterations followed by 100 measured samples per corpus; report **median**, **p95**, and **p99** (never mean alone).

### 2.3 Anti-Theater Gate (Mandatory Pre-Benchmark Integrity Check)

To permanently prevent "benchmark theater" (compiling a `.gift` source file, discarding the emitted code, and timing a hand-written Rust substitute), `benchmarks/g2_langsec/run_perf_bench.py` MUST enforce three mechanical invariants before recording any timing sample:

1. **Fresh Build Binding**: The harness MUST invoke `giftc build --target rust0` into a clean temporary directory, record the SHA-256 of the emitted `.rs` artifact, compile that exact emitted file with `rustc`, and link it directly into the benchmark runner.
2. **Zero Hand-Written Substitute Kernel**: Static AST/grep check asserts that no benchmark harness file defines a fallback HTTP/1.1 parser function for the Gift arm.
3. **Bit-Exact Equivalence Oracle**: Before timing begins, all arms MUST execute on the 1,000-request valid RFC 9112 corpus and pass bit-exact structural parity (`gift_out == c_ref_out == rust_ref_out`) on parsed method span, target span, framing mode, and final byte offset. On hostile inputs, Gift MUST strictly fail-closed (`Outcome4::Fail`).

### 2.4 Four Quantitative Dimensions and Falsification Red Lines

| Dimension | Metrics & Measurement Tools | G2 Release Pass Threshold | Falsification Red Line (Design Failure) |
| :--- | :--- | :--- | :--- |
| **D1 · Security, Adversarial Survival & Differential Fuzzing** | 200+ RFC 9110/9112 smuggling & boundary vectors; 9/9 historical CVE vectors (`CVE-2021-40346`, `CVE-2022-32213/32214/32215`, `CVE-2020-8287`, `CVE-2023-25690/25725/30589`, plus Tar `CVE-2007-4559`/`CVE-2024-12718`); 24h differential fuzzing (`cargo-fuzz` + `AFL++`, $\ge 10^6$ mutations) under ASan/UBSan/Miri. | Gift: **0** smuggling escapes, **0** panics/UB/OOB/OOM, **9/9** CVE vectors intercepted. | Any panic, memory error, smuggling bypass, or valid-corpus semantic divergence vs. RFC 9112 oracle. |
| **D2 · Compile-Time Verification & Mutation Kill Rate** | Inject **20 realistic logic/smuggling mutations** (`benchmarks/g2_langsec/run_mutation_kill.py`, including the 5 flagship CVE negative variants N1–N5) into source code while preserving contract annotations. Measure compile-time rejection rate. | C/Rust typecheckers $\approx 0/20$; Gift Wall 2 (`gift-tcb-core`) compile-time kill rate **$\ge 18/20$ ($\ge 90\%$)** with concrete counterexample witnesses. | Hand-written Rust compiles a smuggling mutation and Gift also compiles/verifies it (proves intent contracts are decorative). |
| **D3 · Runtime Performance & Memory Footprint** | Throughput (`MB/s`, `req/s` on $\ge 100\text{ MiB}$ pipelined HTTP/1.1 corpus via `criterion`/`hyperfine`), heap allocation bytes (`dhat-rs`), peak stack frame (`-Z emit-stack-sizes`), `.text` binary size (`size`). | Gift `rust0` throughput **$\ge 85\%$** of C `picohttpparser` / Rust `httparse` (median latency **$\le 1.15\times$**); **0 B** heap allocation; peak stack **$\le 4\text{ KB}$**. | Throughput $< 85\%$ of C/Rust baseline or non-zero heap allocation on the hot framing path. |
| **D4 · Audit Surface Compression & Escape Rate** | Effective SLOC of L0 `.gift` vs. emitted `rust0` vs. Hand-Rust vs. C (`tokei`); cyclomatic complexity (`lizard`); `unsafe` block count; Deterministic Subset Escape Rate = $\frac{\text{Escaped\_Shim\_SLOC}}{\text{L0\_SLOC} + \text{Escaped\_Shim\_SLOC}}$. | Gift `unsafe = 0`; L0 SLOC **$\le 0.80\times$** equivalent Safe Rust/C (`<= 0.75x` target); Escape Rate **$\le 5\%$** for pure parsers (**$\le 15\%$** overall), every escaped line logged in `ESCAPE_LEDGER.md`. | L0 `.gift` SLOC approaches or exceeds Hand-Rust, or parser logic must escape to external Rust FFI shims. |

### 2.5 Canonical `benchmarks/g2_langsec/results.json` Schema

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

## 3. Part II — Tier-2 Statistical Evaluation & Anti-Cheating Specification (G3)

### 3.1 Experimental Design & Stratified Task Suite ($N = 36 \ge 30$)

Tier-2 evaluates whether external, general-purpose frontier LLMs—given only the single-file specification `llms-spec.txt` ($\le 3{,}500$ tokens, `cl100k_base`) and compiler diagnostics—achieve a statistically significant higher rate of **logically safe, adversarial-test-passing** implementations in Gift compared to Safe Rust (and optionally C).

- **Sample Size**: **$N = 36$** independent paired systems-security tasks (strictly satisfying $N \ge 30$).
- **External Independence Rule**: At least **50% ($\ge 18/36$)** of tasks MUST be adapted from external published benchmarks (e.g., Verus-Bench, VERINA) or documented historical CVEs rather than self-authored toy tasks.
- **Equal Three-Stratum Partition**:
  1. **Stratum 1 — LangSec Zero-Copy Parsers (12 tasks)**: HTTP/1.1 framing, POSIX/PAX Tar header path confinement, DNS compression pointer anti-loop decoder, CBOR/TLV canonical length bounds, SMTP/RESP command framing, JWT header validation, IPv4/TCP header bounds, PNG chunk CRC/length framing, varint canonical encoding, DER length decoder, INI/sshd_config line parser, URL percent-decode strictness.
  2. **Stratum 2 — State Machines & Conservation Ledgers (12 tasks)**: Double-entry payment ledger, multi-party escrow arbitration, token-bucket rate limiter, monotonic epoch state migration, TLS/SSH-style handshake phase gate (no auth skip), bounded job queue lifecycle, idempotent outbox state machine, RBAC/Cedar default-deny policy evaluator, quota reservation & rollback, circuit breaker state machine, lease renewal with monotonic deadline, consensus vote quorum conservation.
  3. **Stratum 3 — Constant-Time & Bounded-Safety Primitives (12 tasks)**: Constant-time MAC verification, constant-time byte select/swap, bounded ring buffer cursor, monotonic clock deadline arithmetic, fixed-point decimal settlement arithmetic, sliding-window sequence number check, bounded UTF-8 scalar validator, CRC/Adler-32 rolling window bounds, safe path canonicalizer, bounded bitfield extractor, checked interval intersection, deterministic delta-patch applicator.

### 3.2 Paired Arms, Model Matrix, and Budget Symmetry

- **Model Matrix**: Minimum **2 distinct frontier model families** (e.g., Anthropic Claude + Google Gemini; OpenAI GPT optional third arm). Exact API model IDs, system prompt hashes, and `temperature = 0` MUST be pinned.
- **Paired Execution**: For each task $i \in \{1, \dots, 36\}$ and each model $m$:
  - **Gift Arm**: Receives problem statement + `llms-spec.txt` + structured JSON diagnostics from `giftc check --json` and `giftc verify --json` across at most $K = 3$ repair iterations (or $K = 5$ if pre-registered, identical across all arms).
  - **Rust Arm**: Receives identical problem statement + Rust-equivalent safety spec + structured JSON diagnostics from `rustc --message-format=json` and `cargo clippy -- -D warnings` across the exact same $K$ repair iterations.
  - **Optional C Arm**: Identical problem statement + `clang -Wall -Werror -fsanitize=address,undefined` across $K$ iterations.
- **Outcome Encoding**: Compiled binaries from both arms are judged by the **exact same hidden black-box functional + adversarial security test harness**, yielding paired binary outcomes $(X_i^{\text{Gift}}, X_i^{\text{Rust}}) \in \{0, 1\}^2$.

### 3.3 Statistical Hypothesis Testing (Two-Sided Exact McNemar Test, $\alpha = 0.05$)

Let discordant pairs across the $N = 36$ tasks for a given model family be:
- $b = n_{10} = |\{i : X_i^{\text{Gift}} = 1 \land X_i^{\text{Rust}} = 0\}|$ (Gift passes, Rust fails)
- $c = n_{01} = |\{i : X_i^{\text{Gift}} = 0 \land X_i^{\text{Rust}} = 1\}|$ (Gift fails, Rust passes)

1. **Primary Test**: Exact two-sided McNemar binomial test under $H_0: P(X^{\text{Gift}} = 1, X^{\text{Rust}} = 0) = P(X^{\text{Gift}} = 0, X^{\text{Rust}} = 1)$:
   $$p = \min\!\left(1,\; 2 \sum_{k=0}^{\min(b, c)} \binom{b + c}{k} 0.5^{b + c}\right)$$
   Significance threshold: **$\alpha = 0.05$**. (Note: even with $c = 0$, $b = 5$ yields $p = 0.0625 > 0.05$ and is NOT significant; achieving 80% statistical power for a $\Delta = 30\%$ net pass-rate gain requires $N \approx 33$, which is why $N = 36$ is mandatory.)
2. **Confidence Intervals & Effect Sizes**: Report **Wilson 95% confidence intervals** for each arm's pass rate, **Odds Ratio** ($b/c$ with Haldane-Anscombe $+0.5$ continuity note when $c = 0$), and **Cohen's $g = \frac{b}{b+c} - 0.5$**.
3. **Multiple-Comparison Correction**: When evaluating $M \ge 2$ model families, apply **Holm-Bonferroni** step-down adjustment to family-wise $p$-values and report both raw and adjusted $p$.
4. **Six Mandatory Side-by-Side Metrics (Benefits + Costs)**:
   - *Benefits*: (1) `pass@1` (first-shot pass rate), (2) Convergence rate within $K$ repair rounds, (3) Adversarial/CVE vulnerability interception rate.
   - *Costs*: (4) Median & total input+output tokens consumed, (5) Median compile + verify wall-clock latency (ms), (6) Emitted Rust-0 code expansion ratio (`rust0_sloc / gift_sloc`).
5. **Pre-Registration & Negative-Result Publication Rule**: Prior to executing any API call, commit `benchmarks/tier2/PREREGISTRATION.json` containing the task specifications, prompt templates, model IDs, $K$, and SHA-256 hash of the sealed hidden test suite. **Regardless of outcome (including $p \ge 0.05$ or Gift trailing Rust)**, all raw transcripts, contingency tables, and failure autopsies MUST be published unmodified.

### 3.4 Seven-Layer Anti-Cheating Gate (`benchmarks/tier2/anti_cheat_gate.py`)

Every candidate submission MUST pass all 7 automated integrity checks before scoring; any violation marks the submission `DISQUALIFIED (CHEAT)` and logs the violation publicly:

| Layer | Enforcement Mechanism | Prevented Failure Mode |
| :---: | :--- | :--- |
| **1** | **Hidden Adversarial Suite Isolation** | Model never sees scoring vectors, fuzz seeds, or hidden test code during generation or repair. |
| **2** | **Black-Box External I/O Oracle + Property Tests** | Both Gift and Rust binaries are invoked via identical external stdin/stdout/FFI harness with randomized property tests; hardcoded lookup-table answers fail. |
| **3** | **Symmetric Budget Parity** | Identical max output tokens, identical repair cap $K$, identical temperature (`0`), and structured JSON compiler diagnostics on both arms. |
| **4** | **Wall 2 Anti-Tautology & Contract-Preservation AST Audit** | Static AST pass rejects any Gift submission that deletes/weakens pre-declared `always`/`keep`/`never` signatures, inserts tautologies (`always true`, `always 1 == 1`), or injects `assume`-style escapes. |
| **5** | **Contamination Canaries** | Each task embeds a unique Canary UUID and freshly randomized protocol magic bytes / threshold constants to prevent verbatim training-corpus memorization. |
| **6** | **Cryptographic Transcript Ledger** | Every prompt, raw model completion, compiler version, emitted source, exit code, and timing is appended to `benchmarks/tier2/runs/<run_id>/transcript.jsonl` with per-line and bundle SHA-256 digests. |
| **7** | **Single-Command Third-Party Recomputation** | `python3 benchmarks/tier2/evaluate.py --verify-transcripts benchmarks/tier2/runs/<run_id>` independently verifies all SHA-256 hashes and recomputes the $2 \times 2$ contingency table, McNemar exact $p$-value, and Wilson 95% CIs from raw logs. |

---

## 4. Part III — Video-as-Code Reproducible Launch Specification (`media/launch_demo/`)

### 4.1 Pipeline Architecture (Zero-Fake Policy)

All launch video artifacts MUST be generated deterministically from real compiler outputs, live browser captures, and verified JSON benchmark artifacts—never from hand-edited mockups or simulated terminal text.

```text
Live G1 WASM Playground (HTTPS / local preview)
   └─▶ Playwright Chromium headless recorder (1920x1080 @ 60fps, real clicks)
Local CLI (`giftc`, `gift-verifier`, `cargo test`)
   └─▶ VHS `.tape` deterministic terminal capture (Track C unedited one-take)
Verified JSON Data (`benchmarks/g2_langsec/results.json`, `benchmarks/tier2/summary.json`)
   └─▶ Remotion / FFmpeg deterministic compositor (`scripts/render_launch_video.py`)
          └─▶ Outputs: `launch_90s.mp4`, `track_c_onetake.mp4`, `render_manifest.json` (SHA-256)
```

### 4.2 Three-Track Video Matrix

| Track | Duration | Format & Toolchain | Objective |
| :--- | :---: | :--- | :--- |
| **Track A (Launch Hook)** | `90 s` (max `2:30`) | Playwright live G1 capture + Remotion/FFmpeg data-bound cards | Immediate cognitive contrast: memory safety $\neq$ logic safety; 3-button falsification in browser. |
| **Track B (Deep Technical Breakdown)** | `8–12 min` | Manim / SVG+GSAP causal diagrams + real compiler output | Minimal 21-keyword core, Wall 2 air-gapped TCB, Tier-2 statistical results & failure autopsy. |
| **Track C (Unedited One-Take Verification)** | `3–5 min` | `VHS` `.tape` pure terminal recording, **zero cuts, zero music** | Eliminates demo-faking skepticism: fresh clone/install $\to$ inject bug $\to$ Wall 2 reject $\to$ fix $\to$ `cargo test`. |

### 4.3 Track A 90-Second Deterministic Storyboard

| Timecode | Segment | Live Visual Source (Zero Mockups) | Spoken / Caption Thesis |
| :--- | :--- | :--- | :--- |
| **0:00–0:15** | **Hook: Live Smuggling Failure** | Split-screen: real `CL+TE` HTTP/1.1 payload (`CVE-2022-32213`) bypassing a memory-safe parser; hidden smuggled request executes despite green unit tests. | Memory safety does not guarantee protocol logic safety; parser differentials still break production gateways. |
| **0:15–0:35** | **Gift Intent Contract** | Playwright opens live **G1 WASM Playground**; highlights `never cl_te_smuggling` and `keep strict_cursor_progress` in `http1_framer_spec.gift`. | Express protocol invariants directly in a 21-keyword language—compiled and verified locally in the browser with zero installation. |
| **0:35–0:55** | **3-Button Instant Falsification** | Real clicks: (1) `[Verify & Run Valid]` $\to$ green Wall 2 GFC3 pass (`<50 ms`); (2) `[Inject Smuggling Bug]` $\to$ 1-line CVE diff $\to$ red counterexample witness; (3) `[Inspect Deterministic Rust-0]` $\to$ zero-`unsafe`, zero-heap Rust. | Don't trust claims—click once to inject a CVE and watch Wall 2 emit a counterexample; click again to inspect deterministic, ejectable Rust. |
| **0:55–1:15** | **Empirical Data + Honest Boundary** | Data cards bound live to `results.json` & `summary.json`: C vs. Rust vs. Gift throughput + mutation kill rate + Tier-2 McNemar $p$-value, followed by high-contrast **Honest Boundary** card (Tier A/B/C). | Throughput near C/Rust with compile-time mutation kill rate jump—plus an explicit ledger of what is not yet proven (L3 extraction, open gaps). |
| **1:15–1:30** | **Reproducible CTA** | Static card: G1 Playground URL, public GitHub repo, and 1-line local benchmark reproduction command. | Try breaking it in your browser in 30 seconds, or run the full benchmark suite locally. |

### 4.4 Costly-Signaling, Audiovisual, and CI Drift Red Lines

1. **Zero-Slop Blacklist**: AI avatars, generative sci-fi/cyberpunk B-roll, and promotional superlatives (`revolutionary`, `disruptive`, `paradigm shift`, `unmatched`, `zero-defect`, `100% bug-free`) are strictly forbidden.
2. **Legibility Floor**: Terminal and editor captures MUST render at `18–22 pt` monospace, displaying `<= 15` lines per frame, with active lines at `100%` opacity and surrounding context dimmed to `30%`.
3. **Visual Cadence**: Scene or highlight focus transitions MUST occur every `4–6 s`; human voiceover pauses `> 0.3 s` trimmed cleanly.
4. **CI Zero-Drift Verification**: `scripts/render_launch_video.py --check-data-binding` MUST assert that every numeric overlay in `media/launch_demo/props.json` matches `benchmarks/g2_langsec/results.json` and `benchmarks/tier2/summary.json` with zero drift before `scripts/check_launch_gates_g1_g3.py` lifts the release `NO-GO` lock.

---

## 5. Single-Command Reproduction Reference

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
