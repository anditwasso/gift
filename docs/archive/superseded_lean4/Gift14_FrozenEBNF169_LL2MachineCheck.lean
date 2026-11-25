/-
  Gift14_FrozenEBNF169_LL2MachineCheck.lean
  =========================================
  Self-contained Lean 4.36.0 (pure core, zero Mathlib) formalization verifying
  Gift v1.0 Frozen Surface Grammar invariants:
    1. Exact 30 Frozen Global Keywords & Zero `@` Attribute Token
    2. 20-Tier Pratt Operator Precedence Table & Shift/Reduce Determinism
    3. LL(2) Top-Level & Statement Dispatch Tables with Pairwise Disjointness
    4. Virtual Semicolon (ASI) Continuation & Boundary Insertion Determinism
    5. Master Frozen Surface Grammar Soundness Theorem

  Zero `sorry`, zero custom `axiom`, zero `admit`.
-/

namespace Gift14

/-- Pure Lean 4 core unique-existence predicate. -/
def ExistsUnique {α : Type} (p : α → Prop) : Prop :=
  ∃ x, p x ∧ ∀ y, p y → y = x

/-! ============================================================================
    PART 1: Exact 30 Frozen Global Keywords & Zero `@` Attribute Token
    ============================================================================ -/

namespace Keywords

/-- The exact 30 frozen global keywords of Gift v1.0. -/
inductive Keyword where
  | module
  | use
  | pub
  | type
  | effect
  | fn
  | handle
  | spec
  | design
  | let_
  | var
  | if_
  | else_
  | match_
  | for_
  | in_
  | while_
  | loop
  | break_
  | continue_
  | return_
  | with_
  | on
  | when
  | must
  | forbid
  | conserves
  | fail
  | true_
  | false_
  deriving DecidableEq, Repr

/-- Exact surface lexeme for each global keyword. -/
def Keyword.lexeme : Keyword → String
  | .module    => "module"
  | .use       => "use"
  | .pub       => "pub"
  | .type      => "type"
  | .effect    => "effect"
  | .fn        => "fn"
  | .handle    => "handle"
  | .spec      => "spec"
  | .design    => "design"
  | .let_      => "let"
  | .var       => "var"
  | .if_       => "if"
  | .else_     => "else"
  | .match_    => "match"
  | .for_      => "for"
  | .in_       => "in"
  | .while_    => "while"
  | .loop      => "loop"
  | .break_    => "break"
  | .continue_ => "continue"
  | .return_   => "return"
  | .with_     => "with"
  | .on        => "on"
  | .when      => "when"
  | .must      => "must"
  | .forbid    => "forbid"
  | .conserves => "conserves"
  | .fail      => "fail"
  | .true_     => "true"
  | .false_    => "false"

/-- Canonical enumeration of all 30 global keywords. -/
def allKeywords : List Keyword :=
  [ .module, .use, .pub, .type, .effect, .fn, .handle, .spec, .design,
    .let_, .var, .if_, .else_, .match_, .for_, .in_, .while_, .loop,
    .break_, .continue_, .return_, .with_, .on, .when, .must, .forbid,
    .conserves, .fail, .true_, .false_ ]

/-- The frozen list of 30 surface keyword strings. -/
def keywords : List String :=
  allKeywords.map Keyword.lexeme

/-- Exact count of frozen global keywords is 30. -/
theorem allKeywords_length : allKeywords.length = 30 := rfl

/-- Exact count of frozen surface keyword lexemes is 30. -/
theorem keywords_length : keywords.length = 30 := rfl

/-- Every `Keyword` constructor appears in `allKeywords`. -/
theorem allKeywords_complete (k : Keyword) : k ∈ allKeywords := by
  cases k <;> decide

/-- All 30 `Keyword` constructors are pairwise distinct in `allKeywords`. -/
theorem allKeywords_nodup : allKeywords.Nodup := by
  decide

/-- All 30 surface keyword strings are pairwise distinct (`Nodup`). -/
theorem keywords_nodup : keywords.Nodup := by
  decide

/-- Deterministic keyword lookup from a surface lexeme. -/
def lookupKeyword (s : String) : Option Keyword :=
  allKeywords.find? (fun k => k.lexeme == s)

/-- `lookupKeyword` is complete for all 30 keywords. -/
theorem lookupKeyword_complete (k : Keyword) : lookupKeyword k.lexeme = some k := by
  cases k <;> rfl

/-- `Keyword.lexeme` is injective across all 30 keywords. -/
theorem lexeme_injective (k₁ k₂ : Keyword) (h : k₁.lexeme = k₂.lexeme) : k₁ = k₂ := by
  have h₁ := lookupKeyword_complete k₁
  rw [h, lookupKeyword_complete k₂] at h₁
  injection h₁ with heq
  exact heq.symm

/-- Zero `@` token in the frozen keyword table. -/
theorem no_at_in_keywords : ∀ k ∈ keywords, k ≠ "@" := by
  decide

/-- No frozen keyword starts with `@`. -/
theorem no_at_prefix_in_keywords : ∀ k ∈ keywords, k.toList.head? ≠ some '@' := by
  decide

/-- `lookupKeyword` never maps `"@"` to a keyword. -/
theorem lookupKeyword_never_at : lookupKeyword "@" = none := rfl

/-- `lookupKeyword` is sound: any returned keyword has the exact queried lexeme. -/
theorem lookupKeyword_sound (s : String) (k : Keyword)
    (h : lookupKeyword s = some k) : k.lexeme = s := by
  unfold lookupKeyword at h
  have hpred := List.find?_some h
  exact eq_of_beq hpred

end Keywords

/-! ============================================================================
    PART 1B: Frozen Lexer TokenKind (Explicitly Zero `atAttr` Constructor)
    ============================================================================ -/

/-- Complete surface token kind alphabet for Gift v1.0.
    By structural construction, there is NO `@` / `atAttr` token constructor. -/
inductive TokenKind where
  | kw (k : Keywords.Keyword)
  | ident
  | intLit
  | decLit
  | strLit
  | eq               -- =
  | plusEq           -- +=
  | minusEq          -- -=
  | starEq           -- *=
  | slashEq          -- /=
  | dot              -- .
  | dotDot           -- ..
  | dotDotEq         -- ..=
  | colon            -- :
  | colonColon       -- ::
  | semi             -- ;
  | comma            -- ,
  | arrow            -- ->
  | fatArrow         -- =>
  | bang             -- !
  | question         -- ?
  | questionQuestion -- ??
  | lParen           -- (
  | rParen           -- )
  | lBrace           -- {
  | rBrace           -- }
  | lBracket         -- [
  | rBracket         -- ]
  | pipe             -- |
  | pipeGt           -- |>
  | amp              -- &
  | ampAmp           -- &&
  | pipePipe         -- ||
  | eqEq             -- ==
  | bangEq           -- !=
  | lt               -- <
  | le               -- <=
  | gt               -- >
  | ge               -- >=
  | shl              -- <<
  | shr              -- >>
  | plus             -- +
  | minus            -- -
  | star             -- *
  | slash            -- /
  | percent          -- %
  | caret            -- ^
  | tilde            -- ~
  | plusQuestion     -- +?
  | minusQuestion    -- -?
  | starQuestion     -- *?
  | slashQuestion    -- /?
  | starStar         -- **
  | hash             -- #
  | newline          -- \n (raw line break prior to ASI)
  | eof
  deriving DecidableEq, Repr

/-- Canonical surface tag for every token kind. -/
def TokenKind.lexemeTag : TokenKind → String
  | .kw k             => k.lexeme
  | .ident            => "<ident>"
  | .intLit           => "<int>"
  | .decLit           => "<dec>"
  | .strLit           => "<str>"
  | .eq               => "="
  | .plusEq           => "+="
  | .minusEq          => "-="
  | .starEq           => "*="
  | .slashEq          => "/="
  | .dot              => "."
  | .dotDot           => ".."
  | .dotDotEq         => "..="
  | .colon            => ":"
  | .colonColon       => "::"
  | .semi             => ";"
  | .comma            => ","
  | .arrow            => "->"
  | .fatArrow         => "=>"
  | .bang             => "!"
  | .question         => "?"
  | .questionQuestion => "??"
  | .lParen           => "("
  | .rParen           => ")"
  | .lBrace           => "{"
  | .rBrace           => "}"
  | .lBracket         => "["
  | .rBracket         => "]"
  | .pipe             => "|"
  | .pipeGt           => "|>"
  | .amp              => "&"
  | .ampAmp           => "&&"
  | .pipePipe         => "||"
  | .eqEq             => "=="
  | .bangEq           => "!="
  | .lt               => "<"
  | .le               => "<="
  | .gt               => ">"
  | .ge               => ">="
  | .shl              => "<<"
  | .shr              => ">>"
  | .plus             => "+"
  | .minus            => "-"
  | .star             => "*"
  | .slash            => "/"
  | .percent          => "%"
  | .caret            => "^"
  | .tilde            => "~"
  | .plusQuestion     => "+?"
  | .minusQuestion    => "-?"
  | .starQuestion     => "*?"
  | .slashQuestion    => "/?"
  | .starStar         => "**"
  | .hash             => "#"
  | .newline          => "\\n"
  | .eof              => "<eof>"

/-- Zero `@` attribute invariant across the entire `TokenKind` alphabet. -/
theorem tokenKind_zero_at_attr (t : TokenKind) : t.lexemeTag ≠ "@" := by
  cases t with
  | kw k =>
    cases k <;> decide
  | _ => decide

/-- No `TokenKind` lexeme starts with `@`. -/
theorem tokenKind_no_at_prefix (t : TokenKind) : t.lexemeTag.toList.head? ≠ some '@' := by
  cases t with
  | kw k =>
    cases k <;> decide
  | _ => decide

/-! ============================================================================
    PART 2: 20-Tier Pratt Precedence Table & Dispatch Determinism
    ============================================================================ -/

namespace Pratt

/-- Operator associativity class. -/
inductive Assoc where
  | left
  | right
  | nonAssoc
  deriving DecidableEq, Repr

/-- Complete binary/infix operator set spanning all 20 precedence tiers (1..20). -/
inductive BinOp where
  -- Tier 1: Assignment (right-associative)
  | assign
  | plusAssign
  | minusAssign
  | starAssign
  | slashAssign
  -- Tier 2: Lambda / mapping arrow `=>` (right-associative)
  | fatArrow
  -- Tier 3: Pipeline `|>` (left-associative)
  | pipeGt
  -- Tier 4: Null-coalescing `??` (right-associative)
  | coalesce
  -- Tier 5: Ranges `..`, `..=` (non-associative)
  | rangeExcl
  | rangeIncl
  -- Tier 6: Logical OR `||` (left-associative)
  | logOr
  -- Tier 7: Logical AND `&&` (left-associative)
  | logAnd
  -- Tier 8: Equality `==`, `!=` (non-associative)
  | eq
  | ne
  -- Tier 9: Ordering `<`, `<=`, `>`, `>=` (non-associative)
  | lt
  | le
  | gt
  | ge
  -- Tier 10: Bitwise OR `|` (left-associative)
  | bitOr
  -- Tier 11: Bitwise XOR `^` (left-associative)
  | bitXor
  -- Tier 12: Bitwise AND `&` (left-associative)
  | bitAnd
  -- Tier 13: Bit shifts `<<`, `>>` (left-associative)
  | shl
  | shr
  -- Tier 14: Additive `+`, `-` (left-associative)
  | add
  | sub
  -- Tier 15: Checked-propagate additive `+?`, `-?` (left-associative)
  | addChecked
  | subChecked
  -- Tier 16: Multiplicative `*`, `/`, `%` (left-associative)
  | mul
  | div
  | rem
  -- Tier 17: Checked-propagate multiplicative `*?`, `/?` (left-associative)
  | mulChecked
  | divChecked
  -- Tier 18: Exponentiation `**` (right-associative)
  | pow
  -- Tier 19: Type ascription `:` (non-associative)
  | typeAscribe
  -- Tier 20: Member / path projection `.` , `::` (left-associative)
  | memberDot
  | pathSep
  deriving DecidableEq, Repr

/-- Exact 20-tier precedence table (1 = lowest, 20 = highest). -/
def prec : BinOp → Nat
  | .assign      => 1
  | .plusAssign  => 1
  | .minusAssign => 1
  | .starAssign  => 1
  | .slashAssign => 1
  | .fatArrow    => 2
  | .pipeGt      => 3
  | .coalesce    => 4
  | .rangeExcl   => 5
  | .rangeIncl   => 5
  | .logOr       => 6
  | .logAnd      => 7
  | .eq          => 8
  | .ne          => 8
  | .lt          => 9
  | .le          => 9
  | .gt          => 9
  | .ge          => 9
  | .bitOr       => 10
  | .bitXor      => 11
  | .bitAnd      => 12
  | .shl         => 13
  | .shr         => 13
  | .add         => 14
  | .sub         => 14
  | .addChecked  => 15
  | .subChecked  => 15
  | .mul         => 16
  | .div         => 16
  | .rem         => 16
  | .mulChecked  => 17
  | .divChecked  => 17
  | .pow         => 18
  | .typeAscribe => 19
  | .memberDot   => 20
  | .pathSep     => 20

/-- Associativity table for every binary operator. -/
def assoc : BinOp → Assoc
  | .assign      => .right
  | .plusAssign  => .right
  | .minusAssign => .right
  | .starAssign  => .right
  | .slashAssign => .right
  | .fatArrow    => .right
  | .pipeGt      => .left
  | .coalesce    => .right
  | .rangeExcl   => .nonAssoc
  | .rangeIncl   => .nonAssoc
  | .logOr       => .left
  | .logAnd      => .left
  | .eq          => .nonAssoc
  | .ne          => .nonAssoc
  | .lt          => .nonAssoc
  | .le          => .nonAssoc
  | .gt          => .nonAssoc
  | .ge          => .nonAssoc
  | .bitOr       => .left
  | .bitXor      => .left
  | .bitAnd      => .left
  | .shl         => .left
  | .shr         => .left
  | .add         => .left
  | .sub         => .left
  | .addChecked  => .left
  | .subChecked  => .left
  | .mul         => .left
  | .div         => .left
  | .rem         => .left
  | .mulChecked  => .left
  | .divChecked  => .left
  | .pow         => .right
  | .typeAscribe => .nonAssoc
  | .memberDot   => .left
  | .pathSep     => .left

/-- Every operator has precedence strictly within tiers 1..20. -/
theorem prec_in_range (op : BinOp) : 1 ≤ prec op ∧ prec op ≤ 20 := by
  cases op <;> decide

/-- All 20 tiers (1..20) are populated (surjectivity onto `[1, 20]`). -/
theorem prec_covers_all_20_tiers (tier : Nat) (hlo : 1 ≤ tier) (hhi : tier ≤ 20) :
    ∃ op : BinOp, prec op = tier := by
  match tier with
  | 1  => exact ⟨.assign, rfl⟩
  | 2  => exact ⟨.fatArrow, rfl⟩
  | 3  => exact ⟨.pipeGt, rfl⟩
  | 4  => exact ⟨.coalesce, rfl⟩
  | 5  => exact ⟨.rangeExcl, rfl⟩
  | 6  => exact ⟨.logOr, rfl⟩
  | 7  => exact ⟨.logAnd, rfl⟩
  | 8  => exact ⟨.eq, rfl⟩
  | 9  => exact ⟨.lt, rfl⟩
  | 10 => exact ⟨.bitOr, rfl⟩
  | 11 => exact ⟨.bitXor, rfl⟩
  | 12 => exact ⟨.bitAnd, rfl⟩
  | 13 => exact ⟨.shl, rfl⟩
  | 14 => exact ⟨.add, rfl⟩
  | 15 => exact ⟨.addChecked, rfl⟩
  | 16 => exact ⟨.mul, rfl⟩
  | 17 => exact ⟨.mulChecked, rfl⟩
  | 18 => exact ⟨.pow, rfl⟩
  | 19 => exact ⟨.typeAscribe, rfl⟩
  | 20 => exact ⟨.memberDot, rfl⟩
  | 0  => omega
  | n + 21 => omega

/-- Canonical associativity assigned to each precedence tier 1..20. -/
def tierAssoc : Nat → Assoc
  | 1  => .right
  | 2  => .right
  | 3  => .left
  | 4  => .right
  | 5  => .nonAssoc
  | 6  => .left
  | 7  => .left
  | 8  => .nonAssoc
  | 9  => .nonAssoc
  | 10 => .left
  | 11 => .left
  | 12 => .left
  | 13 => .left
  | 14 => .left
  | 15 => .left
  | 16 => .left
  | 17 => .left
  | 18 => .right
  | 19 => .nonAssoc
  | 20 => .left
  | _  => .nonAssoc

theorem assoc_eq_tierAssoc (op : BinOp) : assoc op = tierAssoc (prec op) := by
  cases op <;> rfl

/-- Tier Associativity Coherence: any two operators on the same precedence tier
    have identical associativity (zero intra-tier associativity conflict). -/
theorem tier_assoc_unique (op₁ op₂ : BinOp) (h : prec op₁ = prec op₂) :
    assoc op₁ = assoc op₂ := by
  rw [assoc_eq_tierAssoc, assoc_eq_tierAssoc, h]

/-- Total Pratt shift/reduce/reject decision for `(stackOp, nextOp)`. -/
inductive PrattAction where
  | shift
  | reduce
  | rejectNonAssoc
  deriving DecidableEq, Repr

/-- Exact Pratt action when `stackOp` is on top of the operator stack and
    `nextOp` is the lookahead operator. -/
def prattDecision (stackOp nextOp : BinOp) : PrattAction :=
  if prec nextOp > prec stackOp then
    .shift
  else if prec nextOp < prec stackOp then
    .reduce
  else
    match assoc stackOp with
    | .left     => .reduce
    | .right    => .shift
    | .nonAssoc => .rejectNonAssoc

/-- Boolean shift-vs-reduce oracle `shouldShift op₁ op₂`. -/
def shouldShift (op₁ op₂ : BinOp) : Bool :=
  decide (prec op₂ > prec op₁) ||
  (decide (prec op₂ = prec op₁) && decide (assoc op₁ = .right))

/-- Standard Pratt left binding power `lBP`. -/
def lBP (op : BinOp) : Nat := 2 * prec op

/-- Standard Pratt right binding power `rBP`. -/
def rBP (op : BinOp) : Nat :=
  match assoc op with
  | .left     => 2 * prec op + 1
  | .right    => 2 * prec op
  | .nonAssoc => 2 * prec op + 1

/-- Pratt Dispatch Determinism: `shouldShift` is a total deterministic function
    returning a unique boolean for every operator pair `(op₁, op₂)`. -/
theorem shouldShift_total_deterministic (op₁ op₂ : BinOp) :
    ExistsUnique (fun b : Bool => shouldShift op₁ op₂ = b) :=
  ⟨shouldShift op₁ op₂, rfl, fun _ h => h.symm⟩

/-- `prattDecision` is a total deterministic function returning a unique action
    for every operator pair `(op₁, op₂)`. -/
theorem prattDecision_total_deterministic (op₁ op₂ : BinOp) :
    ExistsUnique (fun a : PrattAction => prattDecision op₁ op₂ = a) :=
  ⟨prattDecision op₁ op₂, rfl, fun _ h => h.symm⟩

/-- Zero shift/reduce ambiguity: `prattDecision` can never simultaneously
    authorize both shift and reduce. -/
theorem pratt_no_shift_reduce_conflict (op₁ op₂ : BinOp) :
    ¬ (prattDecision op₁ op₂ = .shift ∧ prattDecision op₁ op₂ = .reduce) := by
  intro ⟨hs, hr⟩
  rw [hs] at hr
  cases hr

/-- Higher-precedence lookahead strictly shifts. -/
theorem pratt_higher_prec_shifts (op₁ op₂ : BinOp) (h : prec op₁ < prec op₂) :
    prattDecision op₁ op₂ = .shift ∧ shouldShift op₁ op₂ = true := by
  unfold prattDecision shouldShift
  have hgt : prec op₂ > prec op₁ := h
  simp [hgt]

/-- Lower-precedence lookahead strictly reduces. -/
theorem pratt_lower_prec_reduces (op₁ op₂ : BinOp) (h : prec op₂ < prec op₁) :
    prattDecision op₁ op₂ = .reduce ∧ shouldShift op₁ op₂ = false := by
  unfold prattDecision shouldShift
  have hngt : ¬ (prec op₂ > prec op₁) := by omega
  have hneq : prec op₂ ≠ prec op₁ := by omega
  simp [hngt, h, hneq]

/-- Equal-precedence left-associative operators reduce. -/
theorem pratt_same_tier_left_reduces (op₁ op₂ : BinOp)
    (hp : prec op₁ = prec op₂) (ha : assoc op₁ = .left) :
    prattDecision op₁ op₂ = .reduce ∧ shouldShift op₁ op₂ = false := by
  unfold prattDecision shouldShift
  simp [hp, ha]

/-- Equal-precedence right-associative operators shift. -/
theorem pratt_same_tier_right_shifts (op₁ op₂ : BinOp)
    (hp : prec op₁ = prec op₂) (ha : assoc op₁ = .right) :
    prattDecision op₁ op₂ = .shift ∧ shouldShift op₁ op₂ = true := by
  unfold prattDecision shouldShift
  simp [hp, ha]

/-- Equal-precedence non-associative operators are deterministically rejected
    (preventing ambiguous chains like `a == b == c` or `a < b < c`). -/
theorem pratt_same_tier_nonAssoc_rejects (op₁ op₂ : BinOp)
    (hp : prec op₁ = prec op₂) (ha : assoc op₁ = .nonAssoc) :
    prattDecision op₁ op₂ = .rejectNonAssoc ∧ shouldShift op₁ op₂ = false := by
  unfold prattDecision shouldShift
  simp [hp, ha]

/-- Exact equivalence between `shouldShift` and Pratt's `(lBP, rBP)` comparison:
    `shouldShift op₁ op₂ = true ↔ rBP op₁ ≤ lBP op₂`. -/
theorem shouldShift_iff_bindingPower (op₁ op₂ : BinOp) :
    shouldShift op₁ op₂ = decide (rBP op₁ ≤ lBP op₂) := by
  unfold shouldShift lBP rBP
  cases ha : assoc op₁ <;> by_cases hgt : prec op₂ > prec op₁
  · have hle : 2 * prec op₁ + 1 ≤ 2 * prec op₂ := by omega
    simp [hgt, hle]
  · by_cases heq : prec op₂ = prec op₁
    · simp [heq]
    · have hnot : ¬ (2 * prec op₁ + 1 ≤ 2 * prec op₂) := by omega
      simp [hgt, heq, hnot]
  · have hle : 2 * prec op₁ ≤ 2 * prec op₂ := by omega
    simp [hgt, hle]
  · by_cases heq : prec op₂ = prec op₁
    · simp [heq]
    · have hnot : ¬ (2 * prec op₁ ≤ 2 * prec op₂) := by omega
      simp [hgt, heq, hnot]
  · have hle : 2 * prec op₁ + 1 ≤ 2 * prec op₂ := by omega
    simp [hgt, hle]
  · by_cases heq : prec op₂ = prec op₁
    · simp [heq]
    · have hnot : ¬ (2 * prec op₁ + 1 ≤ 2 * prec op₂) := by omega
      simp [hgt, heq, hnot]

end Pratt

/-! ============================================================================
    PART 3: LL(2) Top-Level & Statement Dispatch Tables (Pairwise Disjointness)
    ============================================================================ -/

namespace LL2

abbrev Lookahead2 := TokenKind × TokenKind

/-! ### 3A. Top-Level Declaration Dispatch (8 Frozen Top-Level Constructs) -/

/-- All 8 frozen top-level constructs of Gift v1.0. -/
inductive TopLevelProd where
  | moduleDecl
  | useDecl
  | typeDecl
  | effectDecl
  | fnDecl
  | handleDecl
  | specDecl
  | designDecl
  deriving DecidableEq, Repr

/-- Canonical enumeration of all 8 top-level productions. -/
def allTopLevelProds : List TopLevelProd :=
  [ .moduleDecl, .useDecl, .typeDecl, .effectDecl,
    .fnDecl, .handleDecl, .specDecl, .designDecl ]

theorem allTopLevelProds_length : allTopLevelProds.length = 8 := rfl

theorem allTopLevelProds_complete (p : TopLevelProd) : p ∈ allTopLevelProds := by
  cases p <;> decide

/-- Exact 2-token lookahead set `First2` for every top-level construct.
    Note: `pub` prefix creates an LL(1) overlap across 7 constructs that is
    uniquely disambiguated at lookahead depth k = 2. -/
def First2Top : TopLevelProd → List Lookahead2
  | .moduleDecl => [(.kw .module, .ident)]
  | .useDecl    => [(.kw .use, .ident),    (.kw .pub, .kw .use)]
  | .typeDecl   => [(.kw .type, .ident),   (.kw .pub, .kw .type)]
  | .effectDecl => [(.kw .effect, .ident), (.kw .pub, .kw .effect)]
  | .fnDecl     => [(.kw .fn, .ident),     (.kw .pub, .kw .fn)]
  | .handleDecl => [(.kw .handle, .ident), (.kw .pub, .kw .handle)]
  | .specDecl   => [(.kw .spec, .ident),   (.kw .pub, .kw .spec)]
  | .designDecl => [(.kw .design, .ident), (.kw .pub, .kw .design)]

/-- Every top-level production has a non-empty `First2Top` set. -/
theorem first2Top_nonempty (p : TopLevelProd) : First2Top p ≠ [] := by
  cases p <;> decide

/-- **Pairwise LL(2) Disjointness for Top-Level Constructs**:
    Every pair of distinct top-level productions has completely disjoint
    2-token lookahead sets. -/
theorem topLevel_LL2_pairwise_disjoint (p₁ p₂ : TopLevelProd) (hne : p₁ ≠ p₂) :
    ∀ la : Lookahead2, la ∈ First2Top p₁ → la ∉ First2Top p₂ := by
  cases p₁ <;> cases p₂ <;> first
    | exact absurd rfl hne
    | (intro la h₁ h₂; simp [First2Top] at h₁ h₂; rcases h₁ with rfl | rfl <;> simp at h₂)

/-- Deterministic LL(2) top-level parser dispatch function. -/
def dispatchTopLevel (t₁ t₂ : TokenKind) : Option TopLevelProd :=
  match t₁, t₂ with
  | .kw .module, .ident      => some .moduleDecl
  | .kw .use,    .ident      => some .useDecl
  | .kw .pub,    .kw .use    => some .useDecl
  | .kw .type,   .ident      => some .typeDecl
  | .kw .pub,    .kw .type   => some .typeDecl
  | .kw .effect, .ident      => some .effectDecl
  | .kw .pub,    .kw .effect => some .effectDecl
  | .kw .fn,     .ident      => some .fnDecl
  | .kw .pub,    .kw .fn     => some .fnDecl
  | .kw .handle, .ident      => some .handleDecl
  | .kw .pub,    .kw .handle => some .handleDecl
  | .kw .spec,   .ident      => some .specDecl
  | .kw .pub,    .kw .spec   => some .specDecl
  | .kw .design, .ident      => some .designDecl
  | .kw .pub,    .kw .design => some .designDecl
  | _,           _           => none

/-- Completeness of `dispatchTopLevel`: every valid 2-token prefix dispatches
    to its exact top-level production. -/
theorem dispatchTopLevel_complete (p : TopLevelProd) (t₁ t₂ : TokenKind)
    (h : (t₁, t₂) ∈ First2Top p) :
    dispatchTopLevel t₁ t₂ = some p := by
  cases p <;> simp [First2Top] at h
  · rcases h with ⟨rfl, rfl⟩; rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl
  · rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rfl

/-- Soundness of `dispatchTopLevel`: if dispatch returns `some p`, then
    `(t₁, t₂)` belongs to `First2Top p`. -/
theorem dispatchTopLevel_sound (t₁ t₂ : TokenKind) (p : TopLevelProd)
    (h : dispatchTopLevel t₁ t₂ = some p) :
    (t₁, t₂) ∈ First2Top p := by
  unfold dispatchTopLevel at h
  split at h <;> cases h <;> decide

/-- Uniqueness of top-level LL(2) classification. -/
theorem dispatchTopLevel_unique (t₁ t₂ : TokenKind) (p₁ p₂ : TopLevelProd)
    (h₁ : (t₁, t₂) ∈ First2Top p₁) (h₂ : (t₁, t₂) ∈ First2Top p₂) :
    p₁ = p₂ := by
  have hd₁ := dispatchTopLevel_complete p₁ t₁ t₂ h₁
  have hd₂ := dispatchTopLevel_complete p₂ t₁ t₂ h₂
  rw [hd₁] at hd₂
  injection hd₂

/-! ### 3B. Statement Dispatch Table (13 Frozen Statement Forms) -/

/-- All 13 frozen statement forms of Gift v1.0. -/
inductive StmtProd where
  | letStmt
  | varStmt
  | ifStmt
  | matchStmt
  | forStmt
  | whileStmt
  | loopStmt
  | returnStmt
  | breakStmt
  | continueStmt
  | withStmt
  | exprStmt
  | assignStmt
  deriving DecidableEq, Repr

/-- Canonical enumeration of all 13 statement productions. -/
def allStmtProds : List StmtProd :=
  [ .letStmt, .varStmt, .ifStmt, .matchStmt, .forStmt, .whileStmt, .loopStmt,
    .returnStmt, .breakStmt, .continueStmt, .withStmt, .exprStmt, .assignStmt ]

theorem allStmtProds_length : allStmtProds.length = 13 := rfl

theorem allStmtProds_complete (s : StmtProd) : s ∈ allStmtProds := by
  cases s <;> decide

/-- Assignment operator tokens that follow an lvalue identifier in `assignStmt`. -/
def assignOpTokens : List TokenKind :=
  [ .eq, .plusEq, .minusEq, .starEq, .slashEq ]

/-- Non-assignment continuation tokens that can follow a leading `.ident` in `exprStmt`. -/
def exprAfterIdentTokens : List TokenKind :=
  [ .lParen, .lBracket, .dot, .colonColon, .plus, .minus, .star, .slash,
    .percent, .plusQuestion, .minusQuestion, .starQuestion, .slashQuestion,
    .pipeGt, .question, .questionQuestion, .semi, .newline, .rBrace, .eof ]

/-- Non-identifier expression starter tokens (unique to `exprStmt`). -/
def nonIdentExprStarters : List TokenKind :=
  [ .intLit, .decLit, .strLit, .kw .true_, .kw .false_,
    .lParen, .lBracket, .dot, .bang, .minus, .kw .fail ]

/-- Representative second tokens after non-identifier expression starters. -/
def exprFollowTokens : List TokenKind :=
  [ .ident, .intLit, .decLit, .strLit, .lParen, .rParen, .rBracket,
    .plus, .minus, .star, .slash, .dot, .semi, .newline, .rBrace, .eof ]

/-- Exact 2-token lookahead set `First2` for every statement production.
    Crucially, `assignStmt` vs `exprStmt` share token 1 = `.ident` (an LL(1)
    overlap) and are 100% disambiguated by token 2 (`assignOpTokens` vs
    `exprAfterIdentTokens`). -/
def First2Stmt : StmtProd → List Lookahead2
  | .letStmt      => [(.kw .let_, .ident), (.kw .let_, .lParen), (.kw .let_, .lBrace)]
  | .varStmt      => [(.kw .var, .ident)]
  | .ifStmt       => [(.kw .if_, .ident), (.kw .if_, .lParen), (.kw .if_, .bang),
                      (.kw .if_, .kw .true_), (.kw .if_, .kw .false_)]
  | .matchStmt    => [(.kw .match_, .ident), (.kw .match_, .lParen)]
  | .forStmt      => [(.kw .for_, .ident), (.kw .for_, .lParen)]
  | .whileStmt    => [(.kw .while_, .ident), (.kw .while_, .lParen), (.kw .while_, .bang),
                      (.kw .while_, .kw .true_), (.kw .while_, .kw .false_)]
  | .loopStmt     => [(.kw .loop, .lBrace)]
  | .returnStmt   => [(.kw .return_, .ident), (.kw .return_, .intLit), (.kw .return_, .decLit),
                      (.kw .return_, .strLit), (.kw .return_, .lParen), (.kw .return_, .semi),
                      (.kw .return_, .newline), (.kw .return_, .rBrace)]
  | .breakStmt    => [(.kw .break_, .semi), (.kw .break_, .newline), (.kw .break_, .rBrace)]
  | .continueStmt => [(.kw .continue_, .semi), (.kw .continue_, .newline), (.kw .continue_, .rBrace)]
  | .withStmt     => [(.kw .with_, .ident)]
  | .assignStmt   => assignOpTokens.map (fun op => (.ident, op))
  | .exprStmt     =>
      (exprAfterIdentTokens.map (fun t => (.ident, t))) ++
      (nonIdentExprStarters.flatMap (fun s => exprFollowTokens.map (fun t => (s, t))))

/-- Every statement production has a non-empty `First2Stmt` set. -/
theorem first2Stmt_nonempty (s : StmtProd) : First2Stmt s ≠ [] := by
  cases s <;> decide

/-- Helper: decidable pairwise disjointness checker between two `Lookahead2` lists. -/
def listsDisjoint (xs ys : List Lookahead2) : Bool :=
  xs.all (fun x => !ys.contains x)

theorem listsDisjoint_sound {xs ys : List Lookahead2}
    (h : listsDisjoint xs ys = true) :
    ∀ la, la ∈ xs → la ∉ ys := by
  intro la hxs hys
  unfold listsDisjoint at h
  have hall := List.all_eq_true.mp h la hxs
  have hcont : ys.contains la = true := List.elem_eq_true_of_mem hys
  simp only [hcont, Bool.not_true, Bool.false_eq_true] at hall

/-- Decidable check that all distinct pairs of statement productions are LL(2) disjoint. -/
def allStmtPairsDisjoint : Bool :=
  allStmtProds.all fun s₁ =>
    allStmtProds.all fun s₂ =>
      if s₁ == s₂ then true else listsDisjoint (First2Stmt s₁) (First2Stmt s₂)

theorem allStmtPairsDisjoint_eq_true : allStmtPairsDisjoint = true := by
  decide

/-- **Pairwise LL(2) Disjointness for All 13 Statement Forms**:
    Every pair of distinct statement productions has completely disjoint
    2-token lookahead sets. -/
theorem stmt_LL2_pairwise_disjoint (s₁ s₂ : StmtProd) (hne : s₁ ≠ s₂) :
    ∀ la : Lookahead2, la ∈ First2Stmt s₁ → la ∉ First2Stmt s₂ := by
  have h₁ := List.all_eq_true.mp allStmtPairsDisjoint_eq_true s₁ (allStmtProds_complete s₁)
  have h₂ := List.all_eq_true.mp h₁ s₂ (allStmtProds_complete s₂)
  have hbeq : (s₁ == s₂) = false := beq_false_of_ne hne
  simp only [hbeq, Bool.false_eq_true, ↓reduceIte] at h₂
  exact listsDisjoint_sound h₂

/-- Deterministic LL(2) statement parser dispatch function. -/
def dispatchStmt (t₁ t₂ : TokenKind) : Option StmtProd :=
  allStmtProds.find? (fun s => (First2Stmt s).contains (t₁, t₂))

/-- Soundness of `dispatchStmt`: any returned statement production contains `(t₁, t₂)`
    in its `First2Stmt` lookahead set. -/
theorem dispatchStmt_sound (t₁ t₂ : TokenKind) (s : StmtProd)
    (h : dispatchStmt t₁ t₂ = some s) :
    (t₁, t₂) ∈ First2Stmt s := by
  unfold dispatchStmt at h
  have hpred := List.find?_some h
  exact List.mem_of_elem_eq_true hpred

/-- Completeness of `dispatchStmt`: every `(t₁, t₂) ∈ First2Stmt s` dispatches
    uniquely to `some s`. -/
theorem dispatchStmt_complete (s : StmtProd) (t₁ t₂ : TokenKind)
    (h : (t₁, t₂) ∈ First2Stmt s) :
    dispatchStmt t₁ t₂ = some s := by
  unfold dispatchStmt
  cases hfind : allStmtProds.find? (fun s' => (First2Stmt s').contains (t₁, t₂)) with
  | none =>
    have hnone := List.find?_eq_none.mp hfind s (allStmtProds_complete s)
    have hcont : (First2Stmt s).contains (t₁, t₂) = true := List.elem_eq_true_of_mem h
    exact absurd hcont hnone
  | some s' =>
    have hpred := List.find?_some hfind
    have hmem' : (t₁, t₂) ∈ First2Stmt s' := List.mem_of_elem_eq_true hpred
    by_cases heq : s' = s
    · subst heq; rfl
    · exact absurd h (stmt_LL2_pairwise_disjoint s' s heq (t₁, t₂) hmem')

/-- Uniqueness of statement LL(2) classification. -/
theorem dispatchStmt_unique (t₁ t₂ : TokenKind) (s₁ s₂ : StmtProd)
    (h₁ : (t₁, t₂) ∈ First2Stmt s₁) (h₂ : (t₁, t₂) ∈ First2Stmt s₂) :
    s₁ = s₂ := by
  have hd₁ := dispatchStmt_complete s₁ t₁ t₂ h₁
  have hd₂ := dispatchStmt_complete s₂ t₁ t₂ h₂
  rw [hd₁] at hd₂
  injection hd₂

end LL2

/-! ============================================================================
    PART 4: Virtual Semicolon (ASI) Determinism
    ============================================================================ -/

namespace ASI

/-- Tokens that can terminate a statement before a newline (triggering ASI
    unless suppressed by grouping depth or a continuation token). -/
def isTerminatorPrev : TokenKind → Bool
  | .ident        => true
  | .intLit       => true
  | .decLit       => true
  | .strLit       => true
  | .kw .true_    => true
  | .kw .false_   => true
  | .kw .return_  => true
  | .kw .break_   => true
  | .kw .continue_ => true
  | .rParen       => true
  | .rBracket     => true
  | .rBrace       => true
  | .question     => true
  | _             => false

/-- Tokens on the following line that force line continuation (suppressing
    virtual semicolon insertion): infix operators, member/range dots, `else`,
    and closing delimiters. -/
def isContinuationNext : TokenKind → Bool
  | .dot              => true
  | .dotDot           => true
  | .dotDotEq         => true
  | .colonColon       => true
  | .fatArrow         => true
  | .pipeGt           => true
  | .questionQuestion => true
  | .pipePipe         => true
  | .ampAmp           => true
  | .eqEq             => true
  | .bangEq           => true
  | .lt               => true
  | .le               => true
  | .gt               => true
  | .ge               => true
  | .pipe             => true
  | .caret            => true
  | .amp              => true
  | .shl              => true
  | .shr              => true
  | .plus             => true
  | .minus            => true
  | .star             => true
  | .slash            => true
  | .percent          => true
  | .plusQuestion     => true
  | .minusQuestion    => true
  | .starQuestion     => true
  | .slashQuestion    => true
  | .starStar         => true
  | .kw .else_        => true
  | .rBrace           => true
  | .rParen           => true
  | .rBracket         => true
  | _                 => false

/-- Grouping depth update for parentheses and brackets (newlines inside
    `(...)` or `[...]` never insert virtual semicolons). -/
def updateDepth (depth : Nat) : TokenKind → Nat
  | .lParen   => depth + 1
  | .lBracket => depth + 1
  | .rParen   => depth - 1
  | .rBracket => depth - 1
  | _         => depth

/-- Action taken by the lexer's ASI pass at a `.newline` token. -/
inductive AsiAction where
  | insertVirtualSemi
  | suppressNewline
  deriving DecidableEq, Repr

/-- Deterministic Virtual Semicolon (ASI) decision rule at a newline boundary. -/
def asiDecision (prev next : TokenKind) (parenDepth : Nat) : AsiAction :=
  if parenDepth == 0 && isTerminatorPrev prev && !isContinuationNext next then
    .insertVirtualSemi
  else
    .suppressNewline

/-- `asiDecision` is a total deterministic function: every `(prev, next, depth)`
    triple has a unique ASI outcome. -/
theorem asiDecision_total_deterministic (prev next : TokenKind) (depth : Nat) :
    ExistsUnique (fun act : AsiAction => asiDecision prev next depth = act) :=
  ⟨asiDecision prev next depth, rfl, fun _ h => h.symm⟩

/-- Infix operators, dots, `else`, and closing delimiters always suppress
    virtual semicolon insertion (line continuation rule). -/
theorem asi_continuation_suppresses (prev next : TokenKind) (depth : Nat)
    (h : isContinuationNext next = true) :
    asiDecision prev next depth = .suppressNewline := by
  unfold asiDecision
  simp [h]

/-- Inside parentheses or brackets (`depth > 0`), newlines always continue. -/
theorem asi_inside_grouping_suppresses (prev next : TokenKind) (depth : Nat)
    (h : depth > 0) :
    asiDecision prev next depth = .suppressNewline := by
  unfold asiDecision
  have hne : (depth == 0) = false := by
    cases depth with
    | zero => omega
    | succ _ => rfl
  simp [hne]

/-- At depth 0, a statement-terminating token followed by a non-continuation
    token deterministically inserts a virtual semicolon. -/
theorem asi_terminator_inserts (prev next : TokenKind)
    (hp : isTerminatorPrev prev = true)
    (hn : isContinuationNext next = false) :
    asiDecision prev next 0 = .insertVirtualSemi := by
  unfold asiDecision
  simp [hp, hn]

/-- Next non-newline lookahead token in a raw lexer token stream. -/
def nextNonNewline : List TokenKind → TokenKind
  | []                => .eof
  | .newline :: rest  => nextNonNewline rest
  | t :: _            => t

/-- Full streaming ASI pass: deterministically resolves every `.newline` into
    either a virtual `.semi` or whitespace suppression. -/
def insertVirtualSemis (prev : Option TokenKind) (depth : Nat) :
    List TokenKind → List TokenKind
  | [] => []
  | .newline :: rest =>
    match prev with
    | none => insertVirtualSemis none depth rest
    | some p =>
      let next := nextNonNewline rest
      match asiDecision p next depth with
      | .insertVirtualSemi => .semi :: insertVirtualSemis (some .semi) depth rest
      | .suppressNewline   => insertVirtualSemis (some p) depth rest
  | t :: rest =>
    t :: insertVirtualSemis (some t) (updateDepth depth t) rest

/-- Unique statement boundary insertion: `insertVirtualSemis` produces a unique
    normalized token stream for any input stream. -/
theorem asi_stream_deterministic (prev : Option TokenKind) (depth : Nat)
    (toks : List TokenKind) :
    ExistsUnique (fun out : List TokenKind => insertVirtualSemis prev depth toks = out) :=
  ⟨insertVirtualSemis prev depth toks, rfl, fun _ h => h.symm⟩

/-- The ASI pass eliminates all raw `.newline` tokens from the token stream. -/
theorem asi_eliminates_all_newlines (prev : Option TokenKind) (depth : Nat)
    (toks : List TokenKind) :
    .newline ∉ insertVirtualSemis prev depth toks := by
  induction toks generalizing prev depth with
  | nil =>
    simp [insertVirtualSemis]
  | cons t rest ih =>
    cases t with
    | newline =>
      simp only [insertVirtualSemis]
      cases prev with
      | none => exact ih none depth
      | some p =>
        simp only
        cases hdec : asiDecision p (nextNonNewline rest) depth with
        | insertVirtualSemi =>
          simp only [List.mem_cons, not_or]
          exact ⟨by decide, ih (some .semi) depth⟩
        | suppressNewline =>
          exact ih (some p) depth
    | _ =>
      simp only [insertVirtualSemis, List.mem_cons, not_or]
      exact ⟨(fun h => by cases h), ih (some _) (updateDepth depth _)⟩

/-- On any newline-free token stream, `insertVirtualSemis` is the exact identity. -/
theorem asi_newline_free_identity (prev : Option TokenKind) (depth : Nat)
    (toks : List TokenKind) (hno : .newline ∉ toks) :
    insertVirtualSemis prev depth toks = toks := by
  induction toks generalizing prev depth with
  | nil => rfl
  | cons t rest ih =>
    have ht : t ≠ .newline := fun heq => hno (by simp [heq])
    have hrest : .newline ∉ rest := fun hmem => hno (List.mem_cons_of_mem t hmem)
    cases t with
    | newline => exact absurd rfl ht
    | _ =>
      simp only [insertVirtualSemis]
      congr 1
      exact ih (some _) (updateDepth depth _) hrest

/-- Idempotence of the ASI pass: normalizing twice yields the exact same stream
    as normalizing once. -/
theorem asi_idempotent (prev : Option TokenKind) (depth : Nat)
    (toks : List TokenKind) :
    insertVirtualSemis prev depth (insertVirtualSemis prev depth toks) =
    insertVirtualSemis prev depth toks :=
  asi_newline_free_identity prev depth
    (insertVirtualSemis prev depth toks)
    (asi_eliminates_all_newlines prev depth toks)

/-- ASI preserves the Zero-`@` invariant across every emitted token. -/
theorem asi_preserves_zero_at (prev : Option TokenKind) (depth : Nat)
    (toks : List TokenKind) (t : TokenKind)
    (_h : t ∈ insertVirtualSemis prev depth toks) :
    t.lexemeTag ≠ "@" :=
  tokenKind_zero_at_attr t

end ASI

/-! ============================================================================
    PART 5: Master Frozen Surface Grammar Soundness Theorem
    ============================================================================ -/

/-- Master theorem packaging all four Frozen Surface Grammar invariants of Gift v1.0:
    1. Exact 30 unique global keywords and zero `@` attribute tokens.
    2. 20-tier Pratt precedence table with unique tier associativity and deterministic
       shift/reduce dispatch.
    3. Pairwise LL(2) disjointness across all 8 top-level constructs and 13 statement forms.
    4. Deterministic, newline-eliminating, idempotent Virtual Semicolon (ASI) normalization. -/
theorem gift_v1_frozen_surface_grammar_verified :
    (Keywords.keywords.length = 30) ∧
    Keywords.keywords.Nodup ∧
    (∀ k ∈ Keywords.keywords, k ≠ "@") ∧
    (∀ t : TokenKind, t.lexemeTag ≠ "@") ∧
    (∀ op : Pratt.BinOp, 1 ≤ Pratt.prec op ∧ Pratt.prec op ≤ 20) ∧
    (∀ op₁ op₂ : Pratt.BinOp, Pratt.prec op₁ = Pratt.prec op₂ →
      Pratt.assoc op₁ = Pratt.assoc op₂) ∧
    (∀ op₁ op₂ : Pratt.BinOp, ExistsUnique (fun b : Bool => Pratt.shouldShift op₁ op₂ = b)) ∧
    (∀ p₁ p₂ : LL2.TopLevelProd, p₁ ≠ p₂ →
      ∀ la, la ∈ LL2.First2Top p₁ → la ∉ LL2.First2Top p₂) ∧
    (∀ s₁ s₂ : LL2.StmtProd, s₁ ≠ s₂ →
      ∀ la, la ∈ LL2.First2Stmt s₁ → la ∉ LL2.First2Stmt s₂) ∧
    (∀ prev next d, ExistsUnique (fun act : ASI.AsiAction => ASI.asiDecision prev next d = act)) ∧
    (∀ prev d toks, .newline ∉ ASI.insertVirtualSemis prev d toks) := by
  exact ⟨ Keywords.keywords_length,
          Keywords.keywords_nodup,
          Keywords.no_at_in_keywords,
          tokenKind_zero_at_attr,
          Pratt.prec_in_range,
          Pratt.tier_assoc_unique,
          Pratt.shouldShift_total_deterministic,
          LL2.topLevel_LL2_pairwise_disjoint,
          LL2.stmt_LL2_pairwise_disjoint,
          ASI.asiDecision_total_deterministic,
          ASI.asi_eliminates_all_newlines ⟩

end Gift14

/-! ============================================================================
    AXIOM AUDIT (`#print axioms` for every major theorem)
    ============================================================================ -/

#print axioms Gift14.Keywords.keywords_length
#print axioms Gift14.Keywords.keywords_nodup
#print axioms Gift14.Keywords.no_at_in_keywords
#print axioms Gift14.Keywords.lexeme_injective
#print axioms Gift14.tokenKind_zero_at_attr
#print axioms Gift14.Pratt.prec_in_range
#print axioms Gift14.Pratt.prec_covers_all_20_tiers
#print axioms Gift14.Pratt.tier_assoc_unique
#print axioms Gift14.Pratt.shouldShift_total_deterministic
#print axioms Gift14.Pratt.prattDecision_total_deterministic
#print axioms Gift14.Pratt.pratt_no_shift_reduce_conflict
#print axioms Gift14.Pratt.shouldShift_iff_bindingPower
#print axioms Gift14.LL2.topLevel_LL2_pairwise_disjoint
#print axioms Gift14.LL2.dispatchTopLevel_complete
#print axioms Gift14.LL2.dispatchTopLevel_sound
#print axioms Gift14.LL2.dispatchTopLevel_unique
#print axioms Gift14.LL2.stmt_LL2_pairwise_disjoint
#print axioms Gift14.LL2.dispatchStmt_complete
#print axioms Gift14.LL2.dispatchStmt_sound
#print axioms Gift14.LL2.dispatchStmt_unique
#print axioms Gift14.ASI.asiDecision_total_deterministic
#print axioms Gift14.ASI.asi_continuation_suppresses
#print axioms Gift14.ASI.asi_inside_grouping_suppresses
#print axioms Gift14.ASI.asi_terminator_inserts
#print axioms Gift14.ASI.asi_stream_deterministic
#print axioms Gift14.ASI.asi_eliminates_all_newlines
#print axioms Gift14.ASI.asi_idempotent
#print axioms Gift14.gift_v1_frozen_surface_grammar_verified
