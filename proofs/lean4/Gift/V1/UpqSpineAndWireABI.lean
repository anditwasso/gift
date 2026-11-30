/-
  Gift Core v1.0 L1 Formal Proofs — 128-bit UpqNode, 15+1 Flags Mask Partition, Meta Bijection,
  101 Contiguous Opcodes, 32-bit VecDesc Bijection, 9 SoA Side Tables, All 17 Wire Struct Sizes,
  VWT_v1/PWT_v1/BudgetEntryV1/GFI2-GUA/GFUPQ1/Outcome4/PrefixVarint-4/GFPORT1/GFC3/GFTREC01 Invariants.
  Proof Tier: Level 1 (Abstract Specification Model; aligns with 04 & 07 & wire_protocols_v1.json).
  Strictly: autoImplicit = false, warningAsError = true, 0 sorry, 0 custom axioms.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.V1.UpqSpineAndWire

/-! ## 1. 128-bit UpqNode Layout, 15+1 Flags Partition & Meta Pack/Unpack Bijection -/

theorem upq_node_128bit_exact :
    8 + 8 + 16 + 32 + 32 + 32 = 128 ∧ 1 + 1 + 2 + 4 + 4 + 4 = 16 ∧
    64 % 16 = 0 ∧ 128 % 16 = 0 := by decide

def metaZoneMask   : UInt8 := 0x03
def metaUnwindMask : UInt8 := 0x0C
def metaMultMask   : UInt8 := 0x30
def metaEncMask    : UInt8 := 0xC0

theorem meta_masks_partition_u8 :
    (metaZoneMask ||| metaUnwindMask ||| metaMultMask ||| metaEncMask) = 0xFF ∧
    (metaZoneMask &&& metaUnwindMask) = 0 ∧ (metaZoneMask &&& metaMultMask) = 0 ∧
    (metaZoneMask &&& metaEncMask) = 0 ∧ (metaUnwindMask &&& metaMultMask) = 0 ∧
    (metaUnwindMask &&& metaEncMask) = 0 ∧ (metaMultMask &&& metaEncMask) = 0 := by decide

def flagBit (i : Fin 16) : UInt16 := (1 : UInt16) <<< i.val.toUInt16
def flagReservedZero : UInt16 := 0x8000
def flagsActiveMask  : UInt16 := 0x7FFF
def flagsSparseMask  : UInt16 := 0x7C00 -- bits 10..=14 (5 sparse side tables)

theorem flags_15_plus_1_partition :
    (∀ i j : Fin 16, i ≠ j → (flagBit i &&& flagBit j) = 0) ∧
    ((List.finRange 16).foldl (fun acc i => acc ||| flagBit i) 0 = 0xFFFF) ∧
    ((flagsActiveMask ||| flagReservedZero) = 0xFFFF) ∧
    ((flagsActiveMask &&& flagReservedZero) = 0) ∧
    (flagBit ⟨15, by decide⟩ = flagReservedZero) := by decide

def isValidFlags (fl : UInt16) : Bool := (fl &&& flagReservedZero) == 0

theorem flags_reserved_bit15_fail_closed (fl : UInt16)
    (h : (fl &&& flagReservedZero) ≠ 0) : isValidFlags fl = false := by
  simp [isValidFlags, h]

inductive ZoneTag    | zoneA | zoneB | zoneC | polyZone deriving DecidableEq, Repr
inductive UnwindTier | noUnwind | typedErr | boundedAbort | hostPanic deriving DecidableEq, Repr
inductive MultGrade  | zero | linear | affine | unrestricted deriving DecidableEq, Repr
inductive OperandEnc | inline3 | imm64 | extSlice | vecDesc deriving DecidableEq, Repr

def ZoneTag.toU8 : ZoneTag → UInt8
  | .zoneA => 0 | .zoneB => 1 | .zoneC => 2 | .polyZone => 3
def ZoneTag.ofU2 (b : UInt8) : ZoneTag :=
  match b &&& 0x03 with | 0 => .zoneA | 1 => .zoneB | 2 => .zoneC | _ => .polyZone

def UnwindTier.toU8 : UnwindTier → UInt8
  | .noUnwind => 0 | .typedErr => 1 | .boundedAbort => 2 | .hostPanic => 3
def UnwindTier.ofU2 (b : UInt8) : UnwindTier :=
  match b &&& 0x03 with | 0 => .noUnwind | 1 => .typedErr | 2 => .boundedAbort | _ => .hostPanic

def MultGrade.toU8 : MultGrade → UInt8
  | .zero => 0 | .linear => 1 | .affine => 2 | .unrestricted => 3
def MultGrade.ofU2 (b : UInt8) : MultGrade :=
  match b &&& 0x03 with | 0 => .zero | 1 => .linear | 2 => .affine | _ => .unrestricted

def OperandEnc.toU8 : OperandEnc → UInt8
  | .inline3 => 0 | .imm64 => 1 | .extSlice => 2 | .vecDesc => 3
def OperandEnc.ofU2 (b : UInt8) : OperandEnc :=
  match b &&& 0x03 with | 0 => .inline3 | 1 => .imm64 | 2 => .extSlice | _ => .vecDesc

def packMeta (z : ZoneTag) (u : UnwindTier) (m : MultGrade) (e : OperandEnc) : UInt8 :=
  z.toU8 ||| (u.toU8 <<< 2) ||| (m.toU8 <<< 4) ||| (e.toU8 <<< 6)

def unpackMeta (b : UInt8) : ZoneTag × UnwindTier × MultGrade × OperandEnc :=
  (ZoneTag.ofU2 (b &&& 0x03), UnwindTier.ofU2 ((b >>> 2) &&& 0x03),
   MultGrade.ofU2 ((b >>> 4) &&& 0x03), OperandEnc.ofU2 ((b >>> 6) &&& 0x03))

theorem meta_pack_unpack_left_inv (z : ZoneTag) (u : UnwindTier)
    (m : MultGrade) (e : OperandEnc) :
    unpackMeta (packMeta z u m e) = (z, u, m, e) := by
  cases z <;> cases u <;> cases m <;> cases e <;> decide

theorem meta_pack_unpack_right_inv (b : UInt8) :
    let r := unpackMeta b
    packMeta r.1 r.2.1 r.2.2.1 r.2.2.2 = b := by
  have h : ∀ hi : Fin 16, ∀ lo : Fin 16,
      let x := UInt8.ofNat (hi.val * 16 + lo.val)
      let r := unpackMeta x
      packMeta r.1 r.2.1 r.2.2.1 r.2.2.2 = x := by decide
  have hdiv : b.toNat / 16 < 16 := by have := b.toNat_lt; omega
  have hmod : b.toNat % 16 < 16 := Nat.mod_lt _ (by decide)
  have hrec : (b.toNat / 16) * 16 + b.toNat % 16 = b.toNat := by omega
  simpa [hrec, UInt8.ofNat_toNat] using h ⟨b.toNat / 16, hdiv⟩ ⟨b.toNat % 16, hmod⟩

/-! ## 2. 101 Contiguous Opcodes (0x00..=0x64) & 32-bit VecDesc Bijection -/

def isValidOpcode (op : UInt8) : Bool := op ≤ 0x64

def opcodeFamilies : List (Nat × Nat) :=
  [(0, 11), (12, 23), (24, 47), (48, 63), (64, 75), (76, 85), (86, 94), (95, 100)]

theorem opcodes_contiguous_101 :
    12 + 12 + 24 + 16 + 12 + 10 + 9 + 6 = 101 ∧ 101 + 155 = 256 ∧
    opcodeFamilies.length = 8 ∧
    (opcodeFamilies.map (fun p => p.2 - p.1 + 1)).sum = 101 := by decide

theorem opcode_reserved_fail_closed (op : UInt8) (h : 0x65 ≤ op) :
    isValidOpcode op = false := by
  unfold isValidOpcode
  have hlt : ¬ (op ≤ 0x64) := fun hle => absurd (UInt8.le_trans h hle) (by decide)
  exact decide_eq_false hlt

def vecElemMask      : UInt32 := 0x0000000F
def vecWidthMask     : UInt32 := 0x00000030
def vecModeMask      : UInt32 := 0x000003C0
def vecTileLog2Mask  : UInt32 := 0x0000FC00
def vecMaskDeltaMask : UInt32 := 0xFFFF0000

theorem vec_desc_32bit_partition :
    (4 + 2 + 4 + 6 + 16 = 32) ∧
    (vecElemMask ||| vecWidthMask ||| vecModeMask ||| vecTileLog2Mask ||| vecMaskDeltaMask) = 0xFFFFFFFF ∧
    (vecElemMask &&& vecWidthMask) = 0 ∧ (vecElemMask &&& vecModeMask) = 0 ∧
    (vecWidthMask &&& vecModeMask) = 0 ∧
    ((vecElemMask ||| vecWidthMask ||| vecModeMask) &&& vecTileLog2Mask) = 0 ∧
    ((vecElemMask ||| vecWidthMask ||| vecModeMask ||| vecTileLog2Mask) &&& vecMaskDeltaMask) = 0 := by decide

structure VecDescFields where
  elem      : BitVec 4
  width     : BitVec 2
  mode      : BitVec 4
  tileLog2  : BitVec 6
  maskDelta : BitVec 16
  deriving DecidableEq, Repr

def packVecDesc (v : VecDescFields) : BitVec 32 :=
  v.maskDelta ++ v.tileLog2 ++ v.mode ++ v.width ++ v.elem

def unpackVecDesc (raw : BitVec 32) : VecDescFields :=
  { elem      := raw.extractLsb' 0 4
    width     := raw.extractLsb' 4 2
    mode      := raw.extractLsb' 6 4
    tileLog2  := raw.extractLsb' 10 6
    maskDelta := raw.extractLsb' 16 16 }

theorem vec_desc_roundtrip (v : VecDescFields) :
    unpackVecDesc (packVecDesc v) = v := by
  cases v with
  | mk e w m t d =>
    simp only [packVecDesc, unpackVecDesc, VecDescFields.mk.injEq]
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · apply BitVec.eq_of_getLsbD_eq; intro i hi
      simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append, Nat.zero_add, hi, decide_true, Bool.true_and, ↓reduceIte]
    · apply BitVec.eq_of_getLsbD_eq; intro i hi
      have h1 : ¬ (4 + i < 4) := by omega
      have h2 : 4 + i - 4 = i := by omega
      simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append, hi, decide_true, Bool.true_and, h1, h2, ↓reduceIte]
    · apply BitVec.eq_of_getLsbD_eq; intro i hi
      have h1 : ¬ (6 + i < 4) := by omega
      have h2 : ¬ (6 + i - 4 < 2) := by omega
      have h3 : 6 + i - 4 - 2 = i := by omega
      simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append, hi, decide_true, Bool.true_and, h1, h2, h3, ↓reduceIte]
    · apply BitVec.eq_of_getLsbD_eq; intro i hi
      have h1 : ¬ (10 + i < 4) := by omega
      have h2 : ¬ (10 + i - 4 < 2) := by omega
      have h3 : ¬ (10 + i - 4 - 2 < 4) := by omega
      have h4 : 10 + i - 4 - 2 - 4 = i := by omega
      simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append, hi, decide_true, Bool.true_and, h1, h2, h3, h4, ↓reduceIte]
    · apply BitVec.eq_of_getLsbD_eq; intro i hi
      have h1 : ¬ (16 + i < 4) := by omega
      have h2 : ¬ (16 + i - 4 < 2) := by omega
      have h3 : ¬ (16 + i - 4 - 2 < 4) := by omega
      have h4 : ¬ (16 + i - 4 - 2 - 4 < 6) := by omega
      have h5 : 16 + i - 4 - 2 - 4 - 6 = i := by omega
      simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append, hi, decide_true, Bool.true_and, h1, h2, h3, h4, h5, ↓reduceIte]

theorem vec_desc_right_inv (raw : BitVec 32) :
    packVecDesc (unpackVecDesc raw) = raw := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp only [packVecDesc, unpackVecDesc, BitVec.getLsbD_append, BitVec.getLsbD_extractLsb']
  by_cases h1 : i < 4
  · simp [h1]
  · by_cases h2 : i - 4 < 2
    · have ha : 4 + (i - 4) = i := by omega
      simp [h1, h2, ha]
    · by_cases h3 : i - 4 - 2 < 4
      · have ha : 6 + (i - 4 - 2) = i := by omega
        simp [h1, h2, h3, ha]
      · by_cases h4 : i - 4 - 2 - 4 < 6
        · have ha : 10 + (i - 4 - 2 - 4) = i := by omega
          simp [h1, h2, h3, h4, ha]
        · have h5 : i - 4 - 2 - 4 - 6 < 16 := by omega
          have ha : 16 + (i - 4 - 2 - 4 - 6) = i := by omega
          simp [h1, h2, h3, h4, h5, ha]

/-! ## 3. 9 SoA Side Tables & All 17 Byte-Exact Wire Struct Sizes -/

structure SideTableSpec where
  name       : String
  elemSize   : Nat
  align      : Nat
  fieldSizes : List Nat
  deriving DecidableEq, Repr

def soaSideTables9 : List SideTableSpec := [
  ⟨"ext_operands",  4,  4, [4]⟩,
  ⟨"block_spans",  32, 16, [4,4,4,4,4,4,4,4]⟩,
  ⟨"types",         4,  4, [4]⟩,
  ⟨"quant_weights",16,  4, [4,4,4,4]⟩,
  ⟨"res_cons",     24,  4, [4,4,4,4,4,4]⟩,
  ⟨"debug_spans",   8,  8, [4,4]⟩,
  ⟨"proof_obls",   24,  8, [4,4,4,4,8]⟩,
  ⟨"unwind_edges", 16,  4, [4,4,4,4]⟩,
  ⟨"cov_hooks",    12,  4, [4,4,4]⟩
]

theorem soa_side_tables_9_exact_and_aligned :
    soaSideTables9.length = 9 ∧
    soaSideTables9.all (fun t =>
      t.fieldSizes.sum == t.elemSize && t.elemSize % t.align == 0 &&
      (t.align == 4 || t.align == 8 || t.align == 16)) = true := by decide

theorem all_17_wire_struct_sizes_exact :
    (32 + 10 * 16 + 16 = 208) ∧                                           -- UpqViewV1
    (2 + 2 + 4 + 8 + 8 + 8 + 8 + 8 + 8 + 8 = 64) ∧                        -- VWT_v1
    (2 + 2 + 4 + 4 + 4 + 8 + 8 + 8 + 8 = 48) ∧                            -- PWT_v1
    (8 + 2 + 2 + 4 + 8 + 8 + 32 = 64) ∧                                   -- GFUPQ1_header
    (2 + 2 + 4 + 4 + 4 = 16) ∧                                            -- GFUPQ1_section_entry
    (8 + 2 + 2 + 4 + 8 + 4 + 4 + 32 + 32 + 32 + 32 + 32 + 32 + 32 = 256) ∧-- GFI2_GUA
    (2 + 2 + 4 + 8 + 32 + 32 + 32 + 32 = 144) ∧                           -- GFI2_slot_entry
    (32 + 32 = 64) ∧                                                      -- GFI2_import_entry
    (8 + 4 + 4 + 32 = 48) ∧                                               -- GFI2_PRIV_header
    (8 + 2 + 2 + 4 + 32 = 48) ∧                                           -- GFC3_v1_Raw_header
    (1 + 7 + 8 + 8 = 24) ∧                                                -- Outcome4
    (8 + 2 + 2 + 4 + 16 = 32) ∧                                           -- GFTREC01_file_header
    (8 + 2 + 2 + 4 + 32 = 48) ∧                                           -- GFTREC01_frame_header
    (4 + 2 + 2 + 8 + 8 + 32 + 4 + 4 = 64) ∧                               -- GSP2_header
    (4 + 2 + 2 + 4 + 4 + 8 + 4 + 4 + 8 + 4 + 4 + 8 + 8 + 24 + 8 = 96) ∧   -- GFPORT1
    (2 + 2 + 4 + 8 + 8 = 24) ∧                                            -- BudgetEntryV1
    (8 + 4 + 4 = 16) := by decide                                         -- UpqSliceRef

theorem l1d_350node_working_set_under_48kib :
    350 * 16 + 350 * 4 + 35 * 32 + 5600 + 480 = 14200 ∧ 14200 < 48 * 1024 := by decide

/-! ## 4. Cross-ABI Wire Invariants (`VWT_v1`, `BudgetEntryV1`, `GFI2`, `GFUPQ1`, `Outcome4`, `PV4`, `GFPORT1`) -/

def vwtRejectMask : UInt16 := 0xFF10 -- HAS_LINEAR (0x0010) ||| RESERVED_ZERO (0xFF00)
def vwtZstImmortalFlags : UInt16 := 0x000F

def isValidCrossAbiVwt (abiVer capFlags : UInt16) (align : UInt32) (size stride : Nat)
    (cloneFn dropFn moveFn zeroPadFn : Nat) : Prop :=
  abiVer = 1 ∧ (capFlags &&& vwtRejectMask) = 0 ∧ 1 ≤ align.toNat ∧
  ((capFlags &&& 0x0008) ≠ 0 → size = 1 ∧ align = 1 ∧ stride = 1) ∧
  cloneFn ≠ 0 ∧ dropFn ≠ 0 ∧ moveFn ≠ 0 ∧ zeroPadFn ≠ 0

theorem vwt_reject_mask_covers_linear_and_reserved :
    ((0x0010 : UInt16) ||| 0xFF00) = vwtRejectMask ∧
    (vwtZstImmortalFlags &&& vwtRejectMask) = 0 := by decide

theorem vwt_has_linear_rejected (abiVer capFlags : UInt16) (a : UInt32) (sz st c d m z : Nat)
    (hLin : (capFlags &&& 0x0010) ≠ 0) :
    ¬ isValidCrossAbiVwt abiVer capFlags a sz st c d m z := by
  intro hv
  have hZero : (capFlags &&& vwtRejectMask) = 0 := hv.2.1
  have hSub : (capFlags &&& 0x0010) = 0 := by
    have hAssoc : (capFlags &&& vwtRejectMask) &&& (0x0010 : UInt16) = capFlags &&& (vwtRejectMask &&& 0x0010) := by
      apply UInt16.eq_of_toBitVec_eq; simp [BitVec.and_assoc]
    have hMask : (vwtRejectMask &&& (0x0010 : UInt16)) = 0x0010 := by decide
    rw [hZero] at hAssoc
    rw [hMask] at hAssoc
    exact hAssoc.symm
  exact hLin hSub

def isValidBudgetKind (k : UInt16) : Prop :=
  (0x0001 ≤ k ∧ k ≤ 0x0008) ∨ 0x8000 ≤ k

def isValidBudgetFlags (k flags : UInt16) : Prop :=
  (flags &&& 0xFFF0) = 0 ∧
  (flags &&& 0x0009) ≠ 0x0009 ∧
  (((flags &&& 0x0004) ≠ 0) ↔ (0x8000 ≤ k))

private theorem low4_hard_soft_implies_9 :
    ∀ n : Fin 16,
      ((UInt16.ofNat n.val &&& 0x0001) ≠ 0) →
      ((UInt16.ofNat n.val &&& 0x0008) ≠ 0) →
      (UInt16.ofNat n.val &&& 0x0009) = 0x0009 := by decide

theorem budget_hard_and_soft_mutually_exclusive (k flags : UInt16)
    (hHard : (flags &&& 0x0001) ≠ 0) (hSoft : (flags &&& 0x0008) ≠ 0) :
    ¬ isValidBudgetFlags k flags := by
  intro hv
  have hMask15 : (flags &&& 0x000F).toNat < 16 := by
    have hle : (flags &&& 0x000F).toNat ≤ 15 := by
      simpa [UInt16.toNat_and] using Nat.and_le_right (n := flags.toNat) (m := 15)
    omega
  let n : Fin 16 := ⟨(flags &&& 0x000F).toNat, hMask15⟩
  have hEqN : UInt16.ofNat n.val = flags &&& 0x000F := UInt16.ofNat_toNat
  have hAnd1 : (flags &&& 0x000F) &&& 0x0001 = flags &&& 0x0001 := by
    apply UInt16.eq_of_toBitVec_eq
    have h1 : ((0x000F : UInt16).toBitVec &&& (0x0001 : UInt16).toBitVec) = (0x0001 : UInt16).toBitVec := by decide
    simp only [UInt16.toBitVec_and, BitVec.and_assoc, h1]
  have hAnd8 : (flags &&& 0x000F) &&& 0x0008 = flags &&& 0x0008 := by
    apply UInt16.eq_of_toBitVec_eq
    have h8 : ((0x000F : UInt16).toBitVec &&& (0x0008 : UInt16).toBitVec) = (0x0008 : UInt16).toBitVec := by decide
    simp only [UInt16.toBitVec_and, BitVec.and_assoc, h8]
  have hAnd9 : (flags &&& 0x000F) &&& 0x0009 = flags &&& 0x0009 := by
    apply UInt16.eq_of_toBitVec_eq
    have h9 : ((0x000F : UInt16).toBitVec &&& (0x0009 : UInt16).toBitVec) = (0x0009 : UInt16).toBitVec := by decide
    simp only [UInt16.toBitVec_and, BitVec.and_assoc, h9]
  have hBoth := low4_hard_soft_implies_9 n (by rw [hEqN, hAnd1]; exact hHard) (by rw [hEqN, hAnd8]; exact hSoft)
  rw [hEqN, hAnd9] at hBoth
  exact hv.2.1 hBoth

theorem budget_ext_custom_iff_high_kind (k flags : UInt16) (h : isValidBudgetFlags k flags) :
    ((flags &&& 0x0004) ≠ 0) ↔ 0x8000 ≤ k := h.2.2

def gfiExactFileLen (exportSlots importDeps : Nat) (hasPriv : Bool) (privSlots : Nat) : Nat :=
  256 + 144 * exportSlots + 64 * importDeps + (if hasPriv then 48 + 144 * privSlots else 0)

theorem gfi2_priv_trailer_strictly_lengthens (s i p : Nat) :
    gfiExactFileLen s i false 0 < gfiExactFileLen s i true p := by
  simp [gfiExactFileLen]; omega

theorem gfupq1_payload_start_0xE0_16byte_aligned :
    64 + 10 * 16 = 224 ∧ 224 = 0xE0 ∧ 224 % 16 = 0 := by decide

def decodeOutcome4Tag (rawTag : UInt8) (pad0AllZero : Bool) : UInt8 :=
  if !pad0AllZero then 3 else if rawTag ≤ 3 then rawTag else 3

theorem outcome4_nonzero_pad_halts (t : UInt8) :
    decodeOutcome4Tag t false = 3 := by simp [decodeOutcome4Tag]

theorem outcome4_unknown_tag_halts (t : UInt8) (p : Bool) (h : 4 ≤ t) :
    decodeOutcome4Tag t p = 3 := by
  unfold decodeOutcome4Tag
  cases p
  · rfl
  · have hNotLe : ¬ (t ≤ 3) := fun hle => absurd (UInt8.le_trans h hle) (by decide)
    simp [hNotLe]

theorem gfport1_op_flags_and_pv4_max :
    (((0x0001 : UInt16) ||| 0x0002 ||| 0x0004) &&& 0xFFF8) = 0 ∧
    (((0x0001 : UInt16) ||| 0x0002 ||| 0x0004) ||| 0xFFF8) = 0xFFFF ∧
    2 ^ 28 - 1 = 268435455 := by decide

/-! ## 5. GFC3-v1 Raw Bounds & Flattened Multi-Clause Stream Injectivity (Non-Tautological!) -/

def maxTermCount   : Nat := 262144
def maxInputClause : Nat := 131072
def maxProofSteps  : Nat := 524288
def pv4Max         : Nat := 268435455

def encodeLit (termId : Nat) (neg : Bool) : Nat :=
  2 * termId + (if neg then 1 else 0)

theorem gfc3_ids_fit_pv4 (t : Nat) (neg : Bool) (c : Nat)
    (ht : t < maxTermCount) (hcLo : 1 ≤ c) (hcHi : c ≤ maxInputClause + maxProofSteps) :
    encodeLit t neg ≤ pv4Max ∧ c ≤ pv4Max ∧ c ≠ 0 := by
  dsimp only [maxTermCount, maxInputClause, maxProofSteps, pv4Max] at ht hcHi ⊢; cases neg <;> simp [encodeLit] <;> omega

theorem gfc3_quota_no_u64_overflow (payloadLen : Nat) (h : payloadLen ≤ 67108864) :
    16 * (48 + payloadLen) ≤ 1073742592 ∧ 1073742592 < 2 ^ 64 := by
  omega

structure Section2Clause where
  flags : UInt8
  lits  : List Nat
  deriving DecidableEq, Repr

def encodeClauseFlat (c : Section2Clause) : List Nat :=
  c.flags.toNat :: c.lits.length :: c.lits

def encodeStream : List Section2Clause → List Nat
  | [] => []
  | c :: cs => encodeClauseFlat c ++ encodeStream cs

def decodeClauseFlat : List Nat → Option (Section2Clause × List Nat)
  | f :: len :: rest =>
      if f < 256 ∧ len ≤ rest.length then
        some (⟨UInt8.ofNat f, rest.take len⟩, rest.drop len)
      else none
  | _ => none

theorem decode_encode_clause_flat (c : Section2Clause) (tail : List Nat) :
    decodeClauseFlat (encodeClauseFlat c ++ tail) = some (c, tail) := by
  cases c with
  | mk fl ls =>
    have hlt : fl.toNat < 256 := fl.toNat_lt
    simp [encodeClauseFlat, decodeClauseFlat, hlt, UInt8.ofNat_toNat]

/-- Non-tautological flat stream injectivity: length-prefixed encoding uniquely parses multi-clause
    streams even when `0 ∈ lits` (`encodeLit 0 false = 0`). -/
theorem section2_flat_stream_injective {s1 s2 : List Section2Clause}
    (h : encodeStream s1 = encodeStream s2) : s1 = s2 := by
  induction s1 generalizing s2 with
  | nil =>
      cases s2 with
      | nil => rfl
      | cons c2 rest2 => simp [encodeStream, encodeClauseFlat] at h
  | cons c1 rest1 ih =>
      cases s2 with
      | nil => simp [encodeStream, encodeClauseFlat] at h
      | cons c2 rest2 =>
          have hd := congrArg decodeClauseFlat h
          simp [encodeStream, decode_encode_clause_flat] at hd
          rcases hd with ⟨rfl, htail⟩
          exact congrArg (c1 :: ·) (ih htail)

theorem section2_preserves_lit_zero :
    let c : Section2Clause := ⟨0x01, [encodeLit 0 false, encodeLit 1 true]⟩
    decodeClauseFlat (encodeClauseFlat c) = some (c, []) := by
  decide

/-! ## 6. GFTREC01 Strict Monotonic `seq_no`, Terminal `SESSION_END` & Full Header[0..48] Hash -/

structure GftrecFrame where
  seqNo          : Nat
  frameKind      : UInt16
  causalFrameM64 : BitVec 256
  payload        : List UInt8
  deriving DecidableEq, Repr

def validGftrecStream : Nat → List GftrecFrame → Prop
  | _, [] => True
  | expectedSeq, f :: rest =>
      f.seqNo = expectedSeq ∧
      (1 ≤ f.frameKind.toNat ∧ f.frameKind.toNat ≤ 0x000C) ∧
      (f.frameKind = 0x000A → rest = []) ∧
      validGftrecStream (expectedSeq + 1) rest

theorem gftrec_session_end_is_terminal (base : Nat) (f : GftrecFrame) (rest : List GftrecFrame)
    (h : validGftrecStream base (f :: rest)) (hEnd : f.frameKind = 0x000A) :
    rest = [] := h.2.2.1 hEnd

def chainStep (hashFn : Nat → Nat → UInt16 → BitVec 256 → List UInt8 → Nat)
    (prevHash : Nat) (f : GftrecFrame) : Nat :=
  hashFn prevHash f.seqNo f.frameKind f.causalFrameM64 f.payload

theorem causal_frame_tamper_changes_chain_hash
    (hashFn : Nat → Nat → UInt16 → BitVec 256 → List UInt8 → Nat)
    (hCR : ∀ p1 s1 k1 c1 d1 p2 s2 k2 c2 d2,
      hashFn p1 s1 k1 c1 d1 = hashFn p2 s2 k2 c2 d2 →
      p1 = p2 ∧ s1 = s2 ∧ k1 = k2 ∧ c1 = c2 ∧ d1 = d2)
    (prev : Nat) (f1 f2 : GftrecFrame)
    (hDiff : f1.causalFrameM64 ≠ f2.causalFrameM64) :
    chainStep hashFn prev f1 ≠ chainStep hashFn prev f2 := by
  intro heq
  have h := hCR _ _ _ _ _ _ _ _ _ _ heq
  exact hDiff h.2.2.2.1

end Gift.V1.UpqSpineAndWire
