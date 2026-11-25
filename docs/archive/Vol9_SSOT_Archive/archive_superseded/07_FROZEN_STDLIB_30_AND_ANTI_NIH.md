# 07. Frozen 30-Module Standard Library & Whole-Stack Anti-NIH Audit

## 1. Frozen v1.0 Standard Library (30 Modules + `std.prelude` Facade, Acyclic 3-Tier DAG)
- **Tier 0**: `std.prim`
- **Tier 1 (`no_std` / Pure Cores)**: `std.collections`, `std.num`, `std.time`, `std.codec`, `std.regex`, `std.simd`, `std.crypto`, `std.ratelimit`, `std.bitemporal`, `std.calm`
- **Tier 2 (Effects & Platforms)**: `std.prelude`, `std.observe`, `std.db`, `std.http`, `std.conc`, `std.stream`, `std.durable`, `std.events`, `std.cache`, `std.flags`, `std.cron`, `std.auth`, `std.audit`, `std.reconcile`, `std.ai`, `std.search`, `std.analytics`, `std.plugin`, `std.session`, `std.test`
- **Post-v1.0 Hard Cut**: `std.ui`, `std.gpu`, `wgpu`, `CubeCL`.

## 2. Anti-NIH Master Split (5 In-House Moats vs. 8 Replaced Reinventions)
- **5 Irreplaceable In-House Moat Components**:
  1. `gift-syntax` + `gift-check` + `gift-memir` (Zero-`@` 7-construct parser, Remy effects, 3-Zone, MVS-2A).
  2. `gift-verifier` (Wall 2 independent TCB, `{syn, sha2}` only).
  3. `gift-vm` (`GFVM1` bytecode VM: dev/test, `std.plugin`, Path C DDC oracle).
  4. `gift-runtime` Tier 2 DST (`SimRuntime`, lexical `EventPQ`, 8-op fault algebra, `GFTREC01`).
  5. `gift-codegen-rust` (explicit "Rust-0" emitter, `PersistedCps<S>`, `GFTSPAN2`).
- **8 Replaced NIH Reinventions**: `carcara` (Alethe elaboration), `minicbor`/`ciborium` (`GFCBOR1`), `sea-query` (SQL AST), `rtrb` (wait-free SPSC), `regex-automata` (DFA/NFA), `ariadne`/`miette` (diagnostics), `bolero`+`proptest` (fuzz/PBT), `feldera/dbsp` (incremental views).
- **4-Tier Dependency Quarantine**: Wall 2 `{syn, sha2}` -> `core_m0` `{gift-core-axioms, minicbor}` -> `dist_m2` `{core_m0, gift-runtime-traits}` -> `app_host` (all Zone C wheels behind `gift_host_firewall`, `default = []`).
