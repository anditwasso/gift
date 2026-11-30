#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Layer 4 Language Server Protocol (LSP) workspace slot and spec-immutability
//! guard placeholders.

/// Incremental LSP workspace state slot placeholder (Salsa-ready boundary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspWorkspaceSlot {
    workspace_id: String,
    revision: u64,
    active_uri: Option<String>,
    diagnostic_count: usize,
    dirty: bool,
}

impl LspWorkspaceSlot {
    /// Creates a new clean workspace slot at revision `0`.
    pub fn new(workspace_id: impl Into<String>) -> Self {
        Self {
            workspace_id: workspace_id.into(),
            revision: 0,
            active_uri: None,
            diagnostic_count: 0,
            dirty: false,
        }
    }

    /// Returns the logical workspace identifier.
    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    /// Returns the monotonically tracked document revision.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the currently focused document URI, if any.
    pub fn active_uri(&self) -> Option<&str> {
        self.active_uri.as_deref()
    }

    /// Returns the last published diagnostic count.
    pub const fn diagnostic_count(&self) -> usize {
        self.diagnostic_count
    }

    /// Returns true if pending edits have not yet been re-analyzed.
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Records a document open or edit event and marks the slot dirty.
    pub fn touch_document(&mut self, uri: impl Into<String>, revision: u64) {
        self.active_uri = Some(uri.into());
        self.revision = revision;
        self.dirty = true;
    }

    /// Records completion of incremental analysis for the current revision.
    pub fn mark_analyzed(&mut self, diagnostic_count: usize) {
        self.diagnostic_count = diagnostic_count;
        self.dirty = false;
    }
}

/// Error returned when an LSP edit or quick-fix targets a frozen spec artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecGuardError {
    ImmutableTarget { path: String },
}

/// Guard preventing LSP quick-fixes or refactorings from mutating frozen
/// normative specification and proof paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecImmutableGuard {
    protected_prefixes: Vec<String>,
    locked: bool,
}

impl SpecImmutableGuard {
    /// Constructs a locked guard protecting canonical Gift spec and proof paths.
    pub fn new_default() -> Self {
        Self {
            protected_prefixes: vec![
                String::from("docs/spec/"),
                String::from("proofs/lean4/"),
                String::from("BOUNDARY_MANIFEST.json"),
            ],
            locked: true,
        }
    }

    /// Constructs a locked guard with explicit protected path prefixes.
    pub fn with_prefixes(protected_prefixes: Vec<String>) -> Self {
        Self {
            protected_prefixes,
            locked: true,
        }
    }

    /// Returns true while immutability enforcement is active.
    pub const fn is_locked(&self) -> bool {
        self.locked
    }

    /// Returns true if `path` falls under any protected prefix.
    pub fn is_protected(&self, path: &str) -> bool {
        let normalized = path.trim_start_matches("./");
        self.protected_prefixes
            .iter()
            .any(|prefix| normalized == prefix || normalized.starts_with(prefix.as_str()))
    }

    /// Verifies that `path` is writable by LSP code actions.
    pub fn check_write_allowed(&self, path: &str) -> Result<(), SpecGuardError> {
        if self.locked && self.is_protected(path) {
            Err(SpecGuardError::ImmutableTarget {
                path: String::from(path),
            })
        } else {
            Ok(())
        }
    }
}

impl Default for SpecImmutableGuard {
    fn default() -> Self {
        Self::new_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_workspace_slot_tracks_revisions_and_dirty_state() {
        let mut slot = LspWorkspaceSlot::new("gift-main");
        assert_eq!(slot.workspace_id(), "gift-main");
        assert_eq!(slot.revision(), 0);
        assert_eq!(slot.active_uri(), None);
        assert!(!slot.is_dirty());

        slot.touch_document("file:///workspace/src/main.gift", 3);
        assert_eq!(slot.revision(), 3);
        assert_eq!(slot.active_uri(), Some("file:///workspace/src/main.gift"));
        assert!(slot.is_dirty());

        slot.mark_analyzed(2);
        assert!(!slot.is_dirty());
        assert_eq!(slot.diagnostic_count(), 2);
    }

    #[test]
    fn spec_immutable_guard_blocks_frozen_paths_and_allows_user_code() {
        let guard = SpecImmutableGuard::new_default();
        assert!(guard.is_locked());

        assert_eq!(
            guard.check_write_allowed("docs/spec/00_CONSTITUTION_AND_NUMBERS.md"),
            Err(SpecGuardError::ImmutableTarget {
                path: String::from("docs/spec/00_CONSTITUTION_AND_NUMBERS.md"),
            })
        );
        assert_eq!(
            guard.check_write_allowed("./proofs/lean4/Gift/Core.lean"),
            Err(SpecGuardError::ImmutableTarget {
                path: String::from("./proofs/lean4/Gift/Core.lean"),
            })
        );
        assert!(guard.check_write_allowed("BOUNDARY_MANIFEST.json").is_err());
        assert_eq!(guard.check_write_allowed("examples/hello.gift"), Ok(()));
    }
}
