-- SPDX-License-Identifier: Apache-2.0
/-!
# L2 Wire-Constant Alignment Model (`GFC3-v1` & `VerdictMux`)

[Evidence: T0 Constant Parity]

This module is an **L2 Wire-Constant Alignment Model** (28 wire/algorithm constants,
opcodes, bitmasks, and domain-separation tags) mirroring:
- `crates/gift-tcb-core/src/gfc3.rs`
- `tcb/gift-verdict-mux/src/lib.rs`

Cross-language literal constant parity is checked by
`scripts/verify_l25_tcb_equivalence.py`, alongside structural algebraic properties
of `verdictMuxAccept` and `gfc3CertPreimage`.

## Non-Goals

* This module is **NOT** L3 or L2.5 Charon/Aeneas mechanical Rust-to-Lean full-source
  extraction (see `docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md` and
  `docs/reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md`).
* Constant parity does **not** prove semantic refinement, memory safety, or functional
  correctness of any Rust function body.
-/
set_option autoImplicit false
set_option relaxedAutoImplicit false

namespace Gift.Refinement.TcbRustEquivalence

/-! ## 1. Exact Rust `gift-tcb-core` Wire Constants (`crates/gift-tcb-core/src/gfc3.rs`) -/

def GFC3_RAW_MAGIC : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x52, 0x41, 0x57, 0x00]

def GFC3_VERSION : UInt16 := 1
def GFC3_FLAG_REQ_ANTI_TAUT : UInt16 := 0x0001
def GFC3_ALLOWED_FLAGS_MASK : UInt16 := 0x0001
def GFC3_MAX_PAYLOAD_LEN : UInt32 := 67108864
def CLAUSE_FLAG_IS_PREMISE : UInt8 := 0x01

def HEADER_PREFIX_LEN : Nat := 16
def PAYLOAD_SHA256_LEN : Nat := 32
def CONTAINER_HEADER_LEN : Nat := 48

-- Section 3 3-bit opcodes (`tag[7:5]`)
def OP_RUP_ADD : UInt8 := 0
def OP_EQ_CHAIN : UInt8 := 1
def OP_ADT_RULE : UInt8 := 2
def OP_FARKAS_I256 : UInt8 := 3
def OP_ANTI_TAUT : UInt8 := 4
def OP_DEL : UInt8 := 5
def OP_EXT_CALL : UInt8 := 6
def OP_RES_CONS : UInt8 := 7

def stepTag (op sub5 : UInt8) : UInt8 :=
  (op <<< 5) ||| (sub5 &&& 0x1F)

-- Domain-separation tags
def GFC3_CERT_DOMAIN_TAG : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x2D, 0x43, 0x45, 0x52, 0x54, 0x2D, 0x76, 0x31, 0x00]

def GFC3_VC_DOMAIN_TAG : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x2D, 0x56, 0x43, 0x00]

def GFC3_TARGET_DOMAIN_TAG : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x2D, 0x76, 0x31, 0x00]

def GFC3_EXT_DOMAIN_TAG : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x2D, 0x45, 0x58, 0x54, 0x00]

/-! ## 2. Exact Rust `gift-verdict-mux` Constants & Predicate (`tcb/gift-verdict-mux/src/lib.rs`) -/

def MK_ALL_12_MASK : UInt16 := 0x1FFF
def MK_RESV_MASK : UInt16 := 0xE000
def EXT_VALID_MASK : UInt16 := 0x000F
def EXT_RESV_MASK : UInt16 := 0xFFF0
def CORE_BIT : UInt16 := 0x0001
def ALL_GATES_MASK : UInt8 := 0x0F

def MUX_DOMAIN_TAG : List UInt8 :=
  [0x47, 0x49, 0x46, 0x54, 0x2D, 0x56, 0x45, 0x52, 0x44, 0x49,
   0x43, 0x54, 0x2D, 0x4D, 0x55, 0x58, 0x2D, 0x56, 0x31, 0x00]

structure VerdictState where
  mkMask         : UInt16
  invokedExtMask : UInt16
  requiredMkMask : UInt16
  allowedExtMask : UInt16
  deriving DecidableEq, Repr

def verdictMuxAccept (v : VerdictState) : Bool :=
  ((v.mkMask &&& MK_RESV_MASK) == 0) &&
  ((v.invokedExtMask &&& EXT_RESV_MASK) == 0) &&
  ((v.mkMask &&& CORE_BIT) == CORE_BIT) &&
  ((v.mkMask &&& v.requiredMkMask) == v.requiredMkMask) &&
  ((v.invokedExtMask &&& (~~~v.allowedExtMask)) == 0)

def bitMask16 (k : Nat) : UInt16 :=
  (1 : UInt16) <<< k.toUInt16

/-! ## 3. Header Layout, Opcode & Mask Equivalence Theorems -/

theorem rust_gfc3_header_len_exact :
    HEADER_PREFIX_LEN = 16 ∧
    PAYLOAD_SHA256_LEN = 32 ∧
    CONTAINER_HEADER_LEN = 48 ∧
    HEADER_PREFIX_LEN + PAYLOAD_SHA256_LEN = CONTAINER_HEADER_LEN ∧
    GFC3_RAW_MAGIC.length + 2 + 2 + 4 = HEADER_PREFIX_LEN := by
  decide

theorem rust_opcodes_exact_3bit :
    OP_RUP_ADD = 0 ∧ OP_EQ_CHAIN = 1 ∧ OP_ADT_RULE = 2 ∧ OP_FARKAS_I256 = 3 ∧
    OP_ANTI_TAUT = 4 ∧ OP_DEL = 5 ∧ OP_EXT_CALL = 6 ∧ OP_RES_CONS = 7 ∧
    GFC3_VERSION = 1 ∧ GFC3_FLAG_REQ_ANTI_TAUT = 0x0001 ∧
    GFC3_ALLOWED_FLAGS_MASK = GFC3_FLAG_REQ_ANTI_TAUT ∧
    GFC3_MAX_PAYLOAD_LEN = 67108864 ∧ CLAUSE_FLAG_IS_PREMISE = 0x01 ∧
    stepTag OP_RUP_ADD 0 = 0x00 ∧ stepTag OP_ANTI_TAUT 0 = 0x80 := by
  decide

theorem rust_mk_mask_covers_all_12_bits :
    MK_ALL_12_MASK.toNat = 8191 ∧
    (MK_ALL_12_MASK &&& CORE_BIT) = CORE_BIT ∧
    (∀ k : Nat, k < 13 → (MK_ALL_12_MASK &&& bitMask16 k) = bitMask16 k) ∧
    (MK_ALL_12_MASK &&& MK_RESV_MASK) = 0 ∧
    (MK_ALL_12_MASK ||| MK_RESV_MASK) = 0xFFFF := by
  refine ⟨by decide, by decide, ?_, by decide, by decide⟩
  intro k hk
  match k, hk with
  | 0, _ | 1, _ | 2, _ | 3, _ | 4, _ | 5, _ | 6, _
  | 7, _ | 8, _ | 9, _ | 10, _ | 11, _ | 12, _ => decide
  | _ + 13, hk => omega

theorem rust_ext_mask_partition_exact :
    (EXT_VALID_MASK &&& EXT_RESV_MASK) = 0 ∧
    (EXT_VALID_MASK ||| EXT_RESV_MASK) = 0xFFFF ∧
    ALL_GATES_MASK = 0x0F := by
  decide

/-! ## 4. Fail-Closed `verdictMuxAccept` Theorems -/

theorem rust_verdict_mux_accept_iff (v : VerdictState) :
    verdictMuxAccept v = true ↔
      (v.mkMask &&& MK_RESV_MASK) = 0 ∧
      (v.invokedExtMask &&& EXT_RESV_MASK) = 0 ∧
      (v.mkMask &&& CORE_BIT) = CORE_BIT ∧
      (v.mkMask &&& v.requiredMkMask) = v.requiredMkMask ∧
      (v.invokedExtMask &&& (~~~v.allowedExtMask)) = 0 := by
  simp [verdictMuxAccept, and_assoc]

private theorem clear_bit_mask_bit_false :
    ∀ (k : Nat), k < 13 → (~~~(bitMask16 k)).toBitVec.getLsbD k = false
  | 0, _ | 1, _ | 2, _ | 3, _ | 4, _ | 5, _ | 6, _
  | 7, _ | 8, _ | 9, _ | 10, _ | 11, _ | 12, _ => by decide
  | _ + 13, hk => by omega

private theorem mk_all_12_mask_bit_true :
    ∀ (k : Nat), k < 13 → MK_ALL_12_MASK.toBitVec.getLsbD k = true
  | 0, _ | 1, _ | 2, _ | 3, _ | 4, _ | 5, _ | 6, _
  | 7, _ | 8, _ | 9, _ | 10, _ | 11, _ | 12, _ => by decide
  | _ + 13, hk => by omega

private theorem clear_bit_fails_required_mask (mkMask : UInt16) (k : Nat) (hk : k < 13) :
    ((mkMask &&& (~~~(bitMask16 k))) &&& MK_ALL_12_MASK) ≠ MK_ALL_12_MASK := by
  intro hEq
  have hbit := congrArg (fun x => x.toBitVec.getLsbD k) hEq
  simp only [UInt16.toBitVec_and, BitVec.getLsbD_and] at hbit
  rw [clear_bit_mask_bit_false k hk, mk_all_12_mask_bit_true k hk] at hbit
  simp at hbit

theorem rust_verdict_mux_fail_closed_on_missing_bit
    (mkMask invokedExtMask allowedExtMask : UInt16)
    (k : Nat) (hk : k < 13) :
    verdictMuxAccept
      { mkMask := mkMask &&& (~~~(bitMask16 k))
        invokedExtMask := invokedExtMask
        requiredMkMask := MK_ALL_12_MASK
        allowedExtMask := allowedExtMask } = false := by
  have hNe := clear_bit_fails_required_mask mkMask k hk
  simp [verdictMuxAccept, hNe]

/-! ## 5. `GFC3-CERT-v1` Preimage Injectivity on Header Prefix & `vc_sha256` -/

def u64ToLeBytes (x : UInt64) : List UInt8 :=
  [(x &&& 0xFF).toUInt8, ((x >>> 8) &&& 0xFF).toUInt8,
   ((x >>> 16) &&& 0xFF).toUInt8, ((x >>> 24) &&& 0xFF).toUInt8,
   ((x >>> 32) &&& 0xFF).toUInt8, ((x >>> 40) &&& 0xFF).toUInt8,
   ((x >>> 48) &&& 0xFF).toUInt8, ((x >>> 56) &&& 0xFF).toUInt8]

def gfc3CertPreimage
    (artifactSha : List UInt8)
    (headerPrefix : List UInt8)
    (vcSha : List UInt8)
    (sec3 : List UInt8) : List UInt8 :=
  GFC3_CERT_DOMAIN_TAG ++ artifactSha ++ headerPrefix ++ vcSha ++
    u64ToLeBytes sec3.length.toUInt64 ++ sec3

private theorem list_append_cancel_left_eq {α : Type} :
    ∀ (p x y : List α), p ++ x = p ++ y → x = y
  | [], _, _, h => h
  | _ :: ps, x, y, h => list_append_cancel_left_eq ps x y (List.cons.inj h).2

private theorem list_append_eq_of_length_eq {α : Type} :
    ∀ {a b c d : List α}, a.length = c.length → a ++ b = c ++ d → a = c ∧ b = d
  | [], _, [], _, _, h => ⟨rfl, h⟩
  | _ :: _, _, [], _, hlen, _ | [], _, _ :: _, _, hlen, _ => by simp at hlen
  | _ :: _, _, _ :: _, _, hlen, h => by
    have hcons := List.cons.inj h
    have ih := list_append_eq_of_length_eq (Nat.succ.inj hlen) hcons.2
    exact ⟨by rw [hcons.1, ih.1], ih.2⟩

theorem rust_cert_binding_injective_on_prefix_and_vc
    (artifactSha₁ artifactSha₂ : List UInt8)
    (prefix₁ prefix₂ : List UInt8)
    (vcSha₁ vcSha₂ : List UInt8)
    (sec3₁ sec3₂ : List UInt8)
    (hArtLen₁ : artifactSha₁.length = PAYLOAD_SHA256_LEN)
    (hArtLen₂ : artifactSha₂.length = PAYLOAD_SHA256_LEN)
    (hPfxLen₁ : prefix₁.length = HEADER_PREFIX_LEN)
    (hPfxLen₂ : prefix₂.length = HEADER_PREFIX_LEN)
    (hVcLen₁ : vcSha₁.length = PAYLOAD_SHA256_LEN)
    (hVcLen₂ : vcSha₂.length = PAYLOAD_SHA256_LEN)
    (hEq : gfc3CertPreimage artifactSha₁ prefix₁ vcSha₁ sec3₁ =
           gfc3CertPreimage artifactSha₂ prefix₂ vcSha₂ sec3₂) :
    artifactSha₁ = artifactSha₂ ∧
    prefix₁ = prefix₂ ∧
    vcSha₁ = vcSha₂ ∧
    sec3₁ = sec3₂ := by
  simp only [gfc3CertPreimage, List.append_assoc] at hEq
  have h1 := list_append_cancel_left_eq GFC3_CERT_DOMAIN_TAG _ _ hEq
  have h2 := list_append_eq_of_length_eq (hArtLen₁.trans hArtLen₂.symm) h1
  have h3 := list_append_eq_of_length_eq (hPfxLen₁.trans hPfxLen₂.symm) h2.2
  have h4 := list_append_eq_of_length_eq (hVcLen₁.trans hVcLen₂.symm) h3.2
  have hLenEq : (u64ToLeBytes sec3₁.length.toUInt64).length =
      (u64ToLeBytes sec3₂.length.toUInt64).length := rfl
  have h5 := list_append_eq_of_length_eq hLenEq h4.2
  exact ⟨h2.1, h3.1, h4.1, h5.2⟩

theorem rust_cert_binding_distinct_on_prefix_or_vc
    (artifactSha : List UInt8)
    (prefix₁ prefix₂ vcSha₁ vcSha₂ sec3 : List UInt8)
    (hArtLen : artifactSha.length = PAYLOAD_SHA256_LEN)
    (hPfxLen₁ : prefix₁.length = HEADER_PREFIX_LEN)
    (hPfxLen₂ : prefix₂.length = HEADER_PREFIX_LEN)
    (hVcLen₁ : vcSha₁.length = PAYLOAD_SHA256_LEN)
    (hVcLen₂ : vcSha₂.length = PAYLOAD_SHA256_LEN)
    (hDiff : prefix₁ ≠ prefix₂ ∨ vcSha₁ ≠ vcSha₂) :
    gfc3CertPreimage artifactSha prefix₁ vcSha₁ sec3 ≠
      gfc3CertPreimage artifactSha prefix₂ vcSha₂ sec3 := by
  intro hEq
  have hInj := rust_cert_binding_injective_on_prefix_and_vc
    artifactSha artifactSha prefix₁ prefix₂ vcSha₁ vcSha₂ sec3 sec3
    hArtLen hArtLen hPfxLen₁ hPfxLen₂ hVcLen₁ hVcLen₂ hEq
  cases hDiff with
  | inl hPfx => exact hPfx hInj.2.1
  | inr hVc => exact hVc hInj.2.2.1

end Gift.Refinement.TcbRustEquivalence
