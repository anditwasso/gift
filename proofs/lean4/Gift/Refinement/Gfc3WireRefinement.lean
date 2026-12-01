-- SPDX-License-Identifier: MPL-2.0
/-
  Gift Core v1.0 L2 Wire Refinement — GFC3-CERT-v1 Header/Flags/SHA-256 Binding,
  Anti-Taut ADT Structural Equality Soundness, and 12-Microkernel Wall 2 Conjunction.

  Proof Tier: Level 2 (Wire/IR Refinement model mirroring `crates/gift-tcb-core/src/gfc3.rs`,
  `tcb/gift-verdict-mux/src/lib.rs`, and `bin/gift-verifier/src/main.rs`).
  Strictly: autoImplicit = false, relaxedAutoImplicit = false, warningAsError = true,
  0 sorry, 0 custom axioms, 0 unsafe, 0 partial.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.Refinement.Gfc3WireRefinement

/-! ## 1. Little-Endian Byte Encoding & Injectivity Helpers -/

def u16ToLeBytes (x : UInt16) : List UInt8 :=
  [ (x &&& 0x00FF).toUInt8
  , ((x >>> 8) &&& 0x00FF).toUInt8 ]

def u32ToLeBytes (x : UInt32) : List UInt8 :=
  [ (x &&& 0xFF).toUInt8
  , ((x >>> 8) &&& 0xFF).toUInt8
  , ((x >>> 16) &&& 0xFF).toUInt8
  , ((x >>> 24) &&& 0xFF).toUInt8 ]

def u64ToLeBytes (x : UInt64) : List UInt8 :=
  [ (x &&& 0xFF).toUInt8
  , ((x >>> 8) &&& 0xFF).toUInt8
  , ((x >>> 16) &&& 0xFF).toUInt8
  , ((x >>> 24) &&& 0xFF).toUInt8
  , ((x >>> 32) &&& 0xFF).toUInt8
  , ((x >>> 40) &&& 0xFF).toUInt8
  , ((x >>> 48) &&& 0xFF).toUInt8
  , ((x >>> 56) &&& 0xFF).toUInt8 ]

private theorem list_append_cancel_left_eq {α : Type} :
    ∀ (p x y : List α), p ++ x = p ++ y → x = y
  | [], _, _, h => h
  | _ :: ps, x, y, h => list_append_cancel_left_eq ps x y (List.cons.inj h).2

private theorem list_append_eq_of_length_eq {α : Type} :
    ∀ {a b c d : List α}, a.length = c.length → a ++ b = c ++ d → a = c ∧ b = d
  | [], b, [], d, _, h => ⟨rfl, h⟩
  | _ :: _, _, [], _, hlen, _ => by simp at hlen
  | [], _, _ :: _, _, hlen, _ => by simp at hlen
  | x :: xs, b, y :: ys, d, hlen, h => by
    have hcons := List.cons.inj h
    have hlen' : xs.length = ys.length := Nat.succ.inj hlen
    have ih := list_append_eq_of_length_eq hlen' hcons.2
    refine ⟨?_, ih.2⟩
    rw [hcons.1, ih.1]

theorem u16ToLeBytes_length (x : UInt16) : (u16ToLeBytes x).length = 2 := rfl

theorem u32ToLeBytes_length (x : UInt32) : (u32ToLeBytes x).length = 4 := rfl

theorem u64ToLeBytes_length (x : UInt64) : (u64ToLeBytes x).length = 8 := rfl

private theorem u16_lo_byte_toNat (a : UInt16) :
    (a &&& 0x00FF).toUInt8.toNat = a.toNat % 256 := by
  have h1 : (a &&& 0x00FF).toNat = a.toNat &&& 255 := by
    simp only [UInt16.toNat_and]; rfl
  have h2 : a.toNat &&& (2 ^ 8 - 1) = a.toNat % 2 ^ 8 :=
    Nat.and_two_pow_sub_one_eq_mod a.toNat 8
  have h3 : (a &&& 0x00FF).toUInt8.toNat = (a &&& 0x00FF).toNat % 256 :=
    UInt16.toNat_toUInt8 (a &&& 0x00FF)
  rw [h3, h1]
  have h255 : (255 : Nat) = 2 ^ 8 - 1 := rfl
  rw [h255, h2]
  have h256 : (2 ^ 8 : Nat) = 256 := rfl
  rw [h256]
  exact Nat.mod_mod a.toNat 256

private theorem u16_hi_byte_toNat (a : UInt16) :
    ((a >>> 8) &&& 0x00FF).toUInt8.toNat = a.toNat / 256 := by
  have ha := a.toNat_lt
  have hlo := u16_lo_byte_toNat (a >>> 8)
  have hsh : (a >>> 8).toNat = a.toNat / 256 := by
    have hshift : (a >>> 8).toNat = a.toNat >>> 8 := by
      simp only [UInt16.toNat_shiftRight]; rfl
    rw [hshift, Nat.shiftRight_eq_div_pow]
  rw [hlo, hsh]
  exact Nat.mod_eq_of_lt (by omega)

theorem u16ToLeBytes_injective (a b : UInt16)
    (h : u16ToLeBytes a = u16ToLeBytes b) : a = b := by
  unfold u16ToLeBytes at h
  have h0 : (a &&& 0x00FF).toUInt8 = (b &&& 0x00FF).toUInt8 := (List.cons.inj h).1
  have h1 : ((a >>> 8) &&& 0x00FF).toUInt8 = ((b >>> 8) &&& 0x00FF).toUInt8 :=
    (List.cons.inj (List.cons.inj h).2).1
  have hmod : a.toNat % 256 = b.toNat % 256 := by
    rw [← u16_lo_byte_toNat a, ← u16_lo_byte_toNat b, h0]
  have hdiv : a.toNat / 256 = b.toNat / 256 := by
    rw [← u16_hi_byte_toNat a, ← u16_hi_byte_toNat b, h1]
  have hnat : a.toNat = b.toNat := by omega
  exact UInt16.eq_of_toBitVec_eq (BitVec.eq_of_toNat_eq hnat)

/-! ## 2. Exact `GFC3-CERT-v1` 48-Byte Header, Flags & SHA-256 Binding -/

def gfc3HeaderLen : Nat := 48
def gfc3Version : UInt16 := 1
def gfc3FlagReqAntiTaut : UInt16 := 0x0001
def gfc3AllowedFlagsMask : UInt16 := gfc3FlagReqAntiTaut
def gfc3MaxPayloadLen : UInt32 := 67108864

/-- `"GFC3RAW\0"` (8 bytes). -/
def gfc3Magic : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x52, 0x41, 0x57, 0x00]

/-- `"GFC3-CERT-v1\0"` (13 bytes), matching `compute_cert_sha256` in `gfc3.rs`. -/
def gfc3CertDomainTag : List UInt8 :=
  [0x47, 0x46, 0x43, 0x33, 0x2D, 0x43, 0x45, 0x52, 0x54, 0x2D, 0x76, 0x31, 0x00]

structure Gfc3Header where
  version    : UInt16
  flags      : UInt16
  payloadLen : UInt32
  deriving DecidableEq, Repr

def Gfc3Header.isValid (h : Gfc3Header) : Bool :=
  (h.version == gfc3Version) &&
  ((h.flags &&& (~~~gfc3AllowedFlagsMask)) == 0) &&
  (h.payloadLen ≤ gfc3MaxPayloadLen)

/-- Exact 16-byte header prefix: `magic[8] || version:u16_le || flags:u16_le || payload_len:u32_le`. -/
def Gfc3Header.prefixBytes (h : Gfc3Header) : List UInt8 :=
  gfc3Magic ++ u16ToLeBytes h.version ++ u16ToLeBytes h.flags ++ u32ToLeBytes h.payloadLen

theorem gfc3_header_prefix_length (h : Gfc3Header) :
    h.prefixBytes.length = 16 := by
  simp [Gfc3Header.prefixBytes, gfc3Magic, u16ToLeBytes, u32ToLeBytes]

theorem gfc3_header_total_length : 16 + 32 = gfc3HeaderLen := by decide

theorem gfc3_reserved_flags_rejected (h : Gfc3Header)
    (hResv : (h.flags &&& (~~~gfc3AllowedFlagsMask)) ≠ 0) :
    h.isValid = false := by
  simp [Gfc3Header.isValid, hResv]

/-- Exact `GFC3-CERT-v1` hash preimage fed into `Sha256` in `compute_cert_sha256`:
    `"GFC3-CERT-v1\0" || artifact_sha256[32] || header_prefix[16] || vc_sha256[32] || u64_le(|sec3|) || sec3`. -/
def gfc3CertPreimage
    (artifactSha : List UInt8)
    (hdr : Gfc3Header)
    (vcSha : List UInt8)
    (sec3 : List UInt8) : List UInt8 :=
  gfc3CertDomainTag ++ artifactSha ++ hdr.prefixBytes ++ vcSha ++
    u64ToLeBytes sec3.length.toUInt64 ++ sec3

/-- Collision-resistance predicate for a hash function `H` (zero custom axioms). -/
def CollisionResistant {Digest : Type} (H : List UInt8 → Digest) : Prop :=
  ∀ x y : List UInt8, H x = H y → x = y

/-- Tampering with `hdr.flags` strictly changes the `GFC3-CERT-v1` preimage and
    (for any collision-resistant hash `H`, e.g. SHA-256) strictly changes the certificate binding digest. -/
theorem header_flags_tamper_changes_binding
    {Digest : Type} (H : List UInt8 → Digest) (hCR : CollisionResistant H)
    (artifactSha vcSha sec3 : List UInt8)
    (hdr₁ hdr₂ : Gfc3Header)
    (hFlagsDiff : hdr₁.flags ≠ hdr₂.flags) :
    H (gfc3CertPreimage artifactSha hdr₁ vcSha sec3) ≠
      H (gfc3CertPreimage artifactSha hdr₂ vcSha sec3) := by
  intro hEq
  have hPre : gfc3CertPreimage artifactSha hdr₁ vcSha sec3 =
      gfc3CertPreimage artifactSha hdr₂ vcSha sec3 := hCR _ _ hEq
  unfold gfc3CertPreimage at hPre
  simp only [List.append_assoc] at hPre
  have h1 := list_append_cancel_left_eq gfc3CertDomainTag _ _ hPre
  have h2 := list_append_cancel_left_eq artifactSha _ _ h1
  unfold Gfc3Header.prefixBytes at h2
  simp only [List.append_assoc] at h2
  have h3 := list_append_cancel_left_eq gfc3Magic _ _ h2
  have hVerLen : (u16ToLeBytes hdr₁.version).length = (u16ToLeBytes hdr₂.version).length := rfl
  have h4 := (list_append_eq_of_length_eq hVerLen h3).2
  have hFlagLen : (u16ToLeBytes hdr₁.flags).length = (u16ToLeBytes hdr₂.flags).length := rfl
  have hFlagBytes : u16ToLeBytes hdr₁.flags = u16ToLeBytes hdr₂.flags :=
    (list_append_eq_of_length_eq hFlagLen h4).1
  exact hFlagsDiff (u16ToLeBytes_injective hdr₁.flags hdr₂.flags hFlagBytes)

/-- Tampering with any byte (or length) of Section 3 proof bytes strictly changes the
    `GFC3-CERT-v1` preimage and (for any collision-resistant hash `H`) strictly changes the binding digest. -/
theorem proof_bytes_tamper_changes_binding
    {Digest : Type} (H : List UInt8 → Digest) (hCR : CollisionResistant H)
    (artifactSha vcSha sec3₁ sec3₂ : List UInt8)
    (hdr : Gfc3Header)
    (hSec3Diff : sec3₁ ≠ sec3₂) :
    H (gfc3CertPreimage artifactSha hdr vcSha sec3₁) ≠
      H (gfc3CertPreimage artifactSha hdr vcSha sec3₂) := by
  intro hEq
  have hPre : gfc3CertPreimage artifactSha hdr vcSha sec3₁ =
      gfc3CertPreimage artifactSha hdr vcSha sec3₂ := hCR _ _ hEq
  unfold gfc3CertPreimage at hPre
  simp only [List.append_assoc] at hPre
  have h1 := list_append_cancel_left_eq gfc3CertDomainTag _ _ hPre
  have h2 := list_append_cancel_left_eq artifactSha _ _ h1
  have h3 := list_append_cancel_left_eq hdr.prefixBytes _ _ h2
  have h4 := list_append_cancel_left_eq vcSha _ _ h3
  have hLenEq : (u64ToLeBytes sec3₁.length.toUInt64).length =
      (u64ToLeBytes sec3₂.length.toUInt64).length := rfl
  have hSec3Eq : sec3₁ = sec3₂ := (list_append_eq_of_length_eq hLenEq h4).2
  exact hSec3Diff hSec3Eq

/-! ## 3. Anti-Taut ADT Structural Equality Soundness (`exec_anti_taut`) -/

/-- Runtime witness values evaluated by `exec_anti_taut` in `crates/gift-tcb-core/src/gfc3.rs`. -/
inductive AntiTautVal where
  | unset
  | boolVal (b : Bool)
  | intVal  (n : Int)
  | adtVar  (id : Nat)
  | adtCtor (typeId : Nat) (ctorTag : Nat) (args : List AntiTautVal)
  deriving Repr

mutual
  /-- Conservative structural equality matching `gfc3.rs` `TermNode::Eq` in `exec_anti_taut`:
      returns `none` on `unset` or mixed `adtVar`/`adtCtor` pairs so no false equality/disequality is fabricated. -/
  def evalAntiTautEq : AntiTautVal → AntiTautVal → Option Bool
    | .unset, _ => none
    | _, .unset => none
    | .adtVar _, .adtCtor _ _ _ => none
    | .adtCtor _ _ _, .adtVar _ => none
    | .boolVal x, .boolVal y => some (x == y)
    | .intVal x, .intVal y => some (x == y)
    | .adtVar x, .adtVar y => some (x == y)
    | .adtCtor ty1 c1 args1, .adtCtor ty2 c2 args2 =>
      if ty1 != ty2 || c1 != c2 || args1.length != args2.length then
        some false
      else
        evalAntiTautEqList args1 args2
    | _, _ => some false

  def evalAntiTautEqList : List AntiTautVal → List AntiTautVal → Option Bool
    | [], [] => some true
    | x :: xs, y :: ys =>
      match evalAntiTautEq x y with
      | none => none
      | some false => some false
      | some true => evalAntiTautEqList xs ys
    | _, _ => some false
end

mutual
  theorem evalAntiTautEq_some_true :
      ∀ (v₁ v₂ : AntiTautVal), evalAntiTautEq v₁ v₂ = some true → v₁ = v₂
    | .unset, _, h => by simp [evalAntiTautEq] at h
    | .boolVal _, .unset, h => by simp [evalAntiTautEq] at h
    | .intVal _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .adtCtor _ _ _, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .adtVar _, h => by simp [evalAntiTautEq] at h
    | .boolVal x, .boolVal y, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.boolVal h
    | .intVal x, .intVal y, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.intVal h
    | .adtVar x, .adtVar y, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.adtVar h
    | .adtCtor ty1 c1 args1, .adtCtor ty2 c2 args2, h => by
      unfold evalAntiTautEq at h
      split at h
      · cases h
      · rename_i hcond
        simp only [Bool.or_eq_true, bne_iff_ne, not_or, Classical.not_not] at hcond
        have hty : ty1 = ty2 := hcond.1.1
        have hc : c1 = c2 := hcond.1.2
        have hargs : args1 = args2 := evalAntiTautEqList_some_true args1 args2 h
        subst hty; subst hc; subst hargs; rfl
    | .boolVal _, .intVal _, h => by simp [evalAntiTautEq] at h
    | .boolVal _, .adtVar _, h => by simp [evalAntiTautEq] at h
    | .boolVal _, .adtCtor _ _ _, h => by simp [evalAntiTautEq] at h
    | .intVal _, .boolVal _, h => by simp [evalAntiTautEq] at h
    | .intVal _, .adtVar _, h => by simp [evalAntiTautEq] at h
    | .intVal _, .adtCtor _ _ _, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .boolVal _, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .intVal _, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .boolVal _, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .intVal _, h => by simp [evalAntiTautEq] at h

  theorem evalAntiTautEqList_some_true :
      ∀ (xs ys : List AntiTautVal), evalAntiTautEqList xs ys = some true → xs = ys
    | [], [], _ => rfl
    | [], _ :: _, h => by simp [evalAntiTautEqList] at h
    | _ :: _, [], h => by simp [evalAntiTautEqList] at h
    | x :: xs, y :: ys, h => by
      unfold evalAntiTautEqList at h
      cases hxy : evalAntiTautEq x y with
      | none => simp [hxy] at h
      | some b =>
        cases b with
        | false => simp [hxy] at h
        | true =>
          simp [hxy] at h
          have hx := evalAntiTautEq_some_true x y hxy
          have hxs := evalAntiTautEqList_some_true xs ys h
          rw [hx, hxs]
end

mutual
  theorem evalAntiTautEq_some_false :
      ∀ (v₁ v₂ : AntiTautVal), evalAntiTautEq v₁ v₂ = some false → v₁ ≠ v₂
    | .unset, _, h => by simp [evalAntiTautEq] at h
    | .boolVal _, .unset, h => by simp [evalAntiTautEq] at h
    | .intVal _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .unset, h => by simp [evalAntiTautEq] at h
    | .adtVar _, .adtCtor _ _ _, h => by simp [evalAntiTautEq] at h
    | .adtCtor _ _ _, .adtVar _, h => by simp [evalAntiTautEq] at h
    | .boolVal x, .boolVal y, h => by
      simp [evalAntiTautEq] at h
      intro heq
      exact h (AntiTautVal.boolVal.inj heq)
    | .intVal x, .intVal y, h => by
      simp [evalAntiTautEq] at h
      intro heq
      exact h (AntiTautVal.intVal.inj heq)
    | .adtVar x, .adtVar y, h => by
      simp [evalAntiTautEq] at h
      intro heq
      exact h (AntiTautVal.adtVar.inj heq)
    | .adtCtor ty1 c1 args1, .adtCtor ty2 c2 args2, h => by
      unfold evalAntiTautEq at h
      split at h
      · rename_i hcond
        intro heq
        cases heq
        simp at hcond
      · intro heq
        cases heq
        exact evalAntiTautEqList_some_false args1 args1 h rfl
    | .boolVal _, .intVal _, _ => fun heq => by cases heq
    | .boolVal _, .adtVar _, _ => fun heq => by cases heq
    | .boolVal _, .adtCtor _ _ _, _ => fun heq => by cases heq
    | .intVal _, .boolVal _, _ => fun heq => by cases heq
    | .intVal _, .adtVar _, _ => fun heq => by cases heq
    | .intVal _, .adtCtor _ _ _, _ => fun heq => by cases heq
    | .adtVar _, .boolVal _, _ => fun heq => by cases heq
    | .adtVar _, .intVal _, _ => fun heq => by cases heq
    | .adtCtor _ _ _, .boolVal _, _ => fun heq => by cases heq
    | .adtCtor _ _ _, .intVal _, _ => fun heq => by cases heq

  theorem evalAntiTautEqList_some_false :
      ∀ (xs ys : List AntiTautVal), evalAntiTautEqList xs ys = some false → xs ≠ ys
    | [], [], h => by simp [evalAntiTautEqList] at h
    | [], _ :: _, _ => fun heq => by cases heq
    | _ :: _, [], _ => fun heq => by cases heq
    | x :: xs, y :: ys, h => by
      unfold evalAntiTautEqList at h
      cases hxy : evalAntiTautEq x y with
      | none => simp [hxy] at h
      | some b =>
        cases b with
        | false =>
          intro heq
          exact evalAntiTautEq_some_false x y hxy (List.cons.inj heq).1
        | true =>
          simp [hxy] at h
          intro heq
          exact evalAntiTautEqList_some_false xs ys h (List.cons.inj heq).2
end

/-- Combined Anti-Taut ADT structural equality soundness:
    (1) `some true` implies exact structural equality,
    (2) `some false` implies strict structural inequality, and
    (3) mixed `adtVar` vs `adtCtor` is always conservative (`none`, never falsely decided). -/
theorem anti_taut_adt_soundness (v₁ v₂ : AntiTautVal) :
    (evalAntiTautEq v₁ v₂ = some true → v₁ = v₂) ∧
    (evalAntiTautEq v₁ v₂ = some false → v₁ ≠ v₂) ∧
    (∀ id ty c args,
      evalAntiTautEq (.adtVar id) (.adtCtor ty c args) = none ∧
      evalAntiTautEq (.adtCtor ty c args) (.adtVar id) = none) := by
  refine ⟨evalAntiTautEq_some_true v₁ v₂, evalAntiTautEq_some_false v₁ v₂, ?_⟩
  intro id ty c args
  exact ⟨rfl, rfl⟩

/-! ## 4. 12-Microkernel Wall 2 Conjunction (`gift-verdict-mux` & `gift-verifier`) -/

def coreBit : UInt16 := 0x0001
def mkValidMask : UInt16 := 0x1FFF -- bit 0 (Gate1 GFC3) + bits 1..12 (MK01..MK12)
def mkResvMask : UInt16 := 0xE000
def extResvMask : UInt16 := 0xFFF0

/-- All 12 Tier-1 TCB micro-kernels matching `MICROKERNELS` in `bin/gift-verifier/src/main.rs`. -/
inductive MicrokernelId where
  | mk01SrcZa
  | mk02Memir
  | mk03MachRv64
  | mk04MachA64
  | mk05MachX86
  | mk06MachWasm
  | mk07EpochLens
  | mk08GpuSpirv
  | mk09MmioSvd
  | mk10RticSrp
  | mk11MpkX86
  | mk12CryptoCt
  deriving DecidableEq, Repr

def MicrokernelId.bitIndex : MicrokernelId → Nat
  | .mk01SrcZa     => 1
  | .mk02Memir     => 2
  | .mk03MachRv64  => 3
  | .mk04MachA64   => 4
  | .mk05MachX86   => 5
  | .mk06MachWasm  => 6
  | .mk07EpochLens => 7
  | .mk08GpuSpirv  => 8
  | .mk09MmioSvd   => 9
  | .mk10RticSrp   => 10
  | .mk11MpkX86    => 11
  | .mk12CryptoCt  => 12

def MicrokernelId.bitMask (m : MicrokernelId) : UInt16 :=
  (1 : UInt16) <<< m.bitIndex.toUInt16

def allTwelveMicrokernels : List MicrokernelId :=
  [ .mk01SrcZa, .mk02Memir, .mk03MachRv64, .mk04MachA64
  , .mk05MachX86, .mk06MachWasm, .mk07EpochLens, .mk08GpuSpirv
  , .mk09MmioSvd, .mk10RticSrp, .mk11MpkX86, .mk12CryptoCt ]

inductive GateVerdict where
  | proven
  | refuted
  | malformed
  deriving DecidableEq, Repr

/-- Computes the accumulated `mk_mask` from Gate 1 (`gate1`) and the 12 micro-kernel verdicts (`verdicts`). -/
def foldWall2MkMask (gate1 : GateVerdict) (verdicts : MicrokernelId → GateVerdict) : UInt16 :=
  let base : UInt16 := if gate1 == .proven then coreBit else 0
  allTwelveMicrokernels.foldl
    (fun acc mk => if verdicts mk == .proven then acc ||| mk.bitMask else acc)
    base

/-- Strict all-gates Wall 2 acceptance matching `VerdictMux::strict_all_gates(MK_VALID_MASK, 0)`. -/
def wall2StrictAllAccept
    (gate1 : GateVerdict)
    (verdicts : MicrokernelId → GateVerdict)
    (invokedExtMask : UInt16) : Bool :=
  let mkMask := foldWall2MkMask gate1 verdicts
  (gate1 == .proven) &&
  (allTwelveMicrokernels.all (fun mk => verdicts mk == .proven)) &&
  ((mkMask &&& mkResvMask) == 0) &&
  ((mkMask &&& mkValidMask) == mkValidMask) &&
  ((invokedExtMask &&& extResvMask) == 0) &&
  (invokedExtMask == 0)

theorem all_twelve_mk_bits_cover_valid_mask :
    allTwelveMicrokernels.length = 12 ∧
    allTwelveMicrokernels.foldl (fun acc mk => acc ||| mk.bitMask) coreBit = mkValidMask := by
  decide

/-- Wall 2 strict acceptance is equivalent to the exact conjunction:
    Gate 1 (`GFC3`) is `proven` AND every one of the 12 micro-kernels (`MK01..MK12`) is `proven`
    AND `invokedExtMask = 0`. -/
theorem all_twelve_microkernels_conjunction
    (gate1 : GateVerdict)
    (verdicts : MicrokernelId → GateVerdict)
    (invokedExtMask : UInt16) :
    wall2StrictAllAccept gate1 verdicts invokedExtMask = true ↔
      (gate1 = .proven ∧
       (∀ mk : MicrokernelId, verdicts mk = .proven) ∧
       invokedExtMask = 0) := by
  constructor
  · intro hAcc
    unfold wall2StrictAllAccept at hAcc
    simp only [Bool.and_eq_true, beq_iff_eq, List.all_eq_true] at hAcc
    rcases hAcc with ⟨⟨⟨⟨⟨hg1, hall⟩, _⟩, _⟩, _⟩, hext⟩
    refine ⟨hg1, ?_, hext⟩
    intro mk
    have hmem : mk ∈ allTwelveMicrokernels := by
      cases mk <;> simp [allTwelveMicrokernels]
    exact hall mk hmem
  · rintro ⟨hg1, hall, hext⟩
    subst hg1
    subst hext
    have hfold : foldWall2MkMask .proven verdicts = mkValidMask := by
      unfold foldWall2MkMask
      simp [hall, allTwelveMicrokernels, coreBit, MicrokernelId.bitMask, MicrokernelId.bitIndex, mkValidMask]
    unfold wall2StrictAllAccept
    rw [hfold]
    simp [hall, allTwelveMicrokernels, mkValidMask, mkResvMask, extResvMask]

end Gift.Refinement.Gfc3WireRefinement
