//! @spec(SPEC-DIAG-SSOT)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Auto-generated Single-Source-of-Truth diagnostic catalog projected from
//! `docs/spec/ref/diagnostics.json` by `scripts/gen_ssot_projections.py`.
//! Do not edit manually; re-run `python3 scripts/gen_ssot_projections.py`.

pub const ERR_E_CAP_BUDGET_EXCEEDED: &str = "E-CAP-BUDGET-EXCEEDED";
pub const ERR_E_CHK_NON_EXHAUSTIVE_MATCH: &str = "E-CHK-NON-EXHAUSTIVE-MATCH";
pub const ERR_E_CHK_TYPE_MISMATCH: &str = "E-CHK-TYPE-MISMATCH";
pub const ERR_E_CHK_UNKNOWN_TYPE: &str = "E-CHK-UNKNOWN-TYPE";
pub const ERR_E_COL_NONDETERMINISTIC: &str = "E-COL-NONDETERMINISTIC";
pub const ERR_E_COMPARE_REPO_ARGS: &str = "E-COMPARE-REPO-ARGS";
pub const ERR_E_COMPARE_REPO_DIVERGENCE: &str = "E-COMPARE-REPO-DIVERGENCE";
pub const ERR_E_COMPARE_REPO_JSON: &str = "E-COMPARE-REPO-JSON";
pub const ERR_E_CONSTRUCT_INVARIANT: &str = "E-CONSTRUCT-INVARIANT";
pub const ERR_E_EFF_CAPABILITY_MISSING: &str = "E-EFF-CAPABILITY-MISSING";
pub const ERR_E_EFF_CLOSURE_ESCAPE: &str = "E-EFF-CLOSURE-ESCAPE";
pub const ERR_E_EFF_CORE_M0_IMPURE: &str = "E-EFF-CORE-M0-IMPURE";
pub const ERR_E_EFF_CPS_IN_NONCPS: &str = "E-EFF-CPS-IN-NONCPS";
pub const ERR_E_EFF_LEASE_ESCAPE: &str = "E-EFF-LEASE-ESCAPE";
pub const ERR_E_EFF_ROW_MISMATCH: &str = "E-EFF-ROW-MISMATCH";
pub const ERR_E_EFF_UNDECLARED: &str = "E-EFF-UNDECLARED";
pub const ERR_E_EFF_UNHANDLED_EFFECT: &str = "E-EFF-UNHANDLED-EFFECT";
pub const ERR_E_GATE_COVERAGE_LOW: &str = "E-GATE-COVERAGE-LOW";
pub const ERR_E_GATE_EVIDENCE_INSUFFICIENT: &str = "E-GATE-EVIDENCE-INSUFFICIENT";
pub const ERR_E_GATE_INCIDENT_HOLE_OPEN: &str = "E-GATE-INCIDENT-HOLE-OPEN";
pub const ERR_E_GATE_MISSING_REQ: &str = "E-GATE-MISSING-REQ";
pub const ERR_E_GATE_OPEN_DECIDE_HOLE: &str = "E-GATE-OPEN-DECIDE-HOLE";
pub const ERR_E_HOLES_TRIAGE_ARGS: &str = "E-HOLES-TRIAGE-ARGS";
pub const ERR_E_HOLES_TRIAGE_JSON: &str = "E-HOLES-TRIAGE-JSON";
pub const ERR_E_INV_ALWAYS_UNPROVEN: &str = "E-INV-ALWAYS-UNPROVEN";
pub const ERR_E_INV_CONFLICT_MUS: &str = "E-INV-CONFLICT-MUS";
pub const ERR_E_INV_CONSERVATION_VIOLATED: &str = "E-INV-CONSERVATION-VIOLATED";
pub const ERR_E_INV_KEEP_FRAME_BROKEN: &str = "E-INV-KEEP-FRAME-BROKEN";
pub const ERR_E_INV_NEVER_REACHABLE: &str = "E-INV-NEVER-REACHABLE";
pub const ERR_E_IO_PATH: &str = "E-IO-PATH";
pub const ERR_E_IO_READ: &str = "E-IO-READ";
pub const ERR_E_IO_SYMLINK: &str = "E-IO-SYMLINK";
pub const ERR_E_IR_LEGACY_REQUIRES_FLAG: &str = "E-IR-LEGACY-REQUIRES-FLAG";
pub const ERR_E_LEX_BIDI: &str = "E-LEX-BIDI";
pub const ERR_E_LEX_BIDI_CONTROL: &str = "E-LEX-BIDI-CONTROL";
pub const ERR_E_LEX_DEDENT_UNDERFLOW: &str = "E-LEX-DEDENT-UNDERFLOW";
pub const ERR_E_LEX_FORBIDDEN_AT: &str = "E-LEX-FORBIDDEN-AT";
pub const ERR_E_LEX_INPUT_TOO_LARGE: &str = "E-LEX-INPUT-TOO-LARGE";
pub const ERR_E_LEX_INVALID_EXPONENT: &str = "E-LEX-INVALID-EXPONENT";
pub const ERR_E_LEX_INVALID_IDENT: &str = "E-LEX-INVALID-IDENT";
pub const ERR_E_LEX_INVALID_RADIX_LIT: &str = "E-LEX-INVALID-RADIX-LIT";
pub const ERR_E_LEX_NO_BLOCK_COMMENT: &str = "E-LEX-NO-BLOCK-COMMENT";
pub const ERR_E_LEX_NO_FN_KW: &str = "E-LEX-NO-FN-KW";
pub const ERR_E_LEX_NO_MANUAL_BITWIDTH: &str = "E-LEX-NO-MANUAL-BITWIDTH";
pub const ERR_E_LEX_NO_MODULE_KW: &str = "E-LEX-NO-MODULE-KW";
pub const ERR_E_LEX_NON_ASCII_IDENT: &str = "E-LEX-NON-ASCII-IDENT";
pub const ERR_E_LIFT_DEPTH_EXCEEDED: &str = "E-LIFT-DEPTH-EXCEEDED";
pub const ERR_E_LIFT_FILE_COUNT_EXCEEDED: &str = "E-LIFT-FILE-COUNT-EXCEEDED";
pub const ERR_E_LIFT_FILE_TOO_LARGE: &str = "E-LIFT-FILE-TOO-LARGE";
pub const ERR_E_LIFT_PATH_TRAVERSAL: &str = "E-LIFT-PATH-TRAVERSAL";
pub const ERR_E_LIFT_REPO_ARGS: &str = "E-LIFT-REPO-ARGS";
pub const ERR_E_LIFT_REPO_BYTES_EXCEEDED: &str = "E-LIFT-REPO-BYTES-EXCEEDED";
pub const ERR_E_LIFT_REPO_PATH: &str = "E-LIFT-REPO-PATH";
pub const ERR_E_LIFT_REPO_SCAN: &str = "E-LIFT-REPO-SCAN";
pub const ERR_E_LIT_DURATION_NO_DAYS: &str = "E-LIT-DURATION-NO-DAYS";
pub const ERR_E_LOOP_CONTRACT_DRIFT: &str = "E-LOOP-CONTRACT-DRIFT";
pub const ERR_E_LOOP_INCIDENT_REPLAY: &str = "E-LOOP-INCIDENT-REPLAY";
pub const ERR_E_LOOP_INVALID_EVENT: &str = "E-LOOP-INVALID-EVENT";
pub const ERR_E_LOOP_ROLLBACK_TRIGGER: &str = "E-LOOP-ROLLBACK-TRIGGER";
pub const ERR_E_LOOP_SHADOW_DIVERGENCE: &str = "E-LOOP-SHADOW-DIVERGENCE";
pub const ERR_E_LOOP_SLO_BREACH: &str = "E-LOOP-SLO-BREACH";
pub const ERR_E_M6_CAUSAL_OUT_OF_ORDER: &str = "E-M6-CAUSAL-OUT-OF-ORDER";
pub const ERR_E_M6_INFLIGHT_CONFLICT: &str = "E-M6-INFLIGHT-CONFLICT";
pub const ERR_E_M6_MUST_RECOVER: &str = "E-M6-MUST-RECOVER";
pub const ERR_E_M6_SCHEMA_DRIFT: &str = "E-M6-SCHEMA-DRIFT";
pub const ERR_E_M6_WASM_BUDGET: &str = "E-M6-WASM-BUDGET";
pub const ERR_E_MEM_STACK_OVERFLOW: &str = "E-MEM-STACK-OVERFLOW";
pub const ERR_E_MIG_SEMANTIC_DRIFT: &str = "E-MIG-SEMANTIC-DRIFT";
pub const ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN: &str = "E-MOD-WILDCARD-IMPORT-FORBIDDEN";
pub const ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN: &str = "E-MUT-EXTERNAL-PARAM-FORBIDDEN";
pub const ERR_E_NUM_UNIT_MISMATCH: &str = "E-NUM-UNIT-MISMATCH";
pub const ERR_E_OBS_UNBOUNDED_CARDINALITY: &str = "E-OBS-UNBOUNDED-CARDINALITY";
pub const ERR_E_OWN_CAPTURE_ZONE_A: &str = "E-OWN-CAPTURE-ZONE-A";
pub const ERR_E_OWN_LAYOUT_WIDENED: &str = "E-OWN-LAYOUT-WIDENED";
pub const ERR_E_PAR_IMMUTABLE_REBIND: &str = "E-PAR-IMMUTABLE-REBIND";
pub const ERR_E_PAR_INDUCTION_VAR_MUTATED: &str = "E-PAR-INDUCTION-VAR-MUTATED";
pub const ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP: &str = "E-PAR-LOOP-CTRL-OUTSIDE-LOOP";
pub const ERR_E_PAR_MUT_RECEIVER: &str = "E-PAR-MUT-RECEIVER";
pub const ERR_E_PAR_PURE_CALL_DISCARD: &str = "E-PAR-PURE-CALL-DISCARD";
pub const ERR_E_PAR_SLOT_CAPTURE: &str = "E-PAR-SLOT-CAPTURE";
pub const ERR_E_PAR_SLOT_OUT_OF_SCOPE: &str = "E-PAR-SLOT-OUT-OF-SCOPE";
pub const ERR_E_PAR_SLOT_OUTSIDE_FOR: &str = "E-PAR-SLOT-OUTSIDE-FOR";
pub const ERR_E_PKG_CYCLIC_DEPENDENCY: &str = "E-PKG-CYCLIC-DEPENDENCY";
pub const ERR_E_PKG_DIAMOND_CONFLICT: &str = "E-PKG-DIAMOND-CONFLICT";
pub const ERR_E_RANGE_PORT_OVERFLOW: &str = "E-RANGE-PORT-OVERFLOW";
pub const ERR_E_REC_COMPENSATE_NON_IDEMPOTENT: &str = "E-REC-COMPENSATE-NON-IDEMPOTENT";
pub const ERR_E_REC_FORBIDDEN_AUTO_RETRY: &str = "E-REC-FORBIDDEN-AUTO-RETRY";
pub const ERR_E_REC_NESTED_COMPENSATE: &str = "E-REC-NESTED-COMPENSATE";
pub const ERR_E_REC_NON_MONOTONIC_DEADLINE: &str = "E-REC-NON-MONOTONIC-DEADLINE";
pub const ERR_E_REC_RETRY_NON_IDEMPOTENT: &str = "E-REC-RETRY-NON-IDEMPOTENT";
pub const ERR_E_REC_TX_IN_PARALLEL: &str = "E-REC-TX-IN-PARALLEL";
pub const ERR_E_REC_UNBOUNDED_RECURSION: &str = "E-REC-UNBOUNDED-RECURSION";
pub const ERR_E_SCOPE_FIELD_SHADOW: &str = "E-SCOPE-FIELD-SHADOW";
pub const ERR_E_SEC_FIREWALL_AUDIT_MISSING: &str = "E-SEC-FIREWALL-AUDIT-MISSING";
pub const ERR_E_SEC_SECRET_IN_INTERP: &str = "E-SEC-SECRET-IN-INTERP";
pub const ERR_E_SEC_SECRET_LEAKAGE: &str = "E-SEC-SECRET-LEAKAGE";
pub const ERR_E_SEC_TAINT_UNVALIDATED_INGRESS: &str = "E-SEC-TAINT-UNVALIDATED-INGRESS";
pub const ERR_E_SEC_ZONE_C_DEADLINE_EXCEEDED: &str = "E-SEC-ZONE-C-DEADLINE-EXCEEDED";
pub const ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A: &str = "E-SEC-ZONE-C-FFI-IN-ZONE-A";
pub const ERR_E_SEC_ZONE_C_FUEL_EXHAUSTED: &str = "E-SEC-ZONE-C-FUEL-EXHAUSTED";
pub const ERR_E_SEC_ZONE_C_PANIC_CONTAINED: &str = "E-SEC-ZONE-C-PANIC-CONTAINED";
pub const ERR_E_SSOT_LEAN_001: &str = "E-SSOT-LEAN-001";
pub const ERR_E_SSOT_LEAN_002: &str = "E-SSOT-LEAN-002";
pub const ERR_E_SSOT_LINK_001: &str = "E-SSOT-LINK-001";
pub const ERR_E_SSOT_LLMS_001: &str = "E-SSOT-LLMS-001";
pub const ERR_E_SSOT_LOCK_001: &str = "E-SSOT-LOCK-001";
pub const ERR_E_SSOT_REF_001: &str = "E-SSOT-REF-001";
pub const ERR_E_SSOT_REF_002: &str = "E-SSOT-REF-002";
pub const ERR_E_SSOT_SPEC_001: &str = "E-SSOT-SPEC-001";
pub const ERR_E_SSOT_SPEC_002: &str = "E-SSOT-SPEC-002";
pub const ERR_E_SYN_BIDI_TROJAN: &str = "E-SYN-BIDI-TROJAN";
pub const ERR_E_SYN_BLOCK_BRACE_ONLY: &str = "E-SYN-BLOCK-BRACE-ONLY";
pub const ERR_E_SYN_BOM: &str = "E-SYN-BOM";
pub const ERR_E_SYN_CHAINED_COMPARISON: &str = "E-SYN-CHAINED-COMPARISON";
pub const ERR_E_SYN_CTOR_REQUIRES_PARENS: &str = "E-SYN-CTOR-REQUIRES-PARENS";
pub const ERR_E_SYN_DUP_FIELD: &str = "E-SYN-DUP-FIELD";
pub const ERR_E_SYN_EXPECTED_EXPR: &str = "E-SYN-EXPECTED-EXPR";
pub const ERR_E_SYN_EXPECTED_IDENT: &str = "E-SYN-EXPECTED-IDENT";
pub const ERR_E_SYN_EXPECTED_ITEM: &str = "E-SYN-EXPECTED-ITEM";
pub const ERR_E_SYN_EXPECTED_PATTERN: &str = "E-SYN-EXPECTED-PATTERN";
pub const ERR_E_SYN_EXPECTED_TYPE: &str = "E-SYN-EXPECTED-TYPE";
pub const ERR_E_SYN_FOR_IN: &str = "E-SYN-FOR-IN";
pub const ERR_E_SYN_FORBIDDEN_BLOCK_COMMENT: &str = "E-SYN-FORBIDDEN-BLOCK-COMMENT";
pub const ERR_E_SYN_FORBIDDEN_OPT_CHAIN: &str = "E-SYN-FORBIDDEN-OPT-CHAIN";
pub const ERR_E_SYN_FORBIDDEN_SEMICOLON: &str = "E-SYN-FORBIDDEN-SEMICOLON";
pub const ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE: &str = "E-SYN-FORBIDDEN-TRAILING-CLOSURE";
pub const ERR_E_SYN_INVALID_NAMED_ARG: &str = "E-SYN-INVALID-NAMED-ARG";
pub const ERR_E_SYN_INVALID_UTF8: &str = "E-SYN-INVALID-UTF8";
pub const ERR_E_SYN_LEGACY_IF: &str = "E-SYN-LEGACY-IF";
pub const ERR_E_SYN_LEGACY_LET: &str = "E-SYN-LEGACY-LET";
pub const ERR_E_SYN_LEGACY_PRINTLN: &str = "E-SYN-LEGACY-PRINTLN";
pub const ERR_E_SYN_LEGACY_RETURN: &str = "E-SYN-LEGACY-RETURN";
pub const ERR_E_SYN_LEGACY_VAR: &str = "E-SYN-LEGACY-VAR";
pub const ERR_E_SYN_LEGACY_WHILE: &str = "E-SYN-LEGACY-WHILE";
pub const ERR_E_SYN_LEX_INVALID_ESCAPE: &str = "E-SYN-LEX-INVALID-ESCAPE";
pub const ERR_E_SYN_LEX_UNEXPECTED_CHAR: &str = "E-SYN-LEX-UNEXPECTED-CHAR";
pub const ERR_E_SYN_LEX_UNTERMINATED_COMMENT: &str = "E-SYN-LEX-UNTERMINATED-COMMENT";
pub const ERR_E_SYN_LEX_UNTERMINATED_STRING: &str = "E-SYN-LEX-UNTERMINATED-STRING";
pub const ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP: &str = "E-SYN-LOOP-CTRL-OUTSIDE-LOOP";
pub const ERR_E_SYN_MAX_DEPTH: &str = "E-SYN-MAX-DEPTH";
pub const ERR_E_SYN_MIXED_BLOCK_MODE: &str = "E-SYN-MIXED-BLOCK-MODE";
pub const ERR_E_SYN_MULTI_PLACEHOLDER: &str = "E-SYN-MULTI-PLACEHOLDER";
pub const ERR_E_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";
pub const ERR_E_SYN_NO_SEMICOLON: &str = "E-SYN-NO-SEMICOLON";
pub const ERR_E_SYN_NON_NFC: &str = "E-SYN-NON-NFC";
pub const ERR_E_SYN_STREAM_SAFE_OVERFLOW: &str = "E-SYN-STREAM-SAFE-OVERFLOW";
pub const ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN: &str = "E-SYN-TRAILING-CLOSURE-FORBIDDEN";
pub const ERR_E_SYN_UNEXPECTED_TOKEN: &str = "E-SYN-UNEXPECTED-TOKEN";
pub const ERR_E_SYN_UNIT_BODY: &str = "E-SYN-UNIT-BODY";
pub const ERR_E_SYNC_CONFLICT: &str = "E-SYNC-CONFLICT";
pub const ERR_E_SYNC_UPSTREAM_ARGS: &str = "E-SYNC-UPSTREAM-ARGS";
pub const ERR_E_SYNC_UPSTREAM_CONFLICT: &str = "E-SYNC-UPSTREAM-CONFLICT";
pub const ERR_E_SYNC_UPSTREAM_PATH: &str = "E-SYNC-UPSTREAM-PATH";
pub const ERR_E_TYP_AMBIGUOUS_DOT_VARIANT: &str = "E-TYP-AMBIGUOUS-DOT-VARIANT";
pub const ERR_E_TYP_ARG_ARITY: &str = "E-TYP-ARG-ARITY";
pub const ERR_E_TYP_ARG_MISMATCH: &str = "E-TYP-ARG-MISMATCH";
pub const ERR_E_TYP_CHECK_ELSE_NOT_NEVER: &str = "E-TYP-CHECK-ELSE-NOT-NEVER";
pub const ERR_E_TYP_COND_NOT_BOOL: &str = "E-TYP-COND-NOT-BOOL";
pub const ERR_E_TYP_GUARD_MUST_BE_NEVER: &str = "E-TYP-GUARD-MUST-BE-NEVER";
pub const ERR_E_TYP_GUARD_NOT_BOOL: &str = "E-TYP-GUARD-NOT-BOOL";
pub const ERR_E_TYP_LET_MISMATCH: &str = "E-TYP-LET-MISMATCH";
pub const ERR_E_TYP_MATCH_ARM_MISMATCH: &str = "E-TYP-MATCH-ARM-MISMATCH";
pub const ERR_E_TYP_MISSING_FIELD: &str = "E-TYP-MISSING-FIELD";
pub const ERR_E_TYP_MISSING_UNIT: &str = "E-TYP-MISSING-UNIT";
pub const ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT: &str = "E-TYP-NO-RUNTIME-TYPE-INSPECT";
pub const ERR_E_TYP_NON_EXHAUSTIVE: &str = "E-TYP-NON-EXHAUSTIVE";
pub const ERR_E_TYP_NON_EXHAUSTIVE_MATCH: &str = "E-TYP-NON-EXHAUSTIVE-MATCH";
pub const ERR_E_TYP_OR_PAT_BINDING_MISMATCH: &str = "E-TYP-OR-PAT-BINDING-MISMATCH";
pub const ERR_E_TYP_POLY_RECURSION: &str = "E-TYP-POLY-RECURSION";
pub const ERR_E_TYP_REDUNDANT_ARM: &str = "E-TYP-REDUNDANT-ARM";
pub const ERR_E_TYP_RET_MISMATCH: &str = "E-TYP-RET-MISMATCH";
pub const ERR_E_TYP_SLOT_ASSIGN_MISMATCH: &str = "E-TYP-SLOT-ASSIGN-MISMATCH";
pub const ERR_E_TYP_SLOT_INIT_MISMATCH: &str = "E-TYP-SLOT-INIT-MISMATCH";
pub const ERR_E_TYP_SLOT_NON_NUMERIC: &str = "E-TYP-SLOT-NON-NUMERIC";
pub const ERR_E_TYP_SLOT_OP_MISMATCH: &str = "E-TYP-SLOT-OP-MISMATCH";
pub const ERR_E_TYP_STALE_AFTER_SUSPEND: &str = "E-TYP-STALE-AFTER-SUSPEND";
pub const ERR_E_TYP_UNKNOWN_IDENT: &str = "E-TYP-UNKNOWN-IDENT";
pub const ERR_E_TYP_UNKNOWN_METHOD: &str = "E-TYP-UNKNOWN-METHOD";
pub const ERR_E_TYP_UNSUPPORTED_DECL_FEATURE: &str = "E-TYP-UNSUPPORTED-DECL-FEATURE";
pub const ERR_E_TYP_WHEN_BRANCH_MISMATCH: &str = "E-TYP-WHEN-BRANCH-MISMATCH";
pub const ERR_E_TYP_WHEN_MISSING_ELSE: &str = "E-TYP-WHEN-MISSING-ELSE";
pub const ERR_E_TYP_ZONE_A_FLOAT: &str = "E-TYP-ZONE-A-FLOAT";
pub const ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED: &str = "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED";
pub const ERR_E_VER_COUNTEREXAMPLE_FOUND: &str = "E-VER-COUNTEREXAMPLE-FOUND";
pub const ERR_E_VER_INDEX_UNPROVED: &str = "E-VER-INDEX-UNPROVED";
pub const ERR_E_VER_INVARIANT_BROKEN_AT_CALL: &str = "E-VER-INVARIANT-BROKEN-AT-CALL";
pub const ERR_E_VER_LOOP_BOUND_EXCEEDED: &str = "E-VER-LOOP-BOUND-EXCEEDED";
pub const ERR_E_VER_LOOP_NON_TERMINATING: &str = "E-VER-LOOP-NON-TERMINATING";
pub const ERR_E_VER_MEASURE_NOT_DECREASING: &str = "E-VER-MEASURE-NOT-DECREASING";
pub const ERR_E_VER_NONLINEAR_UNPROVED: &str = "E-VER-NONLINEAR-UNPROVED";
pub const ERR_E_VER_PROOF_LAUNDERING: &str = "E-VER-PROOF-LAUNDERING";
pub const ERR_E_VER_PROOF_TIMEOUT: &str = "E-VER-PROOF-TIMEOUT";
pub const ERR_E_VER_UNBOUNDED_FOR: &str = "E-VER-UNBOUNDED-FOR";
pub const ERR_E_VER_WALL2_REJECTED: &str = "E-VER-WALL2-REJECTED";
pub const ERR_E_VIS_ESCAPE: &str = "E-VIS-ESCAPE";
pub const ERR_E_VM_STD_UNIMPLEMENTED: &str = "E-VM-STD-UNIMPLEMENTED";
pub const ERR_E_W2_ASYNC: &str = "E-W2-ASYNC";
pub const ERR_E_W2_ASYNC_FORBIDDEN: &str = "E-W2-ASYNC-FORBIDDEN";
pub const ERR_E_W2_CALL_CYCLE: &str = "E-W2-CALL-CYCLE";
pub const ERR_E_W2_CERT: &str = "E-W2-CERT";
pub const ERR_E_W2_DYN: &str = "E-W2-DYN";
pub const ERR_E_W2_DYN_TRAIT_FORBIDDEN: &str = "E-W2-DYN-TRAIT-FORBIDDEN";
pub const ERR_E_W2_GATE_DENIED: &str = "E-W2-GATE-DENIED";
pub const ERR_E_W2_GATE_EXEC: &str = "E-W2-GATE-EXEC";
pub const ERR_E_W2_HASH_COLL: &str = "E-W2-HASH-COLL";
pub const ERR_E_W2_INDEX: &str = "E-W2-INDEX";
pub const ERR_E_W2_INDEXING_FORBIDDEN: &str = "E-W2-INDEXING-FORBIDDEN";
pub const ERR_E_W2_INDIRECT_CALL: &str = "E-W2-INDIRECT-CALL";
pub const ERR_E_W2_IO: &str = "E-W2-IO";
pub const ERR_E_W2_LIFETIME: &str = "E-W2-LIFETIME";
pub const ERR_E_W2_LIFETIME_FORBIDDEN: &str = "E-W2-LIFETIME-FORBIDDEN";
pub const ERR_E_W2_MACRO: &str = "E-W2-MACRO";
pub const ERR_E_W2_MACRO_FORBIDDEN: &str = "E-W2-MACRO-FORBIDDEN";
pub const ERR_E_W2_PANIC: &str = "E-W2-PANIC";
pub const ERR_E_W2_PANIC_CALL: &str = "E-W2-PANIC-CALL";
pub const ERR_E_W2_PANIC_CALL_FORBIDDEN: &str = "E-W2-PANIC-CALL-FORBIDDEN";
pub const ERR_E_W2_PARSE: &str = "E-W2-PARSE";
pub const ERR_E_W2_RECURSION: &str = "E-W2-RECURSION";
pub const ERR_E_W2_STACK_OVERFLOW: &str = "E-W2-STACK-OVERFLOW";
pub const ERR_E_W2_UNBOUNDED_LOOP: &str = "E-W2-UNBOUNDED-LOOP";
pub const ERR_E_W2_UNKNOWN_TYPE_SIZE: &str = "E-W2-UNKNOWN-TYPE-SIZE";
pub const ERR_E_W2_UNSAFE: &str = "E-W2-UNSAFE";
pub const ERR_E_W2_UNSAFE_FORBIDDEN: &str = "E-W2-UNSAFE-FORBIDDEN";
pub const ERR_E_ZON_RECURSIVE_ADT_ZONE_A: &str = "E-ZON-RECURSIVE-ADT-ZONE-A";
pub const ERR_E_ZONEA_RECURSIVE_ADT: &str = "E-ZONEA-RECURSIVE-ADT";
pub const ERR_W_DEAD_CODE: &str = "W-DEAD-CODE";
pub const ERR_W_LIFT_FLOAT_TO_DECIMAL: &str = "W-LIFT-FLOAT-TO-DECIMAL";
pub const ERR_W_MONO_QUOTA_FN: &str = "W-MONO-QUOTA-FN";
pub const ERR_W_MONO_QUOTA_TOTAL: &str = "W-MONO-QUOTA-TOTAL";
pub const ERR_W_OWN_LAYOUT_WIDENED: &str = "W-OWN-LAYOUT-WIDENED";
pub const ERR_W_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

/// Canonical diagnostic metadata template projected from `docs/spec/ref/diagnostics.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticTemplate {
    pub code: &'static str,
    pub status: &'static str,
    pub summary: &'static str,
}

/// Complete deterministically sorted catalog of all diagnostic templates.
pub const ALL_DIAGNOSTIC_TEMPLATES: &[DiagnosticTemplate] = &[
    DiagnosticTemplate {
        code: ERR_E_CAP_BUDGET_EXCEEDED,
        status: "implemented",
        summary: "Diagnostic `E-CAP-BUDGET-EXCEEDED` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_CHK_NON_EXHAUSTIVE_MATCH,
        status: "implemented",
        summary: "Match expression does not cover all enum or algebraic type variants",
    },
    DiagnosticTemplate {
        code: ERR_E_CHK_TYPE_MISMATCH,
        status: "implemented",
        summary: "Expression type does not match expected parameter, binding, or return type",
    },
    DiagnosticTemplate {
        code: ERR_E_CHK_UNKNOWN_TYPE,
        status: "implemented",
        summary: "Referenced type identifier is not defined in the current module or bound imports",
    },
    DiagnosticTemplate {
        code: ERR_E_COL_NONDETERMINISTIC,
        status: "implemented",
        summary: "HashMap/HashSet forbidden; use deterministic BTree Map/Set",
    },
    DiagnosticTemplate {
        code: ERR_E_COMPARE_REPO_ARGS,
        status: "implemented",
        summary: "Missing corpus JSON argument or unknown CLI flag passed to `giftc compare-repo`",
    },
    DiagnosticTemplate {
        code: ERR_E_COMPARE_REPO_DIVERGENCE,
        status: "implemented",
        summary: "Shadow corpus comparison detected unexplained behavioral divergence (`verdict_pass == false`)",
    },
    DiagnosticTemplate {
        code: ERR_E_COMPARE_REPO_JSON,
        status: "implemented",
        summary: "Malformed or unreadable shadow corpus JSON payload supplied to `giftc compare-repo`",
    },
    DiagnosticTemplate {
        code: ERR_E_CONSTRUCT_INVARIANT,
        status: "implemented",
        summary: "Constructor violates declared entity or record invariant",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_CAPABILITY_MISSING,
        status: "implemented",
        summary: "Call requires a port capability not declared in the enclosing signature",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_CLOSURE_ESCAPE,
        status: "implemented",
        summary: "Closure capturing scoped port/bind capability cannot escape its scope",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_CORE_M0_IMPURE,
        status: "implemented",
        summary: "Zone A core_m0 kernel forbids non-deterministic or I/O effects",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_CPS_IN_NONCPS,
        status: "implemented",
        summary: "CPS construct (Retry, Compensate, Within, Parallel) is forbidden inside a !CPS / TxSync region (Law R8)",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_LEASE_ESCAPE,
        status: "implemented",
        summary: "Diagnostic `E-EFF-LEASE-ESCAPE` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_ROW_MISMATCH,
        status: "implemented",
        summary: "Effect row unification failed between caller and callee signatures",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_UNDECLARED,
        status: "implemented",
        summary: "Function invokes a port effect not declared in its '! Effect' signature",
    },
    DiagnosticTemplate {
        code: ERR_E_EFF_UNHANDLED_EFFECT,
        status: "implemented",
        summary: "Effect row contains an unhandled effect not discharged by an enclosing handler or port",
    },
    DiagnosticTemplate {
        code: ERR_E_GATE_COVERAGE_LOW,
        status: "implemented",
        summary: "Requirement-to-constraint coverage (bps) is below the execution zone minimum threshold",
    },
    DiagnosticTemplate {
        code: ERR_E_GATE_EVIDENCE_INSUFFICIENT,
        status: "implemented",
        summary: "Achieved evidence level is below the execution zone required minimum tier",
    },
    DiagnosticTemplate {
        code: ERR_E_GATE_INCIDENT_HOLE_OPEN,
        status: "implemented",
        summary: "Unresolved `decide(\"INCIDENT-...\")` human approval hole blocks release and recommends rollback",
    },
    DiagnosticTemplate {
        code: ERR_E_GATE_MISSING_REQ,
        status: "implemented",
        summary: "Mandatory requirement ID is absent from the spec traceability matrix",
    },
    DiagnosticTemplate {
        code: ERR_E_GATE_OPEN_DECIDE_HOLE,
        status: "implemented",
        summary: "One or more unresolved `decide(...)` holes block release in the target execution zone",
    },
    DiagnosticTemplate {
        code: ERR_E_HOLES_TRIAGE_ARGS,
        status: "implemented",
        summary: "Missing holes JSON path, invalid `--top` value, or unknown CLI flag in `giftc holes-triage`",
    },
    DiagnosticTemplate {
        code: ERR_E_HOLES_TRIAGE_JSON,
        status: "implemented",
        summary: "Malformed JSON payload supplied to `giftc holes-triage`",
    },
    DiagnosticTemplate {
        code: ERR_E_INV_ALWAYS_UNPROVEN,
        status: "implemented",
        summary: "State invariant 'always' could not be discharged across all transition paths",
    },
    DiagnosticTemplate {
        code: ERR_E_INV_CONFLICT_MUS,
        status: "implemented",
        summary: "MARCO MUS solver detected a minimal unsatisfiable subset among always/keep/never invariants",
    },
    DiagnosticTemplate {
        code: ERR_E_INV_CONSERVATION_VIOLATED,
        status: "implemented",
        summary: "Transition violates declared conservation invariant",
    },
    DiagnosticTemplate {
        code: ERR_E_INV_KEEP_FRAME_BROKEN,
        status: "implemented",
        summary: "Frame invariant 'keep' is not preserved across transition",
    },
    DiagnosticTemplate {
        code: ERR_E_INV_NEVER_REACHABLE,
        status: "implemented",
        summary: "Forbidden predicate 'never' is reachable under a valid state transition",
    },
    DiagnosticTemplate {
        code: ERR_E_IO_PATH,
        status: "implemented",
        summary: "Unsafe or invalid filesystem path (e.g., `..` path traversal or out-of-root output target)",
    },
    DiagnosticTemplate {
        code: ERR_E_IO_READ,
        status: "implemented",
        summary: "Failed to read input file or exceeded configured input byte limit",
    },
    DiagnosticTemplate {
        code: ERR_E_IO_SYMLINK,
        status: "implemented",
        summary: "Symlink encountered at input or output path and rejected under fail-closed security policy",
    },
    DiagnosticTemplate {
        code: ERR_E_IR_LEGACY_REQUIRES_FLAG,
        status: "implemented",
        summary: "Legacy IR compatibility mode requires explicit opt-in flag",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_BIDI,
        status: "implemented",
        summary: "Forbidden Unicode Bidi Trojan-Source format character",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_BIDI_CONTROL,
        status: "implemented",
        summary: "Forbidden Unicode bidirectional control character detected (Trojan Source CVE-2021-42574)",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_DEDENT_UNDERFLOW,
        status: "implemented",
        summary: "Diagnostic `E-LEX-DEDENT-UNDERFLOW` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_FORBIDDEN_AT,
        status: "implemented",
        summary: "Attribute prefix '@' is forbidden in Gift P-1 surface syntax",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_INPUT_TOO_LARGE,
        status: "implemented",
        summary: "Input source byte length exceeds lexer maximum size limit",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_INVALID_EXPONENT,
        status: "implemented",
        summary: "Diagnostic `E-LEX-INVALID-EXPONENT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_INVALID_IDENT,
        status: "implemented",
        summary: "Diagnostic `E-LEX-INVALID-IDENT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_INVALID_RADIX_LIT,
        status: "implemented",
        summary: "Diagnostic `E-LEX-INVALID-RADIX-LIT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_NO_BLOCK_COMMENT,
        status: "implemented",
        summary: "C-style block comments '/* ... */' are forbidden; use '//' line comments only",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_NO_FN_KW,
        status: "deprecated",
        summary: "Diagnostic `E-LEX-NO-FN-KW` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_NO_MANUAL_BITWIDTH,
        status: "deprecated",
        summary: "Diagnostic `E-LEX-NO-MANUAL-BITWIDTH` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_NO_MODULE_KW,
        status: "deprecated",
        summary: "Diagnostic `E-LEX-NO-MODULE-KW` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LEX_NON_ASCII_IDENT,
        status: "implemented",
        summary: "Diagnostic `E-LEX-NON-ASCII-IDENT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_DEPTH_EXCEEDED,
        status: "implemented",
        summary: "Diagnostic `E-LIFT-DEPTH-EXCEEDED` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_FILE_COUNT_EXCEEDED,
        status: "implemented",
        summary: "Diagnostic `E-LIFT-FILE-COUNT-EXCEEDED` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_FILE_TOO_LARGE,
        status: "implemented",
        summary: "Diagnostic `E-LIFT-FILE-TOO-LARGE` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_PATH_TRAVERSAL,
        status: "implemented",
        summary: "Diagnostic `E-LIFT-PATH-TRAVERSAL` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_REPO_ARGS,
        status: "implemented",
        summary: "Missing `<repo_dir>` argument or unknown CLI flag passed to `giftc lift-repo`",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_REPO_BYTES_EXCEEDED,
        status: "implemented",
        summary: "Diagnostic `E-LIFT-REPO-BYTES-EXCEEDED` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_REPO_PATH,
        status: "implemented",
        summary: "Unsafe relative path, traversal segment, or symlink refused during `giftc lift-repo`",
    },
    DiagnosticTemplate {
        code: ERR_E_LIFT_REPO_SCAN,
        status: "implemented",
        summary: "Static repository scan failed or violated fail-closed resource quota during `giftc lift-repo`",
    },
    DiagnosticTemplate {
        code: ERR_E_LIT_DURATION_NO_DAYS,
        status: "implemented",
        summary: "Ambiguous calendar unit 1d forbidden; use exact SI seconds/hours",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_CONTRACT_DRIFT,
        status: "implemented",
        summary: "Runtime schema, port, or external API contract drift ingested by `giftc feedback-ingest`",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_INCIDENT_REPLAY,
        status: "implemented",
        summary: "Production incident deterministic replay regression ingested by `giftc feedback-ingest`",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_INVALID_EVENT,
        status: "implemented",
        summary: "Malformed JSON or missing required field in `FeedbackEvent` payload",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_ROLLBACK_TRIGGER,
        status: "implemented",
        summary: "Automated or operator-initiated rollback trigger ingested by `giftc feedback-ingest`",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_SHADOW_DIVERGENCE,
        status: "implemented",
        summary: "Primary-versus-shadow behavioral divergence ingested by `giftc feedback-ingest`",
    },
    DiagnosticTemplate {
        code: ERR_E_LOOP_SLO_BREACH,
        status: "implemented",
        summary: "Latency, error-budget, or throughput SLO breach ingested by `giftc feedback-ingest`",
    },
    DiagnosticTemplate {
        code: ERR_E_M6_CAUSAL_OUT_OF_ORDER,
        status: "implemented",
        summary: "Pass-5 Causal UI projection received logical_clock lower than last committed causal watermark",
    },
    DiagnosticTemplate {
        code: ERR_E_M6_INFLIGHT_CONFLICT,
        status: "implemented",
        summary: "StaleView<E> in Submitting state received begin_submit with a different command_fp",
    },
    DiagnosticTemplate {
        code: ERR_E_M6_MUST_RECOVER,
        status: "implemented",
        summary: "StaleView<E> in StaleConflict state rejected begin_submit prior to calling recover_with()",
    },
    DiagnosticTemplate {
        code: ERR_E_M6_SCHEMA_DRIFT,
        status: "implemented",
        summary: "Client X-Gift-Schema-FP header or CausalEpoch schema_fp does not match server GFI1 SchemaWireManifest fingerprint",
    },
    DiagnosticTemplate {
        code: ERR_E_M6_WASM_BUDGET,
        status: "implemented",
        summary: "Release gift-client-wasm .wasm binary size is >= 16,384 bytes (16 KiB hard ceiling)",
    },
    DiagnosticTemplate {
        code: ERR_E_MEM_STACK_OVERFLOW,
        status: "implemented",
        summary: "Static stack frame analysis exceeded maximum permitted stack bound",
    },
    DiagnosticTemplate {
        code: ERR_E_MIG_SEMANTIC_DRIFT,
        status: "implemented",
        summary: "Diagnostic `E-MIG-SEMANTIC-DRIFT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN,
        status: "implemented",
        summary: "Diagnostic `E-MOD-WILDCARD-IMPORT-FORBIDDEN` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN,
        status: "implemented",
        summary: "Mutating function parameters is forbidden; use local slots or pure return",
    },
    DiagnosticTemplate {
        code: ERR_E_NUM_UNIT_MISMATCH,
        status: "implemented",
        summary: "Incompatible physical or currency units in arithmetic or comparison expression; attach matching unit suffix or explicit conversion",
    },
    DiagnosticTemplate {
        code: ERR_E_OBS_UNBOUNDED_CARDINALITY,
        status: "implemented",
        summary: "Unbounded dynamic Text/Int field used as observability metric label risks cardinality explosion",
    },
    DiagnosticTemplate {
        code: ERR_E_OWN_CAPTURE_ZONE_A,
        status: "implemented",
        summary: "Zone A function values must not capture local variables; use explicit parameters or a higher execution zone",
    },
    DiagnosticTemplate {
        code: ERR_E_OWN_LAYOUT_WIDENED,
        status: "implemented",
        summary: "Zone A entity layout widened relative to schema.lock under --strict",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_IMMUTABLE_REBIND,
        status: "implemented",
        summary: "Cannot apply '<-', '+=', or '-=' to an immutable value binding under MVS-2A",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_INDUCTION_VAR_MUTATED,
        status: "implemented",
        summary: "Cannot mutate a bounded for loop induction variable",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
        status: "implemented",
        summary: "Direct lowerer detected 'break' or 'continue' outside any enclosing for loop",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_MUT_RECEIVER,
        status: "implemented",
        summary: "Mutable receiver 'mut self' is forbidden; all methods must be pure value receivers",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_PURE_CALL_DISCARD,
        status: "implemented",
        summary: "Return value of a pure method call is discarded without binding or state transition",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_SLOT_CAPTURE,
        status: "implemented",
        summary: "MVS-2A forbids capturing or mutating a local for-loop slot inside a closure",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_SLOT_OUT_OF_SCOPE,
        status: "implemented",
        summary: "Local for-loop slot cannot be mutated outside its owning loop scope",
    },
    DiagnosticTemplate {
        code: ERR_E_PAR_SLOT_OUTSIDE_FOR,
        status: "implemented",
        summary: "MVS-2A mutable slot declaration is only permitted inside a bounded for loop",
    },
    DiagnosticTemplate {
        code: ERR_E_PKG_CYCLIC_DEPENDENCY,
        status: "implemented",
        summary: "Cyclic module/package dependency detected with shortest cycle witness",
    },
    DiagnosticTemplate {
        code: ERR_E_PKG_DIAMOND_CONFLICT,
        status: "implemented",
        summary: "Diagnostic `E-PKG-DIAMOND-CONFLICT` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_RANGE_PORT_OVERFLOW,
        status: "implemented",
        summary: "Inferred value range overflows locked port wire bitwidth",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_COMPENSATE_NON_IDEMPOTENT,
        status: "implemented",
        summary: "Saga compensator has effective idempotency L0NonIdempotent; requires >= L1KeyedIdempotent for crash-replay safety (Law R4)",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_FORBIDDEN_AUTO_RETRY,
        status: "implemented",
        summary: "Diagnostic `E-REC-FORBIDDEN-AUTO-RETRY` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_NESTED_COMPENSATE,
        status: "implemented",
        summary: "Directly nested Compensate inside Compensate is forbidden by the 6x6 recovery nesting matrix",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_NON_MONOTONIC_DEADLINE,
        status: "implemented",
        summary: "Nested within deadline cannot exceed parent deadline budget (Law R6)",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_RETRY_NON_IDEMPOTENT,
        status: "implemented",
        summary: "Retry body has effective idempotency L0NonIdempotent; requires >= L1KeyedIdempotent (Law R3)",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_TX_IN_PARALLEL,
        status: "implemented",
        summary: "Synchronous TxSync critical section inside Parallel branch is forbidden by the 6x6 recovery nesting matrix",
    },
    DiagnosticTemplate {
        code: ERR_E_REC_UNBOUNDED_RECURSION,
        status: "implemented",
        summary: "Direct or mutual recursion lacks a statically verified decreasing measure",
    },
    DiagnosticTemplate {
        code: ERR_E_SCOPE_FIELD_SHADOW,
        status: "implemented",
        summary: "FE-03: Local binding or parameter shadows owning Entity field",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_FIREWALL_AUDIT_MISSING,
        status: "implemented",
        summary: "Generated Zone C wrapper failed static firewall audit (missing catch_unwind, Untrusted, deadline, or fuel)",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_SECRET_IN_INTERP,
        status: "implemented",
        summary: "Secret<T> cannot be interpolated into string literals (TINI violation)",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_SECRET_LEAKAGE,
        status: "implemented",
        summary: "Secret<T> value leaked to Response DTO, log sink, or unredacted panic payload",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_TAINT_UNVALIDATED_INGRESS,
        status: "implemented",
        summary: "Untrusted<T> value from Zone C cannot enter core_m0 or dist_m2 without explicit validate()",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_ZONE_C_DEADLINE_EXCEEDED,
        status: "implemented",
        summary: "Zone C foreign call exceeded within deadline budget and resource was quarantined",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
        status: "implemented",
        summary: "Raw unsafe, extern \"C\", #[link], or tokio:: construct is forbidden in Zone A core_m0 / dist_m2",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_ZONE_C_FUEL_EXHAUSTED,
        status: "implemented",
        summary: "Zone C foreign call exhausted deterministic fuel budget and resource was quarantined",
    },
    DiagnosticTemplate {
        code: ERR_E_SEC_ZONE_C_PANIC_CONTAINED,
        status: "implemented",
        summary: "Zone C foreign call panicked; contained by catch_unwind, redacted to PanicKind, and resource quarantined",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_LEAN_001,
        status: "implemented",
        summary: "Lean 4 proof module count in proofs/lean4 is below the minimum gate threshold (56)",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_LEAN_002,
        status: "implemented",
        summary: "Forbidden proof placeholder ('sorry', 'admit', or 'axiom') detected in Lean 4 proof module",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_LINK_001,
        status: "implemented",
        summary: "Broken Markdown link, anchor, or Obsidian wikilink detected in active documentation",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_LLMS_001,
        status: "implemented",
        summary: "Projected llms.txt exceeds hard token budget ceiling (800 tokens)",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_LOCK_001,
        status: "implemented",
        summary: ".sync_lock.json is missing or out of sync with current workspace BLAKE3 layer digests",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_REF_001,
        status: "implemented",
        summary: "Missing required reference file in docs/spec/ref/ (grammar.ebnf, tokens.json, ast.schema.json, diagnostics.json)",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_REF_002,
        status: "implemented",
        summary: "Validation failed for docs/spec/ref/ EBNF syntax or JSON schema contract",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_SPEC_001,
        status: "implemented",
        summary: "Active Rust source file is missing required '@spec(<ID>)' traceability tag",
    },
    DiagnosticTemplate {
        code: ERR_E_SSOT_SPEC_002,
        status: "implemented",
        summary: "'@spec(<ID>)' references a specification ID not registered in active docs/spec/ frontmatter",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_BIDI_TROJAN,
        status: "implemented",
        summary: "Forbidden Unicode bidirectional control character detected (Trojan Source rejection)",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_BLOCK_BRACE_ONLY,
        status: "implemented",
        summary: "Colon indentation block syntax is removed in Gift v2.4+; blocks must use '{ ... }'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_BOM,
        status: "implemented",
        summary: "Forbidden UTF-8 BOM header",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_CHAINED_COMPARISON,
        status: "implemented",
        summary: "Chained comparison operators (e.g. a < b < c) are forbidden; combine comparisons explicitly with '&&' (ADR-074)",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_CTOR_REQUIRES_PARENS,
        status: "implemented",
        summary: "FE-01: Named constructors require parentheses Vault(k: v), not braces",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_DUP_FIELD,
        status: "implemented",
        summary: "Duplicate field key in record construction or update",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_EXPECTED_EXPR,
        status: "implemented",
        summary: "Expected a primary expression",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_EXPECTED_IDENT,
        status: "implemented",
        summary: "Expected identifier token in declaration, field, parameter, or member position",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_EXPECTED_ITEM,
        status: "implemented",
        summary: "Top-level item must start with unit, port, decide, always, keep, never, or bind",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_EXPECTED_PATTERN,
        status: "implemented",
        summary: "Expected wildcard, literal, identifier, or constructor pattern",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_EXPECTED_TYPE,
        status: "implemented",
        summary: "Expected a valid type expression (Named, List/Map bracket type, or Unit '()')",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_FOR_IN,
        status: "implemented",
        summary: "For loop header is missing contextual keyword 'in'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_FORBIDDEN_BLOCK_COMMENT,
        status: "implemented",
        summary: "C-style block comments '/* ... */' are forbidden; use '//' line comments only",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_FORBIDDEN_OPT_CHAIN,
        status: "implemented",
        summary: "Optional chaining operator '?.' is forbidden in Gift v2.4+; use explicit match or check",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_FORBIDDEN_SEMICOLON,
        status: "implemented",
        summary: "Semicolons ';' are forbidden in surface syntax; statements terminate via deterministic newline rules",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE,
        status: "implemented",
        summary: "Trailing closure '{ ... }' syntax after call or identifier is forbidden in Gift v2.4+",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_INVALID_NAMED_ARG,
        status: "implemented",
        summary: "Left-hand side of a named call/constructor argument 'k: v' must be an identifier",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_INVALID_UTF8,
        status: "implemented",
        summary: "Invalid UTF-8 byte sequence",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_IF,
        status: "implemented",
        summary: "Retired keyword 'if' is forbidden in Gift P-1; replace with 'when'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_LET,
        status: "implemented",
        summary: "Retired keyword 'let' is forbidden in Gift P-1; replace with 'bind'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_PRINTLN,
        status: "implemented",
        summary: "Rust/C 'println!' or 'print' is forbidden in Gift P-1; use typed port 'Console.write_line(...)' with '! Console'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_RETURN,
        status: "implemented",
        summary: "Retired keyword 'return' is forbidden in Gift P-1; use a tail expression or 'check <cond> else .Variant'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_VAR,
        status: "implemented",
        summary: "Retired keyword 'var' is forbidden in Gift P-1; replace with 'bind' (and '<-'/'+'/'-' inside bounded 'for')",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEGACY_WHILE,
        status: "implemented",
        summary: "Unbounded 'while' is forbidden in Gift P-1; replace with bounded 'for <cond> by <rank>' or 'for x in xs'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEX_INVALID_ESCAPE,
        status: "implemented",
        summary: "Invalid escape sequence inside string literal",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEX_UNEXPECTED_CHAR,
        status: "implemented",
        summary: "Unrecognized character or bare '&'/'|'/'?' outside valid tokens",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEX_UNTERMINATED_COMMENT,
        status: "implemented",
        summary: "Unterminated nested block comment '/* ... */'",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LEX_UNTERMINATED_STRING,
        status: "implemented",
        summary: "String literal not closed before newline or EOF",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
        status: "implemented",
        summary: "Loop-domain keyword 'break' or 'continue' used outside a bounded for loop body",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_MAX_DEPTH,
        status: "implemented",
        summary: "Syntactic nesting depth exceeded maximum parser recursion limit",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_MIXED_BLOCK_MODE,
        status: "deprecated",
        summary: "Diagnostic `E-SYN-MIXED-BLOCK-MODE` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_MULTI_PLACEHOLDER,
        status: "implemented",
        summary: "At most one _ placeholder allowed per call argument; use explicit x => ...",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_NO_AT_ATTR,
        status: "implemented",
        summary: "Attribute prefix '@' is forbidden in Gift v2.4+ surface syntax",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_NO_SEMICOLON,
        status: "implemented",
        summary: "Semicolons ';' are forbidden in P-1 surface syntax; use deterministic newline termination",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_NON_NFC,
        status: "implemented",
        summary: "Source not in Unicode NFC normal form",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_STREAM_SAFE_OVERFLOW,
        status: "implemented",
        summary: "Combining mark sequence exceeds Stream-Safe K=30",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN,
        status: "implemented",
        summary: "Trailing closures outside (...) are forbidden to preserve LL(1)",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_UNEXPECTED_TOKEN,
        status: "implemented",
        summary: "Unexpected token encountered during single-token LL(1) parsing",
    },
    DiagnosticTemplate {
        code: ERR_E_SYN_UNIT_BODY,
        status: "implemented",
        summary: "Unit declaration must use '(FieldList)' or '{ FieldList }' body syntax",
    },
    DiagnosticTemplate {
        code: ERR_E_SYNC_CONFLICT,
        status: "implemented",
        summary: "Three-way upstream sync detected concurrent upstream and human edits (`ConflictPendingReview`)",
    },
    DiagnosticTemplate {
        code: ERR_E_SYNC_UPSTREAM_ARGS,
        status: "implemented",
        summary: "Missing manifest path, missing `--out-lock` value, or unknown CLI flag in `giftc sync-upstream`",
    },
    DiagnosticTemplate {
        code: ERR_E_SYNC_UPSTREAM_CONFLICT,
        status: "implemented",
        summary: "Legacy alias for `E-SYNC-CONFLICT` when `giftc sync-upstream` encounters `ConflictPendingReview`",
    },
    DiagnosticTemplate {
        code: ERR_E_SYNC_UPSTREAM_PATH,
        status: "implemented",
        summary: "Unsafe path traversal or symlink refused while writing lockfile in `giftc sync-upstream`",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
        status: "implemented",
        summary: "Leading-dot .Variant requires an expected enum type from context",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_ARG_ARITY,
        status: "implemented",
        summary: "Argument count does not match method or function signature",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_ARG_MISMATCH,
        status: "implemented",
        summary: "Argument type does not match expected parameter type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_CHECK_ELSE_NOT_NEVER,
        status: "implemented",
        summary: "'check ... else { Err(...) }' branch is missing '?' to diverge with type Never",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_COND_NOT_BOOL,
        status: "implemented",
        summary: "Condition of check or when expression must evaluate to Bool",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_GUARD_MUST_BE_NEVER,
        status: "implemented",
        summary: "Else branch of 'check cond else { ... }' must diverge with type Never",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_GUARD_NOT_BOOL,
        status: "implemented",
        summary: "Match arm guard expression must evaluate to Bool",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_LET_MISMATCH,
        status: "implemented",
        summary: "Binding initializer type does not match annotated type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_MATCH_ARM_MISMATCH,
        status: "implemented",
        summary: "Match arm body type is incompatible with preceding arms",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_MISSING_FIELD,
        status: "implemented",
        summary: "Required Entity/Record field omitted in constructor",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_MISSING_UNIT,
        status: "implemented",
        summary: "Numeric literal used with unit-typed binding is missing its required physical or currency unit suffix",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
        status: "implemented",
        summary: "Runtime Any/downcast forbidden in pure generics to preserve Reynolds parametricity",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_NON_EXHAUSTIVE,
        status: "implemented",
        summary: "Non-exhaustive match with valid domain counterexample witness",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
        status: "implemented",
        summary: "Maranget matrix exhaustiveness check found a missing witness pattern",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_OR_PAT_BINDING_MISMATCH,
        status: "implemented",
        summary: "Or-pattern branches must bind identical variable sets with identical types",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_POLY_RECURSION,
        status: "implemented",
        summary: "Polymorphic recursion forbidden to guarantee terminating monomorphization",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_REDUNDANT_ARM,
        status: "implemented",
        summary: "Unreachable match arm already covered by earlier arms",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_RET_MISMATCH,
        status: "implemented",
        summary: "Function body type does not match declared return type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
        status: "implemented",
        summary: "Value assigned via '<-' does not match slot type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_SLOT_INIT_MISMATCH,
        status: "implemented",
        summary: "Loop slot initializer type does not match declared slot type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_SLOT_NON_NUMERIC,
        status: "implemented",
        summary: "Operators '+=' and '-=' require a numeric slot (Int, UInt, or Dec)",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_SLOT_OP_MISMATCH,
        status: "implemented",
        summary: "Right-hand operand of '+=' or '-=' does not match slot numeric type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_STALE_AFTER_SUSPEND,
        status: "implemented",
        summary: "Entity binding decayed to StaleView<E> across suspending port call",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_UNKNOWN_IDENT,
        status: "implemented",
        summary: "Unresolved identifier or unknown slot target",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_UNKNOWN_METHOD,
        status: "implemented",
        summary: "Method not found on receiver type",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_UNSUPPORTED_DECL_FEATURE,
        status: "implemented",
        summary: "Type declaration feature is not yet preserved by the canonical compiler pipeline",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_WHEN_BRANCH_MISMATCH,
        status: "implemented",
        summary: "Then and else branches of 'when' have incompatible types",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_WHEN_MISSING_ELSE,
        status: "implemented",
        summary: "A 'when' expression without an 'else' branch must produce Unit (or Never)",
    },
    DiagnosticTemplate {
        code: ERR_E_TYP_ZONE_A_FLOAT,
        status: "implemented",
        summary: "Raw IEEE-754 float type or literal is forbidden in Zone A; use exact Decimal or std.float.TotalF64 in Zone C",
    },
    DiagnosticTemplate {
        code: ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED,
        status: "implemented",
        summary: "FE-04: port members and exported Entity APIs require explicit type signatures",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_COUNTEREXAMPLE_FOUND,
        status: "implemented",
        summary: "Verification condition falsified with concrete counterexample model",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_INDEX_UNPROVED,
        status: "implemented",
        summary: "Slice/Arena index bounds 0 <= i < len not statically proved",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_INVARIANT_BROKEN_AT_CALL,
        status: "implemented",
        summary: "Observable port or re-entrant call forbidden mid-mutation while invariant is suspended",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_LOOP_BOUND_EXCEEDED,
        status: "implemented",
        summary: "Static for loop iteration count or collection capacity exceeds policy maximum bound",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_LOOP_NON_TERMINATING,
        status: "implemented",
        summary: "For range step is 0, causing a non-terminating loop",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_MEASURE_NOT_DECREASING,
        status: "implemented",
        summary: "Diagnostic `E-VER-MEASURE-NOT-DECREASING` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_NONLINEAR_UNPROVED,
        status: "implemented",
        summary: "HB-01: QF_NIA nonlinear expression unproved; add explicit guard, round, or decide",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_PROOF_LAUNDERING,
        status: "implemented",
        summary: "Transitive decide hole prevents Proven certification under --strict",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_PROOF_TIMEOUT,
        status: "implemented",
        summary: "SMT verification query exceeded deterministic resource/time budget",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_UNBOUNDED_FOR,
        status: "implemented",
        summary: "For loop lacks a statically verifiable finite iteration upper bound",
    },
    DiagnosticTemplate {
        code: ERR_E_VER_WALL2_REJECTED,
        status: "implemented",
        summary: "Independent Wall 2 kernel rejected GFC1 v2 proof or Rust-0 artifact",
    },
    DiagnosticTemplate {
        code: ERR_E_VIS_ESCAPE,
        status: "implemented",
        summary: "Diagnostic `E-VIS-ESCAPE` registered in docs/spec/ref/diagnostics.json.",
    },
    DiagnosticTemplate {
        code: ERR_E_VM_STD_UNIMPLEMENTED,
        status: "implemented",
        summary: "Registered standard intrinsic has no verified Gift VM implementation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_ASYNC,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected async fn, async block, or await expression in core_m0",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_ASYNC_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected async fn, async block, or await expression",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_CALL_CYCLE,
        status: "implemented",
        summary: "Wall 2 call-graph audit detected direct or mutual recursion cycle",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_CERT,
        status: "implemented",
        summary: "GFC1 v2 certificate binary integrity, hash binding, or strict-mode proof check failed",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_DYN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected dynamic dispatch trait object (dyn Trait)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_DYN_TRAIT_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected dynamic dispatch trait object (dyn Trait)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_GATE_DENIED,
        status: "implemented",
        summary: "Wall 2 verifier rejected build artifact; generated Rust-0 file purged before rustc invocation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_GATE_EXEC,
        status: "implemented",
        summary: "giftc build gate failed to spawn independent gift-verifier process (Fail-Closed)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_HASH_COLL,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected non-deterministic HashMap, HashSet, or RandomState",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_INDEX,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected unchecked slice/array indexing xs[i] (use .get())",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_INDEXING_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected unchecked slice/array indexing",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_INDIRECT_CALL,
        status: "implemented",
        summary: "Wall 2 call-graph audit rejected indirect function pointer or closure call",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_IO,
        status: "implemented",
        summary: "Wall 2 verifier failed to read input Rust-0, GFC1 certificate, Gift source, or binary artifact",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_LIFETIME,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected explicit lifetime annotation in core_m0 artifact",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_LIFETIME_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected explicit lifetime annotation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_MACRO,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected macro_rules! definition or non-whitelisted macro invocation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_MACRO_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected macro definition or non-whitelisted macro invocation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_PANIC,
        status: "implemented",
        summary: "Wall 2 verifier rejected panicking construct in verified Rust-0 artifact",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_PANIC_CALL,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected panicking method call (unwrap, expect, unwrap_err, index, etc.)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_PANIC_CALL_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected panicking method call (unwrap/expect/index)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_PARSE,
        status: "implemented",
        summary: "Wall 2 verifier failed to parse generated Rust-0 source via syn::parse_file",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_RECURSION,
        status: "implemented",
        summary: "Wall 2 call-graph audit detected direct or mutual recursion causing unbounded stack",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_STACK_OVERFLOW,
        status: "implemented",
        summary: "Wall 2 static stack estimator detected single-frame or transitive call-chain stack > 16 KiB",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_UNBOUNDED_LOOP,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected unbounded 'while' or 'loop' statement (Wall 2 C-15)",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_UNKNOWN_TYPE_SIZE,
        status: "implemented",
        summary: "Wall 2 static stack estimator encountered an unknown or unsized type in stack frame calculation",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_UNSAFE,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected forbidden unsafe block/fn/trait/impl, extern ABI, static mut, or unsafe attribute",
    },
    DiagnosticTemplate {
        code: ERR_E_W2_UNSAFE_FORBIDDEN,
        status: "implemented",
        summary: "Wall 2 Rust-0 verifier rejected unsafe block, fn, trait, impl, extern, or static mut",
    },
    DiagnosticTemplate {
        code: ERR_E_ZON_RECURSIVE_ADT_ZONE_A,
        status: "implemented",
        summary: "Unbounded recursive ADT forbidden in Zone A; use BoundedArena",
    },
    DiagnosticTemplate {
        code: ERR_E_ZONEA_RECURSIVE_ADT,
        status: "implemented",
        summary: "Unbounded recursive algebraic data type is forbidden in Zone A core_m0; use BoundedArena or Zone B",
    },
    DiagnosticTemplate {
        code: ERR_W_DEAD_CODE,
        status: "implemented",
        summary: "Unreachable basic block pruned during MIR SSA BFS reachability pass",
    },
    DiagnosticTemplate {
        code: ERR_W_LIFT_FLOAT_TO_DECIMAL,
        status: "implemented",
        summary: "Floating-point type lifted to exact Decimal; explicit precision and rounding mode confirmation required",
    },
    DiagnosticTemplate {
        code: ERR_W_MONO_QUOTA_FN,
        status: "implemented",
        summary: "Single generic function exceeded its physical monomorphization body quota",
    },
    DiagnosticTemplate {
        code: ERR_W_MONO_QUOTA_TOTAL,
        status: "implemented",
        summary: "Crate-wide physical monomorphization quota exceeded in advisory mode",
    },
    DiagnosticTemplate {
        code: ERR_W_OWN_LAYOUT_WIDENED,
        status: "implemented",
        summary: "Synthesized field byte width widened relative to schema.lock baseline",
    },
    DiagnosticTemplate {
        code: ERR_W_PAT_REDUNDANT,
        status: "implemented",
        summary: "Redundant match arm already covered by preceding pattern matrix rows",
    },
];

/// Looks up a diagnostic template by its canonical code (`O(log n)` binary search).
#[must_use]
pub fn lookup_diagnostic_template(code: &str) -> Option<&'static DiagnosticTemplate> {
    let idx = ALL_DIAGNOSTIC_TEMPLATES
        .binary_search_by_key(&code, |entry| entry.code)
        .ok()?;
    ALL_DIAGNOSTIC_TEMPLATES.get(idx)
}
