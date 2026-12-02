> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)

# Domain Architecture D08: Healthcare, MedTech, Clinical Safety, and Life Sciences

| Metadata | Specification |
| :--- | :--- |
| **Document ID** | `GIFT-DOMAIN-D08` |
| **Target Language Baseline** | Gift Core v1.0 (21-word frozen LL(1) surface, 3-Zone Selective Control, Gift Workspace Dual-Wall TCB) |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHOULD`, `MAY` per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |
| **Surface Keyword Delta** | `+0` global keywords, `+0` contextual keywords, `+0` syntax productions |
| **Wall 2 TCB Delta** | `+0` crates, `+0` SLOC (reuses existing `gift-tcb-core`, `gift-verdict-mux`, and 12 microkernels) |
| **Primary Regulatory Alignment** | IEC 62304 (Class A/B/C), FDA 510(k) & 21 CFR Part 11, HIPAA Privacy & Security Rules (45 CFR Parts 160 & 164), HL7 FHIR R4/R5, DICOM PS3.5 |

## 1. Domain Scope and MECE Sub-Domain Decomposition

Healthcare, medical technology, and life sciences software operates at the intersection of lethal physical actuation, strict patient-privacy governance, hostile interoperability parsers, and multi-year scientific reproducibility. A single defect can cause an irreversible clinical injury (such as a 10x infusion overdose or silent alarm suppression), a statutory privacy breach under HIPAA/GDPR, or invalidation of a regulatory submission.

To eliminate overlap and blind spots, Domain D08 is partitioned into five mutually exclusive, collectively exhaustive (MECE) sub-domains:

| Sub-Domain | Primary Failure Modes | Core Engineering Objective | Dominant Gift Zone |
| :--- | :--- | :--- | :--- |
| **1. PHI Privacy and Consent Governance** | Unredacted PHI in logs/traces, purpose creep, missing consent verification, re-identification of shared cohorts | Enforce purpose-limitation, minimum-necessary projection, consent-token proof, k-anonymity/de-identification, and immutable audit trails **without** triggering cryptographic constant-time rejection | Zone A (`Phi<T, P>` data & policy) + Zone B (`AuditPort`, `ConsentPort`) |
| **2. Clinical Dosage and Infusion Safety** | Unit confusion (`mg` vs `mcg`, `kg` vs `lb`), decimal-point errors, floating-point rounding drift, out-of-window titration | Enforce SI/medical dimensional algebra (`mg/(kg*h)`, BSA `m^2`), exact fixed-scale `Decimal` arithmetic, and machine-checked `always`/`never`/`keep` therapeutic-window contracts | Zone A (`core_m0`, `std.unit`, `std.decimal`) |
| **3. HL7 FHIR, DICOM, and EHR Interoperability** | Memory corruption in binary DICOM VR decoders, JSON/XML depth bombs, schema drift across hospital EHRs, untrusted injection | Isolate all wire parsing behind Zone C `port` boundaries with `Untrusted<T>` quarantine, LangSec bounded decoders, and canonical `GFCBOR1`/strict JSON validation | Zone C (adapters) -> Zone B (validation) -> Zone A (clinical rules) |
| **4. Medical Device Firmware (IEC 62304 Class C / FDA 510(k))** | Priority inversion, stack overflow, unverified MMIO register writes, silent arithmetic overflow, broken requirement-to-binary traceability | Eject `#![no_std]` `#![forbid(unsafe_code)]` Rust-0 or bare-metal ARM/RISC-V code with SVD-verified MMIO, SRP single-stack deadlock freedom, deterministic `Outcome4` fail-safe traps, and cryptographic build-to-source traceability | Zone A (control/alarm kernels) + Zone C (`std.mmio` hardware ports) |
| **5. Clinical Trial and Genomic Pipeline Reproducibility** | Cross-platform floating-point divergence, hash-map iteration nondeterminism, silent schema breaks across multi-year cohorts, unverified provenance | Guarantee bit-exact deterministic math (IEEE 754-2019 RNE + `CORE-MATH` <= 0.5 ULP), deterministic ordered collections (`std.map`), BLAKE3 provenance chains (`GFTREC01`), and `EpochLens` cohort migration | Zone A (statistical/bioinformatics kernels) + Zone B (`GFTREC01`, `EpochLens`) |

### 1.1 Architectural Distinction: PHI Privacy vs. Cryptographic Secrecy

A central design requirement of Domain D08 is that **Protected Health Information (PHI) is not a cryptographic secret**. Treating patient records (`PatientName`, `HbA1c`, `DiagnosisCode`, `WeightKg`) as cryptographic `Secret<T>` values causes immediate architectural failure:

1. **Cryptographic `Secret<T>`** protects high-entropy key material (AES/ChaCha20 keys, Ed25519 private keys, HMAC seeds) against microarchitectural timing and cache side channels. In Gift Core v1.0, `Secret<T>` sets `pc_secret = true`, routes enclosing functions into `.text.gift_ct` under `Wall 2C v2` (`G-CT-1..4`), forbids secret-dependent control flow (`G-CT-1`) and variable-latency division (`G-CT-2`), bans CPS suspension (`E-SEC-EXPOSE-CPS`), and prohibits `GFTREC01` flight recording or `GSP2` persistence (`E-SEC-PC-PERSIST`).
2. **Clinical `Phi<T, Purpose>`** protects regulated human identity and medical records against **unauthorized disclosure, purpose violation, excessive field exposure, and unaudited access**. Clinical software *must* branch on PHI (e.g., `when potassium > 5.5`), *must* divide PHI values (e.g., computing creatinine clearance or weight-based dosing), *must* persist PHI across durable multi-day clinical workflows (`GSP2`), and *must* emit immutable HIPAA audit records (`GFTREC01`) when PHI is accessed.

Section 3 formally resolves this collision by establishing a **Dual Taint Lattice** with zero new language keywords and zero Wall 2 TCB expansion.

## 2. Exact Mapping to Gift Core v1.0 Primitives

Gift's 3-Zone Selective Control model (`Zone A <: Zone B <: Zone C`) maps directly onto clinical safety and privacy boundaries without altering the frozen 21-word grammar or adding special-purpose syntax.

### 2.1 Zone A: Clinical Decision, Dosing, Alarm, and Privacy Policy Kernels

Zone A (`core_m0`) executes total, terminating, allocation-bounded logic (`never: CowClone` default, `Proven` evidence target). In Domain D08, Zone A owns:

* **SI and Medical Dimensional Algebra (`std.unit` + `unit` declarations)**: Represents base dimensions as a $\mathbb{Z}^7$ exponent vector `(m, kg, s, amp, kelvin, mol, cd)` alongside nominal `unit` types (`unit Microgram`, `unit Milligram`, `unit Kilogram`, `unit SquareMeter`, `unit MilliliterPerHour`). Weight-based infusion rates (`mg/(kg*h)`) and Body Surface Area (`m^2`) are checked statically or via `always`/`keep` dimensional invariants so adding `mg` to `mcg` or dividing by `lb` instead of `kg` is rejected before deployment.
* **Exact Clinical Arithmetic (`std.decimal` + checked fixed-width integers)**: Eliminates `usize`/`isize` platform drift and floating-point base-10 representation errors (`0.1 + 0.2 != 0.3`) in medication order calculations. Every division or rescaling uses explicit rounding policies (`HalfEven`, `Floor`, `Trunc`) or `.checked_*` methods returning `T?` (lowering to `Outcome4.FAIL` rather than silent wraparound).
* **Therapeutic Window and Alarm State Contracts (`always`, `never`, `keep`, `within`)**: Hard clinical safety limits—maximum single bolus, maximum cumulative 24-hour dose, hard infusion-rate ceiling, mandatory alarm latching, and bounded response fuel (`within GasBudget(...)`)—are encoded inline as executable contracts verified by Wall 1 SMT solvers and committed in `GFC3-v1 Raw`.
* **`Phi<T, Purpose>` Capability Wrapper**: A nominal library type using Gift's `_`-prefixed `private(_)` field visibility (`_payload: T`) to prevent direct unmediated reads, unredacted formatting, or raw serialization.
* **Cryptographic Key Isolation (`std.secret` / `std.crypto`)**: Strictly restricted to TLS 1.3 transport keys, FHIR OAuth2/SMART-on-FHIR signing keys, and HIPAA encryption-at-rest DEKs/KEKs (`Secret<T>` + `SecretArena` zeroization).

### 2.2 Zone B: HIPAA Consent, Audit, Durable Clinical Workflows, and Cohort Pipelines

Zone B orchestrates managed effectful workflows, durable CPS checkpoints (`GSP2`), and explicit capability-gated ports. In Gift Core v1.0 surface syntax, conceptual effect rows (`! Audit, Consent`) are expressed using the frozen `by` effect clause (`by AuditPort, ConsentPort`) with zero new keywords:

* **Explicit Effect Rows (`by AuditPort, ConsentPort`)**: Any workflow that unwraps, projects, de-identifies, or discloses `Phi<T, Purpose>` MUST declare `by AuditPort, ConsentPort` (or a domain-specific super-port). Because `JPI_5` infers and checks effect rows statically across call graphs, a pure Zone A helper or an unaudited Zone B handler cannot silently exfiltrate PHI.
* **Principal and Tenant Authorization (`std.auth`)**: Combines `AuthToken` freshness/revocation checks and `TenantCap` role-bit proofs with patient-specific `ConsentGrant` records (supporting HIPAA Treatment/Payment/Operations, Research IRB scopes, and audited Emergency Break-Glass overrides).
* **Redacted Observability (`std.observe`)**: Structured `TraceContext` and `SpanRecord` logging tracks `redacted_fields` counts and never accepts raw `Phi<T, Purpose>` values because `Phi` deliberately withholds raw `by Codec` and emits only `"Phi(<redacted>)"` under `Debug`.
* **Immutable Flight Recording (`GFTREC01`) and Schema Evolution (`EpochLens`)**: Every consent check, minimum-necessary projection, clinical order state transition, and alarm acknowledgement is appended to a BLAKE3 hash-chained `GFTREC01` audit log. Multi-year longitudinal trial schemas evolve atomically across epochs using `EpochLens<V1, V2>` without losing historical records or breaking `IdempotencyKey` deduplication.

### 2.3 Zone C: HL7 FHIR, DICOM, EHR Gateways, and Medical Device Hardware Ports

Zone C isolates all external I/O, FFI, network sockets, and hardware registers behind explicit `port` declarations:

* **Mandatory `Untrusted<T>` Ingress Quarantine**: Every byte slice arriving from an HL7 FHIR REST endpoint (`std.http`), an HL7v2 MLLP socket (`std.net`), a DICOM PACS store (`std.fs`), or an external bedside sensor enters Zone B wrapped in `Untrusted<T>` (Gate 6, `E-ZONE-BOUNDARY`). Zone A clinical logic cannot consume raw ingress until a bounded LangSec validator parses and validates it into typed domain records.
* **LangSec Bounded Parsing (`std.json`, `std.cbor`, `std.bounded`, `std.slice`)**: Enforces strict RFC 8259 JSON depth limits, RFC 8949 CDE `GFCBOR1` canonical encoding (`MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`), explicit length-prefixed DICOM Value Representation (VR) framing, and zero-copy bounds-checked slice parsing with no raw pointer arithmetic.
* **Hardware Actuator and Sensor Ports (`std.mmio`)**: Medical device drivers (stepper-motor infusion pumps, pulse-oximeter ADCs, ventilator pressure valves, hardware watchdogs) access registers exclusively through `MmioPort` with `MmioRegion` and `RegOffset` descriptors anchored to SHA-256-pinned hardware SVD files (`gift.lock`, AC-1) and audited by `gift-mk-mmio-svd`.
* **Panic Firewall (`Outcome4.HALT`)**: Every Zone C boundary enforces a non-bypassable panic firewall across `GFABI1`, converting any host driver fault or malformed foreign callback into a deterministic `Outcome4.HALT` that drives the device into its clinical fail-safe state (e.g., KVO / keep-vein-open or hard occlusion stop + audible/visual Class C alarm).

## 3. Stress-Test and Zero-Keyword Gap Closure

### 3.1 Formal Separation of the Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi`)

To eliminate false positives from constant-time enforcement while guaranteeing zero accidental PHI leakage, Gift separates information-flow control into two orthogonal lattices whose product forms the system security lattice:

$$\mathcal{L}_{\text{sec}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$$

1. **Cryptographic Constant-Time Lattice ($\mathcal{L}_{\text{CT}}$)**:
   $$\bot_{\text{CT}} \sqsubset \text{CryptoSecret}$$
   Tracked by the compiler's built-in `Secret<T>` primitive and `pc_secret` taint propagation. Enforces Gate 3 (`expose_scoped` Rank-2 `!CPS`, `.text.gift_ct` routing), Gate 4 (no `GSP2`/`GFTREC01`/I/O/`CowFallback` under `pc_secret`), and Wall 2 `gift-mk-crypto-ct` (`G-CT-1..4`).

2. **Privacy and Purpose-Limitation Lattice ($\mathcal{L}_{\text{PHI}}$)**:
   $$\bot_{\text{PHI}} \sqsubset \text{Deidentified}(k) \sqsubset \text{LimitedDataSet} \sqsubset \text{PrivacyPhi}(P)$$
   where $P \subseteq \{\text{Treatment}, \text{Payment}, \text{Operations}, \text{Research}, \text{PublicHealth}, \text{BreakGlass}\}$ is a nominal purpose tag encoded as a zero-sized marker type (`type PurposeTreatment {}`, `type PurposeResearch {}`, etc.) under Gift's existing `TypeNS`.

| Property / Enforcement Mechanism | `CryptoSecret` (`Secret<T>`) | `PrivacyPhi` (`Phi<T, P>`) |
| :--- | :--- | :--- |
| **Threat Model** | Timing, cache, and memory-remnant extraction of cryptographic keys | Unauthorized disclosure, unredacted logging, purpose creep, and unaudited access to patient data |
| **Branching & Division (`G-CT-1`, `G-CT-2`)** | **Forbidden** (non-constant-time rejected by `gift-mk-crypto-ct`) | **Allowed** (clinical conditionals and dosage arithmetic execute normally) |
| **CPS Persistence (`GSP2`) & Flight Recording (`GFTREC01`)** | **Forbidden** (`!Persisted`, `E-SEC-EXPOSE-CPS`, `E-SEC-PC-PERSIST`) | **Allowed via Controlled Boundary** (encrypted-at-rest `GSP2` payloads; redacted/hashed references in `GFTREC01` audit frames) |
| **Unredacted Logging / `Debug` / Raw `Codec`** | Blocked by compiler (`E-SEC-FORBIDDEN-IMPL`, `E-CAP-NO-CODEC`) | Blocked by `private(_)` field encapsulation + omitted raw `Codec` + redacted `Debug` (`E-VIS-PRIVATE-FIELD`, `E-CAP-NO-CODEC`) |
| **Declassification / Release Condition** | Scoped `.expose_scoped` inside `.text.gift_ct` + `SecretArena` zeroization | Explicit Zone B combinator requiring `ConsentProof` + `AuditPort` effect + minimum-necessary projection or k-anonymity gate |
| **New Global Keywords Required** | `0` (already in Core v1.0) | `0` (pure library type + existing visibility/capability/effect rules) |
| **New Wall 2 TCB Code Required** | `0` (`gift-mk-crypto-ct` already exists) | `0` (enforced by Wall 1 visibility/effect/capability gates + `GFC3-v1` contracts) |

#### Zero-Keyword Implementation Mechanics

Because Gift Core v1.0 already provides four-level structural visibility (`private(_)` via `_`-prefixed fields), capability checks (`Codec` / `Persisted`), linear resource tracking (`q = 1`), and statically closed `by` effect rows, `Phi<T, P>` requires **zero grammar extensions**:

1. **Encapsulation (`E-VIS-PRIVATE-FIELD`)**: `type Phi<T, P> { #1 _payload: T, #2 _patient_hash: I64, #3 _consent_epoch: I64 }` hides `_payload` outside the defining `health.phi` module. Downstream clinical code cannot read, print, or serialize `_payload` directly.
2. **No Accidental Wire Egress (`E-CAP-NO-CODEC`)**: `Phi<T, P>` intentionally omits `by Codec` for raw JSON/HTTP egress. Passing a `Phi<T, P>` value to `std.http`, `std.json`, or `std.observe` fails at compile time under Gate 5 (`E-CAP-NO-CODEC`).
3. **Purpose-Checked Scoped Read**: Reading a clinical field requires invoking a controlled module function such as `read_for_treatment(phi, consent, audit_ctx)` with effect row `by AuditPort, ConsentPort`. The function verifies `consent.purpose == PURPOSE_TREATMENT`, checks revocation and expiration, writes a redacted BLAKE3-chained `AuditEvent` (recording actor, patient hash, purpose code, and timestamp—never the raw PHI value), and returns only the **minimum-necessary projected struct** (e.g., `DosingInputs { weight_g, height_cm, egfr_ml_min }`) rather than the full patient demographics.
4. **De-Identification and k-Anonymity Gate**: Exporting research cohorts requires passing through a `deidentify_cohort` boundary that strips the 18 HIPAA Safe Harbor identifiers, generalizes quasi-identifiers (e.g., age >= 90 clamped, ZIP truncated to 3 digits), and enforces the contract `always k_anon_bound: min_equivalence_class >= k_threshold` (with `k_threshold >= 5` or IRB-specified minimum) before returning a `DeidentifiedCohort` that *does* implement `by Codec`.
5. **Strict Non-Interference with `G-CT`**: Because `Phi<T, P>` does not wrap `Secret<T>` and never invokes `.expose_scoped`, the compiler's `ct_abi_taint_sha256` remains clear. Clinical dosing kernels compile through the standard Zone A / Rust-0 / Cranelift / ARM / RISC-V pipelines without false `G-CT-1..4` rejections, while cryptographic modules in the same binary (e.g., TLS 1.3 or HIPAA database key wrapping) retain full `Wall 2C v2` constant-time isolation.

### 3.2 Mapping `GFTSPAN1`, `GFC3-v1`, and `GFTREC01` to Regulatory Audit Evidence

Medical device premarket submissions (IEC 62304 Class C, FDA 510(k) Enhanced Documentation Level) and HIPAA Security Rule audits demand bidirectional traceability from requirements to source code, verification proofs, binary artifacts, and runtime operational logs. Gift's frozen wire protocols generate this evidence mechanically without bloating Wall 2:

| Regulatory Mandate | Standard Reference | Gift Wire Artifact / Mechanism | Verifiable Evidence Produced |
| :--- | :--- | :--- | :--- |
| **Requirement-to-Code-to-Test Traceability** | IEC 62304 §5.1.1, §5.5.3, §5.7; FDA 510(k) Traceability Matrix | **`GFTSPAN1`** + `gift.causal_quadruple.v1` (`--export-causal-quadruple`) | Deterministic UTF-8 byte-span (`b<start>..<end>`) and SHA-256 `quadruple_id` linking each named clinical contract (`always max_infusion_rate`, `never bolus_overflow`) from `.gift` source to `UpqNode` IR, emitted Rust-0/machine code, and test/proof verdicts |
| **Formal Verification of Class C Safety Units** | IEC 62304 §5.5.4 (Unit Verification) & §5.6 (Integration) | **`GFC3-v1 Raw`** (`gift-verifier --verify-gfc3`) + `AntiTautologyWitness` | Independent, zero-dependency Wall 2 verification that safety obligations are discharged without `TrustHole` opcodes and without vacuous/contradictory premises (`REQ_ANTI_TAUT`), cryptographically bound to `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` |
| **Hardware/Firmware Isolation & Determinism** | IEC 62304 §5.3 (Architecture) & §5.5.2 (Acceptance Criteria) | **`gift-mk-mmio-svd`** + **`gift-mk-rtic-srp`** + **`gift-mk-mach-*`** + `gift.lock` | SHA-256-pinned hardware SVD register permission checks (AC-1), SRP priority-ceiling deadlock-freedom and single-stack bounds, and deterministic target instruction whitelists |
| **Tamper-Evident Clinical & PHI Access Audit** | HIPAA §164.312(b) (Audit Controls); FDA 21 CFR Part 11 §11.10(e) | **`GFTREC01`** (32B header + 48B frame headers + `GFCBOR1` payload + 32B BLAKE3 tail chain) | Append-only cryptographic hash chain (`H_n = BLAKE3("GFTREC01\0" \|\| H_{n-1} \|\| frame_hdr \|\| payload)`) with strictly monotonic `seq_no` and `causal_frame_m64` linking every PHI access, consent check, dose change, and alarm event for deterministic forensic replay (`gift-ops`) |
| **Software Bill of Materials (SBOM) & Reproducible Builds** | FDA Premarket Cybersecurity (FD&C Act §524B); IEC 62304 §8 (Config Mgmt) | **`GFI2-GUA`** + **`gift.lock`** + CycloneDX SBOM + 3-way DDC | Zero external dependencies in Wall 2 (`0` third-party crates), pinned SHA-256/BLAKE3 dependency graph, interface digest fingerprints (`GFI2-GUA`), and bit-exact reproducible build verification |
| **Minimum Necessary & Consent Accountability** | HIPAA §164.502(b), §164.508, §164.514(b) | **`Phi<T, P>`** + `by AuditPort, ConsentPort` + `GFTREC01` | Compile-time proof that raw PHI cannot bypass consent/audit gates, paired with runtime `GFTREC01` frames proving every access carried a valid, unexpired `ConsentGrant` and projected only minimum-necessary fields |

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following blueprint adheres strictly to Gift Core v1.0's frozen 21-word LL(1) grammar. It demonstrates: (a) Zone A dimensional dosage calculation and therapeutic-window contracts for an infusion pump, (b) Zone A/B `Phi<T, Purpose>` privacy governance with `by AuditPort, ConsentPort` effect rows (zero `Secret<T>` / `G-CT` collision), and (c) Zone C `Untrusted<T>` FHIR ingress and SVD-bounded MMIO pump actuation.

```gift
//! Clinical infusion safety and HIPAA PHI governance blueprint.
//! Demonstrates Zone A dosing contracts, Dual Taint Lattice Phi<T, P>,
//! Zone B AuditPort/ConsentPort effects, and Zone C Untrusted/MMIO ports.

bind std.outcome4.{Outcome4}
bind std.mmio.{MmioRegion, RegOffset, MmioPort}

// ---------------------------------------------------------------------------
// 1. Nominal Clinical Units & Therapeutic Window Types (Zone A)
// ---------------------------------------------------------------------------

/// Mass in micrograms (1 mg = 1000 mcg) to avoid fractional float drift.
unit Microgram = I64 by Eq, Ord, Codec

/// Patient mass in grams (1 kg = 1000 g; pediatric-safe resolution).
unit Gram = I64 by Eq, Ord, Codec

/// Body surface area scaled by 10_000 (e.g., 17_500 represents 1.7500 m^2).
unit BsaTenThousandthM2 = I64 by Eq, Ord, Codec

/// Infusion rate in micrograms per kilogram per hour (mcg / (kg * h)).
unit McgPerKgHour = I64 by Eq, Ord, Codec

/// Volumetric pump flow rate in tenths of mL/h (e.g., 125 = 12.5 mL/h).
unit TenthMlPerHour = I64 by Eq, Ord, Codec

/// Drug concentration in micrograms per milliliter (mcg / mL).
unit McgPerMl = I64 by Eq, Ord, Codec

/// Purpose marker types for the PrivacyPhi lattice (zero runtime cost).
type PurposeTreatment {} by Eq
type PurposeResearch {} by Eq

/// HIPAA-governed PHI container: private `_payload` blocks direct reads
/// (E-VIS-PRIVATE-FIELD) and omitted raw Codec blocks accidental egress
/// (E-CAP-NO-CODEC), while remaining strictly outside Secret<T> / G-CT.
type Phi<T, P> {
  #1 _payload: T
  #2 _patient_hash: I64
  #3 _consent_epoch: I64
}

/// Full patient clinical record held inside Phi<PatientRecord, P>.
type PatientRecord {
  #1 mrn_hash: I64
  #2 weight_g: Gram
  #3 bsa_scaled: BsaTenThousandthM2
  #4 allergy_mask: I64
  #5: _
} by Eq

/// Minimum-necessary projection extracted for infusion dosing only.
/// Contains zero direct patient identifiers (no name, MRN, or DOB).
type DosingInputs {
  #1 weight_g: Gram
  #2 bsa_scaled: BsaTenThousandthM2
  #3 allergy_mask: I64
} by Eq, Codec

/// Verified consent token issued by Zone B ConsentPort.
type ConsentProof {
  #1 patient_hash: I64
  #2 actor_id: I64
  #3 purpose_code: I64
  #4 issued_epoch: I64
  #5 expires_epoch: I64
  #6 revoked: I64
} by Eq, Codec

/// Redacted HIPAA audit record appended to GFTREC01 (contains zero raw PHI).
type PhiAuditEvent {
  #1 patient_hash: I64
  #2 actor_id: I64
  #3 purpose_code: I64
  #4 timestamp_epoch: I64
  #5 fields_projected: I64
} by Eq, Codec

/// Infusion pump command validated against hard therapeutic limits.
type InfusionCommand {
  #1 flow_tenth_ml_hr: TenthMlPerHour
  #2 dose_mcg_kg_hr: McgPerKgHour
  #3 max_bolus_mcg: Microgram
} by Eq, Codec

/// Deterministic clinical alarm state machine for Class C infusion control.
type PumpSafetyState = {
  | #1 SafeDelivering(InfusionCommand)
  | #2 HardLimitBlocked(I64)
  | #3 FailSafeKvoAlarm(I64)
  | #4: _
} by Eq, Debug, Codec

// ---------------------------------------------------------------------------
// 2. Zone B & Zone C Capability Ports (Effect Rows via `by`)
// ---------------------------------------------------------------------------

port ConsentPort {
  fn verify_consent(patient_hash: I64, actor_id: I64, purpose_code: I64, now_epoch: I64) -> ConsentProof
}

port AuditPort {
  fn append_phi_audit(ev: PhiAuditEvent) -> Outcome4
}

/// Zone C ingress port: external HL7 FHIR MedicationRequest arrives Untrusted.
type RawFhirOrder {
  #1 drug_class_bit: I64
  #2 ordered_rate_mcg_kg_hr: I64
  #3 concentration_mcg_ml: I64
  #4 bolus_mcg: I64
} by Eq, Codec

port FhirIngressPort {
  fn fetch_medication_order(order_id: I64) -> Untrusted<RawFhirOrder>
}

// ---------------------------------------------------------------------------
// 3. Zone A Pure Clinical Dosing & Therapeutic-Window Kernel
// ---------------------------------------------------------------------------

/// Computes volumetric pump rate (0.1 mL/h) from weight-based dose (mcg/kg/h)
/// and drug concentration (mcg/mL) using exact checked integer scaling.
/// Enforces hard therapeutic bounds and allergy contraindication checks.
fn compute_safe_infusion(
  inputs: DosingInputs,
  drug_class_bit: I64,
  ordered_rate: McgPerKgHour,
  concentration: McgPerMl,
  bolus_mcg: Microgram,
  hard_max_rate: McgPerKgHour,
  hard_max_bolus: Microgram
) -> PumpSafetyState {
  always valid_weight_lo: inputs.weight_g >= 500
  always valid_weight_hi: inputs.weight_g <= 300000
  always valid_bsa_lo: inputs.bsa_scaled >= 1000
  always valid_bsa_hi: inputs.bsa_scaled <= 40000
  always positive_conc: concentration > 0
  always valid_ceilings: hard_max_rate > 0 && hard_max_bolus >= 0
  never zero_concentration: concentration == 0
  never negative_order: ordered_rate < 0 || bolus_mcg < 0

  // Allergy contraindication check (branching on clinical data is allowed
  // because DosingInputs is NOT under Secret<T> / G-CT).
  when (inputs.allergy_mask & drug_class_bit) != 0 {
    PumpSafetyState.HardLimitBlocked(1001)
  } else when ordered_rate > hard_max_rate {
    PumpSafetyState.HardLimitBlocked(1002)
  } else when bolus_mcg > hard_max_bolus {
    PumpSafetyState.HardLimitBlocked(1003)
  } else {
    // Exact integer dimensional conversion:
    // rate_mcg_hr = (ordered_rate * weight_g) / 1000
    // flow_tenth_ml_hr = (rate_mcg_hr * 10) / concentration
    //                  = (ordered_rate * weight_g) / (concentration * 100)
    // Division uses floor (conservative under-delivery bias) to prevent overdose.
    bind numerator = ordered_rate * inputs.weight_g
    bind denom = concentration * 100
    always pos_denom: denom > 0
    bind flow = numerator / denom

    // Hard physical pump ceiling: 1200.0 mL/h (12_000 tenths of mL/h).
    when flow > 12000 {
      PumpSafetyState.FailSafeKvoAlarm(2001)
    } else {
      bind cmd = InfusionCommand {
        flow_tenth_ml_hr: flow,
        dose_mcg_kg_hr: ordered_rate,
        max_bolus_mcg: bolus_mcg
      }
      keep bounded_rate: cmd.dose_mcg_kg_hr <= hard_max_rate
      keep bounded_bolus: cmd.max_bolus_mcg <= hard_max_bolus
      keep bounded_flow: cmd.flow_tenth_ml_hr <= 12000
      PumpSafetyState.SafeDelivering(cmd)
    }
  }
}

// ---------------------------------------------------------------------------
// 4. Zone B Privacy-Governed Minimum-Necessary Projection & Actuation
// ---------------------------------------------------------------------------

/// Projects minimum-necessary dosing fields from Phi<PatientRecord, PurposeTreatment>
/// after verifying live consent and appending an immutable HIPAA audit frame.
fn project_for_dosing(
  phi: Phi<PatientRecord, PurposeTreatment>,
  actor_id: I64,
  now_epoch: I64,
  consent_port: ConsentPort,
  audit_port: AuditPort
) -> DosingInputs? by ConsentPort, AuditPort {
  bind proof = consent_port.verify_consent(phi._patient_hash, actor_id, 1, now_epoch)
  when proof.revoked != 0 || proof.purpose_code != 1 || now_epoch < proof.issued_epoch || now_epoch >= proof.expires_epoch {
    None
  } else {
    bind ev = PhiAuditEvent {
      patient_hash: phi._patient_hash,
      actor_id: actor_id,
      purpose_code: 1,
      timestamp_epoch: now_epoch,
      fields_projected: 3
    }
    bind logged = audit_port.append_phi_audit(ev)
    match logged {
      Outcome4.OK -> Some(DosingInputs {
        weight_g: phi._payload.weight_g,
        bsa_scaled: phi._payload.bsa_scaled,
        allergy_mask: phi._payload.allergy_mask
      })
      _ -> None
    }
  }
}

/// End-to-end Zone B workflow: validates Untrusted FHIR order, projects PHI
/// under consent/audit effects, runs Zone A safety kernel, and writes to SVD MMIO.
fn execute_infusion_order(
  order_id: I64,
  phi: Phi<PatientRecord, PurposeTreatment>,
  actor_id: I64,
  now_epoch: I64,
  pump_region: MmioRegion,
  rate_reg: RegOffset,
  fhir: FhirIngressPort,
  consent_port: ConsentPort,
  audit_port: AuditPort,
  mmio: MmioPort
) -> Outcome4 by FhirIngressPort, ConsentPort, AuditPort, MmioPort {
  within GasBudget(5000) {
    bind untrusted_order = fhir.fetch_medication_order(order_id)
    bind raw = untrusted_order.validate(|o| o.ordered_rate_mcg_kg_hr >= 0 && o.concentration_mcg_ml > 0 && o.bolus_mcg >= 0)?
    bind inputs = project_for_dosing(phi, actor_id, now_epoch, consent_port, audit_port)?
    bind state = compute_safe_infusion(
      inputs,
      raw.drug_class_bit,
      raw.ordered_rate_mcg_kg_hr,
      raw.concentration_mcg_ml,
      raw.bolus_mcg,
      50,
      200
    )
    match state {
      PumpSafetyState.SafeDelivering(cmd) -> {
        bind _status = mmio.write_reg32(pump_region, rate_reg, cmd.flow_tenth_ml_hr)
        Outcome4.OK
      }
      PumpSafetyState.HardLimitBlocked(_code) -> Outcome4.FAIL
      PumpSafetyState.FailSafeKvoAlarm(_code) -> Outcome4.HALT
    }
  }
}
```

## 5. Clinical Safety and Privacy Matrix

The matrix below maps high-severity clinical, privacy, interoperability, firmware, and life-sciences hazards to their exact Gift Core v1.0 controls, diagnostic codes, evidence tiers, and Wall 2 TCB impact.

| Hazard / Failure Mode | Regulatory Impact | Gift Enforcement Layer & Mechanism | Diagnostic / Fail-Closed Action | Evidence Tier | Wall 2 Delta |
| :--- | :--- | :--- | :--- | :--- | :---: |
| **10x Decimal-Point Overdose or Float Rounding Drift** | FDA Class I Recall / Patient Death | Zone A `std.decimal` fixed-scale arithmetic + checked integer scaling + `never`/`keep` therapeutic bounds | `E-VER-CONTRACT-VIOLATION` at compile time; `Outcome4.HALT` (`ArithFault 0x0010..0x0013`) if unchecked trap occurs | `Proven` (Zone A) | `+0` |
| **Unit Mismatch (`mcg` vs `mg`, `lb` vs `kg`, `m^2` BSA)** | Clinical Dosing Error (ISMP High-Alert) | Zone A `unit` nominal types + `std.unit` $\mathbb{Z}^7$ SI dimension algebra (`quantity_add` / `dim_eq`) | Compile-time type mismatch or `E-VER-CONTRACT-VIOLATION` | `Proven` (Zone A) | `+0` |
| **Unredacted PHI Logged to Traces or Sent Over Network** | HIPAA Breach (§164.402) | `Phi<T, P>` `_payload` `private(_)` encapsulation + omitted raw `Codec` + redacted `Debug` | `E-VIS-PRIVATE-FIELD` / `E-CAP-NO-CODEC` at compile time | `Proven` (Static Type/Cap) | `+0` |
| **False Constant-Time Rejection of Clinical Workflows** | System Unavailability / Engineering Workaround | Dual Taint Lattice (`PrivacyPhi` separated from `CryptoSecret`); `Phi<T, P>` does not set `pc_secret = true` | Zero false `G-CT-1..4` / `E-SEC-EXPOSE-CPS` / `E-SEC-PC-PERSIST` errors | `Proven` (Static Separation) | `+0` |
| **PHI Access Without Valid Consent or Audit Trail** | HIPAA §164.312(b), §164.508 | Zone B `by ConsentPort, AuditPort` effect rows + fail-closed `Outcome4.OK` audit gate before projection | Effect-row mismatch at compile time; `None` / `Outcome4.FAIL` at runtime if consent revoked or audit fails | `Proven` (Effect) + `Dst` (Runtime) | `+0` |
| **Re-Identification of Exported Research Cohort** | HIPAA §164.514(b) / GDPR Art. 89 | Zone A/B de-identification gate enforcing Safe Harbor stripping + `always k_anon_bound: min_class >= k` | `E-VER-CONTRACT-VIOLATION` or fail-closed export refusal | `Proven` (Threshold) | `+0` |
| **Malformed FHIR JSON or DICOM VR Buffer Overflow / DoS** | FDA Cybersecurity / RCE / EHR Crash | Zone C `Untrusted<T>` quarantine + `std.json`/`GFCBOR1` `MAX_DEPTH=64`, `MAX_ALLOC_BYTES=16 MiB` + bounds-checked slices | `E-ZONE-BOUNDARY` if unvalidated; deterministic `Outcome4.FAIL`/`HALT` on malformed wire bytes | `Proven` (Bounds) + `Dst` (Fuzz) | `+0` |
| **Unauthorized MMIO Register Write on Infusion Pump** | IEC 62304 Class C Hazard | Zone C `std.mmio` (`MmioRegion`/`RegOffset`) + SHA-256-pinned SVD in `gift.lock` + `gift-mk-mmio-svd` | Wall 2 microkernel rejection on out-of-range/read-only register write | `Proven` (Wall 2 SVD Gate) | `+0` |
| **Priority Inversion or Stack Overflow in Device RTOS** | IEC 62304 Class C Watchdog Reset | `gift-mk-rtic-srp` priority-ceiling & single-stack audit + Zone A `never: CowClone` + `within GasBudget` | Wall 2 microkernel rejection on priority-ceiling cycle or unbounded stack | `Proven` (Wall 2 SRP Gate) | `+0` |
| **Tampered Audit Log or Non-Reproducible Trial Analysis** | FDA 21 CFR Part 11 / GxP Data Integrity | `GFTREC01` BLAKE3 hash-chained frames + IEEE 754-2019 RNE / `CORE-MATH` <= 0.5 ULP + deterministic `std.map` | Fail-closed `GFTREC01` chain-hash verification failure on any altered/dropped frame | `Proven` (Crypto Chain) | `+0` |

## 6. Honest Residual Risk Boundary

In accordance with Gift's proof-tier honesty rules ([TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md)) and active engineering ledger ([OPEN_GAPS.md](../../OPEN_GAPS.md)), Domain D08 explicitly distinguishes between what Gift proves today, what remains in progress, and what no programming language or formal verifier can eliminate.

### 6.1 Current Toolchain and Verification Maturity (`v0.2.0`)

1. **Full Source-to-Wall-2 VC Lowering and L3/T3 Extraction (`GAP-V3-01`)**: Today, Lean 4 formalizations establish **Level 1 / T1** abstract model consistency and **Level 2 / T0** wire-constant parity (`GFC3-v1`, `BackendBisimulation.lean`), and `gift-verifier` verifies `GFC3-v1` header/digest/step integrity across showcase programs. Full automated lowering of arbitrary clinical `always`/`keep`/`never` contracts through Gates 2–4 and mechanical Rust-to-Lean extraction (**Level 3 / T3**) of the compiler and verifier crates remain open engineering deliverables.
2. **Hardware-in-the-Loop (HIL) and Embedded Target Execution (`GAP-V3-03`, `GAP-V1-01`)**: ARM64 and RISC-V 64 emitters are verified structurally on Linux x86-64 hosts; continuous native HIL execution on medical-grade Cortex-M / RISC-V / ARM64 targets with measured worst-case execution time (WCET) and stack watermarks is required prior to Class C production deployment.
3. **Production Audit Persistence (`GAP-V3-04`)**: While `GFTREC01` defines the cryptographic frame format and chain verification, durable WORM (Write-Once-Read-Many) storage, HSM-backed key rotation for `GSP2` snapshots, and live SIEM/OTLP collectors require production Zone C integration and operational qualification (OQ).

### 6.2 Fundamental Mathematical, Physical, and Clinical Impossibilities

Even with a complete Level 3 certified compiler and verified firmware, five irreducible residual risks remain outside the Trust Boundary:

1. **Specification-to-Clinical-Intent Gap**: Gift proves that an infusion kernel obeys its written `always`/`never` bounds (e.g., `ordered_rate <= 50`). It cannot prove that `50 mcg/(kg*h)` is clinically safe for a specific patient with an unrecorded hepatic impairment, novel drug-drug interaction, or erroneous clinical guideline. Clinical safety still requires peer-reviewed pharmacopeia validation and physician oversight.
2. **External Oracle and Sensor Drift**: Zone C `Untrusted<T>` validation guarantees syntactic and range well-formedness, not physical truth. If a bedside nurse enters a patient's weight in pounds into a kilogram field on a legacy EHR UI, or if an optical air-in-line sensor or pressure transducer drifts physically, the Zone A kernel receives a well-typed but physically false input. Mitigation requires dual-channel physical sensor voting, plausibility cross-checks against historical weight deltas, and barcode medication administration (BCMA) workflows.
3. **Quasi-Identifier Linkage and Differential-Privacy Exhaustion**: Enforcing structural k-anonymity (`min_equivalence_class >= k`) and HIPAA Safe Harbor stripping does not mathematically prevent re-identification by an adversary holding rich external auxiliary datasets (linkage attacks) or repeated adaptive queries against a research database. High-sensitivity genomic and rare-disease datasets additionally require external legal Data Use Agreements (DUAs), enclave access controls, and formal $(\varepsilon, \delta)$-differential privacy budget accounting.
4. **Hardware, Silicon, and Electromagnetic Faults**: Single-event upsets (SEUs), brownouts, mechanical pump tubing occlusions, stepper-motor stalls, and CPU errata can violate software-level invariants at the physics layer. IEC 62304 Class C devices MUST pair verified firmware with independent hardware watchdogs, dual-MCU lockstep or supervisor circuits, physical flow sensors, and IEC 60601-1 electrical/EMC compliance.
5. **Regulatory Certification Non-Substitution**: `GFTSPAN1`, `GFC3-v1`, and `GFTREC01` provide machine-verifiable technical evidence that dramatically reduces audit friction, but they do not replace ISO 14971 risk management, IEC 62366 usability/human-factors engineering, clinical trials, HIPAA Business Associate Agreements (BAAs), or formal FDA 510(k)/PMA/CE notified-body review.

## Cross-References and Governance Anchors

- **Domain Atlas**: [`docs/domains/README.md`](README.md) — Ten-industry MECE partition, primitive reuse matrix, and shared library roadmap
- **Ten-Industry Zero-Keyword Closure**: [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi`) and zero-keyword library extensions
- **MECE Concept Boundary Constitution**: [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-axis Containing and Intrinsic boundary rules
- **Architecture Diagram**: [`G29_world_ten_industry_domains.mmd`](../diagrams/mmd/G29_world_ten_industry_domains.mmd) — Visual mapping of `D01`–`D10` onto Three-Zone Selective Control and Wall 2 TCB
