// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `module_graph`.

use super::*;

fn ids(names: &[&str]) -> Vec<ModuleId> {
    names.iter().copied().map(ModuleId::from).collect()
}
fn src(name: &str, sig: &str, body: &str) -> ModuleSource {
    ModuleSource::new()
        .with_public(name, sig)
        .with_private(name, body)
}
fn run_all(db: &mut IncrementalDb) -> (BTreeMap<ModuleId, QueryOutcome>, Vec<ModuleId>) {
    let mut executed = Vec::new();
    let outcomes = db
        .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
        .unwrap();
    (outcomes, executed)
}

#[test]
fn cycle_detection_reports_exact_cycle_path_and_toposort_is_deterministic() {
    let mut g = ModuleGraph::new();
    for (a, b) in [
        ("app", "lib_b"),
        ("app", "lib_a"),
        ("lib_a", "core"),
        ("lib_b", "core"),
    ] {
        g.add_dependency(a, b);
    }
    assert_eq!(g.detect_cycle(), None);
    assert_eq!(
        g.topological_sort().unwrap(),
        ids(&["core", "lib_a", "lib_b", "app"])
    );

    let mut cyclic = ModuleGraph::new();
    for (a, b) in [("a", "b"), ("b", "c"), ("c", "a")] {
        cyclic.add_dependency(a, b);
    }
    let cycle = cyclic.detect_cycle().expect("cycle must be detected");
    assert_eq!(cycle, ids(&["a", "b", "c", "a"]));
    let err = cyclic.topological_sort().unwrap_err();
    assert_eq!(err.diag_code(), DiagCode::EModPkgCycle);
    assert_eq!(err, ModuleGraphError::CycleDetected { cycle });
    assert_eq!(
        cyclic.strongly_connected_components(),
        vec![ids(&["a", "b", "c"])]
    );
}

#[test]
fn early_cutoff_skips_downstream_when_gfi2_gua_unchanged_and_invalidates_when_changed() {
    let mut db = IncrementalDb::new();
    let (core, mid, app) = (
        ModuleId::from("core"),
        ModuleId::from("mid"),
        ModuleId::from("app"),
    );

    db.set_module_source(core.clone(), src("add", "fn(I64, I64) -> I64", "a + b"));
    db.set_module_source(
        mid.clone(),
        src("double", "fn(I64) -> I64", "core.add(x, x)"),
    );
    db.set_module_source(app.clone(), src("main", "fn() -> I64", "mid.double(21)"));
    db.add_dependency(mid.clone(), core.clone());
    db.add_dependency(app.clone(), mid.clone());

    let (o1, e1) = run_all(&mut db);
    assert_eq!(
        (o1[&core], o1[&mid], o1[&app]),
        (
            QueryOutcome::Recomputed,
            QueryOutcome::Recomputed,
            QueryOutcome::Recomputed
        )
    );
    assert_eq!(e1, vec![core.clone(), mid.clone(), app.clone()]);
    let rev_after_cold = db.current_revision();

    db.set_module_source(
        core.clone(),
        src("add", "fn(I64, I64) -> I64", "let tmp = a; tmp + b"),
    );
    let (o2, e2) = run_all(&mut db);
    assert_eq!(
        (o2[&core], o2[&mid], o2[&app]),
        (
            QueryOutcome::Recomputed,
            QueryOutcome::EarlyCutoff,
            QueryOutcome::EarlyCutoff
        )
    );
    assert_eq!(e2, vec![core.clone()]);
    assert_eq!(
        (
            db.typecheck_count(&core),
            db.typecheck_count(&mid),
            db.typecheck_count(&app)
        ),
        (2, 1, 1)
    );
    assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_after_cold);

    let rev_gua = db.set_module_source(
        core.clone(),
        src("add", "fn(I128, I128) -> I128", "let tmp = a; tmp + b"),
    );
    let (o3, e3) = run_all(&mut db);
    assert_eq!(
        (o3[&core], o3[&mid], o3[&app]),
        (
            QueryOutcome::Recomputed,
            QueryOutcome::Recomputed,
            QueryOutcome::EarlyCutoff
        )
    );
    assert_eq!(e3, vec![core.clone(), mid.clone()]);
    assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_gua);
    assert_eq!(
        (
            db.typecheck_count(&core),
            db.typecheck_count(&mid),
            db.typecheck_count(&app)
        ),
        (3, 2, 1)
    );

    db.set_module_source(
        mid.clone(),
        src("double", "fn(I128) -> I128", "core.add(x, x)"),
    );
    let (o4, e4) = run_all(&mut db);
    assert_eq!(
        (o4[&core], o4[&mid], o4[&app]),
        (
            QueryOutcome::EarlyCutoff,
            QueryOutcome::Recomputed,
            QueryOutcome::Recomputed
        )
    );
    assert_eq!(e4, vec![mid.clone(), app.clone()]);
    assert_eq!(db.typecheck_count(&app), 2);
}
