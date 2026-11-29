// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)

use super::{
    EntrypointDescriptor, ProjectionTopology, TargetProfile, project_program,
    project_program_with_entrypoint,
};
use crate::spine_driver::spine_p1_compile_source;

const EFFECTFUL_SOURCE: &str = "
port Meter {
    fn sample(channel: Int) -> Int
}
fn main() -> Int ! Meter {
    Meter.sample(129)
}
";

const PROFILES: [TargetProfile; 3] = [
    TargetProfile::Native,
    TargetProfile::EmbeddedNoStd,
    TargetProfile::Wasm32,
];

#[test]
fn projection_rejects_an_unbound_effectful_entrypoint_before_emission() {
    let checked = spine_p1_compile_source("meter", EFFECTFUL_SOURCE).expect("valid Meter workflow");
    for topology in [
        ProjectionTopology::SingleCrateMultiMod,
        ProjectionTopology::ThreeZoneWorkspace,
    ] {
        for profile in PROFILES {
            let diagnostic = project_program("meter", checked.program(), topology, profile)
                .expect_err("standalone projection without a Meter provider");
            assert_eq!(
                diagnostic,
                "E-EFF-UNHANDLED-EFFECT: entrypoint `main` requires an explicit host provider for `Meter`. Project as a library, implement its generated port traits, and pass the provider to the workflow."
            );
        }
    }
}

#[test]
fn library_projection_preserves_the_provider_abi_without_an_implicit_host() {
    let checked = spine_p1_compile_source("meter", EFFECTFUL_SOURCE).expect("valid Meter workflow");
    for (topology, manifest, ports, workflow, adapters) in [
        (
            ProjectionTopology::SingleCrateMultiMod,
            "Cargo.toml",
            "src/effects/ports.rs",
            "src/workflow.rs",
            "src/adapters/host.rs",
        ),
        (
            ProjectionTopology::ThreeZoneWorkspace,
            "crates/host_runtime/Cargo.toml",
            "crates/app_workflow/src/ports.rs",
            "crates/app_workflow/src/workflow.rs",
            "crates/host_runtime/src/adapters.rs",
        ),
    ] {
        for profile in PROFILES {
            let projection = project_program_with_entrypoint(
                "meter",
                checked.program(),
                topology,
                profile,
                Some(EntrypointDescriptor::LibraryOnly),
            )
            .expect("Meter library projection");
            let files = &projection.artifacts.files;
            assert_eq!(
                projection.artifacts.entrypoint,
                EntrypointDescriptor::LibraryOnly
            );
            assert!(files[ports].contains("fn sample(&mut self, channel: i128) -> i128;"));
            assert!(files[workflow].contains("pub fn main<E: MeterEffect>(eff: &mut E) -> i128"));
            assert!(files[workflow].contains("<E as MeterEffect>::sample(eff, 129_i128)"));
            assert!(files[adapters].lines().all(|line| line.starts_with("//!")));
            assert!(
                files[manifest]
                    .lines()
                    .any(|line| line == "autobins = false")
            );
            assert!(
                files[manifest]
                    .lines()
                    .any(|line| line == "crate-type = [\"rlib\"]")
            );
            assert!(files.keys().all(|path| !path.ends_with("/main.rs")));
            assert!(
                files
                    .values()
                    .all(|content| !content.contains("gift_wasm_entry"))
            );
        }
    }
}

#[test]
fn projection_checks_overrides_against_the_function_signature() {
    let checked = spine_p1_compile_source("meter", EFFECTFUL_SOURCE).expect("valid Meter workflow");
    for (name, expected) in [
        (
            "main",
            "projection entrypoint descriptor disagrees with the signature of `main`",
        ),
        ("missing", "projection entrypoint `missing` is not defined"),
    ] {
        let diagnostic = project_program_with_entrypoint(
            "meter",
            checked.program(),
            ProjectionTopology::SingleCrateMultiMod,
            TargetProfile::Native,
            Some(EntrypointDescriptor::PureSync {
                name: name.to_owned(),
                ret_ty: "i128".to_owned(),
            }),
        )
        .expect_err("invalid entrypoint override");
        assert_eq!(diagnostic, expected);
    }
}

#[test]
fn native_projection_uses_the_selected_pure_logic_slot_in_both_topologies() {
    let checked = spine_p1_compile_source(
        "selector",
        "fn main() -> Int { 3 }\nfn gift_main() -> Int { 41 }",
    )
    .expect("valid pure entry functions");
    for (topology, main_rs, lib, logic) in [
        (
            ProjectionTopology::SingleCrateMultiMod,
            "src/main.rs",
            "selector",
            "src/logic/gift_main.rs",
        ),
        (
            ProjectionTopology::ThreeZoneWorkspace,
            "crates/host_runtime/src/main.rs",
            "core_domain",
            "crates/core_domain/src/logic/gift_main.rs",
        ),
    ] {
        let projection = project_program_with_entrypoint(
            "selector",
            checked.program(),
            topology,
            TargetProfile::Native,
            Some(EntrypointDescriptor::PureSync {
                name: "gift_main".to_owned(),
                ret_ty: "i128".to_owned(),
            }),
        )
        .expect("selected pure function projects as the entrypoint");
        let files = &projection.artifacts.files;
        assert!(files[main_rs].contains(&format!(
            "let result = {lib}::logic::gift_main::gift_main();"
        )));
        assert!(files[logic].contains("pub fn gift_main() -> i128"));
    }
}
