// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M6)
//! 4-state `StaleView<E>` state machine (`Fresh` / `Submitting` / `StaleConflict` / `Recovered`)
//! and deterministic deduplicating idempotency tokens (`#![no_std]`).

use crate::sha256_nostd;

// Centralized canonical diagnostic code table (SSOT within this module).
pub const ERR_M6_INFLIGHT_CONFLICT: &str = "E-M6-INFLIGHT-CONFLICT";
pub const ERR_M6_MUST_RECOVER: &str = "E-M6-MUST-RECOVER";
pub const ERR_M6_CAUSAL_OUT_OF_ORDER: &str = "E-M6-CAUSAL-OUT-OF-ORDER";
pub const ERR_M6_SCHEMA_DRIFT: &str = "E-M6-SCHEMA-DRIFT";

/// Lifecycle phase of the 4-state client view.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPhase {
    Fresh = 0,
    Submitting = 1,
    StaleConflict = 2,
    Recovered = 3,
}

#[inline(always)]
const fn nibble_to_hex(n: u8) -> u8 {
    if n < 10 { b'0' + n } else { b'a' + (n - 10) }
}

/// Deterministic 128-bit idempotency token preventing duplicate submissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdempotencyToken(pub [u8; 16]);

impl IdempotencyToken {
    /// Deterministically derives a 128-bit token from `schema_fp`, `entity_id`, `base_version`, `command_fp`, and `client_nonce`.
    pub const fn derive(
        schema_fp: u64,
        entity_id: u64,
        base_version: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> Self {
        const DOMAIN: [u8; 16] = *b"gift.m6.idemp.v1";
        let [
            d0,
            d1,
            d2,
            d3,
            d4,
            d5,
            d6,
            d7,
            d8,
            d9,
            d10,
            d11,
            d12,
            d13,
            d14,
            d15,
        ] = DOMAIN;
        let [a0, a1, a2, a3, a4, a5, a6, a7] = schema_fp.to_be_bytes();
        let [b0, b1, b2, b3, b4, b5, b6, b7] = entity_id.to_be_bytes();
        let [c0, c1, c2, c3, c4, c5, c6, c7] = base_version.to_be_bytes();
        let [e0, e1, e2, e3, e4, e5, e6, e7] = command_fp.to_be_bytes();
        let [f0, f1, f2, f3, f4, f5, f6, f7] = client_nonce.to_be_bytes();
        let buf = [
            d0, d1, d2, d3, d4, d5, d6, d7, d8, d9, d10, d11, d12, d13, d14, d15, a0, a1, a2, a3,
            a4, a5, a6, a7, b0, b1, b2, b3, b4, b5, b6, b7, c0, c1, c2, c3, c4, c5, c6, c7, e0, e1,
            e2, e3, e4, e5, e6, e7, f0, f1, f2, f3, f4, f5, f6, f7,
        ];
        let [
            h0,
            h1,
            h2,
            h3,
            h4,
            h5,
            h6,
            h7,
            h8,
            h9,
            h10,
            h11,
            h12,
            h13,
            h14,
            h15,
            ..,
        ] = sha256_nostd(&buf);
        Self([
            h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15,
        ])
    }

    /// Zero-allocation encoding into 32 lowercase hexadecimal ASCII bytes (suitable for an `Idempotency-Key` HTTP header).
    pub const fn to_hex_bytes(&self) -> [u8; 32] {
        let [
            b0,
            b1,
            b2,
            b3,
            b4,
            b5,
            b6,
            b7,
            b8,
            b9,
            b10,
            b11,
            b12,
            b13,
            b14,
            b15,
        ] = self.0;
        [
            nibble_to_hex(b0 >> 4),
            nibble_to_hex(b0 & 0x0f),
            nibble_to_hex(b1 >> 4),
            nibble_to_hex(b1 & 0x0f),
            nibble_to_hex(b2 >> 4),
            nibble_to_hex(b2 & 0x0f),
            nibble_to_hex(b3 >> 4),
            nibble_to_hex(b3 & 0x0f),
            nibble_to_hex(b4 >> 4),
            nibble_to_hex(b4 & 0x0f),
            nibble_to_hex(b5 >> 4),
            nibble_to_hex(b5 & 0x0f),
            nibble_to_hex(b6 >> 4),
            nibble_to_hex(b6 & 0x0f),
            nibble_to_hex(b7 >> 4),
            nibble_to_hex(b7 & 0x0f),
            nibble_to_hex(b8 >> 4),
            nibble_to_hex(b8 & 0x0f),
            nibble_to_hex(b9 >> 4),
            nibble_to_hex(b9 & 0x0f),
            nibble_to_hex(b10 >> 4),
            nibble_to_hex(b10 & 0x0f),
            nibble_to_hex(b11 >> 4),
            nibble_to_hex(b11 & 0x0f),
            nibble_to_hex(b12 >> 4),
            nibble_to_hex(b12 & 0x0f),
            nibble_to_hex(b13 >> 4),
            nibble_to_hex(b13 & 0x0f),
            nibble_to_hex(b14 >> 4),
            nibble_to_hex(b14 & 0x0f),
            nibble_to_hex(b15 >> 4),
            nibble_to_hex(b15 & 0x0f),
        ]
    }
}

/// Submission ticket indicating whether the caller is reusing an existing token for an idempotent retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubmitTicket {
    pub token: IdempotencyToken,
    pub base_version: u64,
    pub attempt: u32,
    pub reused: bool,
}

/// Error codes for invalid view state transitions.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// Attempted to submit a different `command_fp` while in `Submitting` (`E-M6-INFLIGHT-CONFLICT`).
    InFlightDifferentCommand = 2001,
    /// Attempted to submit directly from `StaleConflict` without recovering first (`E-M6-MUST-RECOVER`).
    MustRecoverBeforeSubmit = 2002,
    /// Submission acknowledgement is only permitted while in `Submitting`.
    NotSubmitting = 2003,
    /// Server version did not strictly advance (guards against out-of-order or regressed updates).
    NonMonotonicVersion = 2004,
    /// Recovery is only permitted while in `StaleConflict`.
    NotInConflict = 2005,
    /// Missing server conflict snapshot.
    MissingServerSnapshot = 2006,
    /// Client/server schema fingerprint mismatch (`E-M6-SCHEMA-DRIFT`).
    SchemaDrift = 2007,
}

impl TransitionError {
    /// Maps transition errors to their canonical SPEC-M6 diagnostic codes.
    #[inline]
    pub const fn diagnostic_code(self) -> Option<&'static str> {
        match self {
            Self::InFlightDifferentCommand => Some(ERR_M6_INFLIGHT_CONFLICT),
            Self::MustRecoverBeforeSubmit => Some(ERR_M6_MUST_RECOVER),
            Self::NonMonotonicVersion => Some(ERR_M6_CAUSAL_OUT_OF_ORDER),
            Self::SchemaDrift => Some(ERR_M6_SCHEMA_DRIFT),
            Self::NotSubmitting | Self::NotInConflict | Self::MissingServerSnapshot => None,
        }
    }
}

/// Pass-5 Causal UI epoch watermark accompanying every server projection or acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalEpoch {
    pub logical_clock: u64,
    pub causal_tx_id: u64,
    pub schema_fp: u64,
}

/// Structured `#![no_std]` diagnostic emitted by Pass-5 Causal UI & `StaleView` guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalUiDiagnostic {
    pub code: &'static str,
    pub error: TransitionError,
    pub expected_watermark: u64,
    pub observed_value: u64,
}

/// Monotonic Lamport/causal watermark guard enforcing schema alignment and causal ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalWatermarkGuard {
    schema_fp: u64,
    committed_clock: u64,
    last_tx_id: u64,
}

impl CausalWatermarkGuard {
    pub const fn new(schema_fp: u64, initial_clock: u64) -> Self {
        Self {
            schema_fp,
            committed_clock: initial_clock,
            last_tx_id: 0,
        }
    }

    #[inline]
    pub const fn schema_fp(&self) -> u64 {
        self.schema_fp
    }

    #[inline]
    pub const fn committed_clock(&self) -> u64 {
        self.committed_clock
    }

    #[inline]
    pub const fn last_tx_id(&self) -> u64 {
        self.last_tx_id
    }

    /// Validates and advances the causal watermark for an incoming Pass-5 projection epoch:
    /// - Rejects mismatched `schema_fp` with `E-M6-SCHEMA-DRIFT`.
    /// - Rejects regressed `logical_clock` (or regressed `causal_tx_id` at the same clock)
    ///   with `E-M6-CAUSAL-OUT-OF-ORDER`.
    pub fn apply_epoch(&mut self, epoch: CausalEpoch) -> Result<(), CausalUiDiagnostic> {
        if epoch.schema_fp != self.schema_fp {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_SCHEMA_DRIFT,
                error: TransitionError::SchemaDrift,
                expected_watermark: self.schema_fp,
                observed_value: epoch.schema_fp,
            });
        }
        if epoch.logical_clock < self.committed_clock
            || (epoch.logical_clock == self.committed_clock && epoch.causal_tx_id < self.last_tx_id)
        {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_CAUSAL_OUT_OF_ORDER,
                error: TransitionError::NonMonotonicVersion,
                expected_watermark: self.committed_clock,
                observed_value: epoch.logical_clock,
            });
        }
        self.committed_clock = epoch.logical_clock;
        self.last_tx_id = epoch.causal_tx_id;
        Ok(())
    }
}

/// Non-generic state metadata factored out of `StaleView<E>` so state-machine
/// transitions and SHA-256 token derivation compile once per Wasm module
/// regardless of how many entity types `E` are instantiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewMeta {
    entity_id: u64,
    schema_fp: u64,
    phase: ViewPhase,
    view_version: u64,
    server_version: u64,
    active_command_fp: Option<u64>,
    active_token: Option<IdempotencyToken>,
    submit_attempts: u32,
}

impl ViewMeta {
    const fn new(entity_id: u64, schema_fp: u64, initial_version: u64) -> Self {
        Self {
            entity_id,
            schema_fp,
            phase: ViewPhase::Fresh,
            view_version: initial_version,
            server_version: initial_version,
            active_command_fp: None,
            active_token: None,
            submit_attempts: 0,
        }
    }

    #[inline(never)]
    fn begin_submit(
        &mut self,
        command_fp: u64,
        client_nonce: u64,
    ) -> Result<SubmitTicket, TransitionError> {
        match self.phase {
            ViewPhase::Fresh | ViewPhase::Recovered => {
                let token = IdempotencyToken::derive(
                    self.schema_fp,
                    self.entity_id,
                    self.view_version,
                    command_fp,
                    client_nonce,
                );
                self.phase = ViewPhase::Submitting;
                self.active_command_fp = Some(command_fp);
                self.active_token = Some(token);
                self.submit_attempts = 1;
                Ok(SubmitTicket {
                    token,
                    base_version: self.view_version,
                    attempt: 1,
                    reused: false,
                })
            }
            ViewPhase::Submitting => {
                if self.active_command_fp == Some(command_fp)
                    && let Some(token) = self.active_token
                {
                    self.submit_attempts = self.submit_attempts.saturating_add(1);
                    return Ok(SubmitTicket {
                        token,
                        base_version: self.view_version,
                        attempt: self.submit_attempts,
                        reused: true,
                    });
                }
                Err(TransitionError::InFlightDifferentCommand)
            }
            ViewPhase::StaleConflict => Err(TransitionError::MustRecoverBeforeSubmit),
        }
    }

    #[inline(never)]
    fn on_commit_ok(&mut self, new_version: u64) -> Result<(), TransitionError> {
        if self.phase != ViewPhase::Submitting {
            return Err(TransitionError::NotSubmitting);
        }
        if new_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.view_version = new_version;
        self.server_version = new_version;
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::Fresh;
        Ok(())
    }

    #[inline(never)]
    fn on_stale_conflict(&mut self, server_version: u64) -> Result<(), TransitionError> {
        if server_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.server_version = server_version;
        // Invalidate the previous base-version idempotency token so it cannot be reused after recovery.
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::StaleConflict;
        Ok(())
    }

    #[inline]
    fn finish_recover(&mut self) {
        self.view_version = self.server_version;
        self.phase = ViewPhase::Recovered;
    }
}

/// Client-side 4-state view machine: `Fresh` / `Submitting` / `StaleConflict` / `Recovered`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleView<E> {
    meta: ViewMeta,
    local_draft: E,
    server_snapshot: Option<E>,
}

impl<E> StaleView<E> {
    pub const fn new(entity_id: u64, schema_fp: u64, initial_version: u64, entity: E) -> Self {
        Self {
            meta: ViewMeta::new(entity_id, schema_fp, initial_version),
            local_draft: entity,
            server_snapshot: None,
        }
    }

    #[inline]
    pub const fn schema_fp(&self) -> u64 {
        self.meta.schema_fp
    }

    #[inline]
    pub const fn phase(&self) -> ViewPhase {
        self.meta.phase
    }

    #[inline]
    pub const fn view_version(&self) -> u64 {
        self.meta.view_version
    }

    #[inline]
    pub const fn server_version(&self) -> u64 {
        self.meta.server_version
    }

    #[inline]
    pub const fn local_draft(&self) -> &E {
        &self.local_draft
    }

    #[inline]
    pub fn local_draft_mut(&mut self) -> Result<&mut E, TransitionError> {
        if self.meta.phase == ViewPhase::Submitting {
            return Err(TransitionError::InFlightDifferentCommand);
        }
        Ok(&mut self.local_draft)
    }

    #[inline]
    pub const fn server_snapshot(&self) -> Option<&E> {
        self.server_snapshot.as_ref()
    }

    #[inline]
    pub const fn active_token(&self) -> Option<IdempotencyToken> {
        self.meta.active_token
    }

    /// Initiates or retries a submission:
    /// - `Fresh` / `Recovered` -> issues a new token and transitions to `Submitting`
    /// - `Submitting` (same `command_fp`) -> reuses the same `IdempotencyToken` to prevent duplicates
    /// - `Submitting` (different `command_fp`) -> rejected
    /// - `StaleConflict` -> rejected; recovery must be performed first
    #[inline]
    pub fn begin_submit(
        &mut self,
        command_fp: u64,
        client_nonce: u64,
    ) -> Result<SubmitTicket, TransitionError> {
        self.meta.begin_submit(command_fp, client_nonce)
    }

    /// Pass-5 checked submission entrypoint emitting canonical `E-M6-*` diagnostics:
    /// - `E-M6-SCHEMA-DRIFT` when `schema_fp` diverges from the view's manifest fingerprint
    /// - `E-M6-INFLIGHT-CONFLICT` when a different `command_fp` is submitted while `Submitting`
    /// - `E-M6-MUST-RECOVER` when submitted while in `StaleConflict` prior to recovery
    pub fn begin_submit_checked(
        &mut self,
        schema_fp: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> Result<SubmitTicket, CausalUiDiagnostic> {
        if schema_fp != self.meta.schema_fp {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_SCHEMA_DRIFT,
                error: TransitionError::SchemaDrift,
                expected_watermark: self.meta.schema_fp,
                observed_value: schema_fp,
            });
        }
        match self.meta.begin_submit(command_fp, client_nonce) {
            Ok(ticket) => Ok(ticket),
            Err(TransitionError::InFlightDifferentCommand) => Err(CausalUiDiagnostic {
                code: ERR_M6_INFLIGHT_CONFLICT,
                error: TransitionError::InFlightDifferentCommand,
                expected_watermark: self.meta.active_command_fp.unwrap_or(0),
                observed_value: command_fp,
            }),
            Err(TransitionError::MustRecoverBeforeSubmit) => Err(CausalUiDiagnostic {
                code: ERR_M6_MUST_RECOVER,
                error: TransitionError::MustRecoverBeforeSubmit,
                expected_watermark: self.meta.server_version,
                observed_value: self.meta.view_version,
            }),
            Err(other) => Err(CausalUiDiagnostic {
                code: other
                    .diagnostic_code()
                    .unwrap_or(ERR_M6_CAUSAL_OUT_OF_ORDER),
                error: other,
                expected_watermark: self.meta.view_version,
                observed_value: command_fp,
            }),
        }
    }

    /// Server commit acknowledgement (`200`/`201`): `Submitting` -> `Fresh`.
    #[inline]
    pub fn on_commit_ok(&mut self, new_version: u64, committed: E) -> Result<(), TransitionError> {
        self.meta.on_commit_ok(new_version)?;
        self.local_draft = committed;
        self.server_snapshot = None;
        Ok(())
    }

    /// Pass-5 checked commit acknowledgement enforcing schema alignment, recovery discipline,
    /// and strict causal monotonicity (`E-M6-SCHEMA-DRIFT`, `E-M6-MUST-RECOVER`, `E-M6-CAUSAL-OUT-OF-ORDER`).
    pub fn on_commit_ok_checked(
        &mut self,
        epoch: CausalEpoch,
        new_version: u64,
        committed: E,
    ) -> Result<(), CausalUiDiagnostic> {
        if epoch.schema_fp != self.meta.schema_fp {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_SCHEMA_DRIFT,
                error: TransitionError::SchemaDrift,
                expected_watermark: self.meta.schema_fp,
                observed_value: epoch.schema_fp,
            });
        }
        if self.meta.phase == ViewPhase::StaleConflict {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_MUST_RECOVER,
                error: TransitionError::MustRecoverBeforeSubmit,
                expected_watermark: self.meta.server_version,
                observed_value: self.meta.view_version,
            });
        }
        if new_version <= self.meta.view_version || epoch.logical_clock < self.meta.view_version {
            let observed = if new_version <= self.meta.view_version {
                new_version
            } else {
                epoch.logical_clock
            };
            return Err(CausalUiDiagnostic {
                code: ERR_M6_CAUSAL_OUT_OF_ORDER,
                error: TransitionError::NonMonotonicVersion,
                expected_watermark: self.meta.view_version,
                observed_value: observed,
            });
        }
        match self.on_commit_ok(new_version, committed) {
            Ok(()) => Ok(()),
            Err(err) => Err(CausalUiDiagnostic {
                code: err.diagnostic_code().unwrap_or(ERR_M6_CAUSAL_OUT_OF_ORDER),
                error: err,
                expected_watermark: self.meta.view_version,
                observed_value: new_version,
            }),
        }
    }

    /// Handles a server version conflict (`409 Conflict`) or stale-view push notification, transitioning to `StaleConflict`.
    #[inline]
    pub fn on_stale_conflict(
        &mut self,
        server_version: u64,
        server_snapshot: E,
    ) -> Result<(), TransitionError> {
        self.meta.on_stale_conflict(server_version)?;
        self.server_snapshot = Some(server_snapshot);
        Ok(())
    }

    /// Pass-5 checked stale-conflict handler enforcing schema alignment and causal monotonicity
    /// (`E-M6-SCHEMA-DRIFT`, `E-M6-CAUSAL-OUT-OF-ORDER`).
    pub fn on_stale_conflict_checked(
        &mut self,
        epoch: CausalEpoch,
        server_version: u64,
        server_snapshot: E,
    ) -> Result<(), CausalUiDiagnostic> {
        if epoch.schema_fp != self.meta.schema_fp {
            return Err(CausalUiDiagnostic {
                code: ERR_M6_SCHEMA_DRIFT,
                error: TransitionError::SchemaDrift,
                expected_watermark: self.meta.schema_fp,
                observed_value: epoch.schema_fp,
            });
        }
        if server_version <= self.meta.view_version || epoch.logical_clock < self.meta.view_version
        {
            let observed = if server_version <= self.meta.view_version {
                server_version
            } else {
                epoch.logical_clock
            };
            return Err(CausalUiDiagnostic {
                code: ERR_M6_CAUSAL_OUT_OF_ORDER,
                error: TransitionError::NonMonotonicVersion,
                expected_watermark: self.meta.view_version,
                observed_value: observed,
            });
        }
        match self.on_stale_conflict(server_version, server_snapshot) {
            Ok(()) => Ok(()),
            Err(err) => Err(CausalUiDiagnostic {
                code: err.diagnostic_code().unwrap_or(ERR_M6_CAUSAL_OUT_OF_ORDER),
                error: err,
                expected_watermark: self.meta.view_version,
                observed_value: server_version,
            }),
        }
    }

    /// Deterministic rebase recovery: `StaleConflict` -> `Recovered`.
    /// `merge_fn(local_draft, server_snapshot) -> merged_draft`
    pub fn recover_with<F>(&mut self, merge_fn: F) -> Result<(), TransitionError>
    where
        F: FnOnce(&E, &E) -> E,
    {
        if self.meta.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let Some(ref srv) = self.server_snapshot else {
            return Err(TransitionError::MissingServerSnapshot);
        };
        let merged = merge_fn(&self.local_draft, srv);
        self.local_draft = merged;
        self.server_snapshot = None;
        self.meta.finish_recover();
        Ok(())
    }

    /// Discards the local draft and adopts the server snapshot directly: `StaleConflict` -> `Recovered`.
    pub fn accept_server_snapshot(&mut self) -> Result<(), TransitionError> {
        if self.meta.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let srv = self
            .server_snapshot
            .take()
            .ok_or(TransitionError::MissingServerSnapshot)?;
        self.local_draft = srv;
        self.meta.finish_recover();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct OrderDraft {
        amount_cents: i64,
        note_code: u32,
    }

    #[test]
    fn duplicate_submit_reuses_exact_idempotency_token() {
        let mut view = StaleView::new(
            42,
            0xdeadbeef,
            1,
            OrderDraft {
                amount_cents: 500,
                note_code: 1,
            },
        );
        let t1 = view.begin_submit(0x1111, 99).unwrap();
        assert!(!t1.reused);
        assert_eq!(t1.attempt, 1);
        assert_eq!(view.phase(), ViewPhase::Submitting);

        // Double-click or network timeout retry (reuses the exact same token for the same `command_fp` even with a different nonce).
        let t2 = view.begin_submit(0x1111, 100).unwrap();
        assert!(t2.reused);
        assert_eq!(t2.attempt, 2);
        assert_eq!(t1.token, t2.token);

        // A different command is rejected while a submission is in flight.
        assert_eq!(
            view.begin_submit(0x2222, 101),
            Err(TransitionError::InFlightDifferentCommand)
        );
    }

    #[test]
    fn full_4_state_conflict_recovery_and_resubmit_cycle() {
        let mut view = StaleView::new(
            7,
            0xcafe,
            3,
            OrderDraft {
                amount_cents: 1000,
                note_code: 10,
            },
        );
        let t1 = view.begin_submit(0xaaaa, 1).unwrap();
        assert_eq!(view.phase(), ViewPhase::Submitting);

        // Server has advanced to version 5 and returns 409 Conflict.
        view.on_stale_conflict(
            5,
            OrderDraft {
                amount_cents: 1200,
                note_code: 10,
            },
        )
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::StaleConflict);
        assert_eq!(view.active_token(), None);

        // Resubmission is forbidden until recovery completes.
        assert_eq!(
            view.begin_submit(0xaaaa, 2),
            Err(TransitionError::MustRecoverBeforeSubmit)
        );

        // Merge recovery (keep local `note_code`, adopt server `amount_cents`).
        view.recover_with(|local, server| OrderDraft {
            amount_cents: server.amount_cents,
            note_code: local.note_code,
        })
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::Recovered);
        assert_eq!(view.view_version(), 5);

        // Issue a new token based on the updated base version 5 and resubmit.
        let t2 = view.begin_submit(0xaaaa, 2).unwrap();
        assert!(!t2.reused);
        assert_ne!(t1.token, t2.token);
        assert_eq!(t2.base_version, 5);

        // Final submission succeeds and returns to `Fresh`.
        view.on_commit_ok(
            6,
            OrderDraft {
                amount_cents: 1200,
                note_code: 10,
            },
        )
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::Fresh);
        assert_eq!(view.view_version(), 6);
    }

    #[test]
    fn token_hex_encoding_is_lowercase_32_ascii() {
        let tok = IdempotencyToken::derive(1, 2, 3, 4, 5);
        let hex = tok.to_hex_bytes();
        let s = core::str::from_utf8(&hex).unwrap();
        assert_eq!(s.len(), 32);
        assert!(s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    }

    #[test]
    fn pass5_causal_ui_emits_all_four_canonical_m6_diagnostics() {
        const SCHEMA_FP: u64 = 0x1122_3344_5566_7788;
        let mut guard = CausalWatermarkGuard::new(SCHEMA_FP, 10);

        // 1. E-M6-SCHEMA-DRIFT via CausalWatermarkGuard
        let drift = guard
            .apply_epoch(CausalEpoch {
                logical_clock: 11,
                causal_tx_id: 1,
                schema_fp: 0xdead_beef,
            })
            .unwrap_err();
        assert_eq!(drift.code, ERR_M6_SCHEMA_DRIFT);
        assert_eq!(drift.error, TransitionError::SchemaDrift);
        assert_eq!(drift.error.diagnostic_code(), Some(ERR_M6_SCHEMA_DRIFT));

        // Valid advance to clock 12, tx 5.
        guard
            .apply_epoch(CausalEpoch {
                logical_clock: 12,
                causal_tx_id: 5,
                schema_fp: SCHEMA_FP,
            })
            .unwrap();
        assert_eq!(guard.committed_clock(), 12);
        assert_eq!(guard.last_tx_id(), 5);

        // 2. E-M6-CAUSAL-OUT-OF-ORDER on Lamport clock regression (and tx_id regression at same clock).
        let regressed = guard
            .apply_epoch(CausalEpoch {
                logical_clock: 11,
                causal_tx_id: 6,
                schema_fp: SCHEMA_FP,
            })
            .unwrap_err();
        assert_eq!(regressed.code, ERR_M6_CAUSAL_OUT_OF_ORDER);
        assert_eq!(regressed.error, TransitionError::NonMonotonicVersion);
        assert_eq!(
            regressed.error.diagnostic_code(),
            Some(ERR_M6_CAUSAL_OUT_OF_ORDER)
        );

        let same_clock_regressed_tx = guard
            .apply_epoch(CausalEpoch {
                logical_clock: 12,
                causal_tx_id: 4,
                schema_fp: SCHEMA_FP,
            })
            .unwrap_err();
        assert_eq!(same_clock_regressed_tx.code, ERR_M6_CAUSAL_OUT_OF_ORDER);

        // 3. E-M6-INFLIGHT-CONFLICT and E-M6-SCHEMA-DRIFT on StaleView::begin_submit_checked.
        let mut view = StaleView::new(
            77,
            SCHEMA_FP,
            5,
            OrderDraft {
                amount_cents: 2500,
                note_code: 1,
            },
        );
        assert_eq!(view.schema_fp(), SCHEMA_FP);
        let submit_drift = view.begin_submit_checked(0x9999, 0xaaaa, 1).unwrap_err();
        assert_eq!(submit_drift.code, ERR_M6_SCHEMA_DRIFT);

        view.begin_submit_checked(SCHEMA_FP, 0xaaaa, 1).unwrap();
        let inflight = view.begin_submit_checked(SCHEMA_FP, 0xbbbb, 2).unwrap_err();
        assert_eq!(inflight.code, ERR_M6_INFLIGHT_CONFLICT);
        assert_eq!(inflight.error, TransitionError::InFlightDifferentCommand);
        assert_eq!(
            inflight.error.diagnostic_code(),
            Some(ERR_M6_INFLIGHT_CONFLICT)
        );

        // Out-of-order commit ack (version <= view_version) emits E-M6-CAUSAL-OUT-OF-ORDER.
        let bad_ack = view
            .on_commit_ok_checked(
                CausalEpoch {
                    logical_clock: 5,
                    causal_tx_id: 1,
                    schema_fp: SCHEMA_FP,
                },
                5,
                OrderDraft {
                    amount_cents: 2500,
                    note_code: 1,
                },
            )
            .unwrap_err();
        assert_eq!(bad_ack.code, ERR_M6_CAUSAL_OUT_OF_ORDER);

        // 4. E-M6-MUST-RECOVER after transitioning to StaleConflict.
        view.on_stale_conflict_checked(
            CausalEpoch {
                logical_clock: 7,
                causal_tx_id: 2,
                schema_fp: SCHEMA_FP,
            },
            7,
            OrderDraft {
                amount_cents: 3000,
                note_code: 2,
            },
        )
        .unwrap();
        let must_recover = view.begin_submit_checked(SCHEMA_FP, 0xaaaa, 3).unwrap_err();
        assert_eq!(must_recover.code, ERR_M6_MUST_RECOVER);
        assert_eq!(must_recover.error, TransitionError::MustRecoverBeforeSubmit);
        assert_eq!(
            must_recover.error.diagnostic_code(),
            Some(ERR_M6_MUST_RECOVER)
        );
    }
}
