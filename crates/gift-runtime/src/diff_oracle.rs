// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Bit-exact differential equivalence oracle and deterministic `ddmin`
//! counterexample minimizer (`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md` §2.2 `#45`).

use gift_ir::module::UpqModule;

use crate::vm::{UpqVm, VmError, VmRunResult};

/// Default deterministic upper bound on refinement iterations in [`ddmin_minimize`].
pub const DDMIN_MAX_ITERATIONS: usize = 4_096;

/// Observable outcome captured from a single execution lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleOutcome {
    pub exit_code: i64,
    pub stdout: String,
    pub step_count: u64,
}

impl OracleOutcome {
    /// Creates a new [`OracleOutcome`] from an exit code, stdout capture, and step count.
    #[must_use]
    pub fn new(exit_code: i64, stdout: impl Into<String>, step_count: u64) -> Self {
        Self {
            exit_code,
            stdout: stdout.into(),
            step_count,
        }
    }

    /// Returns `true` if `exit_code` and `stdout` match `other` bit-for-bit.
    #[must_use]
    pub fn bit_exact_eq(&self, other: &Self) -> bool {
        self.exit_code == other.exit_code && self.stdout == other.stdout
    }
}

impl From<VmRunResult> for OracleOutcome {
    fn from(r: VmRunResult) -> Self {
        Self {
            exit_code: r.exit_value,
            stdout: r.stdout,
            step_count: r.steps,
        }
    }
}

/// Result of a 2-way (`unopt` vs `opt`) or 3-way (`unopt` vs `opt` vs `external`) check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferentialReport {
    pub unopt: OracleOutcome,
    pub opt: OracleOutcome,
    pub external: Option<OracleOutcome>,
    pub bit_exact_match: bool,
    pub mismatch_reason: Option<String>,
}

/// Compares observable outcomes bit-for-bit on `exit_code` and `stdout` across active lanes.
#[must_use]
pub fn compare_outcomes(
    unopt: &OracleOutcome,
    opt: &OracleOutcome,
    external: Option<&OracleOutcome>,
) -> DifferentialReport {
    let mut reasons = Vec::new();
    for (label, rhs) in [("opt", Some(opt)), ("external", external)] {
        if let Some(other) = rhs {
            if unopt.exit_code != other.exit_code {
                reasons.push(format!(
                    "unopt vs {label} exit_code mismatch: unopt={}, {label}={}",
                    unopt.exit_code, other.exit_code
                ));
            }
            if unopt.stdout != other.stdout {
                reasons.push(format!(
                    "unopt vs {label} stdout mismatch: unopt={:?}, {label}={:?}",
                    unopt.stdout, other.stdout
                ));
            }
        }
    }
    let bit_exact_match = reasons.is_empty();
    DifferentialReport {
        unopt: unopt.clone(),
        opt: opt.clone(),
        external: external.cloned(),
        bit_exact_match,
        mismatch_reason: (!bit_exact_match).then(|| reasons.join("; ")),
    }
}

/// Runs `entry` unoptimized and after `optimize_fn` on [`UpqVm`], comparing bit-for-bit.
///
/// # Errors
/// Returns [`VmError`] if `entry` is missing from `module` or either VM execution traps or
/// exceeds `max_steps`.
pub fn run_vm_differential(
    module: &UpqModule,
    optimize_fn: impl Fn(&mut UpqModule),
    entry: &str,
    args: &[i64],
    max_steps: u64,
) -> Result<DifferentialReport, VmError> {
    let vm = UpqVm::new().with_max_steps(max_steps);
    let run = |m: &UpqModule| -> Result<OracleOutcome, VmError> {
        let id = m
            .find_fn_by_name(entry)
            .ok_or(VmError::EntryNotFound)?
            .fn_def_id;
        Ok(OracleOutcome::from(vm.run_function(m, id, args)?))
    };
    let unopt_outcome = run(module)?;
    let mut opt_module = module.clone();
    optimize_fn(&mut opt_module);
    let opt_outcome = run(&opt_module)?;
    Ok(compare_outcomes(&unopt_outcome, &opt_outcome, None))
}

/// Deterministic Zeller & Hildebrandt delta-debugging (`ddmin`) counterexample minimizer.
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

    let (mut current, mut granularity, mut iterations) = (items.to_vec(), 2usize, 0usize);
    while current.len() >= 2 && iterations < max_iterations {
        iterations += 1;
        let len = current.len();
        let n = granularity.min(len);
        let chunks = partition_ranges(len, n);

        if let Some(&(s, e)) = chunks.iter().find(|&&(s, e)| fails(&current[s..e])) {
            current = current[s..e].to_vec();
            granularity = 2;
        } else if n > 2
            && let Some(comp) = chunks.iter().find_map(|&(s, e)| {
                let mut c = Vec::with_capacity(len - (e - s));
                c.extend_from_slice(&current[..s]);
                c.extend_from_slice(&current[e..]);
                fails(&c).then_some(c)
            })
        {
            current = comp;
            granularity = (n - 1).max(2);
        } else if n >= len {
            break;
        } else {
            granularity = n.saturating_mul(2).min(len);
        }
    }
    current
}

fn partition_ranges(len: usize, n: usize) -> Vec<(usize, usize)> {
    if n == 0 || len == 0 {
        return Vec::new();
    }
    let (base, rem, mut start) = (len / n, len % n, 0usize);
    (0..n)
        .map(|i| {
            let end = start + base + usize::from(i < rem);
            let r = (start, end);
            start = end;
            r
        })
        .collect()
}

#[cfg(test)]
#[path = "diff_oracle_tests.rs"]
mod tests;
