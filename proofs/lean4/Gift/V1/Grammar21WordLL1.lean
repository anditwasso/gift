-- SPDX-License-Identifier: Apache-2.0
-- Gift Core v1.0 L1: 21-word lexicon, Pratt-18, LL(1) disjointness, DelimStack ASI, Pareto optimality.
set_option autoImplicit false

namespace Gift.V1.Grammar21Word

/-! ## 1. Exact 21-Word Frozen Lexicon (17 Global + 2 Contextual + 2 Loop) -/

inductive KwClass where
  | global | contextual | loopOnly
  deriving DecidableEq, Repr

inductive Keyword21 where
  | kw_type | kw_fn | kw_port | kw_unit | kw_bind | kw_always | kw_keep | kw_never | kw_when
  | kw_else | kw_check | kw_match | kw_for | kw_decide | kw_true | kw_false | kw_within
  | kw_in | kw_by | kw_break | kw_continue
  deriving DecidableEq, Repr

def allKeywords21 : List Keyword21 :=
  [ .kw_type, .kw_fn, .kw_port, .kw_unit, .kw_bind, .kw_always, .kw_keep, .kw_never, .kw_when
  , .kw_else, .kw_check, .kw_match, .kw_for, .kw_decide, .kw_true, .kw_false, .kw_within
  , .kw_in, .kw_by, .kw_break, .kw_continue ]

def Keyword21.cls : Keyword21 → KwClass
  | .kw_in | .kw_by => .contextual
  | .kw_break | .kw_continue => .loopOnly
  | _ => .global

def Keyword21.lexeme : Keyword21 → String
  | .kw_type => "type" | .kw_fn => "fn" | .kw_port => "port" | .kw_unit => "unit"
  | .kw_bind => "bind" | .kw_always => "always" | .kw_keep => "keep" | .kw_never => "never"
  | .kw_when => "when" | .kw_else => "else" | .kw_check => "check" | .kw_match => "match"
  | .kw_for => "for" | .kw_decide => "decide" | .kw_true => "true" | .kw_false => "false"
  | .kw_within => "within" | .kw_in => "in" | .kw_by => "by"
  | .kw_break => "break" | .kw_continue => "continue"

theorem lexicon_total_is_21 : allKeywords21.length = 21 := rfl
theorem allKeywords21_nodup : allKeywords21.Nodup := by decide
theorem allKeywords21_complete (k : Keyword21) : k ∈ allKeywords21 := by cases k <;> decide
theorem keyword_lexemes_nodup : (allKeywords21.map Keyword21.lexeme).Nodup := by decide

theorem lexicon_partition_sum :
    (allKeywords21.filter (fun k => k.cls == .global)).length = 17 ∧
    (allKeywords21.filter (fun k => k.cls == .contextual)).length = 2 ∧
    (allKeywords21.filter (fun k => k.cls == .loopOnly)).length = 2 ∧
    (allKeywords21.filter (fun k => k.cls == .global)).length +
    (allKeywords21.filter (fun k => k.cls == .contextual)).length +
    (allKeywords21.filter (fun k => k.cls == .loopOnly)).length = 21 := by decide

/-! ## 2. Lexical Dichotomy, Full Tail Validation & Double-Underscore (`__*`) Rejection -/

inductive IdentClass where
  | upperIdent | lowerIdent | underscoreWildcard | doubleUnderscoreError | invalid
  deriving DecidableEq, Repr

def isAsciiUpper (c : Char) : Bool := 65 ≤ c.toNat && c.toNat ≤ 90
def isAsciiLower (c : Char) : Bool := 97 ≤ c.toNat && c.toNat ≤ 122
def isAsciiDigit (c : Char) : Bool := 48 ≤ c.toNat && c.toNat ≤ 57
def isIdentCont  (c : Char) : Bool := isAsciiUpper c || isAsciiLower c || isAsciiDigit c || c == '_'

def classifyIdent (chars : List Char) : IdentClass :=
  match chars with
  | [] => .invalid
  | c :: tail =>
      if !tail.all isIdentCont then .invalid
      else if c == '_' then
        match tail with
        | [] => .underscoreWildcard
        | c2 :: _ =>
            if c2 == '_' then .doubleUnderscoreError
            else if isAsciiUpper c2 then .upperIdent
            else if isAsciiLower c2 || isAsciiDigit c2 then .lowerIdent
            else .invalid
      else if isAsciiUpper c then .upperIdent
      else if isAsciiLower c then .lowerIdent
      else .invalid

theorem double_underscore_always_rejected (rest : List Char)
    (hCont : rest.all isIdentCont = true) :
    classifyIdent ('_' :: '_' :: rest) = .doubleUnderscoreError := by
  simp [classifyIdent, isIdentCont, hCont]

theorem single_underscore_is_wildcard :
    classifyIdent ['_'] = .underscoreWildcard := rfl

theorem illegal_tail_char_rejected :
    classifyIdent ['a', '@', ';'] = .invalid ∧
    classifyIdent ['_', 'A', '!'] = .invalid := by decide

theorem all_keyword_lexemes_are_lowerIdent (k : Keyword21) :
    classifyIdent k.lexeme.toList = .lowerIdent := by cases k <;> decide

theorem private_upper_is_upper (c : Char) (rest : List Char)
    (hc : isAsciiUpper c = true) (hCont : rest.all isIdentCont = true) :
    classifyIdent ('_' :: c :: rest) = .upperIdent := by
  have hne : (c == '_') = false := by
    cases h : (c == '_') with
    | false => rfl
    | true => rw [beq_iff_eq.mp h] at hc; simp [isAsciiUpper] at hc
  simp [classifyIdent, isIdentCont, hc, hCont, hne]

theorem private_lower_is_lower (c : Char) (rest : List Char)
    (hc : (isAsciiLower c || isAsciiDigit c) = true) (hCont : rest.all isIdentCont = true) :
    classifyIdent ('_' :: c :: rest) = .lowerIdent := by
  have hne : (c == '_') = false := by
    cases h : (c == '_') with
    | false => rfl
    | true => rw [beq_iff_eq.mp h] at hc; simp [isAsciiLower, isAsciiDigit] at hc
  have hNotUp : isAsciiUpper c = false := by
    cases hu : isAsciiUpper c with
    | false => rfl
    | true => simp [isAsciiUpper, isAsciiLower, isAsciiDigit] at hu hc; omega
  have hcCont : isIdentCont c = true := by
    simp [isIdentCont]; cases hl : isAsciiLower c <;> simp_all
  simp [classifyIdent, hcCont, hCont, hne, hNotUp, hc]

/-! ## 3. Exact 18-Level Pratt Precedence & Associativity (Aligned with `01` §4) -/

inductive PrattLevel18 where
  | l1_lambdaBreak | l2_assign | l3_coalesce | l4_implies | l5_logicOr | l6_logicAnd
  | l7_eqNe | l8_relCmp | l9_pipe | l10_range | l11_bitOr | l12_bitXor
  | l13_bitAnd | l14_shift | l15_addSub | l16_mulDivMod | l17_prefixUnary | l18_postfix
  deriving DecidableEq, Repr

def PrattLevel18.bp : PrattLevel18 → Option Nat × Option Nat
  | .l1_lambdaBreak => (none, some 1)      | .l2_assign => (some 2, some 2)
  | .l3_coalesce => (some 6, some 5)       | .l4_implies => (some 8, some 7)
  | .l5_logicOr => (some 9, some 10)       | .l6_logicAnd => (some 11, some 12)
  | .l7_eqNe => (some 13, some 13)         | .l8_relCmp => (some 15, some 15)
  | .l9_pipe => (some 17, some 18)         | .l10_range => (some 19, some 19)
  | .l11_bitOr => (some 21, some 22)       | .l12_bitXor => (some 23, some 24)
  | .l13_bitAnd => (some 25, some 26)      | .l14_shift => (some 27, some 28)
  | .l15_addSub => (some 29, some 30)      | .l16_mulDivMod => (some 31, some 32)
  | .l17_prefixUnary => (none, some 33)    | .l18_postfix => (some 35, none)

def PrattLevel18.maxBp (p : PrattLevel18) : Nat :=
  match p.bp with
  | (some l, some r) => max l r | (some l, none) => l
  | (none, some r) => r         | (none, none) => 0

def allPratt18 : List PrattLevel18 :=
  [ .l1_lambdaBreak, .l2_assign, .l3_coalesce, .l4_implies, .l5_logicOr, .l6_logicAnd
  , .l7_eqNe, .l8_relCmp, .l9_pipe, .l10_range, .l11_bitOr, .l12_bitXor
  , .l13_bitAnd, .l14_shift, .l15_addSub, .l16_mulDivMod, .l17_prefixUnary, .l18_postfix ]

def strictlyAscending : List Nat → Bool
  | [] | [_] => true
  | x :: y :: rest => (x < y) && strictlyAscending (y :: rest)

theorem pratt18_exact_count_and_strictly_monotone :
    allPratt18.length = 18 ∧
    strictlyAscending (allPratt18.map PrattLevel18.maxBp) = true := by decide

theorem pratt18_associativity_laws :
    PrattLevel18.l2_assign.bp = (some 2, some 2) ∧
    PrattLevel18.l3_coalesce.bp = (some 6, some 5) ∧
    PrattLevel18.l4_implies.bp = (some 8, some 7) ∧
    PrattLevel18.l7_eqNe.bp = (some 13, some 13) ∧
    PrattLevel18.l8_relCmp.bp = (some 15, some 15) ∧
    PrattLevel18.l9_pipe.bp = (some 17, some 18) ∧
    PrattLevel18.l10_range.bp = (some 19, some 19) ∧
    PrattLevel18.l15_addSub.bp = (some 29, some 30) := by decide

/-! ## 4. Core LL(1) FIRST/FOLLOW Disjointness (`BreakNoBlock` & Left-Factored Tails) -/

inductive Tok where
  | lowerIdent | upperIdent | underscore | literal
  | lparen | rparen | lbracket | rbracket | lbrace | rbrace
  | dot | colon | eq | comma | arrow | qmark | pipe | dotdot
  | kw_when | kw_else | kw_match | kw_for | kw_within | kw_break | kw_by | vs | eof
  deriving DecidableEq, Repr

def disjointList (a b : List Tok) : Bool := a.all (fun x => !b.contains x)
def firstTypeExpr : List Tok := [.lowerIdent, .upperIdent, .lparen, .lbracket]
def firstExprNoBlock : List Tok :=
  [.lowerIdent, .upperIdent, .literal, .lparen, .lbracket, .kw_when, .kw_match, .kw_for, .kw_within, .kw_break]

theorem breakNoBlock_disjoint_from_lbrace :
    !firstExprNoBlock.contains .lbrace = true := by decide

theorem typeParenTail_ll1_disjoint :
    disjointList [.arrow] [.qmark] = true ∧
    disjointList [.lbrace] firstTypeExpr = true := by decide

theorem topBindPathUpperTail_ll1_disjoint :
    disjointList [.dot] [.lparen, .lbrace] = true ∧
    disjointList [.dot, .lparen, .lbrace] [.eq] = true ∧
    disjointList [.dot, .lparen, .lbrace, .eq] [.colon] = true ∧
    disjointList [.dot, .lparen, .lbrace, .eq, .colon] [.vs, .eof] = true := by decide

/-! ## 5. DelimStack ASI State Machine Determinism & Token Classes (`01` §5) -/

inductive Delim where
  | paren | bracket | brace
  deriving DecidableEq, Repr

def isContToken : Tok → Bool
  | .dot | .pipe | .arrow | .dotdot | .kw_else | .kw_by => true
  | _ => false

def isEndToken : Tok → Bool
  | .lowerIdent | .upperIdent | .underscore | .literal
  | .rparen | .rbracket | .rbrace | .qmark | .kw_break => true
  | _ => false

def stepDelimStack (stack : List Delim) : Tok → List Delim
  | .lparen => .paren :: stack   | .lbracket => .bracket :: stack | .lbrace => .brace :: stack
  | .rparen => match stack with | .paren :: rest => rest | _ => stack
  | .rbracket => match stack with | .bracket :: rest => rest | _ => stack
  | .rbrace => match stack with | .brace :: rest => rest | _ => stack
  | _ => stack

def canEmitVirtualSemi (stack : List Delim) (prevTok nextTok : Tok) : Bool :=
  match stack with
  | .paren :: _ | .bracket :: _ => false
  | _ => isEndToken prevTok && !isContToken nextTok

theorem asi_suppressed_inside_paren (rest : List Delim) (p n : Tok) :
    canEmitVirtualSemi (.paren :: rest) p n = false := rfl

theorem asi_suppressed_inside_bracket (rest : List Delim) (p n : Tok) :
    canEmitVirtualSemi (.bracket :: rest) p n = false := rfl

theorem asi_brace_nested_in_paren_emits (rest : List Delim) :
    canEmitVirtualSemi (stepDelimStack (stepDelimStack rest .lparen) .lbrace) .lowerIdent .lowerIdent = true := rfl

theorem lparen_lbracket_not_cont :
    isContToken .lparen = false ∧ isContToken .lbracket = false := by decide

theorem underscore_can_terminate_tombstone :
    isEndToken .underscore = true := rfl

/-! ## 6. Coupled Infinite-Space Global Pareto Optimality (Non-Vacuous Frontier) -/

structure GrammarDesign where
  globalKeywords : Nat
  lookaheadK     : Nat
  ll1Conflicts   : Nat
  surfaceTax     : Nat
  usesDelimStack : Bool
  deriving DecidableEq, Repr

-- Coupled feasibility bounds derived from `01` §1.2.1 & §5.
def FeasibleGrammar (L : GrammarDesign) : Prop :=
  1 ≤ L.lookaheadK ∧
  (L.globalKeywords < 17 → 2 ≤ L.lookaheadK ∨ 1 ≤ L.ll1Conflicts) ∧
  (L.surfaceTax = 0 ∧ L.usesDelimStack = false → 1 ≤ L.ll1Conflicts)

def WeaklyDominatesG (A B : GrammarDesign) : Prop :=
  A.globalKeywords ≤ B.globalKeywords ∧ A.lookaheadK ≤ B.lookaheadK ∧
  A.ll1Conflicts ≤ B.ll1Conflicts ∧ A.surfaceTax ≤ B.surfaceTax

def StrictlyDominatesG (A B : GrammarDesign) : Prop :=
  WeaklyDominatesG A B ∧
  (A.globalKeywords < B.globalKeywords ∨ A.lookaheadK < B.lookaheadK ∨
   A.ll1Conflicts < B.ll1Conflicts ∨ A.surfaceTax < B.surfaceTax)

def giftV1Grammar : GrammarDesign := ⟨17, 1, 0, 0, true⟩
def contextualWithinDesign : GrammarDesign := ⟨16, 2, 0, 0, true⟩

theorem giftV1_is_feasible : FeasibleGrammar giftV1Grammar :=
  ⟨Nat.le_refl 1, fun h => by dsimp [giftV1Grammar] at h; omega, fun h => by cases h.2⟩

theorem giftV1_universal_pareto_optimal :
    ∀ L : GrammarDesign, FeasibleGrammar L → ¬ StrictlyDominatesG L giftV1Grammar := by
  intro L ⟨hk1, hKw, _⟩ ⟨⟨hg, hk, hc, ht⟩, hStrict⟩
  dsimp [giftV1Grammar] at hg hk hc ht hStrict
  rcases hStrict with h1 | h2 | h3 | h4
  · rcases hKw h1 with hk2 | hc1 <;> omega
  all_goals omega

theorem pareto_frontier_nontrivial_incomparable :
    FeasibleGrammar contextualWithinDesign ∧
    ¬ WeaklyDominatesG contextualWithinDesign giftV1Grammar ∧
    ¬ WeaklyDominatesG giftV1Grammar contextualWithinDesign :=
  ⟨⟨by decide, fun _ => Or.inl (by decide), fun h => by cases h.2⟩,
   fun h => by dsimp [WeaklyDominatesG, contextualWithinDesign, giftV1Grammar] at h; omega,
   fun h => by dsimp [WeaklyDominatesG, contextualWithinDesign, giftV1Grammar] at h; omega⟩

end Gift.V1.Grammar21Word
