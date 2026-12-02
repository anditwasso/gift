// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `module_loader`.

use super::*;
use crate::lower::lower_source_file;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "gift_modloader_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&full, content).expect("write temp file");
        full
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_parses_and_lowers(name: &str, src: &str) {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "merged source must parse cleanly"
    );
    let lowered = lower_source_file(name, &parsed.cst, src);
    assert!(
        lowered.is_ok(),
        "merged source must lower cleanly: {:?}",
        lowered.diagnostics
    );
}

#[test]
fn resolves_multifile_relative_imports_in_topological_order() {
    let dir = TempDir::new("rel_topo");
    dir.write("base.gift", "fn base_val(x: I64) -> I64 {\n  x + 10\n}\n\nfn unused_base(x: I64) -> I64 {\n  x * 99\n}\n");
    dir.write("mid.gift", "use ./base\n\nfn mid_step(x: I64) -> I64 {\n  base_val(x) * 2\n}\n\nfn unused_mid() -> I64 {\n  404\n}\n");
    let entry = dir.write(
        "app.gift",
        "use ./mid\nuse ./base\n\nfn main() -> I64 {\n  mid_step(5) + base_val(2)\n}\n",
    );

    let loaded = ModuleLoader::new()
        .load_file(&entry)
        .expect("load succeeds");
    let ids: Vec<&str> = loaded
        .module_order
        .iter()
        .map(|m| m.module_id.as_str())
        .collect();
    assert_eq!(ids, vec!["base", "mid", "app"]);
    assert_eq!(
        loaded.tree_shake,
        TreeShakeStats {
            total_fns: 5,
            kept_fns: 3,
            pruned_fns: 2
        }
    );
    for kept in ["fn base_val", "fn mid_step", "fn main"] {
        assert!(loaded.merged_source.contains(kept));
    }
    for dead in ["fn unused_base", "fn unused_mid"] {
        assert!(!loaded.merged_source.contains(dead));
    }
    assert_parses_and_lowers("app", &loaded.merged_source);
}

#[test]
fn links_real_std_core_modules_and_prunes_dead_functions() {
    let workspace_std = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .join("std");
    assert!(
        workspace_std.join("core/math.gift").is_file()
            && workspace_std.join("core/num.gift").is_file()
    );

    let dir = TempDir::new("std_link");
    let entry = dir.write(
        "stdlib_demo.gift",
        "use std.core.math\nbind std.core.num\n\nfn main() -> I64 {\n  bind g = gcd_i64(48, 18)\n  bind c = clamp_i64(g * 10, 0, 50)\n  bind d = checked_div(c, 5)\n  d.value\n}\n",
    );

    let loaded = ModuleLoader::new()
        .with_std_dir(&workspace_std)
        .load_file(&entry)
        .expect("std linking succeeds");
    let ids: Vec<&str> = loaded
        .module_order
        .iter()
        .map(|m| m.module_id.as_str())
        .collect();
    assert_eq!(ids, vec!["std.core.math", "std.core.num", "stdlib_demo"]);
    // math.gift has 7 fns, num.gift has 8 fns, entry has 1 fn => 16 total; 6 kept, 10 pruned.
    assert_eq!(
        loaded.tree_shake,
        TreeShakeStats {
            total_fns: 16,
            kept_fns: 6,
            pruned_fns: 10
        }
    );
    for kept in [
        "fn gcd_i64",
        "fn clamp_i64",
        "fn checked_div",
        "fn checked_ok",
        "fn checked_err",
    ] {
        assert!(loaded.merged_source.contains(kept));
    }
    for dead in ["fn is_power_of_two", "fn div_mod_i64"] {
        assert!(!loaded.merged_source.contains(dead));
    }
    assert_parses_and_lowers("stdlib_demo", &loaded.merged_source);
}

#[test]
fn rejects_direct_and_transitive_import_cycles_fail_closed() {
    let dir = TempDir::new("cycle");
    let a = dir.write("a.gift", "use ./b\nfn fa() -> I64 { 1 }\n");
    dir.write("b.gift", "use ./c\nfn fb() -> I64 { 2 }\n");
    dir.write("c.gift", "use ./a\nfn fc() -> I64 { 3 }\n");

    match ModuleLoader::new()
        .load_file(&a)
        .expect_err("cycle must fail")
    {
        ModuleLoadError::CycleDetected { cycle } => {
            assert_eq!(cycle.len(), 4, "expected A -> B -> C -> A cycle: {cycle:?}");
            assert_eq!(cycle.first(), cycle.last());
        }
        other => panic!("expected CycleDetected, got {other:?}"),
    }
}

#[test]
fn preserves_contract_and_extra_roots_and_library_exports() {
    let dir = TempDir::new("roots");
    let entry = dir.write(
        "contract_app.gift",
        "fn inv_helper(x: I64) -> I64 { x + 1 }\nfn dead_fn(x: I64) -> I64 { x - 1 }\nfn exported_hook() -> I64 { 7 }\nalways positive_check: inv_helper(1) > 0\nfn main() -> I64 { 42 }\n",
    );

    let loaded = ModuleLoader::new()
        .with_extra_root("exported_hook")
        .load_file(&entry)
        .expect("load with roots succeeds");
    assert_eq!(
        loaded.tree_shake,
        TreeShakeStats {
            total_fns: 4,
            kept_fns: 3,
            pruned_fns: 1
        }
    );
    assert!(loaded.merged_source.contains("fn inv_helper"));
    assert!(loaded.merged_source.contains("fn exported_hook"));
    assert!(!loaded.merged_source.contains("fn dead_fn"));

    let lib = dir.write(
        "lib_only.gift",
        "fn alpha(x: I64) -> I64 { x + 1 }\nfn beta(x: I64) -> I64 { x + 2 }\n",
    );
    let loaded_lib = ModuleLoader::new()
        .load_file(&lib)
        .expect("library loads cleanly");
    assert_eq!(
        loaded_lib.tree_shake,
        TreeShakeStats {
            total_fns: 2,
            kept_fns: 2,
            pruned_fns: 0
        }
    );
}

#[test]
fn fails_closed_on_missing_module_or_missing_named_symbol() {
    let dir = TempDir::new("missing");
    let bad_mod = dir.write(
        "bad_mod.gift",
        "use ./does_not_exist\nfn main() -> I64 { 0 }\n",
    );
    let err = ModuleLoader::new()
        .load_file(&bad_mod)
        .expect_err("missing module must fail");
    assert!(
        matches!(err, ModuleLoadError::NotFound { .. }),
        "got {err:?}"
    );

    dir.write("helper.gift", "fn real_fn() -> I64 { 1 }\n");
    let bad_sym = dir.write(
        "bad_sym.gift",
        "bind ./helper.{nonexistent_fn}\nfn main() -> I64 { 0 }\n",
    );
    let err2 = ModuleLoader::new()
        .load_file(&bad_sym)
        .expect_err("missing symbol must fail");
    assert!(
        matches!(err2, ModuleLoadError::MissingSymbol { .. }),
        "got {err2:?}"
    );
}
