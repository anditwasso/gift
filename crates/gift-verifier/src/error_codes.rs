//! @spec(SPEC-WALL2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Centralized Wall 2 diagnostic error codes for `gift-verifier`.
//!
//! Zero external dependencies — preserves the minimal Wall 2 `{syn, sha2}` TCB.

/// Target stack policy relational-law violation (`max_step_stack_bytes <= thread_stack / 4`).
pub const ERR_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";

/// `syn::parse_file` failed while parsing emitted Rust-0 source.
pub const ERR_W2_PARSE: &str = "E-W2-PARSE";

/// Out-of-line external module declaration (`mod foo;`) is forbidden in Wall 2 Rust-0.
pub const ERR_W2_EXTERNAL_MOD: &str = "E-W2-EXTERNAL-MOD";

/// Generated crate module paths must resolve entirely within the verified source tree.
pub const ERR_W2_MODULE_TREE: &str = "E-W2-MODULE-TREE";

/// Cross-module or cross-crate call/type reference violates `pub` / `pub(crate)` visibility.
pub const ERR_W2_VISIBILITY: &str = "E-W2-VISIBILITY";

/// `unsafe` block, fn, trait, impl, union, extern ABI, static mut, or forbidden attribute.
pub const ERR_W2_UNSAFE: &str = "E-W2-UNSAFE";

/// Canonical alias for forbidden `unsafe` constructs in Wall 2 Rust-0.
pub const ERR_W2_UNSAFE_FORBIDDEN: &str = "E-W2-UNSAFE-FORBIDDEN";

/// `async fn`, `async { ... }`, or `.await` construct in Rust-0.
pub const ERR_W2_ASYNC: &str = "E-W2-ASYNC";

/// Canonical alias for forbidden `async`/`.await` constructs in Wall 2 Rust-0.
pub const ERR_W2_ASYNC_FORBIDDEN: &str = "E-W2-ASYNC-FORBIDDEN";

/// Non-whitelisted macro invocation or `macro_rules!` definition.
pub const ERR_W2_MACRO: &str = "E-W2-MACRO";

/// Canonical alias for forbidden macro constructs in Wall 2 Rust-0.
pub const ERR_W2_MACRO_FORBIDDEN: &str = "E-W2-MACRO-FORBIDDEN";

/// Panicking macro, panicking std call, or forbidden panicking method.
pub const ERR_W2_PANIC: &str = "E-W2-PANIC";

/// Direct call to a panicking function or forbidden panicking method.
pub const ERR_W2_PANIC_CALL: &str = "E-W2-PANIC-CALL";

/// Canonical alias for forbidden panicking calls/methods in Wall 2 Rust-0.
pub const ERR_W2_PANIC_CALL_FORBIDDEN: &str = "E-W2-PANIC-CALL-FORBIDDEN";

/// Explicit lifetime annotation `'a` is forbidden in Wall 2 Rust-0.
pub const ERR_W2_LIFETIME: &str = "E-W2-LIFETIME";

/// Canonical alias for forbidden explicit lifetime annotations in Wall 2 Rust-0.
pub const ERR_W2_LIFETIME_FORBIDDEN: &str = "E-W2-LIFETIME-FORBIDDEN";

/// Dynamic dispatch (`dyn Trait`) is forbidden in Wall 2 Rust-0.
pub const ERR_W2_DYN: &str = "E-W2-DYN";

/// Canonical alias for forbidden `dyn Trait` object types in Wall 2 Rust-0.
pub const ERR_W2_DYN_TRAIT_FORBIDDEN: &str = "E-W2-DYN-TRAIT-FORBIDDEN";

/// Indirect call via function pointer or closure is forbidden (static call-graph bound).
pub const ERR_W2_INDIRECT_CALL: &str = "E-W2-INDIRECT-CALL";

/// Non-deterministic hash-based collection (`HashMap`, `HashSet`, `RandomState`).
pub const ERR_W2_HASH_COLL: &str = "E-W2-HASH-COLL";

/// Raw `x[i]`, unchecked indexing, or uncertified `verified_index` call (Wall 2 C-17).
pub const ERR_W2_INDEX: &str = "E-W2-INDEX";

/// Canonical alias for forbidden indexing constructs in Wall 2 Rust-0 (C-17).
pub const ERR_W2_INDEXING_FORBIDDEN: &str = "E-W2-INDEXING-FORBIDDEN";

/// Dynamic heap allocation in strict `core_m0` mode.
pub const ERR_W2_HEAP_ALLOC: &str = "E-W2-HEAP-ALLOC";

/// Unbounded `while`, `loop`, non-literal `for`, or out-of-loop `break`/`continue` (Wall 2 C-15).
pub const ERR_W2_UNBOUNDED_LOOP: &str = "E-W2-UNBOUNDED-LOOP";

/// Static stack-frame or transitive call-chain bound exceeded (Wall 2 C-16).
pub const ERR_W2_STACK_OVERFLOW: &str = "E-W2-STACK-OVERFLOW";

/// Unknown external type size in fail-closed stack estimator (Wall 2 C-16).
pub const ERR_W2_UNKNOWN_TYPE_SIZE: &str = "E-W2-UNKNOWN-TYPE-SIZE";

/// Recursive call cycle detected in local or cross-crate call graph.
pub const ERR_W2_RECURSION: &str = "E-W2-RECURSION";

/// Canonical alias for recursive call-cycle rejection in Wall 2 Rust-0.
pub const ERR_W2_CALL_CYCLE: &str = "E-W2-CALL-CYCLE";
