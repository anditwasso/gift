//! Zero-keyword visibility model, single-SSOT facade re-exports, and namespace
//! disjointness enforcement for Gift Core v1.0 (`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §3).
//!
//! Pure Rust `std` + `gift-ir`, zero external crates, zero `unsafe`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256};

/// Zero-keyword visibility tier for top-level declarations.
///
/// Ordered strictly: `FilePrivate < PackageInternal < PublicExport`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Visibility {
    /// Leading `_` identifier (`_foo`, `_Foo`): strictly confined to its defining file.
    FilePrivate = 0,
    /// Normal identifier (`foo`, `Foo`): visible within the defining package.
    PackageInternal = 1,
    /// Re-exported through a single-SSOT `lib.gift` or `workspace.gift` `bind` facade.
    PublicExport = 2,
}

/// Caller-to-target boundary relation used during visibility enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessBoundary {
    /// Access occurs within the same `.gift` source file.
    SameFile,
    /// Access crosses a file boundary within the same package.
    SamePackage,
    /// Access crosses a package boundary (workspace or external package).
    CrossPackage,
}

/// Single-SSOT declarative export facade kind (zero dual-head with `gift.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FacadeKind {
    /// `lib.gift` public package facade.
    LibGift,
    /// `workspace.gift` workspace-internal facade.
    WorkspaceGift,
}

impl FacadeKind {
    /// Canonical file name for this facade.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::LibGift => "lib.gift",
            Self::WorkspaceGift => "workspace.gift",
        }
    }
}

/// Lexical identifier case class governing namespace membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentCase {
    /// Starts with an ASCII uppercase letter (after optional leading `_`), e.g. `Foo`, `_Foo`.
    UpperIdent,
    /// Starts with an ASCII lowercase letter (after optional leading `_`), e.g. `foo`, `_foo`.
    LowerIdent,
    /// Empty or non-alphabetic after stripping a single leading `_`.
    Invalid,
}

/// Distinct semantic namespaces enforced by Gift Core v1.0.
///
/// `TypeNs` uses `UpperIdent`; `ValueNs` and `ModNs` both use `LowerIdent` and must
/// satisfy `ModNs ∩ ValueNs = ∅`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Namespace {
    /// Types, ports, and units (`UpperIdent`).
    TypeNs,
    /// Functions, constants, and value bindings (`LowerIdent`).
    ValueNs,
    /// Module bindings (`LowerIdent`).
    ModNs,
}

/// Returns `true` if `ident` has the file-private `_` lexical prefix (`_foo`, `_Foo`).
#[must_use]
pub fn is_file_private_ident(ident: &str) -> bool {
    ident.starts_with('_')
}

/// Classifies an identifier into `UpperIdent`, `LowerIdent`, or `Invalid`.
///
/// A single leading `_` (file-private marker) is stripped before inspecting the
/// first alphabetic character so `_Foo` maps to `UpperIdent` and `_foo` maps to `LowerIdent`.
#[must_use]
pub fn classify_ident_case(ident: &str) -> IdentCase {
    let core = ident.strip_prefix('_').unwrap_or(ident);
    match core.as_bytes().first() {
        Some(b) if b.is_ascii_uppercase() => IdentCase::UpperIdent,
        Some(b) if b.is_ascii_lowercase() => IdentCase::LowerIdent,
        _ => IdentCase::Invalid,
    }
}

impl Visibility {
    /// Numeric lattice rank (`0..=2`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Derives the default visibility of a declaration from its identifier name.
    ///
    /// - `_foo` / `_Foo` -> `Visibility::FilePrivate`
    /// - normal identifier -> `Visibility::PackageInternal`
    #[must_use]
    pub fn from_ident(ident: &str) -> Self {
        if is_file_private_ident(ident) {
            Self::FilePrivate
        } else {
            Self::PackageInternal
        }
    }

    /// Returns `true` if a declaration with visibility `self` is accessible across `boundary`.
    #[must_use]
    pub const fn can_access(self, boundary: AccessBoundary) -> bool {
        match (self, boundary) {
            (Self::FilePrivate, AccessBoundary::SameFile) => true,
            (Self::FilePrivate, AccessBoundary::SamePackage | AccessBoundary::CrossPackage) => {
                false
            }
            (Self::PackageInternal, AccessBoundary::SameFile | AccessBoundary::SamePackage) => true,
            (Self::PackageInternal, AccessBoundary::CrossPackage) => false,
            (Self::PublicExport, _) => true,
        }
    }

    /// Checks `E-VIS-LEAK`: every type or port referenced in a declaration's signature
    /// must be at least as visible as the declaration itself (`self <= ref_vis`).
    pub fn check_signature_leak(
        self,
        decl_name: &str,
        referenced: &[(&str, Self)],
    ) -> Result<(), VisibilityError> {
        for &(ref_name, ref_vis) in referenced {
            if self > ref_vis {
                return Err(VisibilityError::VisibilityLeak {
                    decl_name: decl_name.to_owned(),
                    decl_vis: self,
                    leaked_name: ref_name.to_owned(),
                    leaked_vis: ref_vis,
                });
            }
        }
        Ok(())
    }
}

/// A declarative `bind` re-export entry inside `lib.gift` or `workspace.gift`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeBind {
    /// Which facade file declared this `bind` (`lib.gift` or `workspace.gift`).
    pub facade: FacadeKind,
    /// Source module path inside the package (e.g. `"math/vec"`).
    pub source_module: String,
    /// Target identifier in `source_module` (e.g. `"Vec3"` or `"_Secret"`).
    pub source_ident: String,
    /// Optional exported alias (`bind math.Vec3 as Vector3`).
    pub export_alias: Option<String>,
    /// `true` for path-level `TopBindDecl` re-exports; `false` for non-export value bindings.
    pub is_path_reexport: bool,
    /// `true` if the statement attempted a wildcard `bind mod.*` re-export.
    pub is_wildcard: bool,
}

impl FacadeBind {
    /// Constructs a valid path-level `bind` re-export entry.
    #[must_use]
    pub fn path_reexport(
        facade: FacadeKind,
        source_module: impl Into<String>,
        source_ident: impl Into<String>,
        export_alias: Option<String>,
    ) -> Self {
        Self {
            facade,
            source_module: source_module.into(),
            source_ident: source_ident.into(),
            export_alias,
            is_path_reexport: true,
            is_wildcard: false,
        }
    }

    /// Effective exported name exposed by the facade.
    #[must_use]
    pub fn exported_name(&self) -> &str {
        self.export_alias.as_deref().unwrap_or(&self.source_ident)
    }
}

/// Read-only derived export manifest computed unilaterally from `lib.gift` / `workspace.gift`.
///
/// Single SSOT: `gift.toml` never declares exports; this manifest is strictly derived
/// from the facade AST and integrity-checked via `digest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportManifest {
    /// Facade file that owns this manifest.
    pub facade: FacadeKind,
    /// Deterministic map: `exported_name -> (source_module, source_ident)`.
    pub exports: BTreeMap<String, (String, String)>,
    /// Domain-separated SHA-256 digest of the canonical export entries.
    pub digest: [u8; 32],
}

impl ExportManifest {
    /// Computes the deterministic digest of an export table.
    #[must_use]
    pub fn compute_digest(
        facade: FacadeKind,
        exports: &BTreeMap<String, (String, String)>,
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(HashDomain::Gfi2GuaMod.dst());
        hasher.update_len_prefixed(facade.file_name().as_bytes());
        hasher.update(&(exports.len() as u64).to_le_bytes());
        for (exported, (src_mod, src_ident)) in exports {
            hasher.update_len_prefixed(exported.as_bytes());
            hasher.update_len_prefixed(src_mod.as_bytes());
            hasher.update_len_prefixed(src_ident.as_bytes());
        }
        hasher.finalize()
    }

    /// Verifies that this derived manifest has not drifted from the facade AST digest.
    pub fn verify_no_drift(&self, expected_digest: &[u8; 32]) -> Result<(), VisibilityError> {
        if &self.digest == expected_digest {
            Ok(())
        } else {
            Err(VisibilityError::ManifestDrift {
                facade: self.facade,
            })
        }
    }
}

/// Metadata recorded for a single top-level declaration in a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclVisibility {
    pub module: String,
    pub ident: String,
    pub namespace: Namespace,
    pub visibility: Visibility,
    pub exported_via: Option<FacadeKind>,
}

/// Package-wide visibility table enforcing zero-keyword naming rules and
/// single-SSOT `lib.gift` / `workspace.gift` re-export promotion.
#[derive(Debug, Clone, Default)]
pub struct VisibilityTable {
    decls: BTreeMap<(String, String), DeclVisibility>,
}

impl VisibilityTable {
    /// Creates an empty visibility table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a top-level declaration, inferring its initial visibility from its name:
    /// `_foo`/`_Foo` -> `FilePrivate`, otherwise `PackageInternal`.
    pub fn register_decl(
        &mut self,
        module: impl Into<String>,
        ident: impl Into<String>,
        namespace: Namespace,
    ) -> Result<Visibility, VisibilityError> {
        let module = module.into();
        let ident = ident.into();
        validate_ident_namespace(&ident, namespace)?;
        let visibility = Visibility::from_ident(&ident);
        self.decls.insert(
            (module.clone(), ident.clone()),
            DeclVisibility {
                module,
                ident,
                namespace,
                visibility,
                exported_via: None,
            },
        );
        Ok(visibility)
    }

    /// Looks up a declaration's current visibility record.
    #[must_use]
    pub fn get(&self, module: &str, ident: &str) -> Option<&DeclVisibility> {
        self.decls.get(&(module.to_owned(), ident.to_owned()))
    }

    /// Applies `bind` re-export declarations from `lib.gift` or `workspace.gift`,
    /// promoting matching `PackageInternal` items to `PublicExport` and deriving
    /// the single-SSOT `ExportManifest`.
    pub fn apply_facade_binds(
        &mut self,
        facade: FacadeKind,
        binds: &[FacadeBind],
    ) -> Result<ExportManifest, VisibilityError> {
        let mut exports: BTreeMap<String, (String, String)> = BTreeMap::new();

        for bind in binds {
            if bind.is_wildcard {
                return Err(VisibilityError::WildcardImportForbidden {
                    module_path: bind.source_module.clone(),
                });
            }
            if !bind.is_path_reexport {
                return Err(VisibilityError::FacadeNonExport {
                    facade,
                    ident: bind.source_ident.clone(),
                    reason: "facade only permits path-level `bind` re-exports",
                });
            }
            if is_file_private_ident(&bind.source_ident) {
                return Err(VisibilityError::FacadeNonExport {
                    facade,
                    ident: bind.source_ident.clone(),
                    reason: "cannot re-export file-private `_` item",
                });
            }

            let key = (bind.source_module.clone(), bind.source_ident.clone());
            let Some(entry) = self.decls.get_mut(&key) else {
                return Err(VisibilityError::CrossFilePrivateItem {
                    from_module: facade.file_name().to_owned(),
                    target_module: bind.source_module.clone(),
                    ident: bind.source_ident.clone(),
                });
            };

            if entry.visibility == Visibility::FilePrivate {
                return Err(VisibilityError::FacadeNonExport {
                    facade,
                    ident: bind.source_ident.clone(),
                    reason: "cannot re-export file-private item",
                });
            }

            let exported_name = bind.exported_name().to_owned();
            if exports.contains_key(&exported_name) {
                return Err(VisibilityError::ExportCollision {
                    facade,
                    exported_name,
                });
            }

            entry.visibility = Visibility::PublicExport;
            entry.exported_via = Some(facade);
            exports.insert(
                exported_name,
                (bind.source_module.clone(), bind.source_ident.clone()),
            );
        }

        let digest = ExportManifest::compute_digest(facade, &exports);
        Ok(ExportManifest {
            facade,
            exports,
            digest,
        })
    }

    /// Checks whether `from_module` may access `target_module.ident` under `boundary`.
    ///
    /// Rejects cross-file access to `_foo`/`_Foo` (`mod_a._Foo`) with `E-VIS-PRIVATE-ITEM`,
    /// and rejects cross-package access to non-exported `PackageInternal` items.
    pub fn check_item_access(
        &self,
        from_module: &str,
        target_module: &str,
        ident: &str,
        same_package: bool,
    ) -> Result<Visibility, VisibilityError> {
        let boundary = if from_module == target_module {
            AccessBoundary::SameFile
        } else if same_package {
            AccessBoundary::SamePackage
        } else {
            AccessBoundary::CrossPackage
        };

        // Fast-path lexical check: `_foo`/`_Foo` is unconditionally forbidden across files.
        if is_file_private_ident(ident) && boundary != AccessBoundary::SameFile {
            return Err(VisibilityError::CrossFilePrivateItem {
                from_module: from_module.to_owned(),
                target_module: target_module.to_owned(),
                ident: ident.to_owned(),
            });
        }

        let vis = self
            .decls
            .get(&(target_module.to_owned(), ident.to_owned()))
            .map_or_else(|| Visibility::from_ident(ident), |d| d.visibility);

        if vis.can_access(boundary) {
            Ok(vis)
        } else {
            Err(VisibilityError::CrossFilePrivateItem {
                from_module: from_module.to_owned(),
                target_module: target_module.to_owned(),
                ident: ident.to_owned(),
            })
        }
    }

    /// Checks struct field visibility (`_field` is file-private and forbidden across modules).
    pub fn check_field_access(
        from_module: &str,
        owner_module: &str,
        field_name: &str,
    ) -> Result<(), VisibilityError> {
        if is_file_private_ident(field_name) && from_module != owner_module {
            return Err(VisibilityError::CrossFilePrivateField {
                from_module: from_module.to_owned(),
                owner_module: owner_module.to_owned(),
                field_name: field_name.to_owned(),
            });
        }
        Ok(())
    }
}

/// Target item of a `bind` import statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportTarget {
    /// Explicit single item import (`bind mod_a.Foo`).
    Named(String),
    /// Forbidden wildcard import (`bind mod_a.*`).
    Wildcard,
}

/// Represents a top-level `bind` import statement for wildcard and namespace validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBind {
    pub module_path: String,
    pub target: ImportTarget,
    pub alias: Option<String>,
}

/// Rejects `bind mod.*` wildcard imports with canonical `E-SYN-WILDCARD-IMPORT`.
pub fn check_import_bind(bind: &ImportBind) -> Result<(), VisibilityError> {
    match &bind.target {
        ImportTarget::Wildcard => Err(VisibilityError::WildcardImportForbidden {
            module_path: bind.module_path.clone(),
        }),
        ImportTarget::Named(_) => Ok(()),
    }
}

/// Validates that `ident`'s lexical case matches `namespace`:
/// - `TypeNs` requires `UpperIdent` (`Foo`, `_Foo`)
/// - `ValueNs` and `ModNs` require `LowerIdent` (`foo`, `_foo`)
pub fn validate_ident_namespace(ident: &str, namespace: Namespace) -> Result<(), VisibilityError> {
    let case = classify_ident_case(ident);
    let valid = matches!(
        (namespace, case),
        (Namespace::TypeNs, IdentCase::UpperIdent)
            | (Namespace::ValueNs | Namespace::ModNs, IdentCase::LowerIdent)
    );
    if valid {
        Ok(())
    } else {
        Err(VisibilityError::InvalidIdentCase {
            ident: ident.to_owned(),
            namespace,
            found: case,
        })
    }
}

/// Per-module namespace registry enforcing:
/// 1. `TypeNs` (`UpperIdent`) vs `ValueNs` / `ModNs` (`LowerIdent`) case discipline;
/// 2. `ModNs ∩ ValueNs = ∅` (`E-RES-MOD-VAL-COLLISION`);
/// 3. Zero wildcard imports (`bind mod.*` -> `E-SYN-WILDCARD-IMPORT`).
#[derive(Debug, Clone, Default)]
pub struct NamespaceScope {
    type_ns: BTreeSet<String>,
    value_ns: BTreeSet<String>,
    mod_ns: BTreeSet<String>,
}

impl NamespaceScope {
    /// Creates an empty namespace scope.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `name` into `namespace`, checking lexical case and `ModNs ∩ ValueNs = ∅`.
    pub fn insert(
        &mut self,
        namespace: Namespace,
        name: impl Into<String>,
    ) -> Result<(), VisibilityError> {
        let name = name.into();
        validate_ident_namespace(&name, namespace)?;

        match namespace {
            Namespace::TypeNs => {
                self.type_ns.insert(name);
            }
            Namespace::ValueNs => {
                if self.mod_ns.contains(&name) {
                    return Err(VisibilityError::ModValueCollision { name });
                }
                self.value_ns.insert(name);
            }
            Namespace::ModNs => {
                if self.value_ns.contains(&name) {
                    return Err(VisibilityError::ModValueCollision { name });
                }
                self.mod_ns.insert(name);
            }
        }
        Ok(())
    }

    /// Validates and records a `bind` import into the appropriate namespace.
    ///
    /// Rejects `bind mod.*` wildcard imports (`E-SYN-WILDCARD-IMPORT`) and any
    /// `ModNs ∩ ValueNs` collision (`E-RES-MOD-VAL-COLLISION`).
    pub fn apply_import(
        &mut self,
        bind: &ImportBind,
        namespace: Namespace,
    ) -> Result<(), VisibilityError> {
        check_import_bind(bind)?;
        let bound_name = match &bind.target {
            ImportTarget::Named(name) => bind.alias.as_deref().unwrap_or(name.as_str()),
            ImportTarget::Wildcard => {
                return Err(VisibilityError::WildcardImportForbidden {
                    module_path: bind.module_path.clone(),
                });
            }
        };
        self.insert(namespace, bound_name)
    }

    /// Verifies `ModNs ∩ ValueNs = ∅` across the entire scope.
    pub fn check_disjoint(&self) -> Result<(), VisibilityError> {
        if let Some(collision) = self.mod_ns.intersection(&self.value_ns).next() {
            return Err(VisibilityError::ModValueCollision {
                name: collision.clone(),
            });
        }
        Ok(())
    }

    /// Returns `true` if `name` is bound in `namespace`.
    #[must_use]
    pub fn contains(&self, namespace: Namespace, name: &str) -> bool {
        match namespace {
            Namespace::TypeNs => self.type_ns.contains(name),
            Namespace::ValueNs => self.value_ns.contains(name),
            Namespace::ModNs => self.mod_ns.contains(name),
        }
    }
}

/// Canonical visibility and namespace errors mapped 1:1 to `gift_ir::diag::DiagCode`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisibilityError {
    /// Cross-file access to a `_foo`/`_Foo` file-private item or unexported item (`E-VIS-PRIVATE-ITEM`).
    CrossFilePrivateItem {
        from_module: String,
        target_module: String,
        ident: String,
    },
    /// Cross-file access to a `_field` file-private struct field (`E-VIS-PRIVATE-FIELD`).
    CrossFilePrivateField {
        from_module: String,
        owner_module: String,
        field_name: String,
    },
    /// Public/wider declaration references a less-visible type or port (`E-VIS-LEAK`).
    VisibilityLeak {
        decl_name: String,
        decl_vis: Visibility,
        leaked_name: String,
        leaked_vis: Visibility,
    },
    /// Invalid non-path statement or `_` re-export in `lib.gift` / `workspace.gift` (`E-VIS-FACADE-NON-EXPORT`).
    FacadeNonExport {
        facade: FacadeKind,
        ident: String,
        reason: &'static str,
    },
    /// Two facade re-exports claim the same exported name (`E-VIS-EXPORT-COLLISION`).
    ExportCollision {
        facade: FacadeKind,
        exported_name: String,
    },
    /// Derived `ExportManifest` digest does not match facade AST (`E-VIS-MANIFEST-DRIFT`).
    ManifestDrift { facade: FacadeKind },
    /// Collision between `ModNs` and `ValueNs` (`E-RES-MOD-VAL-COLLISION`).
    ModValueCollision { name: String },
    /// Wildcard import `bind mod.*` is permanently banned (`E-SYN-WILDCARD-IMPORT`).
    WildcardImportForbidden { module_path: String },
    /// Identifier casing does not match its declared namespace (`UpperIdent` vs `LowerIdent`).
    InvalidIdentCase {
        ident: String,
        namespace: Namespace,
        found: IdentCase,
    },
}

impl VisibilityError {
    /// Returns the canonical `gift_ir::diag::DiagCode` for this error.
    #[must_use]
    pub const fn diag_code(&self) -> DiagCode {
        match self {
            Self::CrossFilePrivateItem { .. } => DiagCode::EVisPrivateItem,
            Self::CrossFilePrivateField { .. } => DiagCode::EVisPrivateField,
            Self::VisibilityLeak { .. } => DiagCode::EVisLeak,
            Self::FacadeNonExport { .. } => DiagCode::EVisFacadeNonExport,
            Self::ExportCollision { .. } => DiagCode::EVisExportCollision,
            Self::ManifestDrift { .. } => DiagCode::EVisManifestDrift,
            Self::ModValueCollision { .. } | Self::InvalidIdentCase { .. } => {
                DiagCode::EResModValCollision
            }
            Self::WildcardImportForbidden { .. } => DiagCode::ESynWildcardImport,
        }
    }

    /// Returns the canonical string code (e.g. `"E-VIS-PRIVATE-ITEM"`).
    #[must_use]
    pub const fn code_str(&self) -> &'static str {
        self.diag_code().as_str()
    }
}

impl fmt::Display for VisibilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CrossFilePrivateItem {
                from_module,
                target_module,
                ident,
            } => write!(
                f,
                "{}: module `{from_module}` cannot access private item `{target_module}.{ident}`",
                self.code_str()
            ),
            Self::CrossFilePrivateField {
                from_module,
                owner_module,
                field_name,
            } => write!(
                f,
                "{}: module `{from_module}` cannot access private field `{field_name}` owned by `{owner_module}`",
                self.code_str()
            ),
            Self::VisibilityLeak {
                decl_name,
                decl_vis,
                leaked_name,
                leaked_vis,
            } => write!(
                f,
                "{}: declaration `{decl_name}` ({decl_vis:?}) leaks less-visible `{leaked_name}` ({leaked_vis:?})",
                self.code_str()
            ),
            Self::FacadeNonExport {
                facade,
                ident,
                reason,
            } => write!(
                f,
                "{}: invalid facade entry `{ident}` in `{}`: {reason}",
                self.code_str(),
                facade.file_name()
            ),
            Self::ExportCollision {
                facade,
                exported_name,
            } => write!(
                f,
                "{}: duplicate export `{exported_name}` in `{}`",
                self.code_str(),
                facade.file_name()
            ),
            Self::ManifestDrift { facade } => write!(
                f,
                "{}: derived ExportManifest drifted from `{}` AST digest",
                self.code_str(),
                facade.file_name()
            ),
            Self::ModValueCollision { name } => write!(
                f,
                "{}: identifier `{name}` collides between ModNS and ValueNS (ModNS ∩ ValueNS must be empty)",
                self.code_str()
            ),
            Self::WildcardImportForbidden { module_path } => write!(
                f,
                "{}: wildcard import `bind {module_path}.*` is forbidden",
                self.code_str()
            ),
            Self::InvalidIdentCase {
                ident,
                namespace,
                found,
            } => write!(
                f,
                "{}: identifier `{ident}` ({found:?}) is invalid for namespace {namespace:?}",
                self.code_str()
            ),
        }
    }
}

impl std::error::Error for VisibilityError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_file_underscore_foo_is_rejected_with_canonical_error() {
        let mut table = VisibilityTable::new();
        assert_eq!(
            table.register_decl("mod_a", "_Foo", Namespace::TypeNs),
            Ok(Visibility::FilePrivate)
        );
        assert_eq!(
            table.register_decl("mod_a", "_helper", Namespace::ValueNs),
            Ok(Visibility::FilePrivate)
        );
        assert_eq!(
            table.register_decl("mod_a", "PublicInPkg", Namespace::TypeNs),
            Ok(Visibility::PackageInternal)
        );

        // Same-file access to `_Foo` succeeds.
        assert_eq!(
            table.check_item_access("mod_a", "mod_a", "_Foo", true),
            Ok(Visibility::FilePrivate)
        );

        // Cross-file access `mod_a._Foo` from `mod_b` is rejected with E-VIS-PRIVATE-ITEM.
        let err = table
            .check_item_access("mod_b", "mod_a", "_Foo", true)
            .unwrap_err();
        assert_eq!(err.diag_code(), DiagCode::EVisPrivateItem);
        assert_eq!(err.code_str(), "E-VIS-PRIVATE-ITEM");

        // Cross-file access to `_helper` is also rejected.
        let err_val = table
            .check_item_access("mod_b", "mod_a", "_helper", true)
            .unwrap_err();
        assert_eq!(err_val.diag_code(), DiagCode::EVisPrivateItem);

        // Cross-file access to `_field` struct field is rejected with E-VIS-PRIVATE-FIELD.
        let field_err = VisibilityTable::check_field_access("mod_b", "mod_a", "_secret_field")
            .unwrap_err();
        assert_eq!(field_err.diag_code(), DiagCode::EVisPrivateField);
        assert!(VisibilityTable::check_field_access("mod_a", "mod_a", "_secret_field").is_ok());
    }

    #[test]
    fn lib_gift_and_workspace_gift_facade_reexport_promotes_to_public_export() {
        let mut table = VisibilityTable::new();
        table
            .register_decl("math", "Vec3", Namespace::TypeNs)
            .unwrap();
        table
            .register_decl("math", "dot", Namespace::ValueNs)
            .unwrap();
        table
            .register_decl("math", "_Internal", Namespace::TypeNs)
            .unwrap();

        // Before re-export, `math.Vec3` is PackageInternal: accessible in-package, denied cross-package.
        assert_eq!(
            table.check_item_access("caller", "math", "Vec3", true),
            Ok(Visibility::PackageInternal)
        );
        let denied = table
            .check_item_access("ext_pkg", "math", "Vec3", false)
            .unwrap_err();
        assert_eq!(denied.diag_code(), DiagCode::EVisPrivateItem);

        // Re-export `math.Vec3` via `lib.gift` and `math.dot` via `workspace.gift`.
        let lib_manifest = table
            .apply_facade_binds(
                FacadeKind::LibGift,
                &[FacadeBind::path_reexport(
                    FacadeKind::LibGift,
                    "math",
                    "Vec3",
                    None,
                )],
            )
            .unwrap();
        assert_eq!(
            table.get("math", "Vec3").unwrap().visibility,
            Visibility::PublicExport
        );
        assert_eq!(
            table.check_item_access("ext_pkg", "math", "Vec3", false),
            Ok(Visibility::PublicExport)
        );
        assert!(lib_manifest.verify_no_drift(&lib_manifest.digest).is_ok());

        let ws_manifest = table
            .apply_facade_binds(
                FacadeKind::WorkspaceGift,
                &[FacadeBind::path_reexport(
                    FacadeKind::WorkspaceGift,
                    "math",
                    "dot",
                    Some("vec_dot".to_owned()),
                )],
            )
            .unwrap();
        assert_eq!(
            table.get("math", "dot").unwrap().visibility,
            Visibility::PublicExport
        );
        assert_eq!(
            ws_manifest.exports.get("vec_dot"),
            Some(&("math".to_owned(), "dot".to_owned()))
        );

        // Attempting to re-export `_Internal` in `lib.gift` fails with E-VIS-FACADE-NON-EXPORT.
        let priv_err = table
            .apply_facade_binds(
                FacadeKind::LibGift,
                &[FacadeBind::path_reexport(
                    FacadeKind::LibGift,
                    "math",
                    "_Internal",
                    None,
                )],
            )
            .unwrap_err();
        assert_eq!(priv_err.diag_code(), DiagCode::EVisFacadeNonExport);

        // Duplicate export alias in the same facade fails with E-VIS-EXPORT-COLLISION.
        let dup_err = table
            .apply_facade_binds(
                FacadeKind::LibGift,
                &[
                    FacadeBind::path_reexport(
                        FacadeKind::LibGift,
                        "math",
                        "Vec3",
                        Some("Item".to_owned()),
                    ),
                    FacadeBind::path_reexport(
                        FacadeKind::LibGift,
                        "math",
                        "dot",
                        Some("Item".to_owned()),
                    ),
                ],
            )
            .unwrap_err();
        assert_eq!(dup_err.diag_code(), DiagCode::EVisExportCollision);

        // Signature visibility leak check (`PublicExport` referencing `PackageInternal`).
        let leak_err = Visibility::PublicExport
            .check_signature_leak("Vec3", &[("Helper", Visibility::PackageInternal)])
            .unwrap_err();
        assert_eq!(leak_err.diag_code(), DiagCode::EVisLeak);
    }

    #[test]
    fn mod_ns_and_value_ns_collision_and_wildcard_import_are_rejected() {
        let mut scope = NamespaceScope::new();

        // TypeNs (`UpperIdent`) coexists cleanly with ModNs/ValueNs (`LowerIdent`).
        assert!(scope.insert(Namespace::TypeNs, "Math").is_ok());
        assert!(scope.insert(Namespace::ModNs, "math").is_ok());
        assert!(scope.insert(Namespace::ValueNs, "compute").is_ok());
        assert!(scope.check_disjoint().is_ok());

        // Inserting `math` into ValueNs when `math` is already in ModNs triggers E-RES-MOD-VAL-COLLISION.
        let err1 = scope.insert(Namespace::ValueNs, "math").unwrap_err();
        assert_eq!(err1.diag_code(), DiagCode::EResModValCollision);
        assert_eq!(err1.code_str(), "E-RES-MOD-VAL-COLLISION");

        // Symmetric: inserting `compute` into ModNs when `compute` is in ValueNs fails.
        let err2 = scope.insert(Namespace::ModNs, "compute").unwrap_err();
        assert_eq!(err2.diag_code(), DiagCode::EResModValCollision);

        // Wildcard import `bind math.*` is permanently banned with E-SYN-WILDCARD-IMPORT.
        let wildcard = ImportBind {
            module_path: "math".to_owned(),
            target: ImportTarget::Wildcard,
            alias: None,
        };
        let wc_err = scope.apply_import(&wildcard, Namespace::ValueNs).unwrap_err();
        assert_eq!(wc_err.diag_code(), DiagCode::ESynWildcardImport);
        assert_eq!(wc_err.code_str(), "E-SYN-WILDCARD-IMPORT");

        // Named import succeeds and respects namespace case rules.
        let named = ImportBind {
            module_path: "math".to_owned(),
            target: ImportTarget::Named("Vec3".to_owned()),
            alias: None,
        };
        assert!(scope.apply_import(&named, Namespace::TypeNs).is_ok());
        assert!(scope.contains(Namespace::TypeNs, "Vec3"));
    }
}
