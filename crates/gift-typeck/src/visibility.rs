// SPDX-License-Identifier: MPL-2.0
//! Zero-keyword visibility model, single-SSOT facade re-exports, and namespace
//! disjointness enforcement for Gift Core v1.0 (`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §3).
//! Pure Rust `std` + `gift-ir`, zero external crates, zero `unsafe`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256};

/// Zero-keyword visibility tier: `FilePrivate < PackageInternal < PublicExport`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Visibility {
    FilePrivate = 0,
    PackageInternal = 1,
    PublicExport = 2,
}

/// Caller-to-target boundary relation used during visibility enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessBoundary {
    SameFile,
    SamePackage,
    CrossPackage,
}

/// Single-SSOT declarative export facade kind (`lib.gift` or `workspace.gift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FacadeKind {
    LibGift,
    WorkspaceGift,
}

impl FacadeKind {
    /// Returns the manifest filename associated with this export facade tier.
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
    UpperIdent,
    LowerIdent,
    Invalid,
}

/// Distinct semantic namespaces (`TypeNs` = `UpperIdent`; `ModNs ∩ ValueNs = ∅`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Namespace {
    TypeNs,
    ValueNs,
    ModNs,
}

/// Returns `true` if `ident` uses the leading `_` file-private prefix.
#[must_use]
pub fn is_file_private_ident(ident: &str) -> bool {
    ident.starts_with('_')
}

/// Classifies `ident` into `UpperIdent`, `LowerIdent`, or `Invalid`.
#[must_use]
pub fn classify_ident_case(ident: &str) -> IdentCase {
    match ident.strip_prefix('_').unwrap_or(ident).as_bytes().first() {
        Some(b) if b.is_ascii_uppercase() => IdentCase::UpperIdent,
        Some(b) if b.is_ascii_lowercase() => IdentCase::LowerIdent,
        _ => IdentCase::Invalid,
    }
}

impl Visibility {
    /// Returns the numeric privilege rank (`0..=3`) of this visibility tier.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Infers default visibility (`Private` for leading `_`, else `Package`).
    #[must_use]
    pub fn from_ident(ident: &str) -> Self {
        if is_file_private_ident(ident) {
            Self::FilePrivate
        } else {
            Self::PackageInternal
        }
    }

    /// Returns `true` if a declaration with `self` visibility is accessible across `boundary`.
    #[must_use]
    pub const fn can_access(self, boundary: AccessBoundary) -> bool {
        self.rank()
            >= match boundary {
                AccessBoundary::SameFile => 0,
                AccessBoundary::SamePackage => 1,
                AccessBoundary::CrossPackage => 2,
            }
    }

    /// Checks `E-VIS-LEAK`: every referenced type/port must satisfy `self <= ref_vis`.
    ///
    /// # Errors
    /// Returns `VisibilityError` if a private/narrower type leaks.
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
    pub facade: FacadeKind,
    pub source_module: String,
    pub source_ident: String,
    pub export_alias: Option<String>,
    pub is_path_reexport: bool,
    pub is_wildcard: bool,
}

impl FacadeBind {
    /// Constructs a path re-export entry with optional alias.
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

    /// Returns the public symbol name exposed by this re-export.
    #[must_use]
    pub fn exported_name(&self) -> &str {
        self.export_alias.as_deref().unwrap_or(&self.source_ident)
    }
}

/// Read-only derived export manifest computed unilaterally from `lib.gift` / `workspace.gift`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportManifest {
    pub facade: FacadeKind,
    pub exports: BTreeMap<String, (String, String)>,
    pub digest: [u8; 32],
}

impl ExportManifest {
    /// Computes the deterministic SHA-256 digest of the export manifest.
    #[must_use]
    pub fn compute_digest(
        facade: FacadeKind,
        exports: &BTreeMap<String, (String, String)>,
    ) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(HashDomain::Gfi2GuaMod.dst());
        h.update_len_prefixed(facade.file_name().as_bytes());
        h.update(&(exports.len() as u64).to_le_bytes());
        for (exported, (src_mod, src_ident)) in exports {
            for s in [exported.as_str(), src_mod.as_str(), src_ident.as_str()] {
                h.update_len_prefixed(s.as_bytes());
            }
        }
        h.finalize()
    }

    /// Verifies that the computed manifest digest matches `expected_digest`.
    ///
    /// # Errors
    /// Returns [`VisibilityError::ManifestDrift`] if the digests differ.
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

/// Package-wide visibility table enforcing zero-keyword naming rules and facade re-exports.
#[derive(Debug, Clone, Default)]
pub struct VisibilityTable {
    decls: BTreeMap<(String, String), DeclVisibility>,
}

fn facade_err(facade: FacadeKind, ident: &str, reason: &'static str) -> VisibilityError {
    VisibilityError::FacadeNonExport {
        facade,
        ident: ident.to_owned(),
        reason,
    }
}

fn private_item_err(from: &str, target: &str, ident: &str) -> VisibilityError {
    VisibilityError::CrossFilePrivateItem {
        from_module: from.to_owned(),
        target_module: target.to_owned(),
        ident: ident.to_owned(),
    }
}

impl VisibilityTable {
    /// Creates an empty `VisibilityChecker`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a declaration in `module` with its visibility and namespace.
    ///
    /// # Errors
    /// Returns [`VisibilityError`] on namespace collision or invalid identifier.
    pub fn register_decl(
        &mut self,
        module: impl Into<String>,
        ident: impl Into<String>,
        namespace: Namespace,
    ) -> Result<Visibility, VisibilityError> {
        let (module, ident) = (module.into(), ident.into());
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

    /// Looks up the registered visibility metadata for `module::ident`.
    #[must_use]
    pub fn get(&self, module: &str, ident: &str) -> Option<&DeclVisibility> {
        self.decls.get(&(module.to_owned(), ident.to_owned()))
    }

    /// Applies `bind` re-export declarations from `lib.gift` or `workspace.gift`.
    ///
    /// # Errors
    /// Returns [`VisibilityError`] on non-exportable items, missing targets, or collisions.
    pub fn apply_facade_binds(
        &mut self,
        facade: FacadeKind,
        binds: &[FacadeBind],
    ) -> Result<ExportManifest, VisibilityError> {
        let mut exports = BTreeMap::new();
        for bind in binds {
            if bind.is_wildcard {
                return Err(VisibilityError::WildcardImportForbidden {
                    module_path: bind.source_module.clone(),
                });
            }
            if !bind.is_path_reexport {
                return Err(facade_err(
                    facade,
                    &bind.source_ident,
                    "facade only permits path-level `bind` re-exports",
                ));
            }
            if is_file_private_ident(&bind.source_ident) {
                return Err(facade_err(
                    facade,
                    &bind.source_ident,
                    "cannot re-export file-private `_` item",
                ));
            }
            let key = (bind.source_module.clone(), bind.source_ident.clone());
            let Some(entry) = self.decls.get_mut(&key) else {
                return Err(private_item_err(
                    facade.file_name(),
                    &bind.source_module,
                    &bind.source_ident,
                ));
            };
            if entry.visibility == Visibility::FilePrivate {
                return Err(facade_err(
                    facade,
                    &bind.source_ident,
                    "cannot re-export file-private item",
                ));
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
            exports.insert(exported_name, key);
        }
        let digest = ExportManifest::compute_digest(facade, &exports);
        Ok(ExportManifest {
            facade,
            exports,
            digest,
        })
    }

    /// Checks whether `from_module` may access `target_module.ident` under `same_package`.
    ///
    /// # Errors
    /// Returns `VisibilityError` if access is denied.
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
        let vis = if is_file_private_ident(ident) {
            Visibility::FilePrivate
        } else {
            self.get(target_module, ident)
                .map_or_else(|| Visibility::from_ident(ident), |d| d.visibility)
        };
        if vis.can_access(boundary) {
            Ok(vis)
        } else {
            Err(private_item_err(from_module, target_module, ident))
        }
    }

    /// Checks struct field visibility (`_field` is file-private and forbidden across modules).
    ///
    /// # Errors
    /// Returns `VisibilityError` if a `_`-prefixed field is accessed externally.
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
    Named(String),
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
///
/// # Errors
/// Returns [`VisibilityError::WildcardImportForbidden`] if `bind.is_wildcard` is `true`.
pub fn check_import_bind(bind: &ImportBind) -> Result<(), VisibilityError> {
    match &bind.target {
        ImportTarget::Wildcard => Err(VisibilityError::WildcardImportForbidden {
            module_path: bind.module_path.clone(),
        }),
        ImportTarget::Named(_) => Ok(()),
    }
}

/// Validates that `ident`'s lexical case matches `namespace`.
///
/// # Errors
/// Returns [`VisibilityError::InvalidIdentCase`] if casing violates `namespace` rules.
pub fn validate_ident_namespace(ident: &str, namespace: Namespace) -> Result<(), VisibilityError> {
    let found = classify_ident_case(ident);
    let ok = matches!(
        (namespace, found),
        (Namespace::TypeNs, IdentCase::UpperIdent)
            | (Namespace::ValueNs | Namespace::ModNs, IdentCase::LowerIdent)
    );
    if ok {
        Ok(())
    } else {
        Err(VisibilityError::InvalidIdentCase {
            ident: ident.to_owned(),
            namespace,
            found,
        })
    }
}

/// Per-module namespace registry enforcing case discipline, `ModNs ∩ ValueNs = ∅`, and no wildcards.
#[derive(Debug, Clone, Default)]
pub struct NamespaceScope {
    type_ns: BTreeSet<String>,
    value_ns: BTreeSet<String>,
    mod_ns: BTreeSet<String>,
}

impl NamespaceScope {
    /// Creates an empty `ScopeBindings` table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `name` into `namespace` within this scope, checking for collisions.
    ///
    /// # Errors
    /// Returns `VisibilityError` if `name` collides across `ModNS` and `ValueNS`.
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
            Namespace::ValueNs if self.mod_ns.contains(&name) => {
                return Err(VisibilityError::ModValueCollision { name });
            }
            Namespace::ModNs if self.value_ns.contains(&name) => {
                return Err(VisibilityError::ModValueCollision { name });
            }
            Namespace::ValueNs => {
                self.value_ns.insert(name);
            }
            Namespace::ModNs => {
                self.mod_ns.insert(name);
            }
        }
        Ok(())
    }

    /// Applies an explicit import binding into the current lexical scope.
    ///
    /// # Errors
    /// Returns [`VisibilityError`] on wildcard imports or `ModNS`/`ValueNS` collisions.
    pub fn apply_import(
        &mut self,
        bind: &ImportBind,
        namespace: Namespace,
    ) -> Result<(), VisibilityError> {
        check_import_bind(bind)?;
        let ImportTarget::Named(name) = &bind.target else {
            unreachable!("checked by check_import_bind")
        };
        self.insert(namespace, bind.alias.as_deref().unwrap_or(name.as_str()))
    }

    /// Verifies that `ModNS` and `ValueNS` are pairwise disjoint in this scope.
    ///
    /// # Errors
    /// Returns `VisibilityError` if any identifier appears in both namespaces.
    pub fn check_disjoint(&self) -> Result<(), VisibilityError> {
        if let Some(name) = self.mod_ns.intersection(&self.value_ns).next() {
            return Err(VisibilityError::ModValueCollision { name: name.clone() });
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
    CrossFilePrivateItem {
        from_module: String,
        target_module: String,
        ident: String,
    },
    CrossFilePrivateField {
        from_module: String,
        owner_module: String,
        field_name: String,
    },
    VisibilityLeak {
        decl_name: String,
        decl_vis: Visibility,
        leaked_name: String,
        leaked_vis: Visibility,
    },
    FacadeNonExport {
        facade: FacadeKind,
        ident: String,
        reason: &'static str,
    },
    ExportCollision {
        facade: FacadeKind,
        exported_name: String,
    },
    ManifestDrift {
        facade: FacadeKind,
    },
    ModValueCollision {
        name: String,
    },
    WildcardImportForbidden {
        module_path: String,
    },
    InvalidIdentCase {
        ident: String,
        namespace: Namespace,
        found: IdentCase,
    },
}

impl VisibilityError {
    /// Returns the canonical `DiagCode` for this visibility error.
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

    /// Returns the canonical `E-*` diagnostic code string for this visibility error.
    #[must_use]
    pub const fn code_str(&self) -> &'static str {
        self.diag_code().as_str()
    }
}

impl fmt::Display for VisibilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code_str();
        match self {
            Self::CrossFilePrivateItem {
                from_module,
                target_module,
                ident,
            } => write!(
                f,
                "{code}: module `{from_module}` cannot access private item `{target_module}.{ident}`"
            ),
            Self::CrossFilePrivateField {
                from_module,
                owner_module,
                field_name,
            } => write!(
                f,
                "{code}: module `{from_module}` cannot access private field `{field_name}` owned by `{owner_module}`"
            ),
            Self::VisibilityLeak {
                decl_name,
                decl_vis,
                leaked_name,
                leaked_vis,
            } => write!(
                f,
                "{code}: declaration `{decl_name}` ({decl_vis:?}) leaks less-visible `{leaked_name}` ({leaked_vis:?})"
            ),
            Self::FacadeNonExport {
                facade,
                ident,
                reason,
            } => write!(
                f,
                "{code}: invalid facade entry `{ident}` in `{}`: {reason}",
                facade.file_name()
            ),
            Self::ExportCollision {
                facade,
                exported_name,
            } => write!(
                f,
                "{code}: duplicate export `{exported_name}` in `{}`",
                facade.file_name()
            ),
            Self::ManifestDrift { facade } => write!(
                f,
                "{code}: derived ExportManifest drifted from `{}` AST digest",
                facade.file_name()
            ),
            Self::ModValueCollision { name } => write!(
                f,
                "{code}: identifier `{name}` collides between ModNS and ValueNS (ModNS ∩ ValueNS must be empty)"
            ),
            Self::WildcardImportForbidden { module_path } => write!(
                f,
                "{code}: wildcard import `bind {module_path}.*` is forbidden"
            ),
            Self::InvalidIdentCase {
                ident,
                namespace,
                found,
            } => write!(
                f,
                "{code}: identifier `{ident}` ({found:?}) is invalid for namespace {namespace:?}"
            ),
        }
    }
}

impl std::error::Error for VisibilityError {}

#[cfg(test)]
#[path = "visibility_tests.rs"]
mod tests;
