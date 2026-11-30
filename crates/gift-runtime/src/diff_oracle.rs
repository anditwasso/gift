//! Bit-exact differential equivalence oracle and deterministic `ddmin`
//! counterexample minimizer (`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`
//! §2.2 `#45`).
//!
//! Compares observable execution outcomes (`exit_code` and `stdout`) bit-for-bit
//! across unoptimized [`UpqVm`] execution, optimized [`UpqVm`] execution, and an
//! optional third external native lane (e.g., ELF64 or `rustc -O3`). Any
//! counterexample triggering a divergence can be shrunk deterministically to a
//! 1-minimal witness via [`ddmin_minimize`].
//!
//! Zero external crates (`std` + `gift-ir` only), `#![forbid(unsafe_code)]`,
//! and zero non-deterministic hashing.

use gift_ir::module::UpqModule;

use crate::vm::{UpqVm, VmError, VmRunResult};

/// Default deterministic upper bound on refinement iterations in [`ddmin_minimize`].
pub const DDMIN_MAX_ITERATIONS: usize = 4_096;

/// Observable outcome captured from a single execution lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleOutcome {
    /// Entry-function return value or process exit code.
    pub exit_code: i64,
    /// Captured deterministic standard output.
    pub stdout: String,
    /// Number of VM instructions executed (or `0` for external native lanes).
    pub step_count: u64,
}

impl OracleOutcome {
    /// Constructs a new [`OracleOutcome`].
    #[must_use]
    pub fn new(exit_code: i64, stdout: impl Into<String>, step_count: u64) -> Self {
        Self {
            exit_code,
            stdout: stdout.into(),
            step_count,
        }
    }

    /// Returns `true` iff `self` and `other` match bit-for-bit on `exit_code`
    /// and `stdout` (independent of `step_count`).
    #[must_use]
    pub fn bit_exact_eq(&self, other: &Self) -> bool {
        self.exit_code == other.exit_code && self.stdout == other.stdout
    }
}

impl From<VmRunResult> for OracleOutcome {
    fn from(result: VmRunResult) -> Self {
        Self {
            exit_code: result.exit_value,
            stdout: result.stdout,
            step_count: result.steps,
        }
    }
}

/// Result of a 2-way (`unopt` vs `opt`) or 3-way (`unopt` vs `opt` vs `external`)
/// bit-exact differential equivalence check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferentialReport {
    /// Outcome of the unoptimized reference lane.
    pub unopt: OracleOutcome,
    /// Outcome of the optimized lane.
    pub opt: OracleOutcome,
    /// Optional outcome of an external native (ELF64 / `rustc -O3`) lane.
    pub external: Option<OracleOutcome>,
    /// `true` iff all active lanes match bit-for-bit on `exit_code` and `stdout`.
    pub bit_exact_match: bool,
    /// Human-readable diagnostic describing every detected lane divergence, or
    /// `None` when `bit_exact_match` is `true`.
    pub mismatch_reason: Option<String>,
}

/// Compares observable outcomes bit-for-bit on `exit_code` and `stdout` across
/// all supplied execution lanes:
/// - 2-way: in-process VM `unopt` vs `opt`
/// - 3-way: in-process VM `unopt` vs `opt` vs an external native lane (`ELF64`
///   or `rustc -O3`) when `external` is `Some`.
#[must_use]
pub fn compare_outcomes(
    unopt: &OracleOutcome,
    opt: &OracleOutcome,
    external: Option<&OracleOutcome>,
) -> DifferentialReport {
    let mut reasons: Vec<String> = Vec::new();

    if unopt.exit_code != opt.exit_code {
        reasons.push(format!(
            "unopt vs opt exit_code mismatch: unopt={}, opt={}",
            unopt.exit_code, opt.exit_code
        ));
    }
    if unopt.stdout != opt.stdout {
        reasons.push(format!(
            "unopt vs opt stdout mismatch: unopt={:?}, opt={:?}",
            unopt.stdout, opt.stdout
        ));
    }

    if let Some(ext) = external {
        if unopt.exit_code != ext.exit_code {
            reasons.push(format!(
                "unopt vs external exit_code mismatch: unopt={}, external={}",
                unopt.exit_code, ext.exit_code
            ));
        }
        if unopt.stdout != ext.stdout {
            reasons.push(format!(
                "unopt vs external stdout mismatch: unopt={:?}, external={:?}",
                unopt.stdout, ext.stdout
            ));
        }
    }

    let bit_exact_match = reasons.is_empty();
    let mismatch_reason = if bit_exact_match {
        None
    } else {
        Some(reasons.join("; "))
    };

    DifferentialReport {
        unopt: unopt.clone(),
        opt: opt.clone(),
        external: external.cloned(),
        bit_exact_match,
        mismatch_reason,
    }
}

/// Runs `entry` in `module` unoptimized on [`UpqVm`], clones `module`, applies
/// `optimize_fn` to the clone, runs `entry` on the optimized clone, and
/// compares both outcomes bit-for-bit.
///
/// # Errors
///
/// Propagates any [`VmError`] returned by [`UpqVm::run_function`] (including
/// [`VmError::EntryNotFound`] if `entry` is absent before or after optimization).
pub fn run_vm_differential(
    module: &UpqModule,
    optimize_fn: impl Fn(&mut UpqModule),
    entry: &str,
    args: &[i64],
    max_steps: u64,
) -> Result<DifferentialReport, VmError> {
    let vm = UpqVm::new().with_max_steps(max_steps);

    let unopt_fn_id = module
        .find_fn_by_name(entry)
        .ok_or(VmError::EntryNotFound)?
        .fn_def_id;
    let unopt_outcome = OracleOutcome::from(vm.run_function(module, unopt_fn_id, args)?);

    let mut opt_module = module.clone();
    optimize_fn(&mut opt_module);

    let opt_fn_id = opt_module
        .find_fn_by_name(entry)
        .ok_or(VmError::EntryNotFound)?
        .fn_def_id;
    let opt_outcome = OracleOutcome::from(vm.run_function(&opt_module, opt_fn_id, args)?);

    Ok(compare_outcomes(&unopt_outcome, &opt_outcome, None))
}

/// Deterministic Zeller & Hildebrandt delta-debugging (`ddmin`) counterexample
/// minimizer.
///
/// Given an input slice `items` and a deterministic failure predicate `fails`,
/// shrinks `items` to a 1-minimal failing subsequence (removing any single
/// element causes `fails` to return `false`), bounded by
/// [`DDMIN_MAX_ITERATIONS`].
///
/// If `items` is empty or `fails(items)` is `false`, returns `items.to_vec()`.
/// If `fails(&[])` is `true`, returns an empty `Vec`.
#[must_use]
pub fn ddmin_minimize<T: Clone>(items: &[T], fails: impl Fn(&[T]) -> bool) -> Vec<T> {
    ddmin_minimize_bounded(items, fails, DDMIN_MAX_ITERATIONS)
}

/// Bounded variant of [`ddmin_minimize`] with an explicit iteration cap.
#[must_use]
pub fn ddmin_minimize_bounded<T: Clone>(
    items: &[T],
    fails: impl Fn(&[T]) -> bool,
    max_iterations: usize,
) -> Vec<T> {
    if items.is_empty() || !fails(items) {
        return items.to_vec();
    }
    if fails(&[]) {
        return Vec::new();
    }
    if items.len() == 1 {
        return items.to_vec();
    }

    let mut current: Vec<T> = items.to_vec();
    let mut granularity: usize = 2;
    let mut iterations: usize = 0;

    while current.len() >= 2 && iterations < max_iterations {
        iterations += 1;
        let len = current.len();
        let n = granularity.min(len);
        let chunks = partition_ranges(len, n);

        let mut reduced = false;

        // Phase 1: check whether any single subset still reproduces the failure.
        for &(start, end) in &chunks {
            let subset = &current[start..end];
            if fails(subset) {
                current = subset.to_vec();
                granularity = 2;
                reduced = true;
                break;
            }
        }

        // Phase 2: check complements (for n == 2, complements equal the subsets
        // already checked in Phase 1).
        if !reduced && n > 2 {
            for &(start, end) in &chunks {
                let mut complement = Vec::with_capacity(len - (end - start));
                complement.extend_from_slice(&current[..start]);
                complement.extend_from_slice(&current[end..]);
                if fails(&complement) {
                    current = complement;
                    granularity = (n - 1).max(2);
                    reduced = true;
                    break;
                }
            }
        }

        // Phase 3: increase granularity or stop once 1-minimality is reached.
        if !reduced {
            if n >= current.len() {
                break;
            }
            granularity = n.saturating_mul(2).min(current.len());
        }
    }

    current
}

/// Partitions `0..len` into `n` contiguous, non-empty, balanced half-open
/// `(start, end)` ranges.
fn partition_ranges(len: usize, n: usize) -> Vec<(usize, usize)> {
    if n == 0 || len == 0 {
        return Vec::new();
    }
    let base = len / n;
    let rem = len % n;
    let mut ranges = Vec::with_capacity(n);
    let mut start = 0;
    for i in 0..n {
        let width = base + usize::from(i < rem);
        let end = start + width;
        ranges.push((start, end));
        start = end;
    }
    ranges
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
    use gift_ir::opt::optimize_module;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
    };

    use super::{
        OracleOutcome, compare_outcomes, ddmin_minimize, ddmin_minimize_bounded,
        run_vm_differential,
    };
    use crate::vm::VmError;

    fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        let is_pure = !matches!(op, OpCode::Return | OpCode::Call);
        let flags = if is_pure {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        } else {
            NodeFlags::EMPTY
        };
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            flags,
            a,
            b,
            c,
        )
    }

    fn ext_node(op: OpCode, offset: u32, len: u32, aux_c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
            ),
            NodeFlags::EMPTY,
            offset,
            len,
            aux_c,
        )
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u64::from_ne_bytes(val.to_ne_bytes()),
            0,
        )
    }

    fn make_sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    /// Builds `compute(x)` which computes `(x + 0) * 1 + (10 + 25 - 5)` alongside
    /// dead arithmetic, prints the result via `print_i64`, and returns it.
    fn build_sample_module() -> UpqModule {
        const FN_COMPUTE: u64 = 1;
        const FN_PRINT: u64 = 2;
        const FN_PRINT_U32: u32 = 2;

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let px = b.emit(inline_node(OpCode::Param, 0, 0, 0), TY_I64, DebugSpan::DUMMY);
        let c0 = b.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let c1 = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let c10 = b.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c25 = b.emit(const_i64(25), TY_I64, DebugSpan::DUMMY);
        let c5 = b.emit(const_i64(5), TY_I64, DebugSpan::DUMMY);
        let c99 = b.emit(const_i64(99), TY_I64, DebugSpan::DUMMY);

        // Dead expression eligible for DCE.
        let _dead = b.emit(
            inline_node(OpCode::IMul, c99.raw(), c5.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // Algebraic identities + constant folding: (x + 0) * 1 + ((10 + 25) - 5) == x + 30.
        let x_plus_0 = b.emit(
            inline_node(OpCode::IAdd, px.raw(), c0.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let x_mul_1 = b.emit(
            inline_node(OpCode::IMul, x_plus_0.raw(), c1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let folded_add = b.emit(
            inline_node(OpCode::IAdd, c10.raw(), c25.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let folded_sub = b.emit(
            inline_node(OpCode::ISub, folded_add.raw(), c5.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let result = b.emit(
            inline_node(OpCode::IAdd, x_mul_1.raw(), folded_sub.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );

        let (pr_off, pr_len) = b.push_ext_operands(&[result.raw()]);
        b.emit(
            ext_node(OpCode::Call, FN_PRINT_U32, pr_off, pr_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.emit(
            inline_node(OpCode::Return, result.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut module = UpqModule::new("diff_oracle_sample");
        module.fn_sigs.push(make_sig(FN_COMPUTE, "compute", 1));
        module.fn_sigs.push(make_sig(FN_PRINT, "print_i64", 1));
        module.functions.push(b.finish(FN_COMPUTE, 1));
        module.entry_fn_id = Some(FN_COMPUTE);
        module
    }

    #[test]
    fn compare_outcomes_two_way_and_three_way_bit_exact_match() {
        let unopt = OracleOutcome::new(42, "hello\n42\n", 120);
        let opt = OracleOutcome::new(42, "hello\n42\n", 37);
        let ext = OracleOutcome::new(42, "hello\n42\n", 0);

        let two_way = compare_outcomes(&unopt, &opt, None);
        assert!(two_way.bit_exact_match);
        assert!(two_way.mismatch_reason.is_none());
        assert!(two_way.external.is_none());
        assert!(two_way.unopt.bit_exact_eq(&two_way.opt));

        let three_way = compare_outcomes(&unopt, &opt, Some(&ext));
        assert!(three_way.bit_exact_match);
        assert!(three_way.mismatch_reason.is_none());
        assert_eq!(three_way.external, Some(ext));
    }

    #[test]
    fn compare_outcomes_detects_two_way_and_three_way_divergences() {
        let unopt = OracleOutcome::new(42, "42\n", 50);
        let bad_exit = OracleOutcome::new(43, "42\n", 20);
        let r1 = compare_outcomes(&unopt, &bad_exit, None);
        assert!(!r1.bit_exact_match);
        let reason1 = r1.mismatch_reason.as_deref().unwrap_or("");
        assert!(reason1.contains("unopt vs opt exit_code mismatch"));

        let bad_stdout = OracleOutcome::new(42, "43\n", 20);
        let r2 = compare_outcomes(&unopt, &bad_stdout, None);
        assert!(!r2.bit_exact_match);
        let reason2 = r2.mismatch_reason.as_deref().unwrap_or("");
        assert!(reason2.contains("unopt vs opt stdout mismatch"));

        // 3-way: VM unopt and opt agree, but external native lane diverges.
        let opt_ok = OracleOutcome::new(42, "42\n", 18);
        let bad_ext = OracleOutcome::new(99, "99\n", 0);
        let r3 = compare_outcomes(&unopt, &opt_ok, Some(&bad_ext));
        assert!(!r3.bit_exact_match);
        let reason3 = r3.mismatch_reason.as_deref().unwrap_or("");
        assert!(reason3.contains("unopt vs external exit_code mismatch"));
        assert!(reason3.contains("unopt vs external stdout mismatch"));
    }

    #[test]
    fn run_vm_differential_bit_exact_match_with_gift_ir_optimizer() {
        let module = build_sample_module();
        let report = run_vm_differential(
            &module,
            |m| {
                let _ = optimize_module(m);
            },
            "compute",
            &[12],
            10_000,
        )
        .expect("differential VM run failed");

        assert!(report.bit_exact_match);
        assert!(report.mismatch_reason.is_none());
        assert_eq!(report.unopt.exit_code, 42);
        assert_eq!(report.opt.exit_code, 42);
        assert_eq!(report.unopt.stdout, "42\n");
        assert_eq!(report.opt.stdout, "42\n");
        assert!(report.unopt.step_count > 0);
        assert!(report.opt.step_count > 0);
    }

    #[test]
    fn run_vm_differential_detects_intentional_miscompilation() {
        let module = build_sample_module();
        let report = run_vm_differential(
            &module,
            |m| {
                // Deliberately corrupt constant 25 -> 26 to simulate a miscompilation.
                if let Some(func) = m.functions.first_mut() {
                    for node in &mut func.nodes {
                        if node.opcode() == Some(OpCode::ConstInt) && node.imm64() == Some(25) {
                            *node = const_i64(26);
                        }
                    }
                }
            },
            "compute",
            &[12],
            10_000,
        )
        .expect("differential VM run with injected bug failed");

        assert!(!report.bit_exact_match);
        assert_eq!(report.unopt.exit_code, 42);
        assert_eq!(report.opt.exit_code, 43);
        assert_eq!(report.unopt.stdout, "42\n");
        assert_eq!(report.opt.stdout, "43\n");
        let reason = report.mismatch_reason.as_deref().unwrap_or("");
        assert!(reason.contains("exit_code mismatch"));
        assert!(reason.contains("stdout mismatch"));
    }

    #[test]
    fn run_vm_differential_reports_missing_entry() {
        let module = build_sample_module();
        let err = run_vm_differential(&module, |_| {}, "does_not_exist", &[], 1_000);
        assert_eq!(err, Err(VmError::EntryNotFound));
    }

    #[test]
    fn ddmin_minimize_shrinks_32_element_witness_to_minimal_2_elements() {
        let input: Vec<usize> = (0..32).collect();

        // Non-adjacent pair witness.
        let min_pair = ddmin_minimize(&input, |s| s.contains(&5) && s.contains(&27));
        assert_eq!(min_pair, vec![5, 27]);

        // Adjacent pair witness.
        let min_adj = ddmin_minimize(&input, |s| s.contains(&14) && s.contains(&15));
        assert_eq!(min_adj, vec![14, 15]);

        // Boundary pair witness.
        let min_bounds = ddmin_minimize(&input, |s| s.contains(&0) && s.contains(&31));
        assert_eq!(min_bounds, vec![0, 31]);

        // Determinism check: identical repeated invocation produces identical witness.
        let repeat = ddmin_minimize(&input, |s| s.contains(&5) && s.contains(&27));
        assert_eq!(min_pair, repeat);
    }

    #[test]
    fn ddmin_minimize_handles_edge_cases_and_iteration_cap() {
        let empty: Vec<u32> = Vec::new();
        assert_eq!(ddmin_minimize(&empty, |_| true), Vec::<u32>::new());

        let input: Vec<usize> = (0..16).collect();
        // Non-failing predicate returns input unchanged.
        assert_eq!(ddmin_minimize(&input, |_| false), input);

        // Empty-failing predicate shrinks all the way to empty.
        assert_eq!(ddmin_minimize(&input, |_| true), Vec::<usize>::new());

        // Single-element failing input stays 1 element.
        assert_eq!(ddmin_minimize(&[7usize], |s| s.contains(&7)), vec![7usize]);

        // Explicit iteration cap terminates early while preserving failure.
        let bounded = ddmin_minimize_bounded(&input, |s| s.contains(&3) && s.contains(&12), 1);
        assert!(bounded.contains(&3) && bounded.contains(&12));
        assert!(bounded.len() <= input.len());
    }
}
