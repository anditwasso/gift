// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Incremental Salsa + `GFI1` 4-Hash Early-Cutoff Bridge for the 6-Stage Single-Spine
//! Workspace Compiler.
//!
//! Connects [`crate::spine_driver::spine_check_workspace`] and
//! [`crate::spine_stage1_cst_hir::SourceFile`] directly with
//! [`crate::salsa_incremental_engine::IncrementalDb`] so multi-file `.gift` workspaces:
//!
//!   Perform full workspace verification on cold builds,
//!
//!   Detect body-only edits via `GFI1` 4-hash `(ast_hash, sig_hash, effect_hash, proof_hash)`
//!   fingerprinting and record downstream dependents as early-cutoff cache hits,
//!
//!   Invalidate and recheck transitive downstream modules whenever a public signature,
//!   effect row, proof specification, or module declaration changes, and
//!
//!   Propagate proof-level [`crate::spine_driver::UnifiedDiagnostic`] errors without
//!   corrupting the last-known-good incremental session state.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing modules in `gift-v1-frontend`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` / `VecDeque` collections
//!
//!   Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::salsa_incremental_engine::{IncrementalDb, InterfaceHashes};
use crate::spine_driver::{SpineCheckReport, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::SourceFile;

/// Result of a single incremental workspace check over the 6-stage compiler spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineIncrementalRun {
    /// Unified Stages 1-5 verification report for the workspace.
    pub check_report: SpineCheckReport,
    /// Deterministically sorted file paths that required recompilation/rechecking.
    pub modules_rechecked: Vec<String>,
    /// Deterministically sorted downstream file paths shielded by `GFI1` early cutoff.
    pub modules_early_cutoff: Vec<String>,
    /// Per-file `GFI1` 4-hash interface digest strings keyed by source path.
    pub gfi1_digests: BTreeMap<String, String>,
}

/// Stateful incremental compilation session bridging `IncrementalDb` (`GFI1` 4-hash early cutoff)
/// with the 6-stage single-spine workspace checker (`spine_check_workspace`).
#[derive(Debug, Clone, Default)]
pub struct SpineIncrementalSession {
    db: IncrementalDb,
    last_report: Option<SpineCheckReport>,
}

impl SpineIncrementalSession {
    /// Creates a fresh incremental workspace compilation session.
    pub fn new() -> Self {
        Self {
            db: IncrementalDb::new(),
            last_report: None,
        }
    }

    /// Returns a read-only reference to the underlying `GFI1` incremental database.
    pub fn db(&self) -> &IncrementalDb {
        &self.db
    }

    /// Returns the last successfully verified workspace [`SpineCheckReport`], if any.
    pub fn last_report(&self) -> Option<&SpineCheckReport> {
        self.last_report.as_ref()
    }

    /// Returns the cumulative compile count recorded for `path`.
    pub fn compile_count(&self, path: &str) -> u64 {
        self.db.compile_count(path)
    }

    /// Returns the current `GFI1` 4-hash [`InterfaceHashes`] for `path`, if tracked.
    pub fn gfi1_hashes(&self, path: &str) -> Option<InterfaceHashes> {
        self.db.get_file(path).map(|rev| rev.hashes)
    }

    /// Incrementally checks a multi-file `.gift` workspace using `GFI1` 4-hash early cutoff.
    ///
    /// - Cold build: all modules are checked and recorded in `modules_rechecked`.
    /// - Warm no-op: returns the cached [`SpineCheckReport`] with empty `modules_rechecked`
    ///   and `modules_early_cutoff`.
    /// - Warm body-only edit: only the edited module is recorded in `modules_rechecked`,
    ///   while unchanged downstream dependents are recorded in `modules_early_cutoff`.
    /// - Interface / signature / effect / spec edit or file removal: invalidates and
    ///   rechecks the affected module(s) and all transitive downstream dependents.
    /// - Diagnostic failure: returns `Err(diagnostics)` without mutating the last-known-good
    ///   session state.
    pub fn check_workspace_incremental(
        &mut self,
        files: &[SourceFile],
    ) -> Result<SpineIncrementalRun, Vec<UnifiedDiagnostic>> {
        // Stage mutations on a cloned database so invalid edits never corrupt
        // the last-known-good incremental snapshot.
        let mut next_db = self.db.clone();
        let current_paths: BTreeSet<String> = files.iter().map(|f| f.path.clone()).collect();

        let mut rechecked: BTreeSet<String> = BTreeSet::new();
        let mut early_cutoff_candidates: BTreeSet<String> = BTreeSet::new();

        // 1. Handle any files removed since the previous successful check.
        let removed_paths: Vec<String> = self
            .db
            .files()
            .keys()
            .filter(|existing| !current_paths.contains(*existing))
            .cloned()
            .collect();

        for removed in &removed_paths {
            let dotted_deps = transitive_dependents_with_dotted_imports(&next_db, removed);
            let stats = next_db.remove_file(removed);
            if stats.recompiled > 0 {
                for dep in next_db.last_recompiled() {
                    if current_paths.contains(dep) {
                        rechecked.insert(dep.clone());
                    }
                }
            }
            for dep in dotted_deps {
                if current_paths.contains(&dep) {
                    rechecked.insert(dep);
                }
            }
        }

        // 2. Apply file updates in deterministic path order and classify early cutoffs
        //    vs. full downstream invalidations.
        let mut ordered_files: BTreeMap<String, &str> = BTreeMap::new();
        for file in files {
            ordered_files.insert(file.path.clone(), file.content.as_str());
        }

        let mut early_cutoff_sources: Vec<String> = Vec::new();
        let mut full_invalidation_sources: Vec<String> = Vec::new();

        for (path, content) in &ordered_files {
            let existed_before = self.db.get_file(path).is_some();
            let stats = next_db.set_file(path, content);

            if stats.recompiled == 0 && stats.early_cutoffs == 0 {
                continue;
            }

            if existed_before && stats.early_cutoffs > 0 {
                rechecked.insert(path.clone());
                early_cutoff_sources.push(path.clone());
            } else {
                rechecked.insert(path.clone());
                for item in next_db.last_recompiled() {
                    if current_paths.contains(item) {
                        rechecked.insert(item.clone());
                    }
                }
                full_invalidation_sources.push(path.clone());
            }
        }

        // Resolve transitive downstream graphs after all files in the snapshot are loaded
        // into `next_db` so reverse dependencies reflect the complete workspace topology.
        for source_path in &full_invalidation_sources {
            for dep in transitive_dependents_with_dotted_imports(&next_db, source_path) {
                if current_paths.contains(&dep) {
                    rechecked.insert(dep);
                }
            }
        }

        for source_path in &early_cutoff_sources {
            for dep in transitive_dependents_with_dotted_imports(&next_db, source_path) {
                if current_paths.contains(&dep) {
                    early_cutoff_candidates.insert(dep);
                }
            }
        }

        // A downstream module is only an early cutoff if it was not itself edited or
        // invalidated by another module's interface change.
        let modules_early_cutoff: Vec<String> = early_cutoff_candidates
            .difference(&rechecked)
            .cloned()
            .collect();
        let modules_rechecked: Vec<String> = rechecked.into_iter().collect();

        // 3. Reuse the cached workspace report on a pure cache hit; otherwise run
        //    the 6-stage single-spine workspace checker (Stages 1-5).
        let check_report = match &self.last_report {
            Some(cached) if modules_rechecked.is_empty() && removed_paths.is_empty() => {
                cached.clone()
            }
            _ => {
                crate::spine_workspace_compiler::compile_workspace_spine("incremental_ws", files)?
                    .check_report
            }
        };

        // 4. Collect canonical `GFI1` 4-hash digests for every tracked file.
        let mut gfi1_digests: BTreeMap<String, String> = BTreeMap::new();
        for path in ordered_files.keys() {
            if let Some(rev) = next_db.get_file(path) {
                gfi1_digests.insert(path.clone(), format_gfi1_digest(&rev.hashes));
            }
        }

        // 5. Commit the verified incremental state.
        self.db = next_db;
        self.last_report = Some(check_report.clone());

        Ok(SpineIncrementalRun {
            check_report,
            modules_rechecked,
            modules_early_cutoff,
            gfi1_digests,
        })
    }
}

/// Formats a canonical `GFI1` 4-hash digest string for a single file's [`InterfaceHashes`].
fn format_gfi1_digest(hashes: &InterfaceHashes) -> String {
    format!(
        "GFI1:ast={:016x}:sig={:016x}:eff={:016x}:prf={:016x}:fp={:016x}",
        hashes.ast_hash,
        hashes.sig_hash,
        hashes.effect_hash,
        hashes.proof_hash,
        hashes.gfi1_interface_fingerprint(),
    )
}

/// Extracts a Gift `module <path>;` declaration from source text, ignoring line comments.
fn extract_declared_module(source: &str) -> Option<String> {
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let name = rest
                .split([';', '{', ' '])
                .next()
                .map(str::trim)
                .unwrap_or("");
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Computes all transitive dependent file paths for `target_path`, combining
/// [`IncrementalDb`]'s built-in reverse dependency graph with Gift dotted-path
/// imports (`use core.math;` and `use core.math.symbol;`).
fn transitive_dependents_with_dotted_imports(
    db: &IncrementalDb,
    target_path: &str,
) -> BTreeSet<String> {
    let mut visited: BTreeSet<String> = db.transitive_dependents(target_path).into_iter().collect();

    let mut declared_by_path: BTreeMap<String, String> = BTreeMap::new();
    for (path, rev) in db.files() {
        if let Some(mod_name) = extract_declared_module(&rev.source) {
            declared_by_path.insert(path.clone(), mod_name);
        }
    }

    let mut reverse_dotted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (importer_path, rev) in db.files() {
        for imp in &rev.imports {
            for (cand_path, cand_mod) in &declared_by_path {
                if cand_path == importer_path {
                    continue;
                }
                let matches_dotted = imp == cand_mod
                    || imp
                        .strip_prefix(cand_mod.as_str())
                        .is_some_and(|rest| rest.starts_with('.'));
                if matches_dotted {
                    reverse_dotted
                        .entry(cand_path.clone())
                        .or_default()
                        .insert(importer_path.clone());
                }
            }
        }
    }

    let mut queue: VecDeque<String> = VecDeque::new();
    queue.push_back(target_path.to_string());
    for dep in &visited {
        queue.push_back(dep.clone());
    }

    while let Some(current) = queue.pop_front() {
        for dep in db.direct_dependents(&current) {
            if dep != target_path && visited.insert(dep.clone()) {
                queue.push_back(dep);
            }
        }
        if let Some(dotted_deps) = reverse_dotted.get(&current) {
            for dep in dotted_deps {
                if dep != target_path && visited.insert(dep.clone()) {
                    queue.push_back(dep.clone());
                }
            }
        }
    }

    visited
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR;

    fn sample_workspace(math_src: &str) -> Vec<SourceFile> {
        vec![
            SourceFile {
                path: "src/math.gift".to_string(),
                content: math_src.to_string(),
            },
            SourceFile {
                path: "src/ledger.gift".to_string(),
                content: r#"
module core.ledger;

use core.math;

pub fn settle(amount: Int, fee: Int) -> Int {
    amount -? fee
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app.main;

use core.ledger;

pub fn main() -> Int {
    let base = 100;
    base +? 25
}
"#
                .to_string(),
            },
        ]
    }

    const MATH_V1: &str = r#"
module core.math;

pub fn add_fee(a: Int, b: Int) -> Int {
    a +? b
}
"#;

    const MATH_V2_BODY_ONLY: &str = r#"
module core.math;

pub fn add_fee(a: Int, b: Int) -> Int {
    let subtotal = a +? b;
    subtotal +? 0
}
"#;

    const MATH_V3_SIG_CHANGE: &str = r#"
module core.math;

pub fn add_fee(a: Int, b: Int, bonus: Int) -> Int {
    let subtotal = a +? b;
    subtotal +? bonus
}
"#;

    #[test]
    fn test_cold_build_checks_all_modules() {
        let mut session = SpineIncrementalSession::new();
        let files = sample_workspace(MATH_V1);

        let run = session
            .check_workspace_incremental(&files)
            .expect("cold workspace check must succeed");

        assert_eq!(run.check_report.module_count, 3);
        assert!(run.check_report.stages_passed.len() >= 4);
        assert_eq!(
            run.modules_rechecked,
            vec![
                "src/app.gift".to_string(),
                "src/ledger.gift".to_string(),
                "src/math.gift".to_string(),
            ]
        );
        assert!(
            run.modules_early_cutoff.is_empty(),
            "cold build should have zero early cutoffs"
        );
        assert_eq!(run.gfi1_digests.len(), 3);
        for (path, digest) in &run.gfi1_digests {
            assert!(
                digest.starts_with("GFI1:ast="),
                "digest for `{path}` must carry GFI1 prefix, got `{digest}`"
            );
        }
        assert!(session.compile_count("src/math.gift") >= 1);
        assert!(session.compile_count("src/ledger.gift") >= 1);
        assert!(session.compile_count("src/app.gift") >= 1);
    }

    #[test]
    fn test_warm_body_only_edit_triggers_gfi1_early_cutoff() {
        let mut session = SpineIncrementalSession::new();
        let cold_files = sample_workspace(MATH_V1);
        let cold_run = session
            .check_workspace_incremental(&cold_files)
            .expect("cold workspace check must succeed");

        let math_hashes_before = session
            .gfi1_hashes("src/math.gift")
            .expect("math.gift hashes tracked after cold build");
        let ledger_compiles_before = session.compile_count("src/ledger.gift");
        let app_compiles_before = session.compile_count("src/app.gift");
        let math_compiles_before = session.compile_count("src/math.gift");

        let warm_files = sample_workspace(MATH_V2_BODY_ONLY);
        let warm_run = session
            .check_workspace_incremental(&warm_files)
            .expect("warm body-only edit must pass spine check");

        let math_hashes_after = session
            .gfi1_hashes("src/math.gift")
            .expect("math.gift hashes tracked after warm edit");

        assert_eq!(warm_run.check_report.module_count, 3);
        assert_eq!(
            warm_run.modules_rechecked,
            vec!["src/math.gift".to_string()],
            "only the body-edited module should be rechecked"
        );
        assert_eq!(
            warm_run.modules_early_cutoff,
            vec!["src/app.gift".to_string(), "src/ledger.gift".to_string()],
            "downstream modules must be shielded via GFI1 early cutoff"
        );

        // Verify GFI1 4-hash orthogonality: ast_hash changed, interface hashes identical.
        assert_ne!(math_hashes_before.ast_hash, math_hashes_after.ast_hash);
        assert_eq!(math_hashes_before.sig_hash, math_hashes_after.sig_hash);
        assert_eq!(
            math_hashes_before.effect_hash,
            math_hashes_after.effect_hash
        );
        assert_eq!(math_hashes_before.proof_hash, math_hashes_after.proof_hash);
        assert_eq!(
            math_hashes_before.gfi1_interface_fingerprint(),
            math_hashes_after.gfi1_interface_fingerprint()
        );
        assert_ne!(
            cold_run.gfi1_digests.get("src/math.gift"),
            warm_run.gfi1_digests.get("src/math.gift")
        );

        // Downstream compile counts remain untouched while math.gift increments by 1.
        assert_eq!(
            session.compile_count("src/math.gift"),
            math_compiles_before + 1
        );
        assert_eq!(
            session.compile_count("src/ledger.gift"),
            ledger_compiles_before
        );
        assert_eq!(session.compile_count("src/app.gift"), app_compiles_before);
    }

    #[test]
    fn test_signature_change_invalidates_downstream_modules() {
        let mut session = SpineIncrementalSession::new();
        let cold_files = sample_workspace(MATH_V1);
        session
            .check_workspace_incremental(&cold_files)
            .expect("cold workspace check must succeed");

        let math_hashes_before = session
            .gfi1_hashes("src/math.gift")
            .expect("math.gift hashes tracked after cold build");
        let ledger_compiles_before = session.compile_count("src/ledger.gift");
        let app_compiles_before = session.compile_count("src/app.gift");

        let sig_change_files = sample_workspace(MATH_V3_SIG_CHANGE);
        let sig_run = session
            .check_workspace_incremental(&sig_change_files)
            .expect("valid signature change must pass spine check");

        let math_hashes_after = session
            .gfi1_hashes("src/math.gift")
            .expect("math.gift hashes tracked after signature change");

        assert_ne!(
            math_hashes_before.sig_hash, math_hashes_after.sig_hash,
            "public signature change must alter GFI1 sig_hash"
        );
        assert_eq!(
            sig_run.modules_rechecked,
            vec![
                "src/app.gift".to_string(),
                "src/ledger.gift".to_string(),
                "src/math.gift".to_string(),
            ],
            "signature change must invalidate all transitive downstream modules"
        );
        assert!(
            sig_run.modules_early_cutoff.is_empty(),
            "signature change must not early-cutoff downstream dependents"
        );
        assert_eq!(
            session.compile_count("src/ledger.gift"),
            ledger_compiles_before + 1
        );
        assert_eq!(
            session.compile_count("src/app.gift"),
            app_compiles_before + 1
        );
    }

    #[test]
    fn test_invalid_edit_propagates_diagnostics_and_preserves_session_state() {
        let mut session = SpineIncrementalSession::new();
        let clean_files = sample_workspace(MATH_V1);
        session
            .check_workspace_incremental(&clean_files)
            .expect("initial clean workspace check must succeed");

        let invalid_math = r#"
module core.math;

@pure
pub fn add_fee(a: Int, b: Int) -> Int {
    a +? b
}
"#;
        let broken_files = sample_workspace(invalid_math);
        let diags = session
            .check_workspace_incremental(&broken_files)
            .expect_err("invalid @ attribute edit must fail and propagate diagnostics");

        assert!(!diags.is_empty(), "expected at least one UnifiedDiagnostic");
        assert!(
            diags
                .iter()
                .any(|d| d.code == ERR_E_SYN_NO_AT_ATTR && d.file == "src/math.gift"),
            "expected E-SYN-NO-AT-ATTR on src/math.gift, got: {diags:?}"
        );

        // Session state must remain at the last-known-good build so a subsequent
        // body-only edit still cleanly triggers GFI1 early cutoff.
        let recovered_files = sample_workspace(MATH_V2_BODY_ONLY);
        let recovered_run = session
            .check_workspace_incremental(&recovered_files)
            .expect("valid recovery edit must succeed");
        assert_eq!(
            recovered_run.modules_rechecked,
            vec!["src/math.gift".to_string()]
        );
        assert_eq!(
            recovered_run.modules_early_cutoff,
            vec!["src/app.gift".to_string(), "src/ledger.gift".to_string()]
        );
    }

    #[test]
    fn test_warm_noop_returns_cached_report_with_zero_rechecks() {
        let mut session = SpineIncrementalSession::new();
        let files = sample_workspace(MATH_V1);

        let cold_run = session
            .check_workspace_incremental(&files)
            .expect("cold workspace check must succeed");
        let math_compiles = session.compile_count("src/math.gift");
        let ledger_compiles = session.compile_count("src/ledger.gift");
        let app_compiles = session.compile_count("src/app.gift");

        let noop_run = session
            .check_workspace_incremental(&files)
            .expect("identical warm workspace check must succeed");

        assert!(noop_run.modules_rechecked.is_empty());
        assert!(noop_run.modules_early_cutoff.is_empty());
        assert_eq!(noop_run.check_report, cold_run.check_report);
        assert_eq!(noop_run.gfi1_digests, cold_run.gfi1_digests);
        assert_eq!(session.compile_count("src/math.gift"), math_compiles);
        assert_eq!(session.compile_count("src/ledger.gift"), ledger_compiles);
        assert_eq!(session.compile_count("src/app.gift"), app_compiles);
    }
}
