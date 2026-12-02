> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md)

# Appendix B · 24 Extension Algorithms, BiDecomp-Decide, Financial Dimensional Algebra, Metatheory Locks & Compliance Details

This appendix preserves all **non-zombie, high-value** semantic and extension engineering details from historical design dossiers, ensuring zero information loss for `Clean Spec v1.0` without polluting the concise structure of core documents `00`–`09`.

## 1. `decide` Hole Semantics & Six Deterministic `BiDecomp-Decide` Decomposition Rules

1. **Three-State Fiber Lattice**: The core language retains a single `decide` hole and a monotone three-state fiber lattice (`OpenIntent ⊑ SynthesizableHole ⊑ Resolved(Proven)` + `Unsat(MUS)`). Dead holes outside the clean subgraph $V_{\text{clean}} = V \setminus \mathsf{Cone}(H)$ are statically erased (0B / 0-cycle overhead).
2. **`BiDecomp-Decide` Strict Priority Order `D2 -> D3 -> D4 -> D5 -> D1 -> D6`**:
   - `D2 (Outcome4-Split)`: Uses effect rows and Octagon refinements to erase unreachable `Cancel`/`Halt` paths and emit early-exit `check` guards;
   - `D3 (Elim-ADT)`: Expands `match` expressions and injects variant invariants to prune empty branches;
   - `D4 (Intro-ADT)`: Peels off the unique satisfiable constructor; 0 candidates emit `E-DECIDE-UNSAT`, and $\ge 2$ candidates are forbidden from guessing (routed to `D5` or reported as `Ambiguous`);
   - `D5 (Packed-Octagon Split)`: Extracts a separating hyperplane to generate `when H*` (bounded by the hard `max_oct_split_depth` cap);
   - `D1 (Intro-Product)`: Solves record field dependency graphs topologically via Tarjan SCC;
   - `D6`: Sends leaf holes (`size <= 6`) to the underlying synthesizer and exports `GFC3-v1 Raw` certificates to Wall 2 for verification.
3. **Three Abnormal Terminal Fallbacks**: `Refuted` (`E-DECIDE-UNSAT` + MARCO MUS), `Ambiguous` (`W-DECIDE-AMBIGUOUS` + distinguishing input under `--dev`; `E-DECIDE-AMBIGUOUS` under `--strict`), and `Incomplete` (`E-DECIDE-FUEL-EXHAUSTED` under `--strict`).

## 2. `Decimal<S>`, Four-Tier Fixed-Point Domains, SI `unit` Dimensional Algebra & Panic-Free `Str`

1. **`Decimal<S>` ($0 \le S \le 18$)**: No NaN, Inf, or `-0`; universal 16B `i128` mantissa (fixed across `GFABI1` as `{ lo: u64, hi: i64 }` with Align 8 to eliminate platform `__int128` alignment drift); multiplication and division use exact 256-bit intermediates with single Euclidean division to eliminate double rounding and overflow-free midpoint comparison `cmp(r, D - r)`; deterministic rounding goes uniformly through pure `Decimal.div_round` or `port RoundPolicy` (zero `round` keyword, supporting 6 IEEE rounding modes). Four orthogonal fixed-point domains: `Q26.6` (4B UI), `ScaledI64<S>` (8B Zone A ledgers), `Decimal<S>` (16B general/FFI), and `Q63.64` (16B scientific/control).
2. **SI `unit` Dimensional Algebra**: Compile-time 7-dimensional integer exponent vector `DimVec = [I8; 7]` (erased to 0B at runtime); multiplication/division automatically add/subtract exponents, addition/subtraction/comparison require exact exponent equality, and cross-dimension arithmetic without explicit conversion is rejected.
3. **Total Panic-Free UTF-8 `Str`**: Raw byte-index slicing (`E-STR-RAW-SLICE`) and bare `.len()` (`E-API-AMBIGUOUS-STR-LEN`) are forbidden; callers must explicitly choose `.len_bytes()`, `.count_scalars()`, or `.count_graphemes()`. Provides `slice_bytes(s, i, j) -> Str?` and $O(1)$ `floor_char_boundary`.
4. **Core Standard Library Contract Additions**: `Option<T> = Outcome4<T, Unit>` (zero-effect-row 0B niche folding; `??` handles `Fail` while strictly propagating `Cancel`/`Halt`); `UtcInstant` is forbidden in `within` deadlines (`E-TIME-WALL-IN-DEADLINE`); `CivilTime` to UTC conversion requires explicit handling of `Unique | Ambiguous | NonExistent`; `SpanRing<8>` (36B root-pinned) carries Zone B/C `Outcome4::Fail` causal chains; `const_eval` enforces $\varepsilon = \emptyset$ and reverse-topological Kahn evaluation straight into `.rodata` (Zero SIOF); cross-platform target dispatch uses `gift.toml [target.<pred>.ports]` with `Typecheck-Before-Prune` (Zero Bitrot).

## 3. R28 Three Formal Metatheory Soundness Locks (`M1` / `M2` / `M3`) & Weak Memory-Ordering Hardware Traps

- **`M1` (Multi-Shot Effect Multiplicity Scaling)**: Resume multiplicity $m \in \{1, \mathsf{aff}, \omega\}$ applies $m \odot \Gamma_{\text{frame}}$ to captured frames, forbidding `q=1` linear resources across multi-shot continuations or cleanup-free aborts (`E-EFF-LINEAR-MULTISHOT`).
- **`M2` (Cross-Zone Monotone Callback Capture)**: $\mathrm{Zone}(\tau_y) \sqsubseteq \zeta_{\text{fn}} \sqsubseteq \zeta_{\text{callee}}$ (`E-ZONE-CAPTURE-VIOLATION`).
- **`M3` (`Secret<T>` Stratified Termination-Sensitive Non-Interference)**: Zone A strictly guarantees **CT-TSNI** (termination-sensitive), while Zone B explicitly scopes **TINI** (termination-insensitive) and emits `W-SEC-TERMINATION-CHANNEL` under `--strict-ifc`.
- **Three Weak Memory-Ordering Hardware Traps Sealed**: ARMv8 `fence(Release)` must lower to `dmb ish` (never `dmb ishst`) and `SeqCst` forbids `LDAPR`; RVWMO enforces the Leading-Fence convention (`CAS(SeqCst)` preceded by `fence rw, rw`); x86-TSO shared memory forbids `movnti`/`movntdq`.

## 4. Tier 2 Catalog of 24 Extension Algorithms (Mounted on `S1`–`S4` Seams, Zero Core Pollution)

1. **Higher Mathematics & Nonlinear Proofs (5)**: `PolyCone` (DSOS/SDSOS, `clarabel`), `IntervalCert` + Padé `[7/7]` (exported back into `FARKAS_I256` via `S3 EXT_CALL`), `Lyapunov-CBF` (`clarabel`), `Tier-2 Z3` McCormick bilinear relaxation, and `DomTiMaskCheck`.
2. **Distributed Consensus, Stream Processing & Hot Migration (5)**: `LightCone-BFT` ($n \ge 3f+1$), `CMB + LBTS` (Tarjan SCC zero-lookahead cycle elimination + local causal 5-tuple), `EpochLens` (PutGet/GetPut/PutPut laws + four-phase live migration + monotonic non-regressing `fence_token` on rollback), `RelPlan` DBSP ($Z$-set incremental differentiation, `feldera`), and zero-float multi-tenant backpressure kernel (GCRA 3-bucket + integer CoDel).
3. **Hardware Synthesis, Drivers & Wasm Rewriting (4)**: `Zgift` ORAAT, Driver IPET WCET (`good_lp` + `highs`), `GFWASM-ZC1` (single-pass `memidx 1` external rewriter via `wasmparser`/`wasm-encoder`), and `TZEC` & `aegraph`.
4. **Toolchain, PQC & External Ecosystem (10)**: `HSVCS` (3-way homotopy pushout), `GFTREC01` (`rtrb >= 0.3.5`), `gift-ui-kernel` (dirty-subtree incremental layout), `gift.lock v2` PQC (ML-DSA + RFC 9162 Merkle), `giftc mcp` (external `Wall 0` client grammar mask), `std.search` RRF, `std.events` (symmetric Inbox/Outbox + partition watermarks), `std.auth` (constant-time RBAC lattice), `std.reconcile` (3-way streaming reconciliation), and Zone C Host Gateways.
5. **Core Algorithm Lower-Bound Supplements**: `A04` decision trees combine exact DP on small matrices ($c\le 8, m\le 16$) with GBS $O(\log m)$ + DAG hash-consing on large matrices; `A07` supports CRK-2019 SIMD $O(k^2)$ incremental Octagons and chordal sparse Octagons; `A09-Ext-Log` (mounted via seam `S3` without polluting Core `A09-Core d<=2`) supports the 5-term Hofmann-Moser linear-logarithmic AARA basis $\{1, n, \binom{n}{2}, \log_2(n+1), n\log_2(n+1)\}$; `PolyRecCheck` uses Tarjan SCC + negated-edge Bellman-Ford $O(|V|\cdot|E|)$ to reject positive-weight polymorphic recursion cycles (`E-TYP-POLY-RECURSION`).

## 5. SLSA L3/L4, 6-Dimensional Reproducible Builds, OpenTelemetry `port Observe` & `GFABI1` Details

1. **SLSA L3/L4 & Dual Static Gates**: Ephemeral isolated CI runners + pinned commit SHAs + in-toto Statement v1 / DSSE + Sigstore Cosign / RFC 9162 Rekor offline bundles + `cargo deny --locked` & `cargo vet --locked` (requiring `safe-to-deploy` for TCB/Runtime).
2. **6-Dimensional Cross-OS Reproducible Build Drift Elimination**: `SOURCE_DATE_EPOCH=0`, `--remap-path-prefix=/gift-src`, ban on `HashMap`/`HashSet` (`clippy::disallowed_types`), `CARGO_INCREMENTAL=0` + `LC_ALL=C` + `TZ=UTC`, `--build-id=none`, and `gift build --verify-repro` verifying bit-identical `BLAKE3` digests across OSes.
3. **OpenTelemetry `port Observe`**: `--obs=off` (0B / 0 instructions) / `--obs=prod` (16,384 lock-free ring -> OTLP) / `--obs=sim`; `Secret<T>: !ObsSafe` (`E-OBS-SECRET-LEAK`), `Untrusted<T>` truncated to `<= 256B`, hard label cardinality cap `16,384` + `"__gift_overflow"` overflow bucket.
4. **`GFABI1` Extension Details**: 16B lock-free ABA-resistant handle `GfHandle16 { slot_idx: u32, generation: u32, type_epoch_tag: u64 }`; empty outbound `Slice<T>` sets `ptr = alignof(T)`; `catch_unwind` writes only `{code, adapter_id, span_id}` and never leaks panic strings; `FfiSafe(Secret<T>) = false` (`E-ABI-SECRET-EXPORT`).
