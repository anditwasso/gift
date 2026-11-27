-- SPDX-License-Identifier: MPL-2.0
-- @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-
  Gift14_Complete44LL1Grammar.lean
  Gift (ADR-063 / ADR-064) Frozen LL(1) Grammar & Kernel-Level Completeness Proof


  Hard constraints:
  - Pure Lean 4 Core (`Init`), zero external dependencies
  - Zero `sorry`, zero `admit`, zero custom `axiom`, zero `native_decide`
  - Strictly frozen 14 global keywords (excluding legacy module/fn/let/if)
  - Single `{ ... }` block mode, 44 complete LL(1) productions
-/


namespace Gift14.Complete44LL1Grammar


/-! ## 1. Lexical Terminals and 14 Frozen Global Keywords -/


inductive Terminal where
  -- 14 strictly frozen global keywords (ADR-063 / ADR-064)
  | kwAlways
  | kwKeep
  | kwNever
  | kwWhen
  | kwElse
  | kwCheck
  | kwMatch
  | kwFor
  | kwPort
  | kwBind
  | kwUnit
  | kwDecide
  | kwTrue
  | kwFalse
  -- Contextual keyword (used only in `for ident in expr { ... }`, excluded from global keywords)
  | ctxIn
  -- Identifiers and scalar literals
  | ident
  | lit
  -- Delimiters and punctuation
  | lbrace    -- {
  | rbrace    -- }
  | lparen    -- (
  | rparen    -- )
  | lbrack    -- [
  | rbrack    -- ]
  | colon     -- :
  | comma     -- ,
  -- Operators and arrows
  | eq        -- =
  | arrow     -- =>
  | larrow    -- <-
  | plusEq    -- +=
  | minusEq   -- -=
  | binOp     -- Binary operator
  -- End-of-input marker
  | eof
  deriving DecidableEq, BEq, Repr


def frozenKeywords : List Terminal :=
  [ .kwAlways, .kwKeep, .kwNever, .kwWhen, .kwElse, .kwCheck, .kwMatch,
    .kwFor, .kwPort, .kwBind, .kwUnit, .kwDecide, .kwTrue, .kwFalse ]


def allTerminals : List Terminal :=
  [ .kwAlways, .kwKeep, .kwNever, .kwWhen, .kwElse, .kwCheck, .kwMatch,
    .kwFor, .kwPort, .kwBind, .kwUnit, .kwDecide, .kwTrue, .kwFalse,
    .ctxIn, .ident, .lit,
    .lbrace, .rbrace, .lparen, .rparen, .lbrack, .rbrack, .colon, .comma,
    .eq, .arrow, .larrow, .plusEq, .minusEq, .binOp, .eof ]


theorem mem_allTerminals (t : Terminal) : t ∈ allTerminals := by
  cases t <;> simp [allTerminals]


/-! ## 2. Nonterminals and Production Data Structures -/


inductive NonTerminal where
  | Program
  | Block
  | StmtList
  | Stmt
  | StmtIdentTail
  | ElseOpt
  | MatchArmList
  | Expr
  | ExprTail
  | Atom
  | Lit
  | CallOpt
  | EntryListOpt
  | EntryListTail
  | ColonExprOpt
  | BracketBody
  deriving DecidableEq, BEq, Repr


def allNonTerminals : List NonTerminal :=
  [ .Program, .Block, .StmtList, .Stmt, .StmtIdentTail, .ElseOpt,
    .MatchArmList, .Expr, .ExprTail, .Atom, .Lit, .CallOpt,
    .EntryListOpt, .EntryListTail, .ColonExprOpt, .BracketBody ]


theorem mem_allNonTerminals (nt : NonTerminal) : nt ∈ allNonTerminals := by
  cases nt <;> simp [allNonTerminals]


inductive Symbol where
  | term (t : Terminal)
  | nonterm (nt : NonTerminal)
  deriving DecidableEq, BEq, Repr


structure ProdRule where
  id  : Nat
  lhs : NonTerminal
  rhs : List Symbol
  deriving DecidableEq, BEq, Repr


/-! ## 3. 44 Complete LL(1) Productions (Single `{ ... }` Block Mode) -/


def grammar : List ProdRule :=
  [ -- Program entry point and single `{ ... }` block
    ⟨ 1, .Program,       [.nonterm .StmtList, .term .eof]⟩,
    ⟨ 2, .Block,         [.term .lbrace, .nonterm .StmtList, .term .rbrace]⟩,
    ⟨ 3, .StmtList,      [.nonterm .Stmt, .nonterm .StmtList]⟩,
    ⟨ 4, .StmtList,      []⟩,
    -- Declarations, constraints, bindings, and control-flow statements
    ⟨ 5, .Stmt,          [.term .kwUnit, .term .ident, .nonterm .Block]⟩,
    ⟨ 6, .Stmt,          [.term .kwPort, .term .ident, .nonterm .Block]⟩,
    ⟨ 7, .Stmt,          [.term .kwDecide, .term .ident, .term .lparen,
                          .nonterm .EntryListOpt, .term .rparen, .nonterm .Block]⟩,
    ⟨ 8, .Stmt,          [.term .kwAlways, .nonterm .Expr]⟩,
    ⟨ 9, .Stmt,          [.term .kwKeep, .nonterm .Expr]⟩,
    ⟨10, .Stmt,          [.term .kwNever, .nonterm .Expr]⟩,
    ⟨11, .Stmt,          [.term .kwBind, .term .ident, .term .eq, .nonterm .Expr]⟩,
    ⟨12, .Stmt,          [.term .kwCheck, .nonterm .Expr, .term .kwElse, .nonterm .Block]⟩,
    ⟨13, .Stmt,          [.term .kwFor, .term .ident, .term .ctxIn,
                          .nonterm .Expr, .nonterm .Block]⟩,
    ⟨14, .Stmt,          [.term .kwWhen, .nonterm .Expr, .nonterm .Block, .nonterm .ElseOpt]⟩,
    ⟨15, .Stmt,          [.term .kwMatch, .nonterm .Expr, .term .lbrace,
                          .nonterm .MatchArmList, .term .rbrace]⟩,
    ⟨16, .Stmt,          [.term .ident, .nonterm .StmtIdentTail]⟩,
    -- Left-factored identifier-led statements: `<-` / `+=` / `-=` / call and expression statements
    ⟨17, .StmtIdentTail, [.term .larrow, .nonterm .Expr]⟩,
    ⟨18, .StmtIdentTail, [.term .plusEq, .nonterm .Expr]⟩,
    ⟨19, .StmtIdentTail, [.term .minusEq, .nonterm .Expr]⟩,
    ⟨20, .StmtIdentTail, [.nonterm .CallOpt, .nonterm .ExprTail]⟩,
    -- `when ... else { ... }` branches
    ⟨21, .ElseOpt,       [.term .kwElse, .nonterm .Block]⟩,
    ⟨22, .ElseOpt,       []⟩,
    -- `match` arm list (supports identifier, literal, constructor, and collection patterns)
    ⟨23, .MatchArmList,  [.nonterm .Atom, .term .arrow,
                          .nonterm .Block, .nonterm .MatchArmList]⟩,
    ⟨24, .MatchArmList,  []⟩,
    -- Expressions and atomic terms
    ⟨25, .Expr,          [.nonterm .Atom, .nonterm .ExprTail]⟩,
    ⟨26, .ExprTail,      [.term .binOp, .nonterm .Atom, .nonterm .ExprTail]⟩,
    ⟨27, .ExprTail,      []⟩,
    ⟨28, .Atom,          [.term .ident, .nonterm .CallOpt]⟩,
    ⟨29, .Atom,          [.nonterm .Lit]⟩,
    ⟨30, .Atom,          [.term .lparen, .nonterm .Expr, .term .rparen]⟩,
    ⟨31, .Atom,          [.term .lbrack, .nonterm .BracketBody]⟩,
    -- Literals (including `true` / `false`)
    ⟨32, .Lit,           [.term .lit]⟩,
    ⟨33, .Lit,           [.term .kwTrue]⟩,
    ⟨34, .Lit,           [.term .kwFalse]⟩,
    -- Constructor and call arguments `Vault(k: v)` / positional arguments
    ⟨35, .CallOpt,       [.term .lparen, .nonterm .EntryListOpt, .term .rparen]⟩,
    ⟨36, .CallOpt,       []⟩,
    ⟨37, .EntryListOpt,  [.nonterm .Expr, .nonterm .ColonExprOpt, .nonterm .EntryListTail]⟩,
    ⟨38, .EntryListOpt,  []⟩,
    ⟨39, .EntryListTail, [.term .comma, .nonterm .Expr,
                          .nonterm .ColonExprOpt, .nonterm .EntryListTail]⟩,
    ⟨40, .EntryListTail, []⟩,
    ⟨41, .ColonExprOpt,  [.term .colon, .nonterm .Expr]⟩,
    ⟨42, .ColonExprOpt,  []⟩,
    -- Bracketed collections: `[:]` empty map, `[]` empty list, `[k: v]` map, `[e1, e2]` list
    ⟨43, .BracketBody,   [.term .colon, .term .rbrack]⟩,
    ⟨44, .BracketBody,   [.nonterm .EntryListOpt, .term .rbrack]⟩
  ]


/-! ## 4. Basic List and Boolean Helper Lemmas (Pure `Init`, No Version-Sensitive Dependencies) -/


def listAll {α : Type} (p : α → Bool) : List α → Bool
  | []      => true
  | a :: as => p a && listAll p as


def listAny {α : Type} (p : α → Bool) : List α → Bool
  | []      => false
  | a :: as => p a || listAny p as


def memTerm (t : Terminal) (ts : List Terminal) : Bool :=
  listAny (fun x => decide (x = t)) ts


def listNoDup {α : Type} [DecidableEq α] : List α → Bool
  | []      => true
  | a :: as => !(listAny (fun x => decide (x = a)) as) && listNoDup as


private theorem listAll_mem {α : Type} {p : α → Bool} :
    ∀ {xs : List α}, listAll p xs = true → ∀ x, x ∈ xs → p x = true
  | [], _, _, h => nomatch h
  | a :: as, hall, x, hx => by
      unfold listAll at hall
      cases hpa : p a with
      | false => simp [hpa] at hall
      | true  =>
          simp [hpa] at hall
          cases hx with
          | head => exact hpa
          | tail _ hmem => exact listAll_mem hall x hmem


private theorem of_bool_and {a b : Bool} (h : (a && b) = true) :
    a = true ∧ b = true := by
  cases a <;> cases b <;> simp at h ⊢


private theorem of_bool_imp {a b : Bool} (h : (!a || b) = true) (ha : a = true) :
    b = true := by
  subst ha
  simpa using h


private theorem of_bool_disjoint {a b : Bool} (h : (!(a && b)) = true)
    (ha : a = true) (hb : b = true) : False := by
  subst ha; subst hb
  simp at h


private theorem of_bool_or {a b : Bool} (h : a = true ∨ b = true) :
    (a || b) = true := by
  cases h with
  | inl ha => simp [ha]
  | inr hb => simp [hb]


/-! ## 5. Basic Theorems on Frozen Keyword and Production Counts -/


theorem frozen_keywords_count : frozenKeywords.length = 14 := rfl


theorem frozen_keywords_nodup : listNoDup frozenKeywords = true := by decide


theorem contextual_in_not_frozen : memTerm .ctxIn frozenKeywords = false := by decide


theorem grammar_productions_count : grammar.length = 44 := rfl


def keywordAppearsInGrammar (kw : Terminal) : Bool :=
  listAny (fun p => listAny (fun s => decide (s = .term kw)) p.rhs) grammar


theorem all_frozen_keywords_used :
    listAll keywordAppearsInGrammar frozenKeywords = true := by decide


/-! ## 6. Standard Inductive Semantics: `Nullable` / `First` / `Follow` / `Predict` -/


mutual
  inductive Nullable : NonTerminal → Prop where
    | rule (p : ProdRule) :
        p ∈ grammar → SeqNullable p.rhs → Nullable p.lhs


  inductive SeqNullable : List Symbol → Prop where
    | nil : SeqNullable []
    | cons (nt : NonTerminal) (rest : List Symbol) :
        Nullable nt → SeqNullable rest → SeqNullable (.nonterm nt :: rest)
end


mutual
  inductive First : NonTerminal → Terminal → Prop where
    | rule (p : ProdRule) (t : Terminal) :
        p ∈ grammar → FirstSeq p.rhs t → First p.lhs t


  inductive FirstSeq : List Symbol → Terminal → Prop where
    | headTerm (t : Terminal) (rest : List Symbol) :
        FirstSeq (.term t :: rest) t
    | headNonTerm (nt : NonTerminal) (rest : List Symbol) (t : Terminal) :
        First nt t → FirstSeq (.nonterm nt :: rest) t
    | skipNullable (nt : NonTerminal) (rest : List Symbol) (t : Terminal) :
        Nullable nt → FirstSeq rest t → FirstSeq (.nonterm nt :: rest) t
end


inductive Follow : NonTerminal → Terminal → Prop where
  | startEof :
      Follow .Program .eof
  | nextFirst (p : ProdRule) (pre suf : List Symbol) (B : NonTerminal) (t : Terminal) :
      p ∈ grammar →
      p.rhs = pre ++ [.nonterm B] ++ suf →
      FirstSeq suf t →
      Follow B t
  | propagate (p : ProdRule) (pre suf : List Symbol) (B : NonTerminal) (t : Terminal) :
      p ∈ grammar →
      p.rhs = pre ++ [.nonterm B] ++ suf →
      SeqNullable suf →
      Follow p.lhs t →
      Follow B t


def Predict (p : ProdRule) (t : Terminal) : Prop :=
  FirstSeq p.rhs t ∨ (SeqNullable p.rhs ∧ Follow p.lhs t)


/-! ## 7. Static Table Definitions (for Kernel `by decide` Closure Verification) -/


def nullableTab : NonTerminal → Bool
  | .Program       => false
  | .Block         => false
  | .StmtList      => true
  | .Stmt          => false
  | .StmtIdentTail => true
  | .ElseOpt       => true
  | .MatchArmList  => true
  | .Expr          => false
  | .ExprTail      => true
  | .Atom          => false
  | .Lit           => false
  | .CallOpt       => true
  | .EntryListOpt  => true
  | .EntryListTail => true
  | .ColonExprOpt  => true
  | .BracketBody   => false


def seqNullableTab : List Symbol → Bool
  | []                 => true
  | .term _ :: _       => false
  | .nonterm nt :: xs  => nullableTab nt && seqNullableTab xs


private def stmtFirstList : List Terminal :=
  [ .kwUnit, .kwPort, .kwDecide, .kwAlways, .kwKeep, .kwNever,
    .kwBind, .kwCheck, .kwFor, .kwWhen, .kwMatch, .ident ]


private def litFirstList : List Terminal :=
  [ .lit, .kwTrue, .kwFalse ]


private def atomFirstList : List Terminal :=
  [ .ident, .lit, .kwTrue, .kwFalse, .lparen, .lbrack ]


def firstList : NonTerminal → List Terminal
  | .Program       => .eof :: stmtFirstList
  | .Block         => [.lbrace]
  | .StmtList      => stmtFirstList
  | .Stmt          => stmtFirstList
  | .StmtIdentTail => [.larrow, .plusEq, .minusEq, .lparen, .binOp]
  | .ElseOpt       => [.kwElse]
  | .MatchArmList  => atomFirstList
  | .Expr          => atomFirstList
  | .ExprTail      => [.binOp]
  | .Atom          => atomFirstList
  | .Lit           => litFirstList
  | .CallOpt       => [.lparen]
  | .EntryListOpt  => atomFirstList
  | .EntryListTail => [.comma]
  | .ColonExprOpt  => [.colon]
  | .BracketBody   => .colon :: .rbrack :: atomFirstList


def firstTab (nt : NonTerminal) (t : Terminal) : Bool :=
  memTerm t (firstList nt)


def seqFirstTab : List Symbol → Terminal → Bool
  | [], _                => false
  | .term a :: _, t      => decide (a = t)
  | .nonterm nt :: xs, t => firstTab nt t || (nullableTab nt && seqFirstTab xs t)


private def stmtFollowList : List Terminal :=
  .eof :: .rbrace :: stmtFirstList


private def exprFollowList : List Terminal :=
  .kwElse :: .lbrace :: .colon :: .comma :: .rparen :: .rbrack :: stmtFollowList


private def atomFollowList : List Terminal :=
  .arrow :: .binOp :: exprFollowList


private def blockFollowList : List Terminal :=
  .kwElse :: .lit :: .kwTrue :: .kwFalse :: .lparen :: .lbrack :: stmtFollowList


def followList : NonTerminal → List Terminal
  | .Program       => [.eof]
  | .Block         => blockFollowList
  | .StmtList      => [.eof, .rbrace]
  | .Stmt          => stmtFollowList
  | .StmtIdentTail => stmtFollowList
  | .ElseOpt       => stmtFollowList
  | .MatchArmList  => [.rbrace]
  | .Expr          => exprFollowList
  | .ExprTail      => exprFollowList
  | .Atom          => atomFollowList
  | .Lit           => atomFollowList
  | .CallOpt       => atomFollowList
  | .EntryListOpt  => [.rparen, .rbrack]
  | .EntryListTail => [.rparen, .rbrack]
  | .ColonExprOpt  => [.comma, .rparen, .rbrack]
  | .BracketBody   => atomFollowList


def followTab (nt : NonTerminal) (t : Terminal) : Bool :=
  memTerm t (followList nt)


def predictTab (p : ProdRule) (t : Terminal) : Bool :=
  seqFirstTab p.rhs t || (seqNullableTab p.rhs && followTab p.lhs t)


/-! ## 8. Table Closure Checks and Inductive Semantics Soundness -/


-- 8.1 Nullable closure
def checkNullableClosed : Bool :=
  listAll (fun p => !(seqNullableTab p.rhs) || nullableTab p.lhs) grammar


theorem checkNullableClosed_true : checkNullableClosed = true := by decide


mutual
  theorem nullable_sound {nt : NonTerminal} : Nullable nt → nullableTab nt = true
    | .rule p hp hseq =>
        of_bool_imp (listAll_mem checkNullableClosed_true p hp) (seqNullable_sound hseq)


  theorem seqNullable_sound {xs : List Symbol} : SeqNullable xs → seqNullableTab xs = true
    | .nil => rfl
    | .cons nt rest hnt hrest => by
        simp [seqNullableTab, nullable_sound hnt, seqNullable_sound hrest]
end


-- 8.2 First closure
def checkFirstClosed : Bool :=
  listAll (fun p =>
    listAll (fun t => !(seqFirstTab p.rhs t) || firstTab p.lhs t) allTerminals
  ) grammar


theorem checkFirstClosed_true : checkFirstClosed = true := by decide


mutual
  theorem first_sound {nt : NonTerminal} {t : Terminal} :
      First nt t → firstTab nt t = true
    | .rule p _ hp hseq =>
        have hpt := listAll_mem (listAll_mem checkFirstClosed_true p hp) t (mem_allTerminals t)
        of_bool_imp hpt (firstSeq_sound hseq)


  theorem firstSeq_sound {xs : List Symbol} {t : Terminal} :
      FirstSeq xs t → seqFirstTab xs t = true
    | .headTerm t rest => by
        simp [seqFirstTab]
    | .headNonTerm nt rest t hnt => by
        simp [seqFirstTab, first_sound hnt]
    | .skipNullable nt rest t hnull hrest => by
        simp [seqFirstTab, nullable_sound hnull, firstSeq_sound hrest]
end


-- 8.3 Follow closure
def nonTermSuffixes : List Symbol → List (NonTerminal × List Symbol)
  | []                  => []
  | .term _ :: rest     => nonTermSuffixes rest
  | .nonterm B :: rest  => (B, rest) :: nonTermSuffixes rest


private theorem mem_nonTermSuffixes_of_append :
    ∀ (pre suf : List Symbol) (B : NonTerminal),
      (B, suf) ∈ nonTermSuffixes (pre ++ [.nonterm B] ++ suf)
  | [], suf, B => by
      simp [nonTermSuffixes]
  | .term _ :: pre, suf, B => by
      simpa [nonTermSuffixes] using mem_nonTermSuffixes_of_append pre suf B
  | .nonterm _ :: pre, suf, B => by
      simp [nonTermSuffixes]
      exact Or.inr (by simpa [List.append_assoc] using mem_nonTermSuffixes_of_append pre suf B)


def checkFollowClosed : Bool :=
  followTab .Program .eof &&
  listAll (fun p =>
    listAll (fun pair =>
      let B := pair.1
      let suf := pair.2
      listAll (fun t =>
        (!(seqFirstTab suf t) || followTab B t) &&
        (!(seqNullableTab suf && followTab p.lhs t) || followTab B t)
      ) allTerminals
    ) (nonTermSuffixes p.rhs)
  ) grammar


theorem checkFollowClosed_true : checkFollowClosed = true := by decide


theorem follow_sound {B : NonTerminal} {t : Terminal} :
    Follow B t → followTab B t = true
  | .startEof =>
      (of_bool_and checkFollowClosed_true).1
  | .nextFirst p pre suf B t hp hrhs hfirst => by
      have hrules := (of_bool_and checkFollowClosed_true).2
      have hp_ok := listAll_mem hrules p hp
      have hmem : (B, suf) ∈ nonTermSuffixes p.rhs := by
        rw [hrhs]
        exact mem_nonTermSuffixes_of_append pre suf B
      have ht := listAll_mem (listAll_mem hp_ok (B, suf) hmem) t (mem_allTerminals t)
      exact of_bool_imp (of_bool_and ht).1 (firstSeq_sound hfirst)
  | .propagate p pre suf B t hp hrhs hnull hfol => by
      have hrules := (of_bool_and checkFollowClosed_true).2
      have hp_ok := listAll_mem hrules p hp
      have hmem : (B, suf) ∈ nonTermSuffixes p.rhs := by
        rw [hrhs]
        exact mem_nonTermSuffixes_of_append pre suf B
      have ht := listAll_mem (listAll_mem hp_ok (B, suf) hmem) t (mem_allTerminals t)
      have hcond : (seqNullableTab suf && followTab p.lhs t) = true := by
        simp [seqNullable_sound hnull, follow_sound hfol]
      exact of_bool_imp (of_bool_and ht).2 hcond


-- 8.4 Predict soundness
theorem predict_sound {p : ProdRule} {t : Terminal} (h : Predict p t) :
    predictTab p t = true := by
  unfold predictTab
  cases h with
  | inl hf =>
      exact of_bool_or (Or.inl (firstSeq_sound hf))
  | inr hnf =>
      apply of_bool_or
      apply Or.inr
      simp [seqNullable_sound hnf.1, follow_sound hnf.2]


/-! ## 9. Main LL(1) Theorems: FIRST/FOLLOW Disjointness and Predict-Table Uniqueness -/


-- 9.1 FIRST / FOLLOW disjointness theorem
def checkFirstFollowDisjoint : Bool :=
  listAll (fun nt =>
    match nullableTab nt with
    | false => true
    | true  => listAll (fun t => !(firstTab nt t && followTab nt t)) allTerminals
  ) allNonTerminals


theorem checkFirstFollowDisjoint_true : checkFirstFollowDisjoint = true := by decide


theorem grammar_ll1_first_follow_disjoint
    {nt : NonTerminal} {t : Terminal}
    (hnull : Nullable nt) (hfirst : First nt t) :
    ¬ Follow nt t := by
  intro hfol
  have hchk := listAll_mem checkFirstFollowDisjoint_true nt (mem_allNonTerminals nt)
  rw [nullable_sound hnull] at hchk
  have ht := listAll_mem hchk t (mem_allTerminals t)
  exact of_bool_disjoint ht (first_sound hfirst) (follow_sound hfol)


theorem grammar_ll1_prod_first_follow_disjoint
    {p : ProdRule} (hp : p ∈ grammar) {t : Terminal}
    (hnull : SeqNullable p.rhs) (hfirst : FirstSeq p.rhs t) :
    ¬ Follow p.lhs t :=
  grammar_ll1_first_follow_disjoint (Nullable.rule p hp hnull) (First.rule p t hp hfirst)


-- 9.2 LL(1) prediction uniqueness theorem (at most one production matches any `(lhs, lookahead)`)
def checkPredictUnique : Bool :=
  listAll (fun p1 =>
    listAll (fun p2 =>
      match decide (p1.lhs = p2.lhs) with
      | false => true
      | true  =>
        match decide (p1 = p2) with
        | true  => true
        | false =>
          listAll (fun t => !(predictTab p1 t && predictTab p2 t)) allTerminals
    ) grammar
  ) grammar


theorem checkPredictUnique_true : checkPredictUnique = true := by decide


theorem grammar_ll1_predict_unique
    {p1 p2 : ProdRule} (hp1 : p1 ∈ grammar) (hp2 : p2 ∈ grammar)
    {t : Terminal} (hlhs : p1.lhs = p2.lhs)
    (h1 : Predict p1 t) (h2 : Predict p2 t) :
    p1 = p2 := by
  have hchk := listAll_mem (listAll_mem checkPredictUnique_true p1 hp1) p2 hp2
  rw [decide_eq_true hlhs] at hchk
  by_cases heq : p1 = p2
  · exact heq
  · rw [decide_eq_false heq] at hchk
    have ht := listAll_mem hchk t (mem_allTerminals t)
    exact False.elim (of_bool_disjoint ht (predict_sound h1) (predict_sound h2))


-- 9.3 Deterministic LL(1) table lookup function and proof of <= 1 matching production
def predictCandidates (lhs : NonTerminal) (t : Terminal) : List ProdRule :=
  grammar.filter fun p => decide (p.lhs = lhs) && predictTab p t


def ll1Lookup (lhs : NonTerminal) (t : Terminal) : Option ProdRule :=
  (predictCandidates lhs t).head?


def checkPredictTableAtMostOne : Bool :=
  listAll (fun lhs =>
    listAll (fun t => decide ((predictCandidates lhs t).length ≤ 1)) allTerminals
  ) allNonTerminals


theorem checkPredictTableAtMostOne_true : checkPredictTableAtMostOne = true := by decide


theorem ll1_predict_table_at_most_one (lhs : NonTerminal) (t : Terminal) :
    (predictCandidates lhs t).length ≤ 1 := by
  have h := listAll_mem
    (listAll_mem checkPredictTableAtMostOne_true lhs (mem_allNonTerminals lhs))
    t (mem_allTerminals t)
  exact of_decide_eq_true h


end Gift14.Complete44LL1Grammar