// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `visibility`.

use super::*;

fn reexport(facade: FacadeKind, m: &str, id: &str, alias: Option<&str>) -> FacadeBind {
    FacadeBind::path_reexport(facade, m, id, alias.map(str::to_owned))
}

#[test]
fn cross_file_underscore_foo_is_rejected_with_canonical_error() {
    let mut t = VisibilityTable::new();
    assert_eq!(
        t.register_decl("mod_a", "_Foo", Namespace::TypeNs),
        Ok(Visibility::FilePrivate)
    );
    assert_eq!(
        t.register_decl("mod_a", "_helper", Namespace::ValueNs),
        Ok(Visibility::FilePrivate)
    );
    assert_eq!(
        t.register_decl("mod_a", "PublicInPkg", Namespace::TypeNs),
        Ok(Visibility::PackageInternal)
    );
    assert_eq!(
        t.check_item_access("mod_a", "mod_a", "_Foo", true),
        Ok(Visibility::FilePrivate)
    );

    let err = t
        .check_item_access("mod_b", "mod_a", "_Foo", true)
        .unwrap_err();
    assert_eq!(
        (err.diag_code(), err.code_str()),
        (DiagCode::EVisPrivateItem, "E-VIS-PRIVATE-ITEM")
    );
    assert_eq!(
        t.check_item_access("mod_b", "mod_a", "_helper", true)
            .unwrap_err()
            .diag_code(),
        DiagCode::EVisPrivateItem
    );
    assert_eq!(
        VisibilityTable::check_field_access("mod_b", "mod_a", "_secret_field")
            .unwrap_err()
            .diag_code(),
        DiagCode::EVisPrivateField
    );
    assert!(VisibilityTable::check_field_access("mod_a", "mod_a", "_secret_field").is_ok());
}

#[test]
fn lib_gift_and_workspace_gift_facade_reexport_promotes_to_public_export() {
    let mut t = VisibilityTable::new();
    for (id, ns) in [
        ("Vec3", Namespace::TypeNs),
        ("dot", Namespace::ValueNs),
        ("_Internal", Namespace::TypeNs),
    ] {
        t.register_decl("math", id, ns).unwrap();
    }
    assert_eq!(
        t.check_item_access("caller", "math", "Vec3", true),
        Ok(Visibility::PackageInternal)
    );
    assert_eq!(
        t.check_item_access("ext_pkg", "math", "Vec3", false)
            .unwrap_err()
            .diag_code(),
        DiagCode::EVisPrivateItem
    );

    let lib_m = t
        .apply_facade_binds(
            FacadeKind::LibGift,
            &[reexport(FacadeKind::LibGift, "math", "Vec3", None)],
        )
        .unwrap();
    assert_eq!(
        t.get("math", "Vec3").unwrap().visibility,
        Visibility::PublicExport
    );
    assert_eq!(
        t.check_item_access("ext_pkg", "math", "Vec3", false),
        Ok(Visibility::PublicExport)
    );
    assert!(lib_m.verify_no_drift(&lib_m.digest).is_ok());

    let ws_m = t
        .apply_facade_binds(
            FacadeKind::WorkspaceGift,
            &[reexport(
                FacadeKind::WorkspaceGift,
                "math",
                "dot",
                Some("vec_dot"),
            )],
        )
        .unwrap();
    assert_eq!(
        t.get("math", "dot").unwrap().visibility,
        Visibility::PublicExport
    );
    assert_eq!(
        ws_m.exports.get("vec_dot"),
        Some(&("math".to_owned(), "dot".to_owned()))
    );

    assert_eq!(
        t.apply_facade_binds(
            FacadeKind::LibGift,
            &[reexport(FacadeKind::LibGift, "math", "_Internal", None)]
        )
        .unwrap_err()
        .diag_code(),
        DiagCode::EVisFacadeNonExport
    );
    assert_eq!(
        t.apply_facade_binds(
            FacadeKind::LibGift,
            &[
                reexport(FacadeKind::LibGift, "math", "Vec3", Some("Item")),
                reexport(FacadeKind::LibGift, "math", "dot", Some("Item"))
            ]
        )
        .unwrap_err()
        .diag_code(),
        DiagCode::EVisExportCollision
    );
    assert_eq!(
        Visibility::PublicExport
            .check_signature_leak("Vec3", &[("Helper", Visibility::PackageInternal)])
            .unwrap_err()
            .diag_code(),
        DiagCode::EVisLeak
    );
}

#[test]
fn mod_ns_and_value_ns_collision_and_wildcard_import_are_rejected() {
    let mut s = NamespaceScope::new();
    assert!(s.insert(Namespace::TypeNs, "Math").is_ok());
    assert!(s.insert(Namespace::ModNs, "math").is_ok());
    assert!(s.insert(Namespace::ValueNs, "compute").is_ok());
    assert!(s.check_disjoint().is_ok());

    let e1 = s.insert(Namespace::ValueNs, "math").unwrap_err();
    assert_eq!(
        (e1.diag_code(), e1.code_str()),
        (DiagCode::EResModValCollision, "E-RES-MOD-VAL-COLLISION")
    );
    assert_eq!(
        s.insert(Namespace::ModNs, "compute")
            .unwrap_err()
            .diag_code(),
        DiagCode::EResModValCollision
    );

    let wc = ImportBind {
        module_path: "math".to_owned(),
        target: ImportTarget::Wildcard,
        alias: None,
    };
    let wc_err = s.apply_import(&wc, Namespace::ValueNs).unwrap_err();
    assert_eq!(
        (wc_err.diag_code(), wc_err.code_str()),
        (DiagCode::ESynWildcardImport, "E-SYN-WILDCARD-IMPORT")
    );

    let named = ImportBind {
        module_path: "math".to_owned(),
        target: ImportTarget::Named("Vec3".to_owned()),
        alias: None,
    };
    assert!(s.apply_import(&named, Namespace::TypeNs).is_ok());
    assert!(s.contains(Namespace::TypeNs, "Vec3"));
}
