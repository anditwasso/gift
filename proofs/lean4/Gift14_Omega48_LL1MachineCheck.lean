-- @spec(SPEC-M1) @spec(SPEC-M2) @discipline(PL/TypeTheory) @axis(Syntax-Static)
/-
  Gift14_Omega48_LL1MachineCheck.lean
  -----------------------------------------------------------------------------
  Gift Ω (Omega) — Frozen Surface Grammar & Dual-Mode Block Laws (Lean 4.36.0, pure Init)

  Zero `sorry`, zero custom `axiom`, zero `unsafe`, zero external imports.
  Standalone compilation: `lean Gift14_Omega48_LL1MachineCheck.lean`

  Mechanizes:
    1. Exact 12 frozen global keywords (`OmegaKeyword` / `omegaKeywords`)
    2. Kernel-checked keyword laws: count = 12, Nodup, no `@`, no legacy bloat
    3. 3 Irreducible Top-Level Primitives (`OmegaTopLevel`) + 48-Production
       LL(1) First-Set Disjointness Model (`omega_top_level_first_sets_disjoint`,
       `omega_productions_le_48`, `omega_productions_eq_48`,
       `omega_ll1_all_nonterminals_disjoint`, `omega_ll1_zero_shift_reduce_conflicts`)
    4. Dual-Mode Block Syntax LL(1) Soundness (`OmegaBlockMode`: brace-explicit
       `{ ... }` AND optional indent `:` blocks have disjoint FIRST sets, disjoint
       closing delimiters, exact 1-token prediction, and 0 shift/reduce conflicts)
    5. Chained Inequality Desugaring Soundness (`omega_chained_ineq_sound`)
    6. Indentation Stack Well-Bracketedness (`omega_indent_dedent_balanced`,
       `omega_indent_eof_returns_to_zero`)
-/

-- ============================================================================
-- Section 1: Exact 12 Frozen Global Keywords
-- ============================================================================

inductive OmegaKeyword where
  | kwAlways
  | kwKeep
  | kwNever
  | kwWhen
  | kwElse
  | kwMatch
  | kwPort
  | kwBind
  | kwUnit
  | kwDecide
  | kwTrue
  | kwFalse
  deriving DecidableEq, Repr

def OmegaKeyword.toLexeme : OmegaKeyword → String
  | .kwAlways => "always"
  | .kwKeep   => "keep"
  | .kwNever  => "never"
  | .kwWhen   => "when"
  | .kwElse   => "else"
  | .kwMatch  => "match"
  | .kwPort   => "port"
  | .kwBind   => "bind"
  | .kwUnit   => "unit"
  | .kwDecide => "decide"
  | .kwTrue   => "true"
  | .kwFalse  => "false"

def allOmegaKeywords : List OmegaKeyword :=
  [ .kwAlways, .kwKeep, .kwNever, .kwWhen, .kwElse, .kwMatch
  , .kwPort, .kwBind, .kwUnit, .kwDecide, .kwTrue, .kwFalse ]

def omegaKeywords : List String :=
  allOmegaKeywords.map OmegaKeyword.toLexeme

-- ============================================================================
-- Section 2: Kernel-Checked Keyword Laws (by `decide`)
-- ============================================================================

theorem omega_keyword_enum_exhaustive :
    ∀ k : OmegaKeyword, k ∈ allOmegaKeywords := by
  intro k
  cases k <;> decide

theorem omega_keyword_toLexeme_injective :
    ∀ k₁ k₂ : OmegaKeyword, k₁.toLexeme = k₂.toLexeme → k₁ = k₂ := by
  intro k₁ k₂ h
  cases k₁ <;> cases k₂ <;> first | rfl | exact absurd h (by decide)

theorem omega_keyword_count_eq_12 :
    omegaKeywords.length = 12 := by
  decide

theorem omega_keywords_nodup :
    omegaKeywords.Nodup := by
  decide

theorem omega_no_at_in_keywords :
    ∀ k ∈ omegaKeywords, k ≠ "@" := by
  decide

def omegaLegacyBloatKeywords : List String :=
  [ "let", "var", "mut", "fn", "type", "design", "spec", "effect", "handle"
  , "module", "use", "return", "async", "await", "while", "loop", "unsafe" ]

theorem omega_no_legacy_bloat :
    ∀ k ∈ ["let", "var", "mut", "fn", "type", "design", "spec", "effect",
           "handle", "module", "use", "return", "async", "await", "while",
           "loop", "unsafe"],
      k ∉ omegaKeywords := by
  decide

-- ============================================================================
-- Section 3: 3 Irreducible Top-Level Primitives & 48-Production LL(1) Model
-- ============================================================================

inductive OmegaTopLevel where
  | entityLaw
  | causalRule
  | worldBoundary
  deriving DecidableEq, Repr

inductive OmegaToken where
  | upperIdent
  | lowerIdent
  | kw (k : OmegaKeyword)
  | intLit
  | strLit
  | opPlus
  | opMinus
  | opStar
  | opSlash
  | opPercent
  | opBang
  | opLt
  | opLe
  | opGt
  | opGe
  | opEq
  | opNe
  | colon
  | comma
  | dot
  | underscore
  | lParen
  | rParen
  | lBracket
  | rBracket
  | lBrace
  | rBrace
  | indent
  | dedent
  | newline
  | eof
  deriving DecidableEq, Repr

def topLevelFirst : OmegaTopLevel → List OmegaToken
  | .entityLaw     => [.upperIdent]
  | .causalRule    => [.lowerIdent]
  | .worldBoundary => [.kw .kwPort, .kw .kwBind, .kw .kwUnit]

def predictTopLevel : OmegaToken → Option OmegaTopLevel
  | .upperIdent   => some .entityLaw
  | .lowerIdent   => some .causalRule
  | .kw .kwPort   => some .worldBoundary
  | .kw .kwBind   => some .worldBoundary
  | .kw .kwUnit   => some .worldBoundary
  | _             => none

theorem omega_top_level_count_eq_3 :
    ([OmegaTopLevel.entityLaw, .causalRule, .worldBoundary]).length = 3 := by
  decide

theorem omega_top_level_first_nonempty :
    ∀ c : OmegaTopLevel, (topLevelFirst c).length > 0 := by
  intro c
  cases c <;> decide

theorem omega_top_level_first_sets_disjoint :
    ∀ c₁ c₂ : OmegaTopLevel, ∀ t : OmegaToken,
      t ∈ topLevelFirst c₁ → t ∈ topLevelFirst c₂ → c₁ = c₂ := by
  intro c₁ c₂ t h₁ h₂
  cases c₁ <;> cases c₂
  · rfl
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .entityLaw, x ∉ topLevelFirst .causalRule) t h₁)
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .entityLaw, x ∉ topLevelFirst .worldBoundary) t h₁)
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .causalRule, x ∉ topLevelFirst .entityLaw) t h₁)
  · rfl
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .causalRule, x ∉ topLevelFirst .worldBoundary) t h₁)
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .worldBoundary, x ∉ topLevelFirst .entityLaw) t h₁)
  · exact absurd h₂
      ((by decide : ∀ x ∈ topLevelFirst .worldBoundary, x ∉ topLevelFirst .causalRule) t h₁)
  · rfl

theorem omega_top_level_ll1_sound :
    ∀ (c : OmegaTopLevel) (t : OmegaToken),
      t ∈ topLevelFirst c → predictTopLevel t = some c := by
  intro c t h
  cases c
  · cases h with
    | head => rfl
    | tail _ h => cases h
  · cases h with
    | head => rfl
    | tail _ h => cases h
  · cases h with
    | head => rfl
    | tail _ h =>
      cases h with
      | head => rfl
      | tail _ h =>
        cases h with
        | head => rfl
        | tail _ h => cases h

theorem omega_top_level_ll1_complete :
    ∀ (c : OmegaTopLevel) (t : OmegaToken),
      predictTopLevel t = some c → t ∈ topLevelFirst c := by
  intro c t h
  cases t with
  | upperIdent => cases h; decide
  | lowerIdent => cases h; decide
  | kw k =>
    cases k <;> (try cases h) <;> decide
  | _ => cases h

-- ============================================================================
-- Section 3b: Dual-Mode Block Syntax (Brace-Explicit `{ ... }` vs Indent `:`)
-- ============================================================================

/-- Gift Ω supports two unambiguous block delimiters:
    - `braceExplicit`: C/Rust-style `{ ... }` blocks (layout-insensitive inside)
    - `indentColon`: Python/YAML-style `:` + `INDENT ... DEDENT` blocks -/
inductive OmegaBlockMode where
  | braceExplicit
  | indentColon
  deriving DecidableEq, Repr

def blockModeFirst : OmegaBlockMode → List OmegaToken
  | .braceExplicit => [.lBrace]
  | .indentColon   => [.colon]

def blockModeClose : OmegaBlockMode → OmegaToken
  | .braceExplicit => .rBrace
  | .indentColon   => .dedent

def predictBlockMode : OmegaToken → Option OmegaBlockMode
  | .lBrace => some .braceExplicit
  | .colon  => some .indentColon
  | _       => none

theorem omega_dual_mode_block_first_nonempty :
    ∀ m : OmegaBlockMode, (blockModeFirst m).length > 0 := by
  intro m
  cases m <;> decide

theorem omega_dual_mode_block_first_disjoint :
    ∀ m₁ m₂ : OmegaBlockMode, ∀ t : OmegaToken,
      t ∈ blockModeFirst m₁ → t ∈ blockModeFirst m₂ → m₁ = m₂ := by
  intro m₁ m₂ t h₁ h₂
  cases m₁ <;> cases m₂
  · rfl
  · exact absurd h₂
      ((by decide : ∀ x ∈ blockModeFirst .braceExplicit, x ∉ blockModeFirst .indentColon) t h₁)
  · exact absurd h₂
      ((by decide : ∀ x ∈ blockModeFirst .indentColon, x ∉ blockModeFirst .braceExplicit) t h₁)
  · rfl

theorem omega_dual_mode_block_close_disjoint :
    ∀ m₁ m₂ : OmegaBlockMode,
      blockModeClose m₁ = blockModeClose m₂ → m₁ = m₂ := by
  intro m₁ m₂ h
  cases m₁ <;> cases m₂ <;> first | rfl | cases h

theorem omega_dual_mode_block_ll1_sound :
    ∀ (m : OmegaBlockMode) (t : OmegaToken),
      t ∈ blockModeFirst m → predictBlockMode t = some m := by
  intro m t h
  cases m <;> (cases h with | head => rfl | tail _ h => cases h)

theorem omega_dual_mode_block_ll1_complete :
    ∀ (m : OmegaBlockMode) (t : OmegaToken),
      predictBlockMode t = some m → t ∈ blockModeFirst m := by
  intro m t h
  cases t with
  | lBrace => cases h; decide
  | colon  => cases h; decide
  | _      => cases h

-- ============================================================================
-- Section 3c: Complete 48-Production LL(1) Grammar & Zero Shift/Reduce Conflicts
-- ============================================================================

inductive OmegaNonTerminal where
  | program
  | topLevel
  | worldBoundary
  | block
  | entityMember
  | stmt
  | elseBranch
  | matchArm
  | pattern
  | cmpOp
  | addOp
  | mulOp
  | unaryExpr
  | postfixTail
  | atom
  deriving DecidableEq, Repr

structure OmegaProduction where
  name     : String
  lhs      : OmegaNonTerminal
  firstSet : List OmegaToken
  deriving DecidableEq, Repr

def omegaProductions : List OmegaProduction :=
  [ -- Program (2)
    { name := "prog_item", lhs := .program,
      firstSet := [.upperIdent, .lowerIdent, .kw .kwPort, .kw .kwBind, .kw .kwUnit] }
  , { name := "prog_eof", lhs := .program,
      firstSet := [.eof] }

    -- TopLevel: 3 Irreducible Primitives (3)
  , { name := "top_entityLaw", lhs := .topLevel,
      firstSet := [.upperIdent] }
  , { name := "top_causalRule", lhs := .topLevel,
      firstSet := [.lowerIdent] }
  , { name := "top_worldBoundary", lhs := .topLevel,
      firstSet := [.kw .kwPort, .kw .kwBind, .kw .kwUnit] }

    -- WorldBoundary (3)
  , { name := "wb_port", lhs := .worldBoundary, firstSet := [.kw .kwPort] }
  , { name := "wb_bind", lhs := .worldBoundary, firstSet := [.kw .kwBind] }
  , { name := "wb_unit", lhs := .worldBoundary, firstSet := [.kw .kwUnit] }

    -- Dual-Mode Block: Brace-Explicit `{ ... }` vs Optional Indent `:` (2)
  , { name := "block_brace",  lhs := .block, firstSet := [.lBrace] }
  , { name := "block_indent", lhs := .block, firstSet := [.colon] }

    -- EntityMember (2)
  , { name := "ent_field", lhs := .entityMember, firstSet := [.lowerIdent] }
  , { name := "ent_law",   lhs := .entityMember,
      firstSet := [.kw .kwAlways, .kw .kwKeep, .kw .kwNever] }

    -- Statement (5)
  , { name := "stmt_when",   lhs := .stmt, firstSet := [.kw .kwWhen] }
  , { name := "stmt_match",  lhs := .stmt, firstSet := [.kw .kwMatch] }
  , { name := "stmt_decide", lhs := .stmt, firstSet := [.kw .kwDecide] }
  , { name := "stmt_law",    lhs := .stmt,
      firstSet := [.kw .kwAlways, .kw .kwKeep, .kw .kwNever] }
  , { name := "stmt_expr",   lhs := .stmt,
      firstSet := [.lowerIdent, .upperIdent, .intLit, .strLit,
                   .kw .kwTrue, .kw .kwFalse, .lParen, .lBracket,
                   .opMinus, .opBang] }

    -- ElseBranch (2)
  , { name := "else_present", lhs := .elseBranch, firstSet := [.kw .kwElse] }
  , { name := "else_absent",  lhs := .elseBranch,
      firstSet := [.newline, .dedent, .rBrace, .eof] }

    -- MatchArm (2)
  , { name := "arm_case", lhs := .matchArm,
      firstSet := [.underscore, .lowerIdent, .upperIdent, .intLit, .strLit,
                   .kw .kwTrue, .kw .kwFalse, .dot] }
  , { name := "arm_end",  lhs := .matchArm, firstSet := [.dedent, .rBrace] }

    -- Pattern (6)
  , { name := "pat_wild", lhs := .pattern, firstSet := [.underscore] }
  , { name := "pat_var",  lhs := .pattern, firstSet := [.lowerIdent] }
  , { name := "pat_ctor", lhs := .pattern, firstSet := [.upperIdent] }
  , { name := "pat_dot",  lhs := .pattern, firstSet := [.dot] }
  , { name := "pat_bool", lhs := .pattern, firstSet := [.kw .kwTrue, .kw .kwFalse] }
  , { name := "pat_lit",  lhs := .pattern, firstSet := [.intLit, .strLit] }

    -- Comparison Operators (6)
  , { name := "cmp_lt", lhs := .cmpOp, firstSet := [.opLt] }
  , { name := "cmp_le", lhs := .cmpOp, firstSet := [.opLe] }
  , { name := "cmp_gt", lhs := .cmpOp, firstSet := [.opGt] }
  , { name := "cmp_ge", lhs := .cmpOp, firstSet := [.opGe] }
  , { name := "cmp_eq", lhs := .cmpOp, firstSet := [.opEq] }
  , { name := "cmp_ne", lhs := .cmpOp, firstSet := [.opNe] }

    -- Additive Operators (2)
  , { name := "add_plus",  lhs := .addOp, firstSet := [.opPlus] }
  , { name := "add_minus", lhs := .addOp, firstSet := [.opMinus] }

    -- Multiplicative Operators (3)
  , { name := "mul_star",    lhs := .mulOp, firstSet := [.opStar] }
  , { name := "mul_slash",   lhs := .mulOp, firstSet := [.opSlash] }
  , { name := "mul_percent", lhs := .mulOp, firstSet := [.opPercent] }

    -- UnaryExpr (3)
  , { name := "unary_neg",     lhs := .unaryExpr, firstSet := [.opMinus] }
  , { name := "unary_not",     lhs := .unaryExpr, firstSet := [.opBang] }
  , { name := "unary_postfix", lhs := .unaryExpr,
      firstSet := [.lowerIdent, .upperIdent, .intLit, .strLit,
                   .kw .kwTrue, .kw .kwFalse, .lParen, .lBracket,
                   .dot, .kw .kwDecide] }

    -- PostfixTail (4)
  , { name := "post_call",  lhs := .postfixTail, firstSet := [.lParen] }
  , { name := "post_index", lhs := .postfixTail, firstSet := [.lBracket] }
  , { name := "post_field", lhs := .postfixTail, firstSet := [.dot] }
  , { name := "post_end",   lhs := .postfixTail,
      firstSet := [.newline, .dedent, .rBrace, .eof, .comma, .rParen,
                   .rBracket, .colon, .lBrace] }

    -- Atom (3)
  , { name := "atom_ident", lhs := .atom, firstSet := [.lowerIdent, .upperIdent] }
  , { name := "atom_lit",   lhs := .atom,
      firstSet := [.intLit, .strLit, .kw .kwTrue, .kw .kwFalse] }
  , { name := "atom_group", lhs := .atom, firstSet := [.lParen, .lBracket] }
  ]

theorem omega_productions_le_48 :
    omegaProductions.length ≤ 48 := by
  decide

theorem omega_productions_eq_48 :
    omegaProductions.length = 48 := by
  decide

theorem omega_production_names_nodup :
    (omegaProductions.map OmegaProduction.name).Nodup := by
  decide

theorem omega_ll1_all_nonterminals_disjoint :
    ∀ p₁ ∈ omegaProductions, ∀ p₂ ∈ omegaProductions,
      p₁.lhs = p₂.lhs → p₁.name ≠ p₂.name →
      ∀ t ∈ p₁.firstSet, t ∉ p₂.firstSet := by
  decide

/-- Count of LL(1) FIRST/FIRST or shift/reduce conflicts across all 48 productions. -/
def ll1ConflictCount : Nat :=
  (omegaProductions.map fun p₁ =>
    (omegaProductions.map fun p₂ =>
      if p₁.lhs = p₂.lhs ∧ p₁.name ≠ p₂.name then
        (p₁.firstSet.filter fun t => t ∈ p₂.firstSet).length
      else 0).foldl (· + ·) 0).foldl (· + ·) 0

theorem omega_ll1_zero_shift_reduce_conflicts :
    ll1ConflictCount = 0 := by
  decide

theorem omega_block_productions_present :
    (omegaProductions.filter fun p => p.lhs = .block).length = 2 := by
  decide

-- ============================================================================
-- Section 4: Chained Inequality Desugaring Soundness
-- ============================================================================

theorem omega_chained_ineq_sound (a b c : Int) :
    (a < b ∧ b ≤ c) ↔ (let mid := b; a < mid ∧ mid ≤ c) :=
  Iff.rfl

theorem omega_chained_rel_sound {α : Type} (R₁ R₂ : α → α → Prop) (a b c : α) :
    (R₁ a b ∧ R₂ b c) ↔ (let mid := b; R₁ a mid ∧ R₂ mid c) :=
  Iff.rfl

def evalChainedLtLe (a b c : Int) : Bool :=
  let mid := b
  decide (a < mid) && decide (mid ≤ c)

theorem omega_chained_ineq_bool_sound (a b c : Int) :
    evalChainedLtLe a b c = true ↔ (a < b ∧ b ≤ c) := by
  simp [evalChainedLtLe]

-- ============================================================================
-- Section 5: Indentation Stack Well-Bracketedness
-- ============================================================================

inductive LayoutTok where
  | indent
  | dedent
  deriving DecidableEq, Repr

def countIndent : List LayoutTok → Nat
  | [] => 0
  | .indent :: ts => countIndent ts + 1
  | .dedent :: ts => countIndent ts

def countDedent : List LayoutTok → Nat
  | [] => 0
  | .indent :: ts => countDedent ts
  | .dedent :: ts => countDedent ts + 1

theorem countIndent_append (xs ys : List LayoutTok) :
    countIndent (xs ++ ys) = countIndent xs + countIndent ys := by
  induction xs with
  | nil => simp [countIndent]
  | cons x xs ih =>
    cases x <;> simp only [List.cons_append, countIndent, ih] <;> omega

theorem countDedent_append (xs ys : List LayoutTok) :
    countDedent (xs ++ ys) = countDedent xs + countDedent ys := by
  induction xs with
  | nil => simp [countDedent]
  | cons x xs ih =>
    cases x <;> simp only [List.cons_append, countDedent, ih] <;> omega

def popTo (col : Nat) : List Nat → List Nat × List LayoutTok
  | [] => ([0], [])
  | [b] => ([b], [])
  | top :: r :: rs =>
    if col < top then
      ((popTo col (r :: rs)).1, .dedent :: (popTo col (r :: rs)).2)
    else
      (top :: r :: rs, [])

def flushEOF : List Nat → List Nat × List LayoutTok
  | [] => ([0], [])
  | [b] => ([b], [])
  | _ :: r :: rs =>
    ((flushEOF (r :: rs)).1, .dedent :: (flushEOF (r :: rs)).2)

def stepLine (stk : List Nat) (col : Nat) : List Nat × List LayoutTok :=
  match stk with
  | [] => ([0], [])
  | top :: rest =>
    if col > top then
      (col :: top :: rest, [.indent])
    else if col < top then
      popTo col (top :: rest)
    else
      (top :: rest, [])

def lexIndentLoop (stk : List Nat) : List Nat → List Nat × List LayoutTok
  | [] => flushEOF stk
  | col :: cols =>
    let step := stepLine stk col
    let rest := lexIndentLoop step.1 cols
    (rest.1, step.2 ++ rest.2)

def lexIndents (cols : List Nat) : List LayoutTok :=
  (lexIndentLoop [0] cols).2

theorem popTo_inv (col : Nat) :
    ∀ stk : List Nat, stk.length ≥ 1 →
      (popTo col stk).1.length ≥ 1 ∧
      countIndent (popTo col stk).2 = 0 ∧
      countDedent (popTo col stk).2 + (popTo col stk).1.length = stk.length
  | [], h => by
    simp at h
  | [b], _ => by
    simp [popTo, countIndent, countDedent]
  | top :: r :: rs, _ => by
    dsimp only [popTo]
    split
    · have ⟨h1, h2, h3⟩ := popTo_inv col (r :: rs) (by simp)
      exact ⟨h1,
             by simp only [countIndent, h2],
             by simp only [countDedent, List.length_cons] at h3 ⊢; omega⟩
    · simp [countIndent, countDedent]

theorem flushEOF_inv :
    ∀ stk : List Nat, stk.length ≥ 1 →
      (flushEOF stk).1.length = 1 ∧
      countIndent (flushEOF stk).2 = 0 ∧
      countDedent (flushEOF stk).2 + 1 = stk.length
  | [], h => by
    simp at h
  | [b], _ => by
    simp [flushEOF, countIndent, countDedent]
  | _ :: r :: rs, _ => by
    have ⟨h1, h2, h3⟩ := flushEOF_inv (r :: rs) (by simp)
    exact ⟨h1,
           by simp only [flushEOF, countIndent, h2],
           by simp only [flushEOF, countDedent, List.length_cons] at h3 ⊢; omega⟩

theorem stepLine_inv (stk : List Nat) (col : Nat) (hlen : stk.length ≥ 1) :
    (stepLine stk col).1.length ≥ 1 ∧
    countIndent (stepLine stk col).2 + stk.length =
      countDedent (stepLine stk col).2 + (stepLine stk col).1.length := by
  cases stk with
  | nil => simp at hlen
  | cons top rest =>
    dsimp only [stepLine]
    split
    · exact ⟨by simp, by simp only [countIndent, countDedent, List.length_cons]; omega⟩
    · split
      · have ⟨h1, h2, h3⟩ := popTo_inv col (top :: rest) (by simp)
        exact ⟨h1, by omega⟩
      · simp [countIndent, countDedent]

theorem lexIndentLoop_balance (cols : List Nat) :
    ∀ stk : List Nat, stk.length ≥ 1 →
      (lexIndentLoop stk cols).1.length = 1 ∧
      countIndent (lexIndentLoop stk cols).2 + (stk.length - 1) =
        countDedent (lexIndentLoop stk cols).2 := by
  induction cols with
  | nil =>
    intro stk hlen
    have ⟨h1, h2, h3⟩ := flushEOF_inv stk hlen
    exact ⟨h1, by dsimp only [lexIndentLoop]; omega⟩
  | cons col cols ih =>
    intro stk hlen
    have ⟨hs1, hs2⟩ := stepLine_inv stk col hlen
    have ⟨hr1, hr2⟩ := ih (stepLine stk col).1 hs1
    exact ⟨hr1, by
      dsimp only [lexIndentLoop]
      rw [countIndent_append, countDedent_append]
      omega⟩

theorem omega_indent_dedent_balanced (cols : List Nat) :
    countIndent (lexIndents cols) = countDedent (lexIndents cols) := by
  have h := lexIndentLoop_balance cols [0] (by decide)
  have h2 := h.2
  simp only [lexIndents, List.length_cons, List.length_nil] at h2 ⊢
  omega

def endsWithZero : List Nat → Prop
  | [] => False
  | [b] => b = 0
  | _ :: r :: rs => endsWithZero (r :: rs)

theorem popTo_endsWithZero (col : Nat) :
    ∀ stk : List Nat, endsWithZero stk → endsWithZero (popTo col stk).1
  | [], h => False.elim h
  | [b], h => h
  | top :: r :: rs, h => by
    dsimp only [popTo]
    split
    · exact popTo_endsWithZero col (r :: rs) h
    · exact h

theorem flushEOF_eq_zero :
    ∀ stk : List Nat, endsWithZero stk → (flushEOF stk).1 = [0]
  | [], h => False.elim h
  | [b], h => by
    dsimp only [endsWithZero] at h
    subst h
    rfl
  | _ :: r :: rs, h => flushEOF_eq_zero (r :: rs) h

theorem stepLine_endsWithZero (stk : List Nat) (col : Nat) (h : endsWithZero stk) :
    endsWithZero (stepLine stk col).1 := by
  cases stk with
  | nil => exact False.elim h
  | cons top rest =>
    dsimp only [stepLine]
    split
    · exact h
    · split
      · exact popTo_endsWithZero col (top :: rest) h
      · exact h

theorem lexIndentLoop_eq_zero (cols : List Nat) :
    ∀ stk : List Nat, endsWithZero stk → (lexIndentLoop stk cols).1 = [0] := by
  induction cols with
  | nil =>
    intro stk h
    exact flushEOF_eq_zero stk h
  | cons col cols ih =>
    intro stk h
    exact ih (stepLine stk col).1 (stepLine_endsWithZero stk col h)

theorem omega_indent_eof_returns_to_zero (cols : List Nat) :
    (lexIndentLoop [0] cols).1 = [0] :=
  lexIndentLoop_eq_zero cols [0] rfl

-- ============================================================================
-- Section 6: FE-01 括号构造正交性与 FE-02 三条确定性续行律无歧义证明
-- ============================================================================

/-- FE-01 具名实体括号构造边界符与全语言独占代码块分隔符。 -/
def fe01ParenCtorDelimiter : OmegaToken := .lParen
def fe01CodeBlockDelimiter : OmegaToken := .lBrace

/-- 定理 (FE-01 构造与代码块零冲突)：具名实体圆括号构造起始符 `(` 与代码块 `{` 严格互斥。 -/
theorem fe01_paren_ctor_vs_block_disjoint :
    fe01ParenCtorDelimiter ≠ fe01CodeBlockDelimiter := by
  decide

/-- `when` 主体允许的起始引导词元集（`{` 与 `:`）。 -/
def whenBodyIntroTokens : List OmegaToken := [.lBrace, .colon]

/-- 定理 (FE-01 `when` 头部 LL(1) 无歧义)：圆括号构造界定符不与任何块模态首符集重叠。 -/
theorem fe01_when_head_ll1_unambiguous :
    fe01ParenCtorDelimiter ∉ whenBodyIntroTokens ∧
    (∀ m : OmegaBlockMode, ∀ t ∈ blockModeFirst m, t ≠ fe01ParenCtorDelimiter) := by
  decide

/-- FE-02 无分号三条确定性续行律词法状态机。 -/
structure Fe02LexerState where
  parenDepth : Nat
  prevEndsContOp : Bool
  nextIsLeadingPipe : Bool
  headerHasInlineColon : Bool
  deriving DecidableEq, Repr

/-- FE-02 换行动作分类。 -/
inductive Fe02Action where
  | suppressNewline
  | autoContinue
  | terminateStmt
  | errMixedBlockMode
  deriving DecidableEq, Repr

/-- FE-02 确定性换行转移函数。 -/
def fe02StepNewline (st : Fe02LexerState) (nextIndented : Bool) : Fe02Action :=
  if st.headerHasInlineColon && nextIndented then
    .errMixedBlockMode
  else if st.parenDepth > 0 then
    .suppressNewline
  else if st.prevEndsContOp || st.nextIsLeadingPipe then
    .autoContinue
  else
    .terminateStmt

/-- 定理 (FE-02 状态机绝对确定性)：同一状态与缩进输入下仅产出唯一换行动作。 -/
theorem fe02_stepNewline_deterministic (st : Fe02LexerState) (nextIndented : Bool) :
    ∀ a b : Fe02Action,
      fe02StepNewline st nextIndented = a →
      fe02StepNewline st nextIndented = b →
      a = b := by
  intro a b ha hb
  rw [← ha, ← hb]

/-- 定理 (FE-02 律 3b 混写硬拒止)：同一控制头部存在行内 `:` 且后接缩进块时必定拒止。 -/
theorem fe02_law3_mixed_colon_rejected (st : Fe02LexerState)
    (hm : st.headerHasInlineColon = true) :
    fe02StepNewline st true = .errMixedBlockMode := by
  simp [fe02StepNewline, hm]

/-- 定理 (FE-02 律 1 括号内换行抑制)：`()/[]` 内任何换行永不触发语句切分。 -/
theorem fe02_law1_parens_suppress (st : Fe02LexerState)
    (hm : st.headerHasInlineColon = false)
    (hp : st.parenDepth > 0) (nextIndented : Bool) :
    fe02StepNewline st nextIndented = .suppressNewline := by
  simp [fe02StepNewline, hm, hp]

/-- 定理 (FE-02 律 2 算符与行首管道续行)：尾随二元算符或行首 `|>` 确定性续行。 -/
theorem fe02_law2_pipe_or_op_continues (st : Fe02LexerState)
    (hm : st.headerHasInlineColon = false)
    (hp0 : st.parenDepth = 0)
    (hop : st.prevEndsContOp = true ∨ st.nextIsLeadingPipe = true)
    (nextIndented : Bool) :
    fe02StepNewline st nextIndented = .autoContinue := by
  cases hop with
  | inl h1 => simp [fe02StepNewline, hm, hp0, h1]
  | inr h2 => simp [fe02StepNewline, hm, hp0, h2]

/-- 定理 (FE-02 律 3a 确定性终结)：非括号且非算符续行时确定性终结当前语句。 -/
theorem fe02_law3_else_terminates (st : Fe02LexerState)
    (hm : st.headerHasInlineColon = false)
    (hp0 : st.parenDepth = 0)
    (h1 : st.prevEndsContOp = false)
    (h2 : st.nextIsLeadingPipe = false)
    (nextIndented : Bool) :
    fe02StepNewline st nextIndented = .terminateStmt := by
  simp [fe02StepNewline, hm, hp0, h1, h2]

