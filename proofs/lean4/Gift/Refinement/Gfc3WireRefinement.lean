-- SPDX-License-Identifier: Apache-2.0
/-! Gift Core v1.0 L2 Wire Refinement — GFC3-CERT-v1, Anti-Taut ADT Soundness,
& 12-MK Wall 2 Conjunction. -/
set_option autoImplicit false

namespace Gift.Refinement.Gfc3WireRefinement

/-! ## 1. Little-Endian Byte Encoding & Injectivity Helpers -/

def u16ToLeBytes (x : UInt16) : List UInt8 :=
  [(x &&& 0x00FF).toUInt8, ((x >>> 8) &&& 0x00FF).toUInt8]

def u32ToLeBytes (x : UInt32) : List UInt8 :=
  [(x &&& 0xFF).toUInt8, ((x >>> 8) &&& 0xFF).toUInt8,
   ((x >>> 16) &&& 0xFF).toUInt8, ((x >>> 24) &&& 0xFF).toUInt8]

def u64ToLeBytes (x : UInt64) : List UInt8 :=
  [(x &&& 0xFF).toUInt8, ((x >>> 8) &&& 0xFF).toUInt8,
   ((x >>> 16) &&& 0xFF).toUInt8, ((x >>> 24) &&& 0xFF).toUInt8,
   ((x >>> 32) &&& 0xFF).toUInt8, ((x >>> 40) &&& 0xFF).toUInt8,
   ((x >>> 48) &&& 0xFF).toUInt8, ((x >>> 56) &&& 0xFF).toUInt8]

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

theorem u16ToLeBytes_length (x : UInt16) : (u16ToLeBytes x).length = 2 := rfl
theorem u32ToLeBytes_length (x : UInt32) : (u32ToLeBytes x).length = 4 := rfl
theorem u64ToLeBytes_length (x : UInt64) : (u64ToLeBytes x).length = 8 := rfl

private theorem u16_lo_byte_toNat (a : UInt16) :
    (a &&& 0x00FF).toUInt8.toNat = a.toNat % 256 := by
  have h1 : (a &&& 0x00FF).toNat = a.toNat &&& (2 ^ 8 - 1) := by
    simp only [UInt16.toNat_and]
    rfl
  rw [UInt16.toNat_toUInt8, h1, Nat.and_two_pow_sub_one_eq_mod]
  exact Nat.mod_mod a.toNat 256

private theorem u16_hi_byte_toNat (a : UInt16) :
    ((a >>> 8) &&& 0x00FF).toUInt8.toNat = a.toNat / 256 := by
  have ha := a.toNat_lt
  have hsh : (a >>> 8).toNat = a.toNat / 256 := by
    have hshift : (a >>> 8).toNat = a.toNat >>> 8 := by
      simp only [UInt16.toNat_shiftRight]
      rfl
    rw [hshift, Nat.shiftRight_eq_div_pow]
  rw [u16_lo_byte_toNat, hsh]
  exact Nat.mod_eq_of_lt (by omega)

theorem u16ToLeBytes_injective (a b : UInt16)
    (h : u16ToLeBytes a = u16ToLeBytes b) : a = b := by
  unfold u16ToLeBytes at h
  have hmod : a.toNat % 256 = b.toNat % 256 := by
    rw [← u16_lo_byte_toNat a, ← u16_lo_byte_toNat b, (List.cons.inj h).1]
  have hdiv : a.toNat / 256 = b.toNat / 256 := by
    rw [← u16_hi_byte_toNat a, ← u16_hi_byte_toNat b, (List.cons.inj (List.cons.inj h).2).1]
  have hnat : a.toNat = b.toNat := by omega
  exact UInt16.eq_of_toBitVec_eq (BitVec.eq_of_toNat_eq hnat)

/-! ## 2. Exact `GFC3-CERT-v1` 48-Byte Header, Flags & SHA-256 Binding -/

def gfc3HeaderLen : Nat := 48
def gfc3Version : UInt16 := 1
def gfc3FlagReqAntiTaut : UInt16 := 0x0001
def gfc3AllowedFlagsMask : UInt16 := gfc3FlagReqAntiTaut
def gfc3MaxPayloadLen : UInt32 := 67108864
def gfc3Magic : List UInt8 := [0x47, 0x46, 0x43, 0x33, 0x52, 0x41, 0x57, 0x00]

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

def gfc3CertPreimage
    (artifactSha : List UInt8)
    (hdr : Gfc3Header)
    (vcSha : List UInt8)
    (sec3 : List UInt8) : List UInt8 :=
  gfc3CertDomainTag ++ artifactSha ++ hdr.prefixBytes ++ vcSha ++
    u64ToLeBytes sec3.length.toUInt64 ++ sec3

def CollisionResistant {Digest : Type} (H : List UInt8 → Digest) : Prop :=
  ∀ x y : List UInt8, H x = H y → x = y

theorem header_flags_tamper_changes_binding
    {Digest : Type} (H : List UInt8 → Digest) (hCR : CollisionResistant H)
    (artifactSha vcSha sec3 : List UInt8)
    (hdr₁ hdr₂ : Gfc3Header)
    (hFlagsDiff : hdr₁.flags ≠ hdr₂.flags) :
    H (gfc3CertPreimage artifactSha hdr₁ vcSha sec3) ≠
      H (gfc3CertPreimage artifactSha hdr₂ vcSha sec3) := by
  intro hEq
  have hPre := hCR _ _ hEq
  simp only [gfc3CertPreimage, Gfc3Header.prefixBytes, List.append_assoc] at hPre
  have h3 := list_append_cancel_left_eq gfc3Magic _ _
    (list_append_cancel_left_eq artifactSha _ _
      (list_append_cancel_left_eq gfc3CertDomainTag _ _ hPre))
  have hVerLen : (u16ToLeBytes hdr₁.version).length = (u16ToLeBytes hdr₂.version).length := rfl
  have h4 := (list_append_eq_of_length_eq hVerLen h3).2
  have hFlagLen : (u16ToLeBytes hdr₁.flags).length = (u16ToLeBytes hdr₂.flags).length := rfl
  exact hFlagsDiff (u16ToLeBytes_injective _ _ (list_append_eq_of_length_eq hFlagLen h4).1)

theorem proof_bytes_tamper_changes_binding
    {Digest : Type} (H : List UInt8 → Digest) (hCR : CollisionResistant H)
    (artifactSha vcSha sec3₁ sec3₂ : List UInt8)
    (hdr : Gfc3Header)
    (hSec3Diff : sec3₁ ≠ sec3₂) :
    H (gfc3CertPreimage artifactSha hdr vcSha sec3₁) ≠
      H (gfc3CertPreimage artifactSha hdr vcSha sec3₂) := by
  intro hEq
  have hPre := hCR _ _ hEq
  simp only [gfc3CertPreimage, List.append_assoc] at hPre
  have h4 := list_append_cancel_left_eq vcSha _ _
    (list_append_cancel_left_eq hdr.prefixBytes _ _
      (list_append_cancel_left_eq artifactSha _ _
        (list_append_cancel_left_eq gfc3CertDomainTag _ _ hPre)))
  have hLenEq : (u64ToLeBytes sec3₁.length.toUInt64).length =
      (u64ToLeBytes sec3₂.length.toUInt64).length := rfl
  exact hSec3Diff (list_append_eq_of_length_eq hLenEq h4).2

/-! ## 3. Anti-Taut ADT Structural Equality Soundness (`exec_anti_taut`) -/

inductive AntiTautVal where
  | unset
  | boolVal (b : Bool)
  | intVal (n : Int)
  | adtVar (id : Nat)
  | adtCtor (typeId : Nat) (ctorTag : Nat) (args : List AntiTautVal)
  deriving Repr

mutual
  def evalAntiTautEq : AntiTautVal → AntiTautVal → Option Bool
    | .unset, _ | _, .unset | .adtVar _, .adtCtor _ _ _ | .adtCtor _ _ _, .adtVar _ => none
    | .boolVal x, .boolVal y => some (x == y)
    | .intVal x, .intVal y => some (x == y)
    | .adtVar x, .adtVar y => some (x == y)
    | .adtCtor ty1 c1 args1, .adtCtor ty2 c2 args2 =>
      if ty1 != ty2 || c1 != c2 || args1.length != args2.length then some false
      else evalAntiTautEqList args1 args2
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
    | .boolVal _, .boolVal _, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.boolVal h
    | .intVal _, .intVal _, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.intVal h
    | .adtVar _, .adtVar _, h => by
      simp [evalAntiTautEq] at h
      exact congrArg AntiTautVal.adtVar h
    | .adtCtor _ _ args1, .adtCtor _ _ args2, h => by
      unfold evalAntiTautEq at h
      split at h
      · cases h
      · rename_i hcond
        simp only [Bool.or_eq_true, bne_iff_ne, not_or, Classical.not_not] at hcond
        rw [hcond.1.1, hcond.1.2, evalAntiTautEqList_some_true args1 args2 h]
    | .unset, _, h
    | .boolVal _, .unset, h | .intVal _, .unset, h | .adtVar _, .unset, h
    | .adtCtor _ _ _, .unset, h
    | .adtVar _, .adtCtor _ _ _, h | .adtCtor _ _ _, .adtVar _, h
    | .boolVal _, .intVal _, h | .boolVal _, .adtVar _, h | .boolVal _, .adtCtor _ _ _, h
    | .intVal _, .boolVal _, h | .intVal _, .adtVar _, h | .intVal _, .adtCtor _ _ _, h
    | .adtVar _, .boolVal _, h | .adtVar _, .intVal _, h
    | .adtCtor _ _ _, .boolVal _, h | .adtCtor _ _ _, .intVal _, h => by
      simp [evalAntiTautEq] at h

  theorem evalAntiTautEqList_some_true :
      ∀ (xs ys : List AntiTautVal), evalAntiTautEqList xs ys = some true → xs = ys
    | [], [], _ => rfl
    | [], _ :: _, h | _ :: _, [], h => by simp [evalAntiTautEqList] at h
    | x :: xs, y :: ys, h => by
      unfold evalAntiTautEqList at h
      cases hxy : evalAntiTautEq x y with
      | none => simp [hxy] at h
      | some b =>
        cases b with
        | false => simp [hxy] at h
        | true =>
          simp [hxy] at h
          rw [evalAntiTautEq_some_true x y hxy, evalAntiTautEqList_some_true xs ys h]
end

mutual
  theorem evalAntiTautEq_some_false :
      ∀ (v₁ v₂ : AntiTautVal), evalAntiTautEq v₁ v₂ = some false → v₁ ≠ v₂
    | .boolVal _, .boolVal _, h => by
      simp [evalAntiTautEq] at h
      exact fun heq => h (AntiTautVal.boolVal.inj heq)
    | .intVal _, .intVal _, h => by
      simp [evalAntiTautEq] at h
      exact fun heq => h (AntiTautVal.intVal.inj heq)
    | .adtVar _, .adtVar _, h => by
      simp [evalAntiTautEq] at h
      exact fun heq => h (AntiTautVal.adtVar.inj heq)
    | .adtCtor _ _ args1, .adtCtor _ _ _, h => by
      unfold evalAntiTautEq at h
      split at h
      · rename_i hcond
        intro heq
        cases heq
        simp at hcond
      · intro heq
        cases heq
        exact evalAntiTautEqList_some_false args1 args1 h rfl
    | .unset, _, h
    | .boolVal _, .unset, h | .intVal _, .unset, h | .adtVar _, .unset, h
    | .adtCtor _ _ _, .unset, h
    | .adtVar _, .adtCtor _ _ _, h | .adtCtor _ _ _, .adtVar _, h => by
      simp [evalAntiTautEq] at h
    | .boolVal _, .intVal _, _ | .boolVal _, .adtVar _, _ | .boolVal _, .adtCtor _ _ _, _
    | .intVal _, .boolVal _, _ | .intVal _, .adtVar _, _ | .intVal _, .adtCtor _ _ _, _
    | .adtVar _, .boolVal _, _ | .adtVar _, .intVal _, _
    | .adtCtor _ _ _, .boolVal _, _ | .adtCtor _ _ _, .intVal _, _ => fun heq => by cases heq

  theorem evalAntiTautEqList_some_false :
      ∀ (xs ys : List AntiTautVal), evalAntiTautEqList xs ys = some false → xs ≠ ys
    | [], [], h => by simp [evalAntiTautEqList] at h
    | [], _ :: _, _ | _ :: _, [], _ => fun heq => by cases heq
    | x :: xs, y :: ys, h => by
      unfold evalAntiTautEqList at h
      cases hxy : evalAntiTautEq x y with
      | none => simp [hxy] at h
      | some b =>
        cases b with
        | false => exact fun heq => evalAntiTautEq_some_false x y hxy (List.cons.inj heq).1
        | true =>
          simp [hxy] at h
          exact fun heq => evalAntiTautEqList_some_false xs ys h (List.cons.inj heq).2
end

theorem anti_taut_adt_soundness (v₁ v₂ : AntiTautVal) :
    (evalAntiTautEq v₁ v₂ = some true → v₁ = v₂) ∧
    (evalAntiTautEq v₁ v₂ = some false → v₁ ≠ v₂) ∧
    (∀ id ty c args,
      evalAntiTautEq (.adtVar id) (.adtCtor ty c args) = none ∧
      evalAntiTautEq (.adtCtor ty c args) (.adtVar id) = none) :=
  ⟨evalAntiTautEq_some_true v₁ v₂, evalAntiTautEq_some_false v₁ v₂, fun _ _ _ _ => ⟨rfl, rfl⟩⟩

/-! ## 4. 12-Microkernel Wall 2 Conjunction (`gift-verdict-mux` & `gift-verifier`) -/

def coreBit : UInt16 := 0x0001
def mkValidMask : UInt16 := 0x1FFF
def mkResvMask : UInt16 := 0xE000
def extResvMask : UInt16 := 0xFFF0

inductive MicrokernelId where
  | mk01SrcZa | mk02Memir | mk03MachRv64 | mk04MachA64
  | mk05MachX86 | mk06MachWasm | mk07EpochLens | mk08GpuSpirv
  | mk09MmioSvd | mk10RticSrp | mk11MpkX86 | mk12CryptoCt
  deriving DecidableEq, Repr

def MicrokernelId.bitIndex : MicrokernelId → Nat
  | .mk01SrcZa => 1
  | .mk02Memir => 2
  | .mk03MachRv64 => 3
  | .mk04MachA64 => 4
  | .mk05MachX86 => 5
  | .mk06MachWasm => 6
  | .mk07EpochLens => 7
  | .mk08GpuSpirv => 8
  | .mk09MmioSvd => 9
  | .mk10RticSrp => 10
  | .mk11MpkX86 => 11
  | .mk12CryptoCt => 12

def MicrokernelId.bitMask (m : MicrokernelId) : UInt16 := (1 : UInt16) <<< m.bitIndex.toUInt16

def allTwelveMicrokernels : List MicrokernelId :=
  [.mk01SrcZa, .mk02Memir, .mk03MachRv64, .mk04MachA64,
   .mk05MachX86, .mk06MachWasm, .mk07EpochLens, .mk08GpuSpirv,
   .mk09MmioSvd, .mk10RticSrp, .mk11MpkX86, .mk12CryptoCt]

inductive GateVerdict where
  | proven | refuted | malformed
  deriving DecidableEq, Repr

def foldWall2MkMask (gate1 : GateVerdict) (verdicts : MicrokernelId → GateVerdict) : UInt16 :=
  allTwelveMicrokernels.foldl
    (fun acc mk => if verdicts mk == .proven then acc ||| mk.bitMask else acc)
    (if gate1 == .proven then coreBit else 0)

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
    exact ⟨hg1, fun mk => hall mk (by cases mk <;> simp [allTwelveMicrokernels]), hext⟩
  · rintro ⟨rfl, hall, rfl⟩
    have hfold : foldWall2MkMask .proven verdicts = mkValidMask := by
      unfold foldWall2MkMask
      simp [hall, allTwelveMicrokernels, coreBit,
        MicrokernelId.bitMask, MicrokernelId.bitIndex, mkValidMask]
    unfold wall2StrictAllAccept
    rw [hfold]
    simp [hall, allTwelveMicrokernels, mkValidMask, mkResvMask, extResvMask]

end Gift.Refinement.Gfc3WireRefinement
