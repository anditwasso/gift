// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Perceus `refcount == 1` 原地复用降级器（结合 MVS-2A 值语义分析）
//!
//! 职责：
//!
//!   消费前端 MVS-2A 活跃度/别名分析事实（`Mvs2aBindingFact`）；
//!
//!   对 `<-`、`+=`、`-=` 结构体字段与集合条目更新执行 Perceus 复用降级：
//!
//!   静态唯一所有权路径 -> `StaticInPlace`（零克隆、零 RC 检查）；
//!
//!   共享托管（Rc/Arc）路径 -> `PerceusDynamicReuse`（`refcount == 1` 原地复用，否则退化 CoW）；
//!
//!   活跃别名/只读借用路径 -> `CowFallback`（显式克隆写时复制，保护值语义）。
//!
//!   生成降级前后 Rust-0 代码对照与优化统计指标。

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Gift 表面更新操作符
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOp {
    /// `<-` 结构体字段或集合条目覆盖更新
    Assign,
    /// `+=` 原地累加更新
    AddAssign,
    /// `-=` 原地累减更新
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

/// 更新目标类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTarget {
    /// 结构体字段更新：`base.field <op> rhs`
    StructField { base: String, field: String },
    /// 集合条目更新：`base[key] <op> rhs`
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

/// MVS-2A 静态值语义分析事实
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mvs2aBindingFact {
    /// 该绑定在更新点之后是否不再被其他路径读取（末次使用 / 可移动）
    pub is_last_use: bool,
    /// 当前作用域内指向同一逻辑值的活跃别名数量（0 表示静态唯一）
    pub alias_count: usize,
    /// 是否已逃逸至闭包/跨任务/共享容器
    pub is_escaped: bool,
    /// 底层运行时是否采用 `Rc`/`Arc` 共享指针承载
    pub is_rc_backed: bool,
    /// 是否仅为只读借用视图
    pub is_read_only_borrow: bool,
}

impl Mvs2aBindingFact {
    /// 静态唯一所有权路径（无别名、未逃逸、非只读借用）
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

    /// 存在活跃静态别名（更新前必须保留原值语义）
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

    /// 运行时引用计数承载（可能共享，需 Perceus `refcount == 1` 动态判定）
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

    /// 只读借用（不可原地修改，必须退化为 CoW）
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

/// 降级前高层 MIR 语句
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighMirUpdate {
    pub stmt_id: u32,
    pub result_binding: String,
    pub target: UpdateTarget,
    pub op: UpdateOp,
    pub rhs_expr: String,
    pub fact: Mvs2aBindingFact,
}

/// 降级后的 Perceus 复用策略
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuseStrategy {
    /// 静态唯一所有权：零开销直接原地修改（无克隆、无 RC 检查）
    StaticInPlace,
    /// Perceus 动态复用：检查 `refcount == 1`，唯一时原地复用，否则退化 CoW
    PerceusDynamicReuse,
    /// 强制写时复制：克隆后修改，保护共享别名的值语义
    CowFallback,
}

/// 降级后低层 IR 指令
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredUpdate {
    pub stmt_id: u32,
    pub result_binding: String,
    pub target: UpdateTarget,
    pub op: UpdateOp,
    pub rhs_expr: String,
    pub strategy: ReuseStrategy,
    /// Perceus 复用令牌标识（仅在原地复用路径分配）
    pub reuse_token: Option<String>,
}

/// 降级统计摘要
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoweringStats {
    pub total_updates: usize,
    pub static_inplace_count: usize,
    pub dynamic_perceus_count: usize,
    pub cow_fallback_count: usize,
    /// 静态消除的堆/结构体克隆次数
    pub statically_eliminated_clones: usize,
}

/// 降级结果包
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredFunction {
    pub fn_name: String,
    pub ops: Vec<LoweredUpdate>,
    pub stats: LoweringStats,
}

/// Perceus + MVS-2A 原地复用降级器
#[derive(Debug, Default)]
pub struct PerceusReuseLowerer {
    next_token_id: u32,
    /// 可选：记录同一函数内已经被消费移动的绑定，防止重复移动违背值语义
    consumed_bindings: BTreeMap<String, u32>,
}

impl PerceusReuseLowerer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 判定单条更新语句的复用策略
    pub fn classify(&self, stmt: &HighMirUpdate) -> ReuseStrategy {
        let fact = stmt.fact;
        let base = stmt.target.base_binding();

        // 若原绑定已被更早语句消费或为只读借用，安全退化为 CoW
        if fact.is_read_only_borrow || self.consumed_bindings.contains_key(base) {
            return ReuseStrategy::CowFallback;
        }

        // 1. MVS-2A 静态唯一所有权：无别名、未逃逸、末次使用且非 RC 共享
        if fact.is_last_use && fact.alias_count == 0 && !fact.is_escaped && !fact.is_rc_backed {
            return ReuseStrategy::StaticInPlace;
        }

        // 2. RC 承载路径：走 Perceus `refcount == 1` 动态原地复用 + CoW 退化
        if fact.is_rc_backed {
            return ReuseStrategy::PerceusDynamicReuse;
        }

        // 3. 其余共享/逃逸/非末次使用路径：严格保值语义，退化 CoW
        ReuseStrategy::CowFallback
    }

    /// 降级整组 MIR 更新语句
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

/// 生成降级前的朴素全 CoW Rust-0 基线代码（用于对比验证）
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

/// 生成降级后的 Perceus 优化 Rust-0 代码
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

/// 运行时 Perceus `Rc` 原地复用辅助原语（对应 `PerceusDynamicReuse` 生成逻辑）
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
            // 1. 共享别名结构体：必须退化为 CoW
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
            // 2. Rc 承载集合：生成 Perceus refcount == 1 动态复用分支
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
            // 3. 只读借用集合：强制 CoW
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

        // 路径 A：refcount == 1 -> 原地复用，堆指针地址保持一致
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
        assert_eq!(ptr_before, ptr_after, "refcount == 1 必须原地复用同一堆块");
        assert_eq!(
            *updated_unique,
            Account {
                balance: 150,
                nonce: 2
            }
        );

        // 路径 B：refcount == 2 -> 自动退化 CoW，原句柄值不变且新句柄地址不同
        let shared_a = Rc::clone(&updated_unique);
        let ptr_shared = Rc::as_ptr(&shared_a);
        let updated_cow = perceus_rc_update(shared_a, |acc| {
            acc.balance -= 30;
        });
        assert_ne!(
            ptr_shared,
            Rc::as_ptr(&updated_cow),
            "共享路径必须退化为 CoW 新分配"
        );
        assert_eq!(updated_unique.balance, 150, "原共享引用值语义不得被破坏");
        assert_eq!(updated_cow.balance, 120);
    }
}
