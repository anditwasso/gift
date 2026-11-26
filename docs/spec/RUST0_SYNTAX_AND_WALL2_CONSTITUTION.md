---
id: SPEC-M7
status: frozen
cell: I4,I5->O3,O4/Rust0-TCB+Zero-Alloc
discipline: Compilation/Formal-TCB
axis: Rust0-Wall2-Constitution
---


# Gift `Rust-0` Target Language Grammar Boundary & Wall 2 Verifier Constitution (`SPEC-M7`)


> **Authority**: Frozen specification for cell `I4,I5 -> O3,O4` defining the exact `Rust-0` (deterministic Rust 2024 subset) target boundary, the 6 underlying compiler/runtime compensations for excised Rust complexity, and the standalone minimal **Wall 2 Verifier** (`crates/gift-verifier/`).
> **Related**: [Constitution & Numbers](./00_CONSTITUTION_AND_NUMBERS.md) · [Master Status Table](../MASTER_STATUS_TABLE.md) · [AI Index](../../llms.txt)


## 1. Two-Wall Trust Architecture


```text
Gift Source (.gift)
   │  [Wall 1: Untrusted Frontend + SMT/CHC Solver — crates/gift-v1-frontend/]
   ▼
Rust-0 Target (.rs, Rust 2024 Subset) + GFC1 v2 Certificate (144B Header + Proof Stream)
   │  [Wall 2: Standalone Minimal TCB — crates/gift-verifier/ (< 1,200 LOC, {syn, sha2, blake3})]
   │  ├─ Gate 1: Rust-0 AST Whitelist & strict_core_m0() (E-W2-HEAP-ALLOC)
   │  ├─ Gate 2: Call-Graph Acyclic DAG Check (E-W2-CALL-CYCLE)
   │  ├─ Gate 3: -O0 Static Stack Frame DP <= 16 KiB (E-MEM-STACK-OVERFLOW)
   │  └─ Gate 4: GFC1 v2 144B Dual-Hash (SHA-256 + BLAKE3) & Proof Kernel Check
   ▼
rustc --edition 2024 -C overflow-checks=on -F unsafe_code  ──►  Verified Native / Wasm / MCU Artifact
```


## 2. Exact `Rust-0` Syntax Boundary (Allowed vs. Forbidden)


### 2.1 Allowed Whitelist
- **Modules & Attributes**: `#![forbid(unsafe_code)]`, `#![no_std]` (`core_m0`), `#![deny(clippy::indexing_slicing)]`, `#[repr(C)]`, `#[doc = "gift:vc:v2:..."]`.
- **Value Semantics & ABI**: stack values, explicit move, `Copy` scalars, single-level anonymous borrows (`&T` / `&mut T`), 5-arg `core_m0` double-buffer ABI (`&State, &Event, &StepCtx, OneShotLease<StepCap>, &mut StepScratch`).
- **Pure Functions & Control Flow**: `pub fn` / `fn`, flat `M0-ANF` bindings, `if / else`, statically bounded loops, labeled `'__gift_try_<id>` blocks.
- **ADTs & Pattern Matching**: `struct`, `enum`, Maranget-exhaustive `match`, read-only guards.
- **Const Generics & Deterministic Collections**: `const N: usize`, `[const { None }; N]`, `DetIndexMap<K, V, const N: usize>`, `BoundedSet<T, const N: usize>`, `BoundedVec<T, const N: usize>`, `BoundedStr<const N: usize>`.
- **Algebraic Errors & Checked Arithmetic**: `Result<T, E>`, `Option<T>`, `checked_*`, `saturating_*`, `Decimal<S>` (`crates/gift-numerics/`).


### 2.2 Strictly Forbidden Blacklist
| Forbidden Construct | Gate & Diagnostic Code | Root Reason |
| :--- | :--- | :--- |
| `unsafe` / raw pointers / `extern "C"` / `union` | `rustc -F unsafe_code` + `E-W2-UNSAFE-FORBIDDEN` | Breaks memory safety axioms; FFI isolated outside Zone C firewall |
| Custom `macro_rules!` / proc-macros | `E-W2-MACRO-FORBIDDEN` | Arbitrary Turing-complete codegen breaks source-level TCB audit |
| Explicit lifetimes `'a` / HRTB `for<'a>` | `E-W2-LIFETIME-FORBIDDEN` | Contagious signature pollution & blocks `PersistedCps` serialization |
| `dyn Trait` / vtable dynamic dispatch | `E-W2-DYN-TRAIT-FORBIDDEN` | Breaks static call-graph closure and 16 KiB stack DP |
| `HashMap` / `HashSet` / `RandomState` | `E-COL-NONDETERMINISTIC` | Randomized iteration destroys consensus & DST bit-exact replay |
| `async` / `await` / `Future` / `Pin` | `E-W2-ASYNC-FORBIDDEN` | Function coloring & opaque unserializable futures |
| Slice/array indexing `arr[i]` | `E-W2-INDEXING-FORBIDDEN` | Implicit panic paths break total-function guarantee |
| `unwrap` / `expect` / `panic!` / `unreachable!` | `E-W2-PANIC-CALL-FORBIDDEN` | Tears linear token consumption proofs |
| Heap allocation in `core_m0` (`alloc`, `Box`, `Vec`, `String`, `Rc`, `Arc`, `BTreeMap`, `format!`) | `strict_core_m0()` → `E-W2-HEAP-ALLOC` | Eliminates OOM, allocator lock contention, and tail latency |
| Direct/mutual recursion & unbounded loops | `E-W2-CALL-CYCLE` / `E-W2-UNBOUNDED-LOOP` | Breaks termination and `-O0` 16 KiB stack bound decidability |


## 3. Six Underlying Compensations for Excised Complexity


| # | Excised Feature | Raw Engineering Cost | Gift Compensation Mechanism |
| :-: | :--- | :--- | :--- |
| 1 | `'a` lifetimes + mutable aliasing | High-frequency deep copies | **Perceus `refcount == 1` in-place reuse** + `core_m0` double-buffered sparse `clone_from` |
| 2 | `HashMap` + `core_m0` heap alloc | Cache pollution & rigid limits | **`DetIndexMap` SoA zero-alloc collections** (contiguous keys, niche len, fallible `try_insert`) |
| 3 | `&'a [T]` / `&'a str` struct fields | Zero-copy slicing blocked | **`SliceRef { base_id, offset, len }` zero-lifetime views** + `CasRef` overflow |
| 4 | `async` / `await` | Blocking I/O or ecosystem split | **Colorless `PersistedCps<S>`** + Tokio / Embassy / DST 3-backend bridges |
| 5 | `unsafe` + direct FFI | Ecosystem lock-out / UB blast | **Zone C Auto-Firewall** (`Untrusted<T>` + `catch_unwind` + `QuarantineGuard`) |
| 6 | Exceptions / raw `panic!` | Saga/retry/cancel corruption | **4-Way Recovery Algebra** (`Ok < Fail < Cancel < Halt` + 5-level Idempotency + R1–R8) |


## 4. Standalone Wall 2 Verifier (`crates/gift-verifier/`)


- **Minimal TCB**: Strictly 3 dependencies (`{syn, sha2, blake3}`), `< 1,200 LOC`, `#![forbid(unsafe_code)]`, `#![deny(clippy::indexing_slicing)]`.
- **16 KiB Static Stack DP**: Bottom-up conservative `-O0` DP over acyclic call graph; warn at `12 KiB` (`W-MEM-STACK-HIGH`), hard reject above `16,384 B` (`E-MEM-STACK-OVERFLOW`).
- **Acyclic Call-Graph DAG**: 3-color DFS rejects direct/mutual recursion (`E-W2-CALL-CYCLE`) and indirect calls (`E-W2-INDIRECT-CALL`).
- **`strict_core_m0()` Heap Interceptor**: Enforces `#![no_std]` and rejects all heap-allocating paths/macros (`E-W2-HEAP-ALLOC`).
- **`GFC1 v2` 144-Byte Dual-Hash Certificate**:
  - `0..4` magic `b"GFC1"`, `4..6` version `2`, `6..8` flags, `8..12` `stack_bound_bytes <= 16_384`, `12..16` `proof_payload_len <= 16 MiB`;
  - `16..48` `ast_sha256` (`GIFT:W2:AST:V2\0`), `48..80` `vc_proof_sha256` (`GIFT:W2:VC:V2\0`), `80..112` `source_blake3` (`GIFT:TC:SRC:V2\0`), `112..144` `cert_envelope_blake3` (`GIFT:W2:GFC1:ENV:V2\0`).
  - Fail-closed exit codes: `0` PASS, `10` AST reject, `11` certificate/hash reject, `12` I/O error.