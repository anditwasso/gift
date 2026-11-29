// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Perceus `refcount == 1` in-place reuse lowerer (integrated with MVS-2A value-semantics analysis)
//!
//! Responsibilities:
//!
//!   Consumes frontend MVS-2A liveness/aliasing facts (`Mvs2aBindingFact`);
//!
//!   Applies Perceus reuse lowering to `<-`, `+=`, `-=` struct-field and collection-entry updates:
//!
//!   Static unique-ownership path -> `StaticInPlace` (zero clone, zero RC check);
//!
//!   Shared managed (`Rc`/`Arc`) path -> `PerceusDynamicReuse` (`refcount == 1` in-place reuse, else CoW fallback);
//!
//!   Live alias / read-only borrow path -> `CowFallback` (explicit copy-on-write clone preserving value semantics).
//!
//!   Emits before/after Rust-0 code comparison and optimization statistics.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Gift surface update operator
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOp {
    /// `<-` struct-field or collection-entry overwrite update
    Assign,
    /// `+=` in-place additive update
    AddAssign,
    /// `-=` in-place subtractive update
    SubAssign,
}

impl UpdateOp {
    #[must_use]
    pub const fn rust_symbol(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::AddAssign => "+=",
            Self::SubAssign => "-=",
        }
    }

    #[must_use]
    pub const fn gift_symbol(self) -> &'static str {
        match self {
            Self::Assign => "<-",
            Self::AddAssign => "+=",
            Self::SubAssign => "-=",
        }
    }
}

/// Update target kind
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTarget {
    /// Struct field update: `base.field <op> rhs`
    StructField { base: String, field: String },
    /// Collection entry update: `base[key] <op> rhs`
    CollectionEntry { base: String, key_expr: String },
}

impl UpdateTarget {
    #[must_use]
    pub fn base_binding(&self) -> &str {
        match self {
            Self::StructField { base, .. } | Self::CollectionEntry { base, .. } => base,
        }
    }
}

/// MVS-2A static value-semantics analysis facts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mvs2aBindingFact {
    /// Whether the binding is never read on any other path after this update (last use / movable)
    pub is_last_use: bool,
    /// Number of live aliases to the same logical value in current scope (0 = statically unique)
    pub alias_count: usize,
    /// Whether the binding escaped to a closure, task boundary, or shared container
    pub is_escaped: bool,
    /// Whether the runtime representation is backed by shared `Rc`/`Arc` pointers
    pub is_rc_backed: bool,
    /// Whether the binding is a read-only borrowed view
    pub is_read_only_borrow: bool,
}

impl Mvs2aBindingFact {
    /// Static unique-ownership path (zero aliases, non-escaping, not read-only borrowed)
    #[must_use]
    pub const fn unique_owned() -> Self {
        Self {
            is_last_use: true,
            alias_count: 0,
            is_escaped: false,
            is_rc_backed: false,
            is_read_only_borrow: false,
        }
    }

    /// Live static alias present (must preserve original value semantics before update)
    #[must_use]
    pub const fn statically_aliased(alias_count: usize) -> Self {
        Self {
            is_last_use: false,
            alias_count,
            is_escaped: false,
            is_rc_backed: false,
            is_read_only_borrow: false,
        }
    }

    /// Runtime reference-counted carrier (may be shared; requires dynamic Perceus `refcount == 1` check)
    #[must_use]
    pub const fn rc_shared(is_last_use: bool) -> Self {
        Self {
            is_last_use,
            alias_count: 1,
            is_escaped: true,
            is_rc_backed: true,
            is_read_only_borrow: false,
        }
    }

    /// Read-only borrow (cannot mutate in place; must fall back to CoW)
    #[must_use]
    pub const fn read_only_borrow() -> Self {
        Self {
            is_last_use: false,
            alias_count: 1,
            is_escaped: false,
            is_rc_backed: false,
            is_read_only_borrow: true,
        }
    }
}

/// Pre-lowering high-level MIR statement
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighMirUpdate {
    pub stmt_id: u32,
    pub result_binding: String,
    pub target: UpdateTarget,
    pub op: UpdateOp,
    pub rhs_expr: String,
    pub fact: Mvs2aBindingFact,
}

/// Post-lowering Perceus reuse strategy
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuseStrategy {
    /// Static unique ownership: zero-overhead direct in-place mutation (no clone, no RC check)
    StaticInPlace,
    /// Perceus dynamic reuse: checks `refcount == 1`; reuses in place when unique, else CoW fallback
    PerceusDynamicReuse,
    /// Forced copy-on-write: clones before mutation to preserve shared-alias value semantics
    CowFallback,
}

/// Post-lowering low-level IR instruction
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredUpdate {
    pub stmt_id: u32,
    pub result_binding: String,
    pub target: UpdateTarget,
    pub op: UpdateOp,
    pub rhs_expr: String,
    pub strategy: ReuseStrategy,
    /// Perceus reuse token identifier (allocated only on in-place reuse paths)
    pub reuse_token: Option<String>,
}

/// Lowering statistics summary
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoweringStats {
    pub total_updates: usize,
    pub static_inplace_count: usize,
    pub dynamic_perceus_count: usize,
    pub cow_fallback_count: usize,
    /// Count of statically eliminated heap/struct clones
    pub statically_eliminated_clones: usize,
}

/// Lowering output bundle
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredFunction {
    pub fn_name: String,
    pub ops: Vec<LoweredUpdate>,
    pub stats: LoweringStats,
}

/// Perceus + MVS-2A in-place reuse lowerer
#[derive(Debug, Default)]
pub struct PerceusReuseLowerer {
    next_token_id: u32,
    /// Tracks bindings already moved/consumed within the same function to prevent double moves
    consumed_bindings: BTreeMap<String, u32>,
}

impl PerceusReuseLowerer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Selects the reuse strategy for a single update statement
    pub fn classify(&self, stmt: &HighMirUpdate) -> ReuseStrategy {
        let fact = stmt.fact;
        let base = stmt.target.base_binding();

        // Fall back safely to CoW if the binding was already consumed or is read-only borrowed
        if fact.is_read_only_borrow || self.consumed_bindings.contains_key(base) {
            return ReuseStrategy::CowFallback;
        }

        // 1. MVS-2A static unique ownership: no aliases, non-escaping, last use, and non-RC
        if fact.is_last_use && fact.alias_count == 0 && !fact.is_escaped && !fact.is_rc_backed {
            return ReuseStrategy::StaticInPlace;
        }

        // 2. RC-backed path: Perceus dynamic `refcount == 1` in-place reuse with CoW fallback
        if fact.is_rc_backed {
            return ReuseStrategy::PerceusDynamicReuse;
        }

        // 3. Remaining shared/escaping/non-last-use paths: preserve value semantics via CoW fallback
        ReuseStrategy::CowFallback
    }

    /// Lowers a batch of MIR update statements
    pub fn lower_function(
        &mut self,
        fn_name: impl Into<String>,
        stmts: &[HighMirUpdate],
    ) -> LoweredFunction {
        self.consumed_bindings.clear();
        let mut ops = Vec::with_capacity(stmts.len());
        let mut stats = LoweringStats {
            total_updates: stmts.len(),
            ..LoweringStats::default()
        };

        for stmt in stmts {
            let strategy = self.classify(stmt);
            let reuse_token = match strategy {
                ReuseStrategy::StaticInPlace => {
                    stats.static_inplace_count += 1;
                    stats.statically_eliminated_clones += 1;
                    let base = stmt.target.base_binding();
                    if base != stmt.result_binding {
                        self.consumed_bindings.insert(base.to_owned(), stmt.stmt_id);
                    }
                    Some(self.alloc_token("static_reuse"))
                }
                ReuseStrategy::PerceusDynamicReuse => {
                    stats.dynamic_perceus_count += 1;
                    Some(self.alloc_token("perceus_rc1"))
                }
                ReuseStrategy::CowFallback => {
                    stats.cow_fallback_count += 1;
                    None
                }
            };

            ops.push(LoweredUpdate {
                stmt_id: stmt.stmt_id,
                result_binding: stmt.result_binding.clone(),
                target: stmt.target.clone(),
                op: stmt.op,
                rhs_expr: stmt.rhs_expr.clone(),
                strategy,
                reuse_token,
            });
        }

        LoweredFunction {
            fn_name: fn_name.into(),
            ops,
            stats,
        }
    }

    fn alloc_token(&mut self, prefix: &str) -> String {
        let id = self.next_token_id;
        self.next_token_id += 1;
        format!("__{prefix}_{id}")
    }
}

/// Generates naive full-CoW baseline Rust-0 code before lowering (for differential comparison)
#[must_use]
pub fn emit_naive_cow_rust0(fn_name: &str, stmts: &[HighMirUpdate]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// [BEFORE] Naive CoW Rust-0 for `{fn_name}`");
    for stmt in stmts {
        let base = stmt.target.base_binding();
        let _ = writeln!(out, "let mut {} = {}.clone();", stmt.result_binding, base);
        emit_mutation_line(
            &mut out,
            &stmt.result_binding,
            &stmt.target,
            stmt.op,
            &stmt.rhs_expr,
            "",
        );
    }
    out
}

/// Generates Perceus-optimized Rust-0 code after lowering
#[must_use]
pub fn emit_lowered_rust0(lowered: &LoweredFunction) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// [AFTER] Perceus + MVS-2A Lowered Rust-0 for `{}` (static_inplace={}, dynamic_rc1={}, cow={})",
        lowered.fn_name,
        lowered.stats.static_inplace_count,
        lowered.stats.dynamic_perceus_count,
        lowered.stats.cow_fallback_count
    );

    for op in &lowered.ops {
        let base = op.target.base_binding();
        match op.strategy {
            ReuseStrategy::StaticInPlace => {
                let token = op.reuse_token.as_deref().unwrap_or("__reuse");
                let _ = writeln!(out, "// perceus: {token} (MVS-2A unique move, zero clone)");
                if op.result_binding != base {
                    let _ = writeln!(out, "let mut {} = {};", op.result_binding, base);
                }
                emit_mutation_line(
                    &mut out,
                    &op.result_binding,
                    &op.target,
                    op.op,
                    &op.rhs_expr,
                    "",
                );
            }
            ReuseStrategy::PerceusDynamicReuse => {
                let token = op.reuse_token.as_deref().unwrap_or("__rc1");
                let _ = writeln!(
                    out,
                    "// perceus: {token} (refcount == 1 in-place, else CoW)"
                );
                let _ = writeln!(out, "let mut {} = {};", op.result_binding, base);
                let _ = writeln!(
                    out,
                    "if let Some(__unique_ref) = ::std::rc::Rc::get_mut(&mut {}) {{",
                    op.result_binding
                );
                emit_mutation_line(
                    &mut out,
                    "__unique_ref",
                    &op.target,
                    op.op,
                    &op.rhs_expr,
                    "    ",
                );
                let _ = writeln!(out, "}} else {{");
                let _ = writeln!(
                    out,
                    "    let mut __cow_cloned = (*{}).clone();",
                    op.result_binding
                );
                emit_mutation_line(
                    &mut out,
                    "__cow_cloned",
                    &op.target,
                    op.op,
                    &op.rhs_expr,
                    "    ",
                );
                let _ = writeln!(
                    out,
                    "    {} = ::std::rc::Rc::new(__cow_cloned);",
                    op.result_binding
                );
                let _ = writeln!(out, "}}");
            }
            ReuseStrategy::CowFallback => {
                let _ = writeln!(out, "// perceus: CoW fallback (shared alias preserved)");
                let _ = writeln!(out, "let mut {} = {}.clone();", op.result_binding, base);
                emit_mutation_line(
                    &mut out,
                    &op.result_binding,
                    &op.target,
                    op.op,
                    &op.rhs_expr,
                    "",
                );
            }
        }
    }

    out
}

fn emit_mutation_line(
    out: &mut String,
    receiver: &str,
    target: &UpdateTarget,
    op: UpdateOp,
    rhs: &str,
    indent: &str,
) {
    match target {
        UpdateTarget::StructField { field, .. } => {
            let _ = writeln!(
                out,
                "{indent}{receiver}.{field} {} {rhs};",
                op.rust_symbol()
            );
        }
        UpdateTarget::CollectionEntry { key_expr, .. } => match op {
            UpdateOp::Assign => {
                let _ = writeln!(out, "{indent}{receiver}.try_insert({key_expr}, {rhs})?;");
            }
            UpdateOp::AddAssign => {
                let _ = writeln!(
                    out,
                    "{indent}if let Some(__slot) = {receiver}.get_mut(&{key_expr}) {{ *__slot += {rhs}; }}"
                );
            }
            UpdateOp::SubAssign => {
                let _ = writeln!(
                    out,
                    "{indent}if let Some(__slot) = {receiver}.get_mut(&{key_expr}) {{ *__slot -= {rhs}; }}"
                );
            }
        },
    }
}

/// Runtime Perceus `Rc` in-place reuse helper (matching `PerceusDynamicReuse` emission)
#[inline]
pub fn perceus_rc_update<T: Clone>(
    mut cell: std::rc::Rc<T>,
    mutate: impl FnOnce(&mut T),
) -> std::rc::Rc<T> {
    if let Some(unique_ref) = std::rc::Rc::get_mut(&mut cell) {
        mutate(unique_ref);
        cell
    } else {
        let mut cloned = (*cell).clone();
        mutate(&mut cloned);
        std::rc::Rc::new(cloned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn test_unique_ownership_lowers_to_static_inplace_zero_clone() {
        let stmts = vec![
            HighMirUpdate {
                stmt_id: 1,
                result_binding: "acct_next".to_owned(),
                target: UpdateTarget::StructField {
                    base: "acct".to_owned(),
                    field: "balance".to_owned(),
                },
                op: UpdateOp::AddAssign,
                rhs_expr: "delta".to_owned(),
                fact: Mvs2aBindingFact::unique_owned(),
            },
            HighMirUpdate {
                stmt_id: 2,
                result_binding: "acct_next".to_owned(),
                target: UpdateTarget::StructField {
                    base: "acct_next".to_owned(),
                    field: "nonce".to_owned(),
                },
                op: UpdateOp::Assign,
                rhs_expr: "next_nonce".to_owned(),
                fact: Mvs2aBindingFact::unique_owned(),
            },
        ];

        let mut lowerer = PerceusReuseLowerer::new();
        let lowered = lowerer.lower_function("apply_credit", &stmts);

        assert_eq!(lowered.stats.total_updates, 2);
        assert_eq!(lowered.stats.static_inplace_count, 2);
        assert_eq!(lowered.stats.cow_fallback_count, 0);
        assert_eq!(lowered.stats.statically_eliminated_clones, 2);

        let before_code = emit_naive_cow_rust0("apply_credit", &stmts);
        let after_code = emit_lowered_rust0(&lowered);

        assert!(before_code.contains(".clone()"));
        assert!(!after_code.contains(".clone()"));
        assert!(after_code.contains("acct_next.balance += delta;"));
        assert!(after_code.contains("acct_next.nonce = next_nonce;"));
    }

    #[test]
    fn test_shared_and_rc_paths_ir_and_rust0_diff() {
        let stmts = vec![
            // 1. Shared aliased struct: must fall back to CoW
            HighMirUpdate {
                stmt_id: 10,
                result_binding: "ledger_v2".to_owned(),
                target: UpdateTarget::StructField {
                    base: "ledger_v1".to_owned(),
                    field: "total_fee".to_owned(),
                },
                op: UpdateOp::SubAssign,
                rhs_expr: "rebate".to_owned(),
                fact: Mvs2aBindingFact::statically_aliased(2),
            },
            // 2. Rc-backed collection: emits Perceus refcount == 1 dynamic reuse branch
            HighMirUpdate {
                stmt_id: 11,
                result_binding: "balances_next".to_owned(),
                target: UpdateTarget::CollectionEntry {
                    base: "balances".to_owned(),
                    key_expr: "account_id".to_owned(),
                },
                op: UpdateOp::AddAssign,
                rhs_expr: "amount".to_owned(),
                fact: Mvs2aBindingFact::rc_shared(true),
            },
            // 3. Read-only borrowed collection: forced CoW
            HighMirUpdate {
                stmt_id: 12,
                result_binding: "snapshot_copy".to_owned(),
                target: UpdateTarget::CollectionEntry {
                    base: "readonly_map".to_owned(),
                    key_expr: "k".to_owned(),
                },
                op: UpdateOp::Assign,
                rhs_expr: "v".to_owned(),
                fact: Mvs2aBindingFact::read_only_borrow(),
            },
        ];

        let mut lowerer = PerceusReuseLowerer::new();
        let lowered = lowerer.lower_function("settle_batch", &stmts);

        assert_eq!(lowered.ops[0].strategy, ReuseStrategy::CowFallback);
        assert_eq!(lowered.ops[1].strategy, ReuseStrategy::PerceusDynamicReuse);
        assert_eq!(lowered.ops[2].strategy, ReuseStrategy::CowFallback);

        assert_eq!(lowered.stats.dynamic_perceus_count, 1);
        assert_eq!(lowered.stats.cow_fallback_count, 2);

        let after_code = emit_lowered_rust0(&lowered);
        assert!(after_code.contains("let mut ledger_v2 = ledger_v1.clone();"));
        assert!(after_code.contains("Rc::get_mut(&mut balances_next)"));
        assert!(after_code.contains("let mut __cow_cloned = (*balances_next).clone();"));
        assert!(after_code.contains("snapshot_copy.try_insert(k, v)?;"));
    }

    #[test]
    fn test_perceus_rc_runtime_pointer_reuse_vs_cow_isolation() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct Account {
            balance: i64,
            nonce: u64,
        }

        // Path A: refcount == 1 -> in-place reuse, heap pointer address stays identical
        let unique = Rc::new(Account {
            balance: 100,
            nonce: 1,
        });
        let ptr_before = Rc::as_ptr(&unique);
        let updated_unique = perceus_rc_update(unique, |acc| {
            acc.balance += 50;
            acc.nonce = 2;
        });
        let ptr_after = Rc::as_ptr(&updated_unique);
        assert_eq!(
            ptr_before, ptr_after,
            "refcount == 1 must reuse the same heap allocation in place"
        );
        assert_eq!(
            *updated_unique,
            Account {
                balance: 150,
                nonce: 2
            }
        );

        // Path B: refcount == 2 -> automatic CoW fallback; original handle unchanged and new allocation distinct
        let shared_a = Rc::clone(&updated_unique);
        let ptr_shared = Rc::as_ptr(&shared_a);
        let updated_cow = perceus_rc_update(shared_a, |acc| {
            acc.balance -= 30;
        });
        assert_ne!(
            ptr_shared,
            Rc::as_ptr(&updated_cow),
            "shared path must fall back to a fresh CoW allocation"
        );
        assert_eq!(
            updated_unique.balance, 150,
            "original shared reference value semantics must remain intact"
        );
        assert_eq!(updated_cow.balance, 120);
    }
}
