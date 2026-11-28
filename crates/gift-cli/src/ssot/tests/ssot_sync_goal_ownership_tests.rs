// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// `SPEC-M8` §2.1 目标唯一归属契约（I1–I6）的对抗性测试。
//
// 设计原则：每个不变量都至少有一条"只违反它"的负例，断言必须命中**该不变量自身的标记**，
// 不允许以"返回非空"充当通过。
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
        "| 编号 | 坐标 | 形式化证明义务 | Lean 4 模块 | 归属规范（主 / 协） |\n\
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
                    format!("`{}`（主）", o.id)
                } else {
                    format!("`{}`（主）· {}", o.id, others.join(" · "))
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
            "| **`{goal}`** | 第 1 跳 × 唯一性 | 义务 | `Gift14` | {cell} |\n"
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
                body.push_str("> 隶属 总纲。\n\n");
            } else {
                body.push_str(&format!("> 隶属 总纲，覆盖 {}。\n\n", d.prose.join("、")));
            }
            if idx == 0 && with_table {
                body.push_str("## 二、4 跳 × 4 公理 = 16 格证明矩阵\n\n");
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

/// 4 份规范 × 5 目标，`covers == owns`，抬头散文与契约一致。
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
        "期望命中 {tag}，实际为：{errors:#?}"
    );
}

#[test]
fn accepts_consistent_matrix() {
    let errors = verify_goal_ownership(&render(&valid_matrix(), true));
    assert!(errors.is_empty(), "合法矩阵不应报错：{errors:#?}");
}

#[test]
fn accepts_contributor_widening() {
    let mut defs = valid_matrix();
    // SPEC-M2 以协作者身份扩覆盖 G-01（本身不主责），归属表须同步出现两个规范。
    defs[1].covers.as_mut().unwrap().push("G-01".to_string());
    defs[1].prose = defs[1].covers.clone().unwrap();
    let errors = verify_goal_ownership(&render(&defs, true));
    assert!(errors.is_empty(), "协覆盖合法时不应报错：{errors:#?}");
}

#[test]
fn rejects_missing_declaration() {
    let mut defs = valid_matrix();
    defs[1].covers = None;
    let errors = verify_goal_ownership(&render(&defs, true));
    assert_violation(&errors, "[I0]");
    assert!(
        errors.iter().any(|e| e.contains("covers_goals")),
        "I0 诊断必须点名缺失的键：{errors:#?}"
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
        "重复主责必须被 I1 点名：{errors:#?}"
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
        "G-20 失去主责必须被 I1 点名：{errors:#?}"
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
        "G-20 规约真空必须被 I3 点名：{errors:#?}"
    );
}

#[test]
fn rejects_registry_table_drift() {
    let defs = valid_matrix();
    let mut specs = render(&defs, true);
    // 篡改归属表：把 G-01 行的主责记号挪到另一个规范
    let patched = specs[0]
        .body
        .replace("`SPEC-M1`（主） |", "`SPEC-M4`（主） |");
    assert_ne!(patched, specs[0].body, "篡改锚点必须命中，否则测试无效");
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
        "I6 必须点名多出的坐标：{errors:#?}"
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
        "越界编号必须被 I5 拒绝：{errors:#?}"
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
        "真实仓库的 `G-01`–`G-20` 归属契约必须自洽：{errors:#?}"
    );

    let specs = collect_spec_records(repo_root, &repo_root.join("docs/spec")).unwrap();
    let mut declared = 0usize;
    for spec in &specs {
        assert!(
            spec.owns_goals.is_some() && spec.covers_goals.is_some(),
            "{} 必须同时声明 owns_goals 与 covers_goals",
            spec.rel_path
        );
        declared += spec.covers_goals.as_ref().unwrap().len();
    }
    assert!(
        declared >= TOTAL_PROOF_GOALS,
        "覆盖声明总量（{declared}）少于目标数（{TOTAL_PROOF_GOALS}），说明归属被稀释"
    );
}
