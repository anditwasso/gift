// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// Adversarial tests for the `SPEC-M8` section 2.1 unique goal-ownership contract (I1-I6).
//
// Design principle: every invariant has at least one targeted negative case that asserts its own exact tag,
// never accepting a generic non-empty error list as a pass.
#![cfg(test)]

use super::*;

#[derive(Clone)]
struct SpecDef {
    id: &'static str,
    owns: Option<Vec<String>>,
    covers: Option<Vec<String>>,
    prose: Vec<String>,
}

fn goals(from: usize, to: usize) -> Vec<String> {
    proof_goal_ids()
        .into_iter()
        .skip(from - 1)
        .take(to - from + 1)
        .collect()
}

fn yaml_list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

fn contains_goal(list: &[String], goal: &str) -> bool {
    list.iter().any(|g| g == goal)
}

fn render_table(specs: &[SpecDef]) -> String {
    let mut out = String::from(
        "| Goal | Coordinate | Formal Proof Obligation | Lean 4 Module | Owner Spec (Primary / Co) |\n\
         | :---: | :--- | :--- | :--- | :--- |\n",
    );
    for goal in proof_goal_ids() {
        let owner = specs
            .iter()
            .find(|s| s.owns.as_ref().is_some_and(|v| contains_goal(v, &goal)));
        let coverers: Vec<&str> = specs
            .iter()
            .filter(|s| s.covers.as_ref().is_some_and(|v| contains_goal(v, &goal)))
            .map(|s| s.id)
            .collect();
        let cell = match owner {
            Some(o) => {
                let others: Vec<String> = coverers
                    .iter()
                    .filter(|id| **id != o.id)
                    .map(|id| format!("`{id}`"))
                    .collect();
                if others.is_empty() {
                    format!("`{}`\u{ff08}\u{4e3b}\u{ff09}", o.id)
                } else {
                    format!("`{}`\u{ff08}\u{4e3b}\u{ff09}· {}", o.id, others.join(" · "))
                }
            }
            None if coverers.is_empty() => "—".to_string(),
            None => coverers
                .iter()
                .map(|id| format!("`{id}`"))
                .collect::<Vec<_>>()
                .join(" · "),
        };
        out.push_str(&format!(
            "| **`{goal}`** | Hop 1 x Uniqueness | Obligation | `Gift14` | {cell} |\n"
        ));
    }
    out
}

fn render(specs: &[SpecDef], with_table: bool) -> Vec<SpecFileRecord> {
    let table = render_table(specs);
    specs
        .iter()
        .enumerate()
        .map(|(idx, d)| {
            let mut body = String::from("---\n");
            body.push_str(&format!(
                "id: {}\nstatus: frozen\ncell: c\ndiscipline: d\naxis: a\n",
                d.id
            ));
            if let Some(owns) = &d.owns {
                body.push_str(&format!("owns_goals: {}\n", yaml_list(owns)));
            }
            if let Some(covers) = &d.covers {
                body.push_str(&format!("covers_goals: {}\n", yaml_list(covers)));
            }
            body.push_str("---\n\n");
            body.push_str(&format!("# {}\n\n", d.id));
            if d.prose.is_empty() {
                body.push_str("> Belongs to master spec.\n\n");
            } else {
                body.push_str(&format!(
                    "> Belongs to master spec, covering {}.\n\n",
                    d.prose.join(", ")
                ));
            }
            if idx == 0 && with_table {
                body.push_str("## 2. 4 Hops x 4 Axioms = 16-Cell Proof Matrix\n\n");
                body.push_str(&table);
            }
            SpecFileRecord {
                id: d.id.to_string(),
                status: "frozen".to_string(),
                cell: "c".to_string(),
                discipline: "d".to_string(),
                axis: "a".to_string(),
                rel_path: format!("docs/spec/{}.md", d.id),
                blake3_hex: String::new(),
                owns_goals: d.owns.clone(),
                covers_goals: d.covers.clone(),
                body,
            }
        })
        .collect()
}

/// 4 specs x 5 goals each, `covers == owns`, header prose aligned with contract.
fn valid_matrix() -> Vec<SpecDef> {
    let block = |from: usize| goals(from, from + 4);
    vec![
        SpecDef {
            id: "SPEC-M1",
            owns: Some(block(1)),
            covers: Some(block(1)),
            prose: block(1),
        },
        SpecDef {
            id: "SPEC-M2",
            owns: Some(block(6)),
            covers: Some(block(6)),
            prose: block(6),
        },
        SpecDef {
            id: "SPEC-M3",
            owns: Some(block(11)),
            covers: Some(block(11)),
            prose: block(11),
        },
        SpecDef {
            id: "SPEC-M4",
            owns: Some(block(16)),
            covers: Some(block(16)),
            prose: block(16),
        },
    ]
}

fn assert_violation(errors: &[String], tag: &str) {
    assert!(
        errors.iter().any(|e| e.starts_with(tag)),
        "expected {tag}, got: {errors:#?}"
    );
}

#[test]
fn accepts_consistent_matrix() {
    let errors = verify_goal_ownership(&render(&valid_matrix(), true));
    assert!(
        errors.is_empty(),
        "valid matrix must not error: {errors:#?}"
    );
}

#[test]
fn accepts_contributor_widening() {
    let mut defs = valid_matrix();
    // SPEC-M2 co-covers G-01 without owning it; both specs must appear in the ownership table.
    defs[1].covers.as_mut().unwrap().push("G-01".to_string());
    defs[1].prose = defs[1].covers.clone().unwrap();
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(
        errors.is_empty(),
        "valid co-coverage must not error: {errors:#?}"
    );
}

#[test]
fn rejects_missing_declaration() {
    let mut defs = valid_matrix();
    defs[1].covers = None;
    let errors = verify_goal_ownership(&render(&defs, true));
    assert_violation(&errors, "[I0]");
    assert!(
        errors.iter().any(|e| e.contains("covers_goals")),
        "I0 diagnostic must name the missing key: {errors:#?}"
    );
}

#[test]
fn rejects_duplicate_owner() {
    let mut defs = valid_matrix();
    let mut owns = defs[1].owns.clone().unwrap();
    owns.push("G-01".to_string());
    defs[1].owns = Some(owns.clone());
    defs[1].covers = Some(owns.clone());
    defs[1].prose = owns;
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[I1]") && e.contains("G-01")),
        "duplicate primary owner must be flagged by I1: {errors:#?}"
    );
}

#[test]
fn rejects_unowned_goal() {
    let mut defs = valid_matrix();
    let mut owns = defs[3].owns.clone().unwrap();
    owns.retain(|g| g != "G-20");
    defs[3].owns = Some(owns);
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[I1]") && e.contains("G-20")),
        "unowned G-20 must be flagged by I1: {errors:#?}"
    );
}

#[test]
fn rejects_uncovered_goal() {
    let mut defs = valid_matrix();
    let mut covers = defs[3].covers.clone().unwrap();
    covers.retain(|g| g != "G-20");
    defs[3].covers = Some(covers.clone());
    defs[3].owns = Some(covers.clone());
    defs[3].prose = covers;
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[I3]") && e.contains("G-20")),
        "uncovered G-20 must be flagged by I3: {errors:#?}"
    );
}

#[test]
fn rejects_registry_table_drift() {
    let defs = valid_matrix();
    let mut specs = render(&defs, true);
    // Tamper with the ownership table: move the primary-owner marker on G-01 to another spec
    let patched = specs[0].body.replace(
        "`SPEC-M1`\u{ff08}\u{4e3b}\u{ff09} |",
        "`SPEC-M4`\u{ff08}\u{4e3b}\u{ff09} |",
    );
    assert_ne!(
        patched, specs[0].body,
        "tamper anchor must match or the test is vacuous"
    );
    specs[0].body = patched;
    let errors = verify_goal_ownership(&specs);
    assert_violation(&errors, "[I4]");
}

#[test]
fn rejects_prose_drift() {
    let mut defs = valid_matrix();
    defs[0].prose.push("G-20".to_string());
    let errors = verify_goal_ownership(&render(&defs, true));
    assert_violation(&errors, "[I6]");
    assert!(
        errors.iter().any(|e| e.contains("G-20")),
        "I6 must flag extra goal coordinates in prose: {errors:#?}"
    );
}

#[test]
fn rejects_out_of_range_goal() {
    let mut defs = valid_matrix();
    defs[0].covers.as_mut().unwrap().push("G-21".to_string());
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[I5]") && e.contains("G-21")),
        "out-of-range goal ID must be rejected by I5: {errors:#?}"
    );
}

#[test]
fn rejects_missing_registry_table() {
    let errors = verify_goal_ownership(&render(&valid_matrix(), false));
    assert_violation(&errors, "[I4]");
}

#[test]
fn real_repo_goal_ownership_is_consistent() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let errors = verify_goal_ownership_at(repo_root);
    assert!(
        errors.is_empty(),
        "real repository `G-01`-`G-20` ownership contract must be consistent: {errors:#?}"
    );

    let specs = collect_spec_records(repo_root, &repo_root.join("docs/spec")).unwrap();
    let mut declared = 0usize;
    for spec in &specs {
        assert!(
            spec.owns_goals.is_some() && spec.covers_goals.is_some(),
            "{} must declare both owns_goals and covers_goals",
            spec.rel_path
        );
        declared += spec.covers_goals.as_ref().unwrap().len();
    }
    assert!(
        declared >= TOTAL_PROOF_GOALS,
        "total declared coverage ({declared}) is less than goal count ({TOTAL_PROOF_GOALS}); ownership is diluted"
    );
}
