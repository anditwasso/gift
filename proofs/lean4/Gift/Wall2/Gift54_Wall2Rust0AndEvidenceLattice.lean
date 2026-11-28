-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4)
-- @spec(SPEC-M5)
-- @spec(SPEC-M7)
-- @discipline(FormalVerificationAndLogic)
-- @axis(VerificationAndTCB)

import Gift.Semantics.Gift61_Hop2_StaticSemanticsParetoAndFullChain

namespace Gift54_Wall2Rust0AndEvidenceLattice

/-! ## 1. 4-Tier Evidence Lattice & Anti-Laundering Laws (`G-17`) -/

/-- Unified 4-tier verification evidence lattice (canonical: `Gift.Hop2.Evidence`). -/
abbrev Evidence := Gift.Hop2.Evidence

def evRank : Evidence → Nat
  | .draft   => 0
  | .guarded => 1
  | .dst     => 2
  | .proven  => 3

def evMeet (a b : Evidence) : Evidence :=
  if evRank a ≤ evRank b then a else b

def evJoin (a b : Evidence) : Evidence :=
  if evRank a ≤ evRank b then b else a

theorem evMeet_comm (a b : Evidence) : evMeet a b = evMeet b a := by
  cases a <;> cases b <;> rfl

theorem evMeet_assoc (a b c : Evidence) :
    evMeet (evMeet a b) c = evMeet a (evMeet b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem evMeet_idem (a : Evidence) : evMeet a a = a := by
  cases a <;> rfl

theorem evMeet_absorb_join (a b : Evidence) :
    evMeet a (evJoin a b) = a := by
  cases a <;> cases b <;> rfl

theorem evJoin_absorb_meet (a b : Evidence) :
    evJoin a (evMeet a b) = a := by
  cases a <;> cases b <;> rfl

theorem evMeet_anti_vacuity :
    evMeet .draft .proven = .draft :=
  rfl

theorem decide_hole_monotone (e : Evidence) :
    evMeet .draft e = .draft := by
  cases e <;> rfl

theorem decide_hole_blocks_proven_laundering (caller : Evidence) :
    evMeet caller .draft = .draft := by
  cases caller <;> rfl

theorem evMeet_proven_identity (e : Evidence) :
    evMeet .proven e = e := by
  cases e <;> rfl

theorem evMeet_le_both (a b : Evidence) :
    evRank (evMeet a b) ≤ evRank a ∧ evRank (evMeet a b) ≤ evRank b := by
  cases a <;> cases b <;> simp [evMeet, evRank]

theorem evMeet_monotone
    (a b c d : Evidence)
    (hab : evRank a ≤ evRank b) (hcd : evRank c ≤ evRank d) :
    evRank (evMeet a c) ≤ evRank (evMeet b d) := by
  unfold evMeet
  split <;> split <;> omega

/-! ## 2. Wall 2 Direct Rust-0 Verification & `GFC1` Soundness (`G-17`) -/

structure Rust0Artifact where
  hasForbidUnsafe : Bool
  hasForbiddenToken : Bool
  gfc1Valid : Bool
  deriving DecidableEq, Repr

def wall2Accepts (a : Rust0Artifact) : Bool :=
  a.hasForbidUnsafe && !a.hasForbiddenToken && a.gfc1Valid

theorem wall2_accept_implies_safe_rust0 (a : Rust0Artifact) (h : wall2Accepts a = true) :
    a.hasForbidUnsafe = true ∧ a.hasForbiddenToken = false ∧ a.gfc1Valid = true := by
  cases hf : a.hasForbidUnsafe <;>
  cases ht : a.hasForbiddenToken <;>
  cases hg : a.gfc1Valid <;>
  simp [wall2Accepts, hf, ht, hg] at h ⊢

structure Gfc1State where
  src : Int
  dst : Int
  deriving DecidableEq, Repr

def gfc1Total (s : Gfc1State) : Int :=
  s.src + s.dst

def gfc1NonNeg (s : Gfc1State) : Prop :=
  0 ≤ s.src ∧ 0 ≤ s.dst

def gfc1Step (s : Gfc1State) (amt : Int) : Gfc1State :=
  { src := s.src - amt, dst := s.dst + amt }

structure Gfc1Cert where
  pre : Gfc1State
  amt : Int
  post : Gfc1State
  deriving DecidableEq, Repr

def verifyGfc1Cert (c : Gfc1Cert) : Bool :=
  decide (0 ≤ c.pre.src ∧ 0 ≤ c.pre.dst ∧ 0 ≤ c.amt ∧ c.amt ≤ c.pre.src ∧
    c.post = gfc1Step c.pre c.amt)

theorem wall2_gfc1_soundness (c : Gfc1Cert) (h_ok : verifyGfc1Cert c = true) :
    gfc1NonNeg c.post ∧ gfc1Total c.post = gfc1Total c.pre := by
  simp only [verifyGfc1Cert, decide_eq_true_eq] at h_ok
  rcases h_ok with ⟨_, h_dst, h_amt, h_bound, h_post⟩
  rw [h_post]
  simp only [gfc1NonNeg, gfc1Total, gfc1Step]
  exact ⟨⟨by omega, by omega⟩, by omega⟩

def verifyGfc1Trace (s : Gfc1State) : List Int → Bool
  | [] => decide (0 ≤ s.src ∧ 0 ≤ s.dst)
  | amt :: rest =>
    decide (0 ≤ s.src ∧ 0 ≤ s.dst ∧ 0 ≤ amt ∧ amt ≤ s.src) &&
    verifyGfc1Trace (gfc1Step s amt) rest

def runGfc1Trace (s : Gfc1State) : List Int → Gfc1State
  | [] => s
  | amt :: rest => runGfc1Trace (gfc1Step s amt) rest

theorem wall2_gfc1_trace_soundness (amts : List Int) (s : Gfc1State)
    (h_ok : verifyGfc1Trace s amts = true) :
    gfc1NonNeg (runGfc1Trace s amts) ∧ gfc1Total (runGfc1Trace s amts) = gfc1Total s := by
  induction amts generalizing s with
  | nil =>
    simp only [verifyGfc1Trace, decide_eq_true_eq] at h_ok
    exact ⟨h_ok, rfl⟩
  | cons amt rest ih =>
    simp only [verifyGfc1Trace, Bool.and_eq_true, decide_eq_true_eq] at h_ok
    rcases h_ok with ⟨_, h_rest⟩
    have ⟨h_nn, h_tot⟩ := ih (gfc1Step s amt) h_rest
    refine ⟨h_nn, ?_⟩
    simp only [runGfc1Trace]
    rw [h_tot]
    simp only [gfc1Total, gfc1Step]
    omega

/-! ## 3. CoreIR AST, HoTT Lens Migration, and Digest Homomorphism (`G-19`) -/

inductive CoreIR where
  | lit (n : Int)
  | var (id : Nat)
  | add (lhs rhs : CoreIR)
  | sub (lhs rhs : CoreIR)
  | tag (schemaVer : Nat) (body : CoreIR)
  deriving DecidableEq, Repr

def evalCoreIR (env : Nat → Int) : CoreIR → Int
  | .lit n => n
  | .var id => env id
  | .add l r => evalCoreIR env l + evalCoreIR env r
  | .sub l r => evalCoreIR env l - evalCoreIR env r
  | .tag _ body => evalCoreIR env body

def intTag (n : Int) : Nat :=
  match n with
  | Int.ofNat k => 2 * k
  | Int.negSucc k => 2 * k + 1

def digest : CoreIR → Nat
  | .lit n => 1 + 31 * intTag n
  | .var id => 2 + 31 * id
  | .add l r => 3 + 31 * digest l + 97 * digest r
  | .sub l r => 4 + 31 * digest l + 97 * digest r
  | .tag _ body => digest body

def migrateExpr (verMap : Nat → Nat) (varMap : Nat → Nat) : CoreIR → CoreIR
  | .lit n => .lit n
  | .var id => .var (varMap id)
  | .add l r => .add (migrateExpr verMap varMap l) (migrateExpr verMap varMap r)
  | .sub l r => .sub (migrateExpr verMap varMap l) (migrateExpr verMap varMap r)
  | .tag v body => .tag (verMap v) (migrateExpr verMap varMap body)

theorem digest_congruence_add
    (l1 l2 r1 r2 : CoreIR)
    (hl : digest l1 = digest l2) (hr : digest r1 = digest r2) :
    digest (.add l1 r1) = digest (.add l2 r2) := by
  simp only [digest, hl, hr]

theorem digest_congruence_sub
    (l1 l2 r1 r2 : CoreIR)
    (hl : digest l1 = digest l2) (hr : digest r1 = digest r2) :
    digest (.sub l1 r1) = digest (.sub l2 r2) := by
  simp only [digest, hl, hr]

theorem migrateExpr_comp
    (ver1 ver2 var1 var2 : Nat → Nat) (e : CoreIR) :
    migrateExpr ver2 var2 (migrateExpr ver1 var1 e) =
      migrateExpr (fun v => ver2 (ver1 v)) (fun id => var2 (var1 id)) e := by
  induction e with
  | lit _ => rfl
  | var _ => rfl
  | add _ _ ihl ihr =>
    simp only [migrateExpr, ihl, ihr]
  | sub _ _ ihl ihr =>
    simp only [migrateExpr, ihl, ihr]
  | tag _ _ ih =>
    simp only [migrateExpr, ih]

theorem migrateExpr_preserves_digest
    (verMap varMap : Nat → Nat)
    (h_id : ∀ (id : Nat), varMap id = id)
    (e : CoreIR) :
    digest (migrateExpr verMap varMap e) = digest e := by
  induction e with
  | lit _ => rfl
  | var _ =>
    simp only [migrateExpr, digest, h_id]
  | add _ _ ihl ihr =>
    simp only [migrateExpr, digest, ihl, ihr]
  | sub _ _ ihl ihr =>
    simp only [migrateExpr, digest, ihl, ihr]
  | tag _ _ ih =>
    simp only [migrateExpr, digest, ih]

theorem migrateExpr_preserves_eval
    (env : Nat → Int) (verMap varMap : Nat → Nat)
    (h_env : ∀ (id : Nat), env (varMap id) = env id)
    (e : CoreIR) :
    evalCoreIR env (migrateExpr verMap varMap e) = evalCoreIR env e := by
  induction e with
  | lit _ => rfl
  | var _ =>
    simp only [migrateExpr, evalCoreIR, h_env]
  | add _ _ ihl ihr =>
    simp only [migrateExpr, evalCoreIR, ihl, ihr]
  | sub _ _ ihl ihr =>
    simp only [migrateExpr, evalCoreIR, ihl, ihr]
  | tag _ _ ih =>
    simp only [migrateExpr, evalCoreIR, ih]

theorem migration_preserves_eval_and_digest
    (env : Nat → Int) (verMap varMap : Nat → Nat)
    (h_id : ∀ (id : Nat), varMap id = id)
    (e : CoreIR) :
    evalCoreIR env (migrateExpr verMap varMap e) = evalCoreIR env e ∧
    digest (migrateExpr verMap varMap e) = digest e := by
  constructor
  · apply migrateExpr_preserves_eval
    intro id
    rw [h_id id]
  · exact migrateExpr_preserves_digest verMap varMap h_id e

end Gift54_Wall2Rust0AndEvidenceLattice
