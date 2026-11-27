-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-
  Gift v1.0–v2.0 Formal Verification Suite — Module 28
  Maranget Pattern-Match Exhaustiveness, Redundancy Checking,
  and Decision Tree Compilation Soundness (Luc Maranget, JFP 2007 / ML 2008)

  Pure Lean 4.36.0 core (zero Mathlib, zero sorry, zero custom axioms).
-/

namespace Gift28

/-! ### Part 1: Closed ADT Constructors, Nested Values, and Nested Patterns -/

/-- Finite closed ADT constructors with fixed arities (0, 1, 2). -/
inductive Ctor where
  | c0
  | c1
  | c2
  deriving DecidableEq, Repr, BEq

instance : LawfulBEq Ctor where
  eq_of_beq {a b} h := by
    cases a <;> cases b <;> first | rfl | contradiction
  rfl {a} := by
    cases a <;> rfl

/-- Fixed arity for each constructor in the closed ADT:
    `c0` is nullary (leaf), `c1` is unary, `c2` is binary. -/
def Ctor.arity : Ctor → Nat
  | .c0 => 0
  | .c1 => 1
  | .c2 => 2

/-- Nested ADT values. -/
inductive Val where
  | vCtor (c : Ctor) (args : List Val)
  deriving Repr

/-- Nested ADT patterns. -/
inductive Pat where
  | pWild
  | pCtor (c : Ctor) (sub : List Pat)
  deriving Repr

/- Well-typedness of nested values (every constructor application respects `Ctor.arity`). -/
mutual
def isWellTypedVal : Val → Bool
  | .vCtor c args => (args.length == c.arity) && isWellTypedValList args

def isWellTypedValList : List Val → Bool
  | [] => true
  | v :: vs => isWellTypedVal v && isWellTypedValList vs
end

abbrev WellTypedVal (v : Val) : Prop := isWellTypedVal v = true
abbrev WellTypedVals (vs : List Val) : Prop := isWellTypedValList vs = true

/- Well-typedness of nested patterns (every constructor pattern respects `Ctor.arity`). -/
mutual
def isWellTypedPat : Pat → Bool
  | .pWild => true
  | .pCtor c sub => (sub.length == c.arity) && isWellTypedPatList sub

def isWellTypedPatList : List Pat → Bool
  | [] => true
  | p :: ps => isWellTypedPat p && isWellTypedPatList ps
end

abbrev WellTypedPat (p : Pat) : Prop := isWellTypedPat p = true
abbrev WellTypedPats (ps : List Pat) : Prop := isWellTypedPatList ps = true

/- Pattern matching predicate on nested values and value vectors
   (`patMatches` avoids collision with Lean 4's built-in `matches` keyword). -/
mutual
def patMatches : Pat → Val → Bool
  | .pWild, _ => true
  | .pCtor c sub, .vCtor c' args =>
      if c == c' then patMatchesList sub args else false

def patMatchesList : List Pat → List Val → Bool
  | [], [] => true
  | p :: ps, v :: vs => patMatches p v && patMatchesList ps vs
  | _, _ => false
end

/-! ### Helper Lemmas on Lists, Well-Typedness, and `patMatchesList` -/

theorem isWellTypedValList_append (xs ys : List Val) :
    isWellTypedValList (xs ++ ys) = (isWellTypedValList xs && isWellTypedValList ys) := by
  induction xs with
  | nil => simp [isWellTypedValList]
  | cons x xs ih =>
    simp [isWellTypedValList, ih, Bool.and_assoc]

theorem isWellTypedPatList_append (xs ys : List Pat) :
    isWellTypedPatList (xs ++ ys) = (isWellTypedPatList xs && isWellTypedPatList ys) := by
  induction xs with
  | nil => simp [isWellTypedPatList]
  | cons x xs ih =>
    simp [isWellTypedPatList, ih, Bool.and_assoc]

theorem isWellTypedPatList_replicate_wild (n : Nat) :
    isWellTypedPatList (List.replicate n Pat.pWild) = true := by
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate, isWellTypedPatList, isWellTypedPat, ih]

theorem patMatchesList_length_eq {ps : List Pat} {vs : List Val}
    (h : patMatchesList ps vs = true) : ps.length = vs.length := by
  induction ps generalizing vs with
  | nil =>
    cases vs with
    | nil => rfl
    | cons _ _ => simp [patMatchesList] at h
  | cons p ps ih =>
    cases vs with
    | nil => simp [patMatchesList] at h
    | cons v vs =>
      simp [patMatchesList] at h
      simp [ih h.2]

theorem patMatchesList_append {ps1 ps2 : List Pat} {vs1 vs2 : List Val}
    (hlen : ps1.length = vs1.length) :
    patMatchesList (ps1 ++ ps2) (vs1 ++ vs2) = (patMatchesList ps1 vs1 && patMatchesList ps2 vs2) := by
  induction ps1 generalizing vs1 with
  | nil =>
    cases vs1 with
    | nil => simp [patMatchesList]
    | cons _ _ => simp at hlen
  | cons p ps1 ih =>
    cases vs1 with
    | nil => simp at hlen
    | cons v vs1 =>
      simp at hlen
      simp [patMatchesList, ih hlen, Bool.and_assoc]

theorem patMatchesList_replicate_wild {n : Nat} {vs : List Val} (hlen : vs.length = n) :
    patMatchesList (List.replicate n Pat.pWild) vs = true := by
  induction n generalizing vs with
  | zero =>
    cases vs with
    | nil => rfl
    | cons _ _ => simp at hlen
  | succ n ih =>
    cases vs with
    | nil => simp at hlen
    | cons v vs =>
      simp at hlen
      simp [List.replicate, patMatchesList, patMatches, ih hlen]

/-- Canonical well-typed inhabitant of `Val` (used for completeness witness construction). -/
def dummyVal : Val := .vCtor .c0 []

theorem dummyVal_wellTyped : WellTypedVal dummyVal := by
  rfl

theorem isWellTypedValList_replicate_dummy (n : Nat) :
    isWellTypedValList (List.replicate n dummyVal) = true := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [List.replicate, isWellTypedValList, ih, Bool.and_true]
    exact dummyVal_wellTyped

/-! ### Part 2: Pattern Matrix, Specialization, Default Matrix, and Termination Measures -/

/-- A Maranget pattern matrix: rows of pattern vectors. -/
abbrev Matrix := List (List Pat)

/- Constructor count in a pattern, pattern list, and pattern matrix (strict termination measure). -/
mutual
def patCtorCount : Pat → Nat
  | .pWild => 0
  | .pCtor _ sub => 1 + patListCtorCount sub

def patListCtorCount : List Pat → Nat
  | [] => 0
  | p :: ps => patCtorCount p + patListCtorCount ps
end

def matrixCtorCount : Matrix → Nat
  | [] => 0
  | r :: rs => patListCtorCount r + matrixCtorCount rs

theorem patListCtorCount_append (xs ys : List Pat) :
    patListCtorCount (xs ++ ys) = patListCtorCount xs + patListCtorCount ys := by
  induction xs with
  | nil => simp [patListCtorCount]
  | cons x xs ih =>
    simp [patListCtorCount, ih, Nat.add_assoc]

theorem patListCtorCount_replicate_wild (n : Nat) :
    patListCtorCount (List.replicate n Pat.pWild) = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate, patListCtorCount, patCtorCount, ih]

/-- Well-formedness of a pattern matrix of column width `w`. -/
def MatrixWF (w : Nat) (M : Matrix) : Prop :=
  ∀ r ∈ M, r.length = w ∧ WellTypedPats r

/-- Maranget specialization of a single row by constructor `c`. -/
def specializeRow (c : Ctor) : List Pat → Option (List Pat)
  | [] => none
  | .pWild :: ps => some (List.replicate c.arity Pat.pWild ++ ps)
  | .pCtor c' sub :: ps =>
      if c == c' then some (sub ++ ps) else none

/-- Maranget specialization matrix `S(c, M)`. -/
def specialize (c : Ctor) : Matrix → Matrix
  | [] => []
  | r :: rs =>
      match specializeRow c r with
      | some r' => r' :: specialize c rs
      | none => specialize c rs

/-- Maranget default matrix `D(M)`. -/
def defaultMat : Matrix → Matrix
  | [] => []
  | (.pWild :: ps) :: rs => ps :: defaultMat rs
  | _ :: rs => defaultMat rs

/-- Check whether constructor `c` appears as a head pattern in column 0 of `M`. -/
def hasCtorHead (c : Ctor) : Matrix → Bool
  | [] => false
  | (.pCtor c' _ :: _) :: rs => (c == c') || hasCtorHead c rs
  | _ :: rs => hasCtorHead c rs

/-- Check whether column 0 of `M` covers the complete signature `{c0, c1, c2}`. -/
def isCompleteSignature (M : Matrix) : Bool :=
  hasCtorHead .c0 M && hasCtorHead .c1 M && hasCtorHead .c2 M

/-! #### Termination & Well-Formedness Lemmas for `specialize` and `defaultMat` -/

theorem matrixCtorCount_specialize_le (c : Ctor) (M : Matrix) :
    matrixCtorCount (specialize c M) ≤ matrixCtorCount M := by
  induction M with
  | nil => simp [specialize, matrixCtorCount]
  | cons r rs ih =>
    cases r with
    | nil =>
      simp only [specialize, specializeRow, matrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [specialize, specializeRow, matrixCtorCount, patListCtorCount, patCtorCount,
          patListCtorCount_append, patListCtorCount_replicate_wild]
        omega
      | pCtor c' sub =>
        by_cases h : c == c'
        · simp only [specialize, specializeRow, h, ↓reduceIte, matrixCtorCount, patListCtorCount,
            patCtorCount, patListCtorCount_append]
          omega
        · simp only [specialize, specializeRow, h, Bool.false_eq_true, ↓reduceIte, matrixCtorCount,
            patListCtorCount, patCtorCount]
          omega

theorem matrixCtorCount_specialize_lt_of_hasCtorHead (c : Ctor) (M : Matrix)
    (h : hasCtorHead c M = true) :
    matrixCtorCount (specialize c M) < matrixCtorCount M := by
  induction M with
  | nil => simp [hasCtorHead] at h
  | cons r rs ih =>
    cases r with
    | nil =>
      simp [hasCtorHead] at h
      have hlt := ih h
      simp only [specialize, specializeRow, matrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      cases p with
      | pWild =>
        simp [hasCtorHead] at h
        have hlt := ih h
        simp only [specialize, specializeRow, matrixCtorCount, patListCtorCount, patCtorCount,
          patListCtorCount_append, patListCtorCount_replicate_wild]
        omega
      | pCtor c' sub =>
        by_cases heq : c == c'
        · have hle := matrixCtorCount_specialize_le c rs
          simp only [specialize, specializeRow, heq, ↓reduceIte, matrixCtorCount, patListCtorCount,
            patCtorCount, patListCtorCount_append]
          omega
        · simp [hasCtorHead, heq] at h
          have hlt := ih h
          simp only [specialize, specializeRow, heq, Bool.false_eq_true, ↓reduceIte, matrixCtorCount,
            patListCtorCount, patCtorCount]
          omega

theorem matrixCtorCount_defaultMat_le (M : Matrix) :
    matrixCtorCount (defaultMat M) ≤ matrixCtorCount M := by
  induction M with
  | nil => simp [defaultMat, matrixCtorCount]
  | cons r rs ih =>
    cases r with
    | nil =>
      simp only [defaultMat, matrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [defaultMat, matrixCtorCount, patListCtorCount, patCtorCount]
        omega
      | pCtor c' sub =>
        simp only [defaultMat, matrixCtorCount, patListCtorCount, patCtorCount]
        omega

theorem matrixWF_specialize {w : Nat} {M : Matrix} (c : Ctor)
    (hM : MatrixWF (w + 1) M) : MatrixWF (c.arity + w) (specialize c M) := by
  induction M with
  | nil =>
    intro r hr
    simp [specialize] at hr
  | cons r rs ih =>
    have hr0 := hM r (List.Mem.head rs)
    have hrs : MatrixWF (w + 1) rs := fun x hx => hM x (List.Mem.tail r hx)
    have ih' := ih hrs
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      cases p with
      | pWild =>
        intro x hx
        simp only [specialize, specializeRow, List.mem_cons] at hx
        rcases hx with rfl | hx
        · constructor
          · simp [List.length_append, List.length_replicate]
            have hlen := hr0.1
            simp at hlen
            omega
          · simp [WellTypedPats, isWellTypedPatList_append, isWellTypedPatList_replicate_wild]
            have hwt := hr0.2
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt
            exact hwt
        · exact ih' x hx
      | pCtor c' sub =>
        by_cases heq : c == c'
        · have hcc : c = c' := eq_of_beq heq
          subst hcc
          intro x hx
          simp only [specialize, specializeRow, beq_self_eq_true, ↓reduceIte, List.mem_cons] at hx
          rcases hx with rfl | hx
          · have hwt := hr0.2
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt
            have hlen := hr0.1
            simp at hlen
            constructor
            · simp [List.length_append]
              omega
            · simp [WellTypedPats, isWellTypedPatList_append, hwt.1.2, hwt.2]
          · exact ih' x hx
        · intro x hx
          simp only [specialize, specializeRow, heq, Bool.false_eq_true, ↓reduceIte] at hx
          exact ih' x hx

theorem matrixWF_defaultMat {w : Nat} {M : Matrix}
    (hM : MatrixWF (w + 1) M) : MatrixWF w (defaultMat M) := by
  induction M with
  | nil =>
    intro r hr
    simp [defaultMat] at hr
  | cons r rs ih =>
    have hr0 := hM r (List.Mem.head rs)
    have hrs : MatrixWF (w + 1) rs := fun x hx => hM x (List.Mem.tail r hx)
    have ih' := ih hrs
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      cases p with
      | pWild =>
        intro x hx
        simp only [defaultMat, List.mem_cons] at hx
        rcases hx with rfl | hx
        · constructor
          · have hlen := hr0.1
            simp at hlen
            exact hlen
          · have hwt := hr0.2
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt
            exact hwt
        · exact ih' x hx
      | pCtor c' sub =>
        intro x hx
        simp only [defaultMat] at hx
        exact ih' x hx

/-! #### Semantic Preservation Lemmas for `specialize` and `defaultMat` -/

theorem specialize_matches_to_orig {c : Ctor} {M : Matrix} {args vs : List Val}
    (hargs : args.length = c.arity)
    (hM : ∀ r ∈ M, WellTypedPats r)
    {r' : List Pat} (hr' : r' ∈ specialize c M)
    (hmatch : patMatchesList r' (args ++ vs) = true) :
    ∃ r ∈ M, patMatchesList r (Val.vCtor c args :: vs) = true := by
  induction M with
  | nil => simp [specialize] at hr'
  | cons r rs ih =>
    have hwt0 := hM r (List.Mem.head rs)
    have hwts : ∀ x ∈ rs, WellTypedPats x := fun x hx => hM x (List.Mem.tail r hx)
    cases r with
    | nil =>
      simp only [specialize, specializeRow] at hr'
      obtain ⟨r0, hr0, hm0⟩ := ih hwts hr'
      exact ⟨r0, List.Mem.tail _ hr0, hm0⟩
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [specialize, specializeRow, List.mem_cons] at hr'
        rcases hr' with rfl | hr'
        · rw [patMatchesList_append (by simp [List.length_replicate, hargs])] at hmatch
          simp only [Bool.and_eq_true] at hmatch
          exact ⟨.pWild :: ps, List.Mem.head rs, by simp [patMatchesList, patMatches, hmatch.2]⟩
        · obtain ⟨r0, hr0, hm0⟩ := ih hwts hr'
          exact ⟨r0, List.Mem.tail _ hr0, hm0⟩
      | pCtor c' sub =>
        by_cases heq : c == c'
        · have hcc : c = c' := eq_of_beq heq
          subst hcc
          simp only [specialize, specializeRow, beq_self_eq_true, ↓reduceIte, List.mem_cons] at hr'
          rcases hr' with rfl | hr'
          · simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt0
            rw [patMatchesList_append (by omega)] at hmatch
            simp only [Bool.and_eq_true] at hmatch
            exact ⟨.pCtor c sub :: ps, List.Mem.head rs,
              by simp [patMatchesList, patMatches, hmatch.1, hmatch.2]⟩
          · obtain ⟨r0, hr0, hm0⟩ := ih hwts hr'
            exact ⟨r0, List.Mem.tail _ hr0, hm0⟩
        · simp only [specialize, specializeRow, heq, Bool.false_eq_true, ↓reduceIte] at hr'
          obtain ⟨r0, hr0, hm0⟩ := ih hwts hr'
          exact ⟨r0, List.Mem.tail _ hr0, hm0⟩

theorem orig_matches_to_specialize {c : Ctor} {M : Matrix} {args vs : List Val}
    (hargs : args.length = c.arity)
    (hM : ∀ r ∈ M, WellTypedPats r)
    {r : List Pat} (hr : r ∈ M)
    (hmatch : patMatchesList r (Val.vCtor c args :: vs) = true) :
    ∃ r' ∈ specialize c M, patMatchesList r' (args ++ vs) = true := by
  induction M with
  | nil => simp at hr
  | cons r0 rs ih =>
    have hwt0 := hM r0 (List.Mem.head rs)
    have hwts : ∀ x ∈ rs, WellTypedPats x := fun x hx => hM x (List.Mem.tail r0 hx)
    simp only [List.mem_cons] at hr
    rcases hr with rfl | hr
    · cases r with
      | nil => simp [patMatchesList] at hmatch
      | cons p ps =>
        cases p with
        | pWild =>
          simp [patMatchesList, patMatches] at hmatch
          refine ⟨List.replicate c.arity Pat.pWild ++ ps, ?_, ?_⟩
          · simp [specialize, specializeRow]
          · rw [patMatchesList_append (by simp [List.length_replicate, hargs])]
            simp [patMatchesList_replicate_wild hargs, hmatch]
        | pCtor c' sub =>
          simp only [patMatchesList, patMatches, Bool.and_eq_true] at hmatch
          by_cases heq : c' == c
          · have hcc : c' = c := eq_of_beq heq
            subst hcc
            simp only [beq_self_eq_true, ↓reduceIte] at hmatch
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt0
            refine ⟨sub ++ ps, ?_, ?_⟩
            · simp [specialize, specializeRow]
            · rw [patMatchesList_append (by omega)]
              simp [hmatch.1, hmatch.2]
          · simp [heq] at hmatch
    · obtain ⟨r', hr', hm'⟩ := ih hwts hr
      refine ⟨r', ?_, hm'⟩
      simp only [specialize]
      cases specializeRow c r0 with
      | none => exact hr'
      | some x => exact List.Mem.tail x hr'

theorem defaultMat_matches_to_orig {M : Matrix} {v : Val} {vs : List Val}
    {r' : List Pat} (hr' : r' ∈ defaultMat M)
    (hmatch : patMatchesList r' vs = true) :
    ∃ r ∈ M, patMatchesList r (v :: vs) = true := by
  induction M with
  | nil => simp [defaultMat] at hr'
  | cons r rs ih =>
    cases r with
    | nil =>
      simp only [defaultMat] at hr'
      obtain ⟨r0, hr0, hm0⟩ := ih hr'
      exact ⟨r0, List.Mem.tail _ hr0, hm0⟩
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [defaultMat, List.mem_cons] at hr'
        rcases hr' with rfl | hr'
        · exact ⟨.pWild :: r', List.Mem.head rs, by simp [patMatchesList, patMatches, hmatch]⟩
        · obtain ⟨r0, hr0, hm0⟩ := ih hr'
          exact ⟨r0, List.Mem.tail _ hr0, hm0⟩
      | pCtor c' sub =>
        simp only [defaultMat] at hr'
        obtain ⟨r0, hr0, hm0⟩ := ih hr'
        exact ⟨r0, List.Mem.tail _ hr0, hm0⟩

theorem orig_matches_to_defaultMat_of_no_ctor {c : Ctor} {M : Matrix} {args vs : List Val}
    (hno : hasCtorHead c M = false)
    {r : List Pat} (hr : r ∈ M)
    (hmatch : patMatchesList r (Val.vCtor c args :: vs) = true) :
    ∃ r' ∈ defaultMat M, patMatchesList r' vs = true := by
  induction M with
  | nil => simp at hr
  | cons r0 rs ih =>
    simp only [List.mem_cons] at hr
    rcases hr with rfl | hr
    · cases r with
      | nil => simp [patMatchesList] at hmatch
      | cons p ps =>
        cases p with
        | pWild =>
          simp [patMatchesList, patMatches] at hmatch
          exact ⟨ps, by simp [defaultMat], hmatch⟩
        | pCtor c' sub =>
          simp only [hasCtorHead, Bool.or_eq_false_iff] at hno
          simp only [patMatchesList, patMatches, Bool.and_eq_true] at hmatch
          by_cases heq : c' == c
          · have hcc : c' = c := eq_of_beq heq
            subst hcc
            simp at hno
          · simp [heq] at hmatch
    · have hno' : hasCtorHead c rs = false := by
        cases r0 with
        | nil => exact hno
        | cons p0 ps0 =>
          cases p0 with
          | pWild => exact hno
          | pCtor ck _ =>
            simp only [hasCtorHead, Bool.or_eq_false_iff] at hno
            exact hno.2
      obtain ⟨r', hr', hm'⟩ := ih hno' hr
      refine ⟨r', ?_, hm'⟩
      cases r0 with
      | nil => exact hr'
      | cons p0 ps0 =>
        cases p0 with
        | pWild => exact List.Mem.tail ps0 hr'
        | pCtor _ _ => exact hr'

/-! ### Part 3: Maranget's Usefulness Algorithm `useful` and Exhaustiveness Checker `isExhaustive` -/

/-- Maranget's usefulness predicate `U(M, q)` (JFP 2007, Section 3).
    Returns `true` iff there exists a value vector matching `q` that matches NO row of `M`.
    Terminates via well-founded lexicographic recursion on `(matrixCtorCount M + patListCtorCount q, q.length)`. -/
def useful (M : Matrix) (q : List Pat) : Bool :=
  match q with
  | [] => M.isEmpty
  | .pCtor c sub :: qs =>
      useful (specialize c M) (sub ++ qs)
  | .pWild :: qs =>
      if _h : isCompleteSignature M then
        useful (specialize .c0 M) (List.replicate Ctor.c0.arity Pat.pWild ++ qs) ||
        useful (specialize .c1 M) (List.replicate Ctor.c1.arity Pat.pWild ++ qs) ||
        useful (specialize .c2 M) (List.replicate Ctor.c2.arity Pat.pWild ++ qs)
      else
        useful (defaultMat M) qs
termination_by (matrixCtorCount M + patListCtorCount q, q.length)
decreasing_by
  · apply Prod.Lex.left
    have hle := matrixCtorCount_specialize_le c M
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append]
    omega
  · apply Prod.Lex.left
    simp only [isCompleteSignature, Bool.and_eq_true] at _h
    have hlt := matrixCtorCount_specialize_lt_of_hasCtorHead .c0 M _h.1.1
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append, patListCtorCount_replicate_wild]
    omega
  · apply Prod.Lex.left
    simp only [isCompleteSignature, Bool.and_eq_true] at _h
    have hlt := matrixCtorCount_specialize_lt_of_hasCtorHead .c1 M _h.1.2
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append, patListCtorCount_replicate_wild]
    omega
  · apply Prod.Lex.left
    simp only [isCompleteSignature, Bool.and_eq_true] at _h
    have hlt := matrixCtorCount_specialize_lt_of_hasCtorHead .c2 M _h.2
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append, patListCtorCount_replicate_wild]
    omega
  · have hle := matrixCtorCount_defaultMat_le M
    by_cases heq : matrixCtorCount (defaultMat M) < matrixCtorCount M
    · apply Prod.Lex.left
      simp only [patListCtorCount, patCtorCount]
      omega
    · have hsame : matrixCtorCount (defaultMat M) + patListCtorCount qs =
                   matrixCtorCount M + patListCtorCount (.pWild :: qs) := by
        simp only [patListCtorCount, patCtorCount]
        omega
      rw [hsame]
      apply Prod.Lex.right
      simp

/-- Decidable Maranget exhaustiveness checker for a list of patterns `pats`:
    checks that all patterns are well-typed and that `[pWild]` is NOT useful against `M`. -/
def isExhaustive (pats : List Pat) : Bool :=
  isWellTypedPatList pats && !useful (pats.map (fun p => [p])) [.pWild]

/-! ### Part 4: Soundness and Completeness of `useful` & `maranget_exhaustiveness_sound` -/

/-- Maranget Usefulness Soundness:
    If `useful M q = false`, then EVERY well-typed value vector matching `q`
    is matched by at least one row `r ∈ M`. -/
theorem useful_false_sound (M : Matrix) (q : List Pat)
    (hM : MatrixWF q.length M) (hq : WellTypedPats q)
    (hU : useful M q = false) :
    ∀ vs : List Val, WellTypedVals vs → patMatchesList q vs = true →
      ∃ r ∈ M, patMatchesList r vs = true := by
  match q with
  | [] =>
    intro vs _ hmatch
    cases vs with
    | cons _ _ => simp [patMatchesList] at hmatch
    | nil =>
      rw [useful] at hU
      cases M with
      | nil => simp at hU
      | cons r rs =>
        have hr := hM r (List.Mem.head rs)
        cases r with
        | nil => exact ⟨[], List.Mem.head rs, rfl⟩
        | cons _ _ => simp at hr
  | .pCtor c sub :: qs =>
    intro vs hvs hmatch
    rw [useful] at hU
    cases vs with
    | nil => simp [patMatchesList] at hmatch
    | cons v vs' =>
      cases v with
      | vCtor c' args =>
        simp only [patMatchesList, patMatches, Bool.and_eq_true] at hmatch
        by_cases heq : c == c'
        · have hcc : c = c' := eq_of_beq heq
          subst hcc
          simp only [beq_self_eq_true, ↓reduceIte] at hmatch
          simp only [WellTypedVals, isWellTypedValList, isWellTypedVal, Bool.and_eq_true,
            beq_iff_eq] at hvs
          simp only [WellTypedPats, isWellTypedPatList, isWellTypedPat, Bool.and_eq_true,
            beq_iff_eq] at hq
          have hM' : MatrixWF (sub ++ qs).length (specialize c M) := by
            have h1 := matrixWF_specialize c hM
            have hlen : (sub ++ qs).length = c.arity + qs.length := by
              simp [List.length_append, hq.1.1]
            rw [hlen]
            exact h1
          have hq' : WellTypedPats (sub ++ qs) := by
            simp [WellTypedPats, isWellTypedPatList_append, hq.1.2, hq.2]
          have hvs' : WellTypedVals (args ++ vs') := by
            simp [WellTypedVals, isWellTypedValList_append, hvs.1.2, hvs.2]
          have hm' : patMatchesList (sub ++ qs) (args ++ vs') = true := by
            rw [patMatchesList_append (by omega)]
            simp [hmatch.1, hmatch.2]
          obtain ⟨r', hr', hrm⟩ := useful_false_sound (specialize c M) (sub ++ qs) hM' hq' hU
            (args ++ vs') hvs' hm'
          exact specialize_matches_to_orig hvs.1.1 (fun r hr => (hM r hr).2) hr' hrm
        · simp [heq] at hmatch
  | .pWild :: qs =>
    intro vs hvs hmatch
    cases vs with
    | nil => simp [patMatchesList] at hmatch
    | cons v vs' =>
      simp only [patMatchesList, patMatches, Bool.true_and] at hmatch
      simp only [WellTypedVals, isWellTypedValList, Bool.and_eq_true] at hvs
      simp only [WellTypedPats, isWellTypedPatList, isWellTypedPat, Bool.true_and] at hq
      rw [useful] at hU
      by_cases hcomp : isCompleteSignature M = true
      · simp only [hcomp, ↓reduceDIte, Bool.or_eq_false_iff] at hU
        cases v with
        | vCtor c args =>
          have hwtv := hvs.1
          simp only [isWellTypedVal, Bool.and_eq_true, beq_iff_eq] at hwtv
          have hUc : useful (specialize c M) (List.replicate c.arity Pat.pWild ++ qs) = false := by
            cases c
            · exact hU.1.1
            · exact hU.1.2
            · exact hU.2
          have hM' : MatrixWF (List.replicate c.arity Pat.pWild ++ qs).length (specialize c M) := by
            have h1 := matrixWF_specialize c hM
            have hlen : (List.replicate c.arity Pat.pWild ++ qs).length = c.arity + qs.length := by
              simp [List.length_append, List.length_replicate]
            rw [hlen]
            exact h1
          have hq' : WellTypedPats (List.replicate c.arity Pat.pWild ++ qs) := by
            simp [WellTypedPats, isWellTypedPatList_append, isWellTypedPatList_replicate_wild, hq]
          have hvs' : WellTypedVals (args ++ vs') := by
            simp [WellTypedVals, isWellTypedValList_append, hwtv.2, hvs.2]
          have hm' : patMatchesList (List.replicate c.arity Pat.pWild ++ qs) (args ++ vs') = true := by
            rw [patMatchesList_append (by simp [List.length_replicate, hwtv.1])]
            simp [patMatchesList_replicate_wild hwtv.1, hmatch]
          have hlt : matrixCtorCount (specialize c M) < matrixCtorCount M := by
            simp only [isCompleteSignature, Bool.and_eq_true] at hcomp
            cases c
            · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c0 M hcomp.1.1
            · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c1 M hcomp.1.2
            · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c2 M hcomp.2
          obtain ⟨r', hr', hrm⟩ := useful_false_sound (specialize c M)
            (List.replicate c.arity Pat.pWild ++ qs) hM' hq' hUc (args ++ vs') hvs' hm'
          exact specialize_matches_to_orig hwtv.1 (fun r hr => (hM r hr).2) hr' hrm
      · simp only [hcomp] at hU
        have hM' : MatrixWF qs.length (defaultMat M) := matrixWF_defaultMat hM
        obtain ⟨r', hr', hrm⟩ := useful_false_sound (defaultMat M) qs hM' hq hU vs' hvs.2 hmatch
        exact defaultMat_matches_to_orig hr' hrm
termination_by (matrixCtorCount M + patListCtorCount q, q.length)
decreasing_by
  · apply Prod.Lex.left
    have hle := matrixCtorCount_specialize_le c M
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append]
    omega
  · apply Prod.Lex.left
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append, patListCtorCount_replicate_wild]
    omega
  · have hle := matrixCtorCount_defaultMat_le M
    by_cases heq : matrixCtorCount (defaultMat M) < matrixCtorCount M
    · apply Prod.Lex.left
      simp only [patListCtorCount, patCtorCount]
      omega
    · have hsame : matrixCtorCount (defaultMat M) + patListCtorCount qs =
                   matrixCtorCount M + patListCtorCount (.pWild :: qs) := by
        simp only [patListCtorCount, patCtorCount]
        omega
      rw [hsame]
      apply Prod.Lex.right
      simp

/-- Maranget Usefulness Completeness (Counterexample Witness Existence):
    If `useful M q = true`, then there EXISTS a well-typed value vector `vs`
    matching `q` that matches NO row `r ∈ M`. -/
theorem useful_true_complete (M : Matrix) (q : List Pat)
    (hM : MatrixWF q.length M) (hq : WellTypedPats q)
    (hU : useful M q = true) :
    ∃ vs : List Val, WellTypedVals vs ∧ patMatchesList q vs = true ∧
      ∀ r ∈ M, patMatchesList r vs = false := by
  match q with
  | [] =>
    rw [useful] at hU
    cases M with
    | nil =>
      exact ⟨[], rfl, rfl, fun _ hr => by simp at hr⟩
    | cons _ _ => simp at hU
  | .pCtor c sub :: qs =>
    rw [useful] at hU
    simp only [WellTypedPats, isWellTypedPatList, isWellTypedPat, Bool.and_eq_true,
      beq_iff_eq] at hq
    have hM' : MatrixWF (sub ++ qs).length (specialize c M) := by
      have h1 := matrixWF_specialize c hM
      have hlen : (sub ++ qs).length = c.arity + qs.length := by
        simp [List.length_append, hq.1.1]
      rw [hlen]
      exact h1
    have hq' : WellTypedPats (sub ++ qs) := by
      simp [WellTypedPats, isWellTypedPatList_append, hq.1.2, hq.2]
    obtain ⟨vs', hvs', hm', hno'⟩ := useful_true_complete (specialize c M) (sub ++ qs) hM' hq' hU
    have hlen_vs' := patMatchesList_length_eq hm'
    simp only [List.length_append] at hlen_vs'
    let args := vs'.take c.arity
    let rest := vs'.drop c.arity
    have hsplit : vs' = args ++ rest := (List.take_append_drop c.arity vs').symm
    have hargs_len : args.length = c.arity := by
      simp [args, List.length_take]
      omega
    rw [hsplit] at hvs' hm' hno'
    unfold WellTypedVals at hvs'
    rw [isWellTypedValList_append] at hvs'
    simp only [Bool.and_eq_true] at hvs'
    rw [patMatchesList_append (by omega)] at hm'
    simp only [Bool.and_eq_true] at hm'
    refine ⟨Val.vCtor c args :: rest, ?_, ?_, ?_⟩
    · simp [WellTypedVals, isWellTypedValList, isWellTypedVal, hargs_len, hvs'.1, hvs'.2]
    · simp [patMatchesList, patMatches, hm'.1, hm'.2]
    · intro r hr
      cases hmr : patMatchesList r (Val.vCtor c args :: rest) with
      | false => rfl
      | true =>
        obtain ⟨r', hr', hm''⟩ := orig_matches_to_specialize hargs_len (fun x hx => (hM x hx).2) hr hmr
        have hfalse := hno' r' hr'
        rw [hm''] at hfalse
        cases hfalse
  | .pWild :: qs =>
    simp only [WellTypedPats, isWellTypedPatList, isWellTypedPat, Bool.true_and] at hq
    rw [useful] at hU
    by_cases hcomp : isCompleteSignature M = true
    · simp only [hcomp, ↓reduceDIte, Bool.or_eq_true] at hU
      have hbranch : ∃ c : Ctor,
          useful (specialize c M) (List.replicate c.arity Pat.pWild ++ qs) = true := by
        rcases hU with (h0 | h1) | h2
        · exact ⟨.c0, h0⟩
        · exact ⟨.c1, h1⟩
        · exact ⟨.c2, h2⟩
      obtain ⟨c, hUc⟩ := hbranch
      have hM' : MatrixWF (List.replicate c.arity Pat.pWild ++ qs).length (specialize c M) := by
        have h1 := matrixWF_specialize c hM
        have hlen : (List.replicate c.arity Pat.pWild ++ qs).length = c.arity + qs.length := by
          simp [List.length_append, List.length_replicate]
        rw [hlen]
        exact h1
      have hq' : WellTypedPats (List.replicate c.arity Pat.pWild ++ qs) := by
        simp [WellTypedPats, isWellTypedPatList_append, isWellTypedPatList_replicate_wild, hq]
      have hlt : matrixCtorCount (specialize c M) < matrixCtorCount M := by
        simp only [isCompleteSignature, Bool.and_eq_true] at hcomp
        cases c
        · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c0 M hcomp.1.1
        · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c1 M hcomp.1.2
        · exact matrixCtorCount_specialize_lt_of_hasCtorHead .c2 M hcomp.2
      obtain ⟨vs', hvs', hm', hno'⟩ := useful_true_complete (specialize c M)
        (List.replicate c.arity Pat.pWild ++ qs) hM' hq' hUc
      have hlen_vs' := patMatchesList_length_eq hm'
      simp only [List.length_append, List.length_replicate] at hlen_vs'
      let args := vs'.take c.arity
      let rest := vs'.drop c.arity
      have hsplit : vs' = args ++ rest := (List.take_append_drop c.arity vs').symm
      have hargs_len : args.length = c.arity := by
        simp [args, List.length_take]
        omega
      rw [hsplit] at hvs' hm' hno'
      unfold WellTypedVals at hvs'
      rw [isWellTypedValList_append] at hvs'
      simp only [Bool.and_eq_true] at hvs'
      rw [patMatchesList_append (by simp [List.length_replicate, hargs_len])] at hm'
      simp only [Bool.and_eq_true] at hm'
      refine ⟨Val.vCtor c args :: rest, ?_, ?_, ?_⟩
      · simp [WellTypedVals, isWellTypedValList, isWellTypedVal, hargs_len, hvs'.1, hvs'.2]
      · simp [patMatchesList, patMatches, hm'.2]
      · intro r hr
        cases hmr : patMatchesList r (Val.vCtor c args :: rest) with
        | false => rfl
        | true =>
          obtain ⟨r', hr', hm''⟩ := orig_matches_to_specialize hargs_len (fun x hx => (hM x hx).2) hr hmr
          have hfalse := hno' r' hr'
          rw [hm''] at hfalse
          cases hfalse
    · simp only [hcomp] at hU
      have hM' : MatrixWF qs.length (defaultMat M) := matrixWF_defaultMat hM
      obtain ⟨vs', hvs', hm', hno'⟩ := useful_true_complete (defaultMat M) qs hM' hq hU
      have hmiss : ∃ c : Ctor, hasCtorHead c M = false := by
        cases h0 : hasCtorHead .c0 M
        · exact ⟨.c0, h0⟩
        · cases h1 : hasCtorHead .c1 M
          · exact ⟨.c1, h1⟩
          · cases h2 : hasCtorHead .c2 M
            · exact ⟨.c2, h2⟩
            · exfalso
              apply hcomp
              simp [isCompleteSignature, h0, h1, h2]
      obtain ⟨c, hnoC⟩ := hmiss
      let args := List.replicate c.arity dummyVal
      refine ⟨Val.vCtor c args :: vs', ?_, ?_, ?_⟩
      · simp [WellTypedVals, isWellTypedValList, isWellTypedVal, args, List.length_replicate,
          isWellTypedValList_replicate_dummy, hvs']
      · simp [patMatchesList, patMatches, hm']
      · intro r hr
        cases hmr : patMatchesList r (Val.vCtor c args :: vs') with
        | false => rfl
        | true =>
          obtain ⟨r', hr', hm''⟩ := orig_matches_to_defaultMat_of_no_ctor hnoC hr hmr
          have hfalse := hno' r' hr'
          rw [hm''] at hfalse
          cases hfalse
termination_by (matrixCtorCount M + patListCtorCount q, q.length)
decreasing_by
  · apply Prod.Lex.left
    have hle := matrixCtorCount_specialize_le c M
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append]
    omega
  · apply Prod.Lex.left
    simp only [patListCtorCount, patCtorCount, patListCtorCount_append, patListCtorCount_replicate_wild]
    omega
  · have hle := matrixCtorCount_defaultMat_le M
    by_cases heq : matrixCtorCount (defaultMat M) < matrixCtorCount M
    · apply Prod.Lex.left
      simp only [patListCtorCount, patCtorCount]
      omega
    · have hsame : matrixCtorCount (defaultMat M) + patListCtorCount qs =
                   matrixCtorCount M + patListCtorCount (.pWild :: qs) := by
        simp only [patListCtorCount, patCtorCount]
        omega
      rw [hsame]
      apply Prod.Lex.right
      simp

/-- Helper: every single-column matrix built from well-typed patterns is `MatrixWF 1`. -/
theorem matrixWF_of_pats {pats : List Pat} (hwt : WellTypedPats pats) :
    MatrixWF 1 (pats.map (fun p => [p])) := by
  induction pats with
  | nil =>
    intro r hr
    simp at hr
  | cons p ps ih =>
    simp only [WellTypedPats, isWellTypedPatList, Bool.and_eq_true] at hwt
    intro r hr
    simp only [List.map, List.mem_cons] at hr
    rcases hr with rfl | hr
    · exact ⟨rfl, by simp [WellTypedPats, isWellTypedPatList, hwt.1]⟩
    · exact ih hwt.2 r hr

/-- **Theorem 1: Maranget Exhaustiveness Soundness** (`maranget_exhaustiveness_sound`).
    If `isExhaustive pats = true`, then for EVERY well-typed value `v : Val`,
    there exists a pattern `p ∈ pats` such that `patMatches p v = true`
    (guaranteeing zero missing-arm runtime crashes). -/
theorem maranget_exhaustiveness_sound (pats : List Pat)
    (hexh : isExhaustive pats = true) :
    ∀ v : Val, WellTypedVal v → ∃ p ∈ pats, patMatches p v = true := by
  intro v hv
  simp only [isExhaustive, Bool.and_eq_true, Bool.not_eq_true'] at hexh
  have hM : MatrixWF 1 (pats.map (fun p => [p])) := matrixWF_of_pats hexh.1
  have hq : WellTypedPats [.pWild] := rfl
  have hvs : WellTypedVals [v] := by simp [WellTypedVals, isWellTypedValList, hv]
  have hm : patMatchesList [.pWild] [v] = true := rfl
  obtain ⟨r, hr, hrm⟩ := useful_false_sound (pats.map (fun p => [p])) [.pWild] hM hq hexh.2 [v] hvs hm
  rw [List.mem_map] at hr
  obtain ⟨p, hp, rfl⟩ := hr
  simp only [patMatchesList, Bool.and_true] at hrm
  exact ⟨p, hp, hrm⟩

/-- **Theorem 1b: Maranget Exhaustiveness Completeness** (`maranget_exhaustiveness_complete`).
    If `pats` is well-typed and `isExhaustive pats = false`, then there exists a
    concrete well-typed counterexample value `v : Val` matched by NO pattern in `pats`. -/
theorem maranget_exhaustiveness_complete (pats : List Pat)
    (hwt : WellTypedPats pats)
    (hnot : isExhaustive pats = false) :
    ∃ v : Val, WellTypedVal v ∧ ∀ p ∈ pats, patMatches p v = false := by
  simp only [isExhaustive, hwt, Bool.true_and, Bool.not_eq_false'] at hnot
  have hM : MatrixWF 1 (pats.map (fun p => [p])) := matrixWF_of_pats hwt
  have hq : WellTypedPats [.pWild] := rfl
  obtain ⟨vs, hvs, hm, hno⟩ := useful_true_complete (pats.map (fun p => [p])) [.pWild] hM hq hnot
  cases vs with
  | nil => simp [patMatchesList] at hm
  | cons v rest =>
    cases rest with
    | cons _ _ => simp [patMatchesList] at hm
    | nil =>
      simp only [WellTypedVals, isWellTypedValList, Bool.and_true] at hvs
      refine ⟨v, hvs, ?_⟩
      intro p hp
      have hfp := hno [p] (List.mem_map_of_mem (f := fun p => [p]) hp)
      simp only [patMatchesList, Bool.and_true] at hfp
      exact hfp

/-! ### Part 5: First-Match Semantics & Redundant Arm Unreachability -/

/-- Linear first-match scan returning the 0-based arm index of the first matching pattern. -/
def firstMatchFrom (idx : Nat) : List Pat → Val → Option Nat
  | [], _ => none
  | p :: ps, v =>
      if patMatches p v then some idx else firstMatchFrom (idx + 1) ps v

def firstMatch (pats : List Pat) (v : Val) : Option Nat :=
  firstMatchFrom 0 pats v

theorem firstMatchFrom_lt_of_match {idx : Nat} {pats : List Pat} {v : Val} {p : Pat}
    (hp : p ∈ pats) (hm : patMatches p v = true) :
    ∃ k, firstMatchFrom idx pats v = some k ∧ k < idx + pats.length := by
  induction pats generalizing idx with
  | nil => simp at hp
  | cons q qs ih =>
    simp only [firstMatchFrom]
    by_cases hq : patMatches q v = true
    · simp only [hq, ↓reduceIte]
      exact ⟨idx, rfl, by simp⟩
    · simp only [hq, Bool.false_eq_true, ↓reduceIte]
      simp only [List.mem_cons] at hp
      rcases hp with rfl | hp
      · exact absurd hm hq
      · obtain ⟨k, hk, hlt⟩ := ih (idx := idx + 1) hp
        exact ⟨k, hk, by simp; omega⟩

theorem firstMatchFrom_lt {idx : Nat} {pats : List Pat} {v : Val} {k : Nat}
    (h : firstMatchFrom idx pats v = some k) : k < idx + pats.length := by
  induction pats generalizing idx with
  | nil => simp [firstMatchFrom] at h
  | cons q qs ih =>
    simp only [firstMatchFrom] at h
    by_cases hq : patMatches q v = true
    · simp only [hq, ↓reduceIte, Option.some.injEq] at h
      simp; omega
    · simp only [hq, Bool.false_eq_true, ↓reduceIte] at h
      have hlt := ih h
      simp; omega

theorem firstMatchFrom_append_left {idx : Nat} {xs ys : List Pat} {v : Val} {k : Nat}
    (h : firstMatchFrom idx xs v = some k) :
    firstMatchFrom idx (xs ++ ys) v = some k := by
  induction xs generalizing idx with
  | nil => simp [firstMatchFrom] at h
  | cons q qs ih =>
    simp only [List.cons_append, firstMatchFrom]
    by_cases hq : patMatches q v = true
    · simp only [firstMatchFrom, hq, ↓reduceIte] at h ⊢
      exact h
    · simp only [firstMatchFrom, hq, Bool.false_eq_true, ↓reduceIte] at h ⊢
      exact ih h

theorem firstMatchFrom_none_append {idx : Nat} {xs ys : List Pat} {v : Val}
    (h : firstMatchFrom idx xs v = none) :
    firstMatchFrom idx (xs ++ ys) v = firstMatchFrom (idx + xs.length) ys v := by
  induction xs generalizing idx with
  | nil => simp
  | cons q qs ih =>
    simp only [firstMatchFrom] at h
    by_cases hq : patMatches q v = true
    · simp [hq] at h
    · simp only [hq, Bool.false_eq_true, ↓reduceIte] at h
      simp only [List.cons_append, firstMatchFrom, hq, Bool.false_eq_true, ↓reduceIte]
      rw [ih h]
      congr 1
      simp
      omega

theorem firstMatchFrom_ge {idx : Nat} {pats : List Pat} {v : Val} {k : Nat}
    (h : firstMatchFrom idx pats v = some k) : idx ≤ k := by
  induction pats generalizing idx with
  | nil => simp [firstMatchFrom] at h
  | cons q qs ih =>
    simp only [firstMatchFrom] at h
    by_cases hq : patMatches q v = true
    · simp only [hq, ↓reduceIte, Option.some.injEq] at h
      omega
    · simp only [hq, Bool.false_eq_true, ↓reduceIte] at h
      have hge := ih h
      omega

/-- **Theorem 2: Redundant Arm Never Reached** (`redundant_arm_never_reached`).
    If an earlier pattern `p₁` subsumes `p₂` (`∀ v, patMatches p₂ v = true → patMatches p₁ v = true`),
    then in first-match semantics over `pre ++ [p₁] ++ mid ++ [p₂] ++ post`,
    the arm index of `p₂` (`pre.length + 1 + mid.length`) is NEVER returned on any value `v`. -/
theorem redundant_arm_never_reached
    (pre mid post : List Pat) (p₁ p₂ : Pat)
    (hsub : ∀ v : Val, patMatches p₂ v = true → patMatches p₁ v = true) :
    ∀ v : Val,
      firstMatch (pre ++ [p₁] ++ mid ++ [p₂] ++ post) v ≠
        some (pre.length + 1 + mid.length) := by
  intro v hEq
  unfold firstMatch at hEq
  let prefix1 := pre ++ [p₁] ++ mid
  have hreassoc : pre ++ [p₁] ++ mid ++ [p₂] ++ post = prefix1 ++ (p₂ :: post) := by
    simp [prefix1, List.append_assoc]
  rw [hreassoc] at hEq
  have hlen : prefix1.length = pre.length + 1 + mid.length := by
    simp [prefix1, List.length_append]
    omega
  cases hpre : firstMatchFrom 0 prefix1 v with
  | some k =>
    have hres := firstMatchFrom_append_left (ys := p₂ :: post) hpre
    rw [hres] at hEq
    injection hEq with hk
    have hlt := firstMatchFrom_lt hpre
    omega
  | none =>
    rw [firstMatchFrom_none_append hpre] at hEq
    simp only [Nat.zero_add, hlen, firstMatchFrom] at hEq
    by_cases hp2 : patMatches p₂ v = true
    · have hp1 : patMatches p₁ v = true := hsub v hp2
      have hmem : p₁ ∈ prefix1 := by simp [prefix1]
      obtain ⟨k, hk, _⟩ := firstMatchFrom_lt_of_match (idx := 0) hmem hp1
      rw [hpre] at hk
      cases hk
    · simp only [hp2, Bool.false_eq_true, ↓reduceIte] at hEq
      have hge := firstMatchFrom_ge hEq
      omega

/-- **Theorem 2b: Maranget Matrix Redundancy Soundness** (`maranget_redundancy_never_reached`).
    If Maranget's usefulness checker reports `useful (prefixPats.map (fun q => [q])) [p] = false`,
    then arm `prefixPats.length` (pattern `p`) is dead/unreachable for every well-typed value `v`. -/
theorem maranget_redundancy_never_reached
    (prefixPats suffixPats : List Pat) (p : Pat)
    (hpre_wt : WellTypedPats prefixPats) (hp_wt : WellTypedPat p)
    (hdead : useful (prefixPats.map (fun q => [q])) [p] = false) :
    ∀ v : Val, WellTypedVal v →
      firstMatch (prefixPats ++ p :: suffixPats) v ≠ some prefixPats.length := by
  intro v hv hEq
  unfold firstMatch at hEq
  cases hpre : firstMatchFrom 0 prefixPats v with
  | some k =>
    have hres := firstMatchFrom_append_left (ys := p :: suffixPats) hpre
    rw [hres] at hEq
    injection hEq with hk
    have hlt := firstMatchFrom_lt hpre
    omega
  | none =>
    rw [firstMatchFrom_none_append hpre] at hEq
    simp only [Nat.zero_add, firstMatchFrom] at hEq
    by_cases hpv : patMatches p v = true
    · have hM := matrixWF_of_pats hpre_wt
      have hq : WellTypedPats [p] := by simp [WellTypedPats, isWellTypedPatList, hp_wt]
      have hvs : WellTypedVals [v] := by simp [WellTypedVals, isWellTypedValList, hv]
      have hm : patMatchesList [p] [v] = true := by simp [patMatchesList, hpv]
      obtain ⟨r, hr, hrm⟩ := useful_false_sound (prefixPats.map (fun q => [q])) [p] hM hq hdead [v] hvs hm
      rw [List.mem_map] at hr
      obtain ⟨q, hq_mem, rfl⟩ := hr
      simp only [patMatchesList, Bool.and_true] at hrm
      obtain ⟨k, hk, _⟩ := firstMatchFrom_lt_of_match (idx := 0) hq_mem hrm
      rw [hpre] at hk
      cases hk
    · simp only [hpv, Bool.false_eq_true, ↓reduceIte] at hEq
      have hge := firstMatchFrom_ge hEq
      omega

/-! ### Part 6: Decision Tree Compilation & Exact Equivalence with First-Match Scan -/

/-- Decision tree for compiled pattern matching:
    - `dFail`: match failure (unreachable for exhaustive pattern sets)
    - `dLeaf arm`: select arm index `arm`
    - `dSkip next`: drop a wildcard column on the value stack and continue with `next`
    - `dSwitch c0Branch c1Branch c2Branch`: switch on head constructor and push its sub-arguments -/
inductive DTree where
  | dFail
  | dLeaf (arm : Nat)
  | dSkip (next : DTree)
  | dSwitch (c0Branch c1Branch c2Branch : DTree)
  deriving Repr, DecidableEq

/-- Evaluate a decision tree against a stack of scrutinee values. -/
def evalDTree : DTree → List Val → Option Nat
  | .dFail, _ => none
  | .dLeaf arm, _ => some arm
  | .dSkip next, _ :: vs => evalDTree next vs
  | .dSkip _, [] => none
  | .dSwitch b0 b1 b2, .vCtor c args :: vs =>
      match c with
      | .c0 => evalDTree b0 (args ++ vs)
      | .c1 => evalDTree b1 (args ++ vs)
      | .c2 => evalDTree b2 (args ++ vs)
  | .dSwitch _ _ _, [] => none

/-- Evaluate a decision tree on a single top-level scrutinee value `v`. -/
def evalDTreeVal (t : DTree) (v : Val) : Option Nat :=
  evalDTree t [v]

/-- Clause matrix: pattern vectors paired with their original arm indices. -/
abbrev CMatrix := List (List Pat × Nat)

def cMatrixCtorCount : CMatrix → Nat
  | [] => 0
  | (r, _) :: rs => patListCtorCount r + cMatrixCtorCount rs

def cMatrixWidth : CMatrix → Nat
  | [] => 0
  | (r, _) :: _ => r.length

def CMatrixWF (w : Nat) (C : CMatrix) : Prop :=
  ∀ row ∈ C, row.1.length = w ∧ WellTypedPats row.1

def allWild : List Pat → Bool
  | [] => true
  | .pWild :: ps => allWild ps
  | .pCtor _ _ :: _ => false

def col0HasCtor : CMatrix → Bool
  | [] => false
  | (.pCtor _ _ :: _, _) :: _ => true
  | _ :: rs => col0HasCtor rs

def dropCol0C : CMatrix → CMatrix
  | [] => []
  | (_ :: ps, arm) :: rs => (ps, arm) :: dropCol0C rs
  | ([], arm) :: rs => ([], arm) :: dropCol0C rs

def specializeC (c : Ctor) : CMatrix → CMatrix
  | [] => []
  | (r, arm) :: rs =>
      match specializeRow c r with
      | some r' => (r', arm) :: specializeC c rs
      | none => specializeC c rs

/-- Linear first-match semantics on a clause matrix against a value vector. -/
def firstMatchC : CMatrix → List Val → Option Nat
  | [], _ => none
  | (ps, arm) :: rs, vs =>
      if patMatchesList ps vs then some arm else firstMatchC rs vs

/-! #### Termination & Well-Formedness Lemmas for `compileC` -/

theorem cMatrixCtorCount_specializeC_le (c : Ctor) (C : CMatrix) :
    cMatrixCtorCount (specializeC c C) ≤ cMatrixCtorCount C := by
  induction C with
  | nil => simp [specializeC, cMatrixCtorCount]
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    cases r with
    | nil =>
      simp only [specializeC, specializeRow, cMatrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [specializeC, specializeRow, cMatrixCtorCount, patListCtorCount, patCtorCount,
          patListCtorCount_append, patListCtorCount_replicate_wild]
        omega
      | pCtor c' sub =>
        by_cases h : c == c'
        · simp only [specializeC, specializeRow, h, ↓reduceIte, cMatrixCtorCount, patListCtorCount,
            patCtorCount, patListCtorCount_append]
          omega
        · simp only [specializeC, specializeRow, h, Bool.false_eq_true, ↓reduceIte,
            cMatrixCtorCount, patListCtorCount, patCtorCount]
          omega

theorem cMatrixCtorCount_specializeC_lt_of_col0HasCtor (c : Ctor) (C : CMatrix)
    (h : col0HasCtor C = true) :
    cMatrixCtorCount (specializeC c C) < cMatrixCtorCount C := by
  induction C with
  | nil => simp [col0HasCtor] at h
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    cases r with
    | nil =>
      simp [col0HasCtor] at h
      have hlt := ih h
      simp only [specializeC, specializeRow, cMatrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      cases p with
      | pWild =>
        simp [col0HasCtor] at h
        have hlt := ih h
        simp only [specializeC, specializeRow, cMatrixCtorCount, patListCtorCount, patCtorCount,
          patListCtorCount_append, patListCtorCount_replicate_wild]
        omega
      | pCtor c' sub =>
        have hle := cMatrixCtorCount_specializeC_le c rs
        by_cases heq : c == c'
        · simp only [specializeC, specializeRow, heq, ↓reduceIte, cMatrixCtorCount,
            patListCtorCount, patCtorCount, patListCtorCount_append]
          omega
        · simp only [specializeC, specializeRow, heq, Bool.false_eq_true, ↓reduceIte,
            cMatrixCtorCount, patListCtorCount, patCtorCount]
          omega

theorem cMatrixCtorCount_dropCol0C_le (C : CMatrix) :
    cMatrixCtorCount (dropCol0C C) ≤ cMatrixCtorCount C := by
  induction C with
  | nil => simp [dropCol0C, cMatrixCtorCount]
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    cases r with
    | nil =>
      simp only [dropCol0C, cMatrixCtorCount, patListCtorCount]
      omega
    | cons p ps =>
      simp only [dropCol0C, cMatrixCtorCount, patListCtorCount]
      omega

theorem cMatrixWF_specializeC {w : Nat} {C : CMatrix} (c : Ctor)
    (hC : CMatrixWF (w + 1) C) : CMatrixWF (c.arity + w) (specializeC c C) := by
  induction C with
  | nil =>
    intro row hrow
    simp [specializeC] at hrow
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    have hr0 := hC (r, arm) (List.Mem.head rs)
    have hrs : CMatrixWF (w + 1) rs := fun x hx => hC x (List.Mem.tail _ hx)
    have ih' := ih hrs
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      cases p with
      | pWild =>
        intro x hx
        simp only [specializeC, specializeRow, List.mem_cons] at hx
        rcases hx with rfl | hx
        · constructor
          · simp [List.length_append, List.length_replicate]
            have hlen := hr0.1
            simp at hlen
            omega
          · simp [WellTypedPats, isWellTypedPatList_append, isWellTypedPatList_replicate_wild]
            have hwt := hr0.2
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt
            exact hwt
        · exact ih' x hx
      | pCtor c' sub =>
        by_cases heq : c == c'
        · have hcc : c = c' := eq_of_beq heq
          subst hcc
          intro x hx
          simp only [specializeC, specializeRow, beq_self_eq_true, ↓reduceIte, List.mem_cons] at hx
          rcases hx with rfl | hx
          · have hwt := hr0.2
            simp [WellTypedPats, isWellTypedPatList, isWellTypedPat] at hwt
            have hlen := hr0.1
            simp at hlen
            constructor
            · simp [List.length_append]
              omega
            · simp [WellTypedPats, isWellTypedPatList_append, hwt.1.2, hwt.2]
          · exact ih' x hx
        · intro x hx
          simp only [specializeC, specializeRow, heq, Bool.false_eq_true, ↓reduceIte] at hx
          exact ih' x hx

theorem cMatrixWF_dropCol0C {w : Nat} {C : CMatrix}
    (hC : CMatrixWF (w + 1) C) : CMatrixWF w (dropCol0C C) := by
  induction C with
  | nil =>
    intro row hrow
    simp [dropCol0C] at hrow
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    have hr0 := hC (r, arm) (List.Mem.head rs)
    have hrs : CMatrixWF (w + 1) rs := fun x hx => hC x (List.Mem.tail _ hx)
    have ih' := ih hrs
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      intro x hx
      simp only [dropCol0C, List.mem_cons] at hx
      rcases hx with rfl | hx
      · constructor
        · have hlen := hr0.1
          simp at hlen
          exact hlen
        · have hwt := hr0.2
          simp [WellTypedPats, isWellTypedPatList] at hwt
          exact hwt.2
      · exact ih' x hx

/-- Maranget decision tree compiler on a clause matrix `C`.
    Terminates via well-founded lexicographic recursion on `(cMatrixCtorCount C, cMatrixWidth C)`. -/
def compileC (C : CMatrix) : DTree :=
  match C with
  | [] => .dFail
  | (ps, arm) :: rs =>
      if allWild ps then
        .dLeaf arm
      else if _h : col0HasCtor ((ps, arm) :: rs) then
        .dSwitch
          (compileC (specializeC .c0 ((ps, arm) :: rs)))
          (compileC (specializeC .c1 ((ps, arm) :: rs)))
          (compileC (specializeC .c2 ((ps, arm) :: rs)))
      else
        .dSkip (compileC (dropCol0C ((ps, arm) :: rs)))
termination_by (cMatrixCtorCount C, cMatrixWidth C)
decreasing_by
  · apply Prod.Lex.left
    exact cMatrixCtorCount_specializeC_lt_of_col0HasCtor .c0 ((ps, arm) :: rs) _h
  · apply Prod.Lex.left
    exact cMatrixCtorCount_specializeC_lt_of_col0HasCtor .c1 ((ps, arm) :: rs) _h
  · apply Prod.Lex.left
    exact cMatrixCtorCount_specializeC_lt_of_col0HasCtor .c2 ((ps, arm) :: rs) _h
  · have hle := cMatrixCtorCount_dropCol0C_le ((ps, arm) :: rs)
    by_cases hlt : cMatrixCtorCount (dropCol0C ((ps, arm) :: rs)) < cMatrixCtorCount ((ps, arm) :: rs)
    · apply Prod.Lex.left
      exact hlt
    · have hsame : cMatrixCtorCount (dropCol0C ((ps, arm) :: rs)) = cMatrixCtorCount ((ps, arm) :: rs) := by
        omega
      rw [hsame]
      apply Prod.Lex.right
      cases ps with
      | nil => simp [allWild] at *
      | cons p ps' =>
        simp [dropCol0C, cMatrixWidth]

/-- Index a pattern list into a 1-column clause matrix starting at `idx`. -/
def indexPats (idx : Nat) : List Pat → CMatrix
  | [] => []
  | p :: ps => ([p], idx) :: indexPats (idx + 1) ps

/-- Compile a pattern list into a Maranget decision tree. -/
def compileDTree (pats : List Pat) : DTree :=
  compileC (indexPats 0 pats)

/-! #### Semantic Equivalence Lemmas for `compileC` and `compileDTree` -/

theorem patMatchesList_of_allWild {ps : List Pat} {vs : List Val}
    (haw : allWild ps = true) (hlen : ps.length = vs.length) :
    patMatchesList ps vs = true := by
  induction ps generalizing vs with
  | nil =>
    cases vs with
    | nil => rfl
    | cons _ _ => simp at hlen
  | cons p ps ih =>
    cases p with
    | pCtor _ _ => simp [allWild] at haw
    | pWild =>
      cases vs with
      | nil => simp at hlen
      | cons v vs =>
        simp at hlen
        simp [allWild] at haw
        simp [patMatchesList, patMatches, ih haw hlen]

theorem firstMatchC_dropCol0C {w : Nat} {C : CMatrix} {v : Val} {vs : List Val}
    (hC : CMatrixWF (w + 1) C)
    (hno : col0HasCtor C = false) :
    firstMatchC C (v :: vs) = firstMatchC (dropCol0C C) vs := by
  induction C with
  | nil => rfl
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    have hr0 := hC (r, arm) (List.Mem.head rs)
    have hrs : CMatrixWF (w + 1) rs := fun x hx => hC x (List.Mem.tail _ hx)
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      cases p with
      | pCtor _ _ => simp [col0HasCtor] at hno
      | pWild =>
        simp [col0HasCtor] at hno
        simp only [firstMatchC, dropCol0C, patMatchesList, patMatches, Bool.true_and]
        by_cases hm : patMatchesList ps vs = true
        · simp [hm]
        · simp [hm, ih hrs hno]

theorem firstMatchC_specializeC {w : Nat} {C : CMatrix} {c : Ctor} {args vs : List Val}
    (hC : CMatrixWF (w + 1) C)
    (hargs : args.length = c.arity) :
    firstMatchC C (Val.vCtor c args :: vs) = firstMatchC (specializeC c C) (args ++ vs) := by
  induction C with
  | nil => rfl
  | cons row rs ih =>
    rcases row with ⟨r, arm⟩
    have hr0 := hC (r, arm) (List.Mem.head rs)
    have hrs : CMatrixWF (w + 1) rs := fun x hx => hC x (List.Mem.tail _ hx)
    cases r with
    | nil => simp at hr0
    | cons p ps =>
      cases p with
      | pWild =>
        simp only [firstMatchC, specializeC, specializeRow, patMatchesList, patMatches, Bool.true_and]
        rw [patMatchesList_append (by simp [List.length_replicate, hargs]),
          patMatchesList_replicate_wild hargs, Bool.true_and]
        by_cases hm : patMatchesList ps vs = true
        · simp [hm]
        · simp [hm, ih hrs]
      | pCtor c' sub =>
        by_cases heq : c == c'
        · have hcc : c = c' := eq_of_beq heq
          subst hcc
          have hwt := hr0.2
          simp only [WellTypedPats, isWellTypedPatList, isWellTypedPat, Bool.and_eq_true,
            beq_iff_eq] at hwt
          simp only [firstMatchC, specializeC, specializeRow, beq_self_eq_true, ↓reduceIte,
            patMatchesList, patMatches]
          rw [patMatchesList_append (by omega)]
          by_cases hm : (patMatchesList sub args && patMatchesList ps vs) = true
          · simp [hm]
          · simp [hm, ih hrs]
        · have hneq : (c' == c) = false := by
            cases h' : c' == c with
            | false => rfl
            | true =>
              have hcc : c' = c := eq_of_beq h'
              subst hcc
              simp at heq
          simp only [firstMatchC, specializeC, specializeRow, heq, hneq, Bool.false_eq_true,
            ↓reduceIte, patMatchesList, patMatches, Bool.false_and]
          exact ih hrs

/-- Core equivalence theorem for compiled clause matrices:
    `evalDTree (compileC C) vs = firstMatchC C vs` for all well-formed `C` and well-typed `vs`. -/
theorem compileC_equiv (C : CMatrix) (vs : List Val)
    (hC : CMatrixWF vs.length C) (hvs : WellTypedVals vs) :
    evalDTree (compileC C) vs = firstMatchC C vs := by
  match C with
  | [] =>
    rw [compileC]
    rfl
  | (ps, arm) :: rs =>
    rw [compileC]
    by_cases haw : allWild ps = true
    · simp only [haw, ↓reduceIte, evalDTree, firstMatchC]
      have hlen : ps.length = vs.length := (hC (ps, arm) (List.Mem.head rs)).1
      simp [patMatchesList_of_allWild haw hlen]
    · simp only [haw, Bool.false_eq_true, ↓reduceIte]
      have hps_nonempty : ps ≠ [] := by
        intro hnil
        subst hnil
        simp [allWild] at haw
      cases vs with
      | nil =>
        have hlen := (hC (ps, arm) (List.Mem.head rs)).1
        simp at hlen
        exact absurd hlen hps_nonempty
      | cons v vs' =>
        simp only [List.length_cons] at hC
        simp only [WellTypedVals, isWellTypedValList, Bool.and_eq_true] at hvs
        by_cases hcol : col0HasCtor ((ps, arm) :: rs) = true
        · simp only [hcol, ↓reduceDIte]
          cases v with
          | vCtor c args =>
            have hwtv := hvs.1
            simp only [isWellTypedVal, Bool.and_eq_true, beq_iff_eq] at hwtv
            have hC' : CMatrixWF (args ++ vs').length (specializeC c ((ps, arm) :: rs)) := by
              have h1 := cMatrixWF_specializeC c hC
              have hlen : (args ++ vs').length = c.arity + vs'.length := by
                simp [List.length_append, hwtv.1]
              rw [hlen]
              exact h1
            have hvs' : WellTypedVals (args ++ vs') := by
              simp [WellTypedVals, isWellTypedValList_append, hwtv.2, hvs.2]
            have hlt : cMatrixCtorCount (specializeC c ((ps, arm) :: rs)) <
                       cMatrixCtorCount ((ps, arm) :: rs) :=
              cMatrixCtorCount_specializeC_lt_of_col0HasCtor c ((ps, arm) :: rs) hcol
            have ih := compileC_equiv (specializeC c ((ps, arm) :: rs)) (args ++ vs') hC' hvs'
            rw [firstMatchC_specializeC hC hwtv.1]
            cases c <;> exact ih
        · simp only [hcol, Bool.false_eq_true, ↓reduceDIte, evalDTree]
          have hno : col0HasCtor ((ps, arm) :: rs) = false := by
            cases h : col0HasCtor ((ps, arm) :: rs)
            · rfl
            · exact absurd h hcol
          have hC' : CMatrixWF vs'.length (dropCol0C ((ps, arm) :: rs)) :=
            cMatrixWF_dropCol0C hC
          have ih := compileC_equiv (dropCol0C ((ps, arm) :: rs)) vs' hC' hvs.2
          rw [firstMatchC_dropCol0C hC hno]
          exact ih
termination_by (cMatrixCtorCount C, cMatrixWidth C)
decreasing_by
  · apply Prod.Lex.left
    exact hlt
  · have hle := cMatrixCtorCount_dropCol0C_le ((ps, arm) :: rs)
    by_cases hlt' : cMatrixCtorCount (dropCol0C ((ps, arm) :: rs)) < cMatrixCtorCount ((ps, arm) :: rs)
    · apply Prod.Lex.left
      exact hlt'
    · have hsame : cMatrixCtorCount (dropCol0C ((ps, arm) :: rs)) = cMatrixCtorCount ((ps, arm) :: rs) := by
        omega
      rw [hsame]
      apply Prod.Lex.right
      cases ps with
      | nil => exact absurd rfl hps_nonempty
      | cons p ps' => simp [dropCol0C, cMatrixWidth]

theorem cMatrixWF_indexPats {idx : Nat} {pats : List Pat} (hwt : WellTypedPats pats) :
    CMatrixWF 1 (indexPats idx pats) := by
  induction pats generalizing idx with
  | nil =>
    intro row hrow
    simp [indexPats] at hrow
  | cons p ps ih =>
    simp only [WellTypedPats, isWellTypedPatList, Bool.and_eq_true] at hwt
    intro row hrow
    simp only [indexPats, List.mem_cons] at hrow
    rcases hrow with rfl | hrow
    · exact ⟨rfl, by simp [WellTypedPats, isWellTypedPatList, hwt.1]⟩
    · exact ih hwt.2 row hrow

theorem firstMatchC_indexPats (idx : Nat) (pats : List Pat) (v : Val) :
    firstMatchC (indexPats idx pats) [v] = firstMatchFrom idx pats v := by
  induction pats generalizing idx with
  | nil => rfl
  | cons p ps ih =>
    simp only [indexPats, firstMatchC, firstMatchFrom, patMatchesList, Bool.and_true]
    by_cases hm : patMatches p v = true
    · simp [hm]
    · simp [hm, ih (idx + 1)]

/-- **Theorem 3: Decision Tree Compilation Equivalence** (`dtree_compilation_equiv`).
    Compiling any well-typed pattern list `pats` via `compileDTree` produces a decision tree
    that evaluates to the EXACT same selected arm index as linear first-match scan
    on every well-typed value `v : Val`. -/
theorem dtree_compilation_equiv (pats : List Pat)
    (hwt : WellTypedPats pats) :
    ∀ v : Val, WellTypedVal v →
      evalDTreeVal (compileDTree pats) v = firstMatch pats v := by
  intro v hv
  unfold evalDTreeVal compileDTree firstMatch
  have hC : CMatrixWF [v].length (indexPats 0 pats) := cMatrixWF_indexPats hwt
  have hvs : WellTypedVals [v] := by simp [WellTypedVals, isWellTypedValList, hv]
  rw [compileC_equiv (indexPats 0 pats) [v] hC hvs]
  exact firstMatchC_indexPats 0 pats v

/-- **Corollary: Exhaustive Compiled Decision Trees Never Fail** (`dtree_exhaustive_never_fails`).
    If `isExhaustive pats = true`, then `evalDTreeVal (compileDTree pats) v` returns `some arm`
    (never `none` / `dFail`) for every well-typed value `v : Val`. -/
theorem dtree_exhaustive_never_fails (pats : List Pat)
    (hexh : isExhaustive pats = true) :
    ∀ v : Val, WellTypedVal v → ∃ arm, evalDTreeVal (compileDTree pats) v = some arm := by
  intro v hv
  have hwt : WellTypedPats pats := by
    simp only [isExhaustive, Bool.and_eq_true] at hexh
    exact hexh.1
  rw [dtree_compilation_equiv pats hwt v hv]
  obtain ⟨p, hp, hm⟩ := maranget_exhaustiveness_sound pats hexh v hv
  obtain ⟨k, hk, _⟩ := firstMatchFrom_lt_of_match (idx := 0) hp hm
  exact ⟨k, hk⟩

/-! ### Part 7: Executable Sanity Checks (Nested Exhaustiveness, Redundancy, & Compilation) -/

private def sampleExhaustivePats : List Pat :=
  [ .pCtor .c0 []
  , .pCtor .c1 [.pCtor .c0 []]
  , .pCtor .c1 [.pCtor .c1 [.pWild]]
  , .pCtor .c1 [.pCtor .c2 [.pWild, .pWild]]
  , .pCtor .c2 [.pWild, .pCtor .c0 []]
  , .pCtor .c2 [.pWild, .pWild]
  ]

private def sampleIncompletePats : List Pat :=
  [ .pCtor .c0 []
  , .pCtor .c1 [.pCtor .c0 []]
  , .pCtor .c2 [.pWild, .pWild]
  ]

example :
    firstMatch sampleExhaustivePats
      (.vCtor .c2 [.vCtor .c1 [.vCtor .c0 []], .vCtor .c0 []]) = some 4 := by rfl

example :
    evalDTreeVal (compileDTree sampleExhaustivePats)
      (.vCtor .c2 [.vCtor .c1 [.vCtor .c0 []], .vCtor .c0 []]) = some 4 := by
  rw [dtree_compilation_equiv sampleExhaustivePats (by rfl) _ (by rfl)]
  rfl

end Gift28

/-! ### Part 8: Axiom Verification (`#print axioms`) -/

#print axioms Gift28.useful_false_sound
#print axioms Gift28.useful_true_complete
#print axioms Gift28.maranget_exhaustiveness_sound
#print axioms Gift28.maranget_exhaustiveness_complete
#print axioms Gift28.redundant_arm_never_reached
#print axioms Gift28.maranget_redundancy_never_reached
#print axioms Gift28.compileC_equiv
#print axioms Gift28.dtree_compilation_equiv
#print axioms Gift28.dtree_exhaustive_never_fails
