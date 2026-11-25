# 27. Gift v1.0 — Third-Round Exhaustive SSOT Consistency & Residual-Drift Audit

> **Scope:** Programmatic & manual verification across the entire `gift_vnext_master_spec_m1_m33/` archive (`00_INDEX.md`–`18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `ADR_PART1`–`ADR_PART5`, `APPENDIX_A`–`APPENDIX_C`, and `examples/01`–`04`).  
> **Mode:** Pure design audit (zero Rust implementation). All patches below are formatted deterministically for M34 ZIP assembly; source files in `gift_vnext_master_spec_m1_m33/` were left untouched to avoid parallel write races.

---

## Executive Audit Summary

| Audit Dimension | Scope Checked | Violations Found | Severity | Status |
| :--- | :--- | :---: | :---: | :--- |
| **1. Residual `@` Attributes** | All Gift code blocks & live prose | **2** (in `08_...md`) | Medium | Patch Ready |
| **2. Deleted Keywords & `decide`** | `loop`, `do`, `pub`, `mut`, `where`, `module`, `on_err`, `async`, `await`, `decide` | **2** (in `01_...md`) | High | Patch Ready |
| **3. Old Built-Ins & `d` Suffix** | `usize`, `uint`, `u8`/`u64`, `bool`, `Instant`, `BoundedStr`, `nil`, `List<T>`, `0.00d` | **35** occurrences across `examples/01`–`04` (+1 note in `05_...md`) | High | Patch Ready |
| **4. Banned Constructs** | `state { ... }` in `design`, `?.`, `\|x\|`, `.<T>`/`::<T>` in live code | **0** live violations | Clean | Verified |
| **5. `var` & Column Alignment** | Mutable `design` fields, call-site `var`, vertical alignment | **4** `design` blocks (`examples/01`–`04`) + **2** alignment sites | High | Patch Ready |
| **6. Cross-SSOT Sync** | `APPENDIX_A`, `13_...md`, `17_...md`, `18_...md`, `00_INDEX.md`, `APPENDIX_C` | **16** discrepancies (incl. 7 missing M33 codes) | Critical | Patch Ready |

---

## 1. Residual `@` Attributes (Outside Historical / Rejection Contexts)

All `@attribute` occurrences in `01_...md`, `02_...md`, `11_...md`, `17_...md`, and `ADR_PART1`–`ADR_PART5` were verified to be historical M15–M28 lineage notes or explicit negative/rejection examples (`E-LEX-NO-AT`). Only **1 file** retains live `@` attribute terminology:

### Patch 1.1 — `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Lines 4–5)
- **Line 4:** `MARCO MUS concrete @test/example counterexamples`
  - **Fix:** Replace `` `@test`/example `` with `` `example` / `property` `` (since `@test` was deleted in M29 and replaced by `spec` `example` clauses).
- **Line 5:** `` `@long_lived` 3-way `std.reconcile` ledger reconciliation sagas ``
  - **Fix:** Replace `` `@long_lived` `` with `` `PersistedCps` ``.

---

## 2. Deleted Keywords & `decide` Demotion

All Gift code blocks are clean of `loop`, `do`, `pub`, `mut`, `where`, `module`, `on_err`, `async`, and `await` (the only matches in `17_...md:535–537` are the intentional `E-SYN-DELETED-KEYWORD` failing snippet). However, the M29–M30 keyword ledger in `01_...md` was never synced to M32 Track 2:

### Patch 2.1 — `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (Lines 16–18)
- **Line 16 (Current):**
  ```markdown
  - 18 Control/Binding/Concurrency/Error: `let`, `var`, `if`, `else`, `match`, `in`, `for`, `while`, `loop`, `break`, `continue`, `with`, `when`, `fail`, `catch`, `is`, `parallel`, `race`, `decide`, `return`
  ```
  *(Actually lists 20 items = 32 global keywords, contradicting the 30-keyword header on line 13 and M32 Track 2.)*
  - **Fix:** Delete `loop` and `decide` so line 16 has the exact 18 items:
    ```markdown
    - 18 Control/Binding/Concurrency/Error: `let`, `var`, `if`, `else`, `match`, `in`, `for`, `while`, `break`, `continue`, `return`, `with`, `when`, `fail`, `catch`, `is`, `parallel`, `race`
    ```
- **Line 18 (Current):** Lists `state` as a contextual keyword and omits M32/M33 contextual keywords.
  - **Fix:** Replace `state` with `states`, `from`, `init`, `const`, `decide`, `compensate` (matching `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` line 24).

---

## 3. Old Built-In Types & Decimal `d` Suffixes

Per M32 Track 1 (`ADR-004`), all primitive/built-in types are `UpperIdent` (`U8`, `U64`, `UInt`, `Bool`, `Vec<T>`, `Str<N>`, `WallTime`) and decimal literals are contextual (`0.00`, no `d` suffix; `E-LEX-NO-TYPE-SUFFIX`). All four `examples/*.gift` files still contain M30 syntax:

### Patch 3.1 — `examples/01_sharded_ledger.gift` (Lines 2, 31, 32)
- **Line 2:** `0.00d` -> `0.00`
- **Line 31:** `0.00d` -> `0.00`
- **Line 32:** `0.00d` -> `0.00`

### Patch 3.2 — `examples/02_ai_refund_workflow.gift` (Lines 2, 16, 37, 47)
- **Line 2:** `0.00d` -> `0.00`; `5000.00d` -> `5000.00`
- **Line 16:** `0.00d` -> `0.00`
- **Line 37:** `250.00d` -> `250.00`
- **Line 47:** `0.00d` -> `0.00`

### Patch 3.3 — `examples/03_tz_billing_recon_chaos.gift` (Lines 2, 3, 6, 12, 13, 15, 16, 27, 28, 29, 31, 39, 50, 51)
- **Line 2:** `u8` -> `U8`
- **Lines 6, 28:** `u64` -> `U64`
- **Lines 6, 15, 27, 29, 39 (2x):** `List<TxId>` -> `Vec<TxId>`, `List<Plan>` -> `Vec<Plan>`, `List<ReconRow>` -> `Vec<ReconRow>`
- **Lines 3, 12, 13, 16, 31 (3x), 50, 51:** `0.00d` -> `0.00`

### Patch 3.4 — `examples/04_hft_order_book.gift` (Lines 2, 3, 5, 6, 13, 14, 16, 17, 34, 47)
- **Lines 2, 3, 5, 6 (2x), 13, 14, 17, 34, 47:** `u64` -> `U64`
- **Line 16:** `usize` -> `UInt`

### Patch 3.5 — `05_GIFT_VM_GFVM1_SPEC.md` (Line 6)
- **Line 6:** `(ScaledI64, BoundedStr, ...)`
  - **Fix:** Clarify as `(ScaledI64, BoundedStr /* Str<N> kernel */, ...)` so Rust kernel naming is not mistaken for a Gift surface type.

---

## 4. Banned Constructs (`state { ... }`, `?.`, `|x|`, `.<T>` / `::<T>`)

**Zero live violations.** Verified across all 31 files:
- `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md` lines 504 & 513 (`match old.state {` / `match new.state {`) are field accesses named `state` (legal per M32 Track 1).
- `ADR_PART1_SYNTAX_AND_TYPE_SYSTEM.md` line 405 (`Db.load(id)?.balance`) is postfix `?` error propagation followed by `.balance`, not `?.`.
- `ADR_PART1` line 471 (`|o|`) and `17_...md` lines 308, 375, 473, 504 are explicitly marked negative/rejected examples.

---

## 5. Missing `var` & Vertical Column Alignment

### 5A. Missing `var` on Mutable `design` Fields (M32 Track 10 #2 Frame Law)
Per `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #2) and `ADR_PART1` (line 541), bare fields inside `design` are immutable by default; any field mutated in `on` transitions MUST be declared with `var`:

- **Patch 5.1 — `examples/01_sharded_ledger.gift` (Lines 9–10):**
  - `balances: Map<AccountId, Decimal<2>>` -> `var balances: Map<AccountId, Decimal<2>>`
  - `applied: Set<TxId>` -> `var applied: Set<TxId>`
- **Patch 5.2 — `examples/02_ai_refund_workflow.gift` (Lines 16–17):**
  - `refunded: Decimal<2> = 0.00d` -> `var refunded: Decimal<2> = 0.00`
  - `status: Decision? = None` -> `var status: Decision? = None`
- **Patch 5.3 — `examples/03_tz_billing_recon_chaos.gift` (Lines 11–13):**
  - `invoiced: Map<SubId, Invoice>` -> `var invoiced: Map<SubId, Invoice>`
  - `total_billed: Decimal<2> = 0.00d` -> `var total_billed: Decimal<2> = 0.00`
  - `suspense: Decimal<2> = 0.00d` -> `var suspense: Decimal<2> = 0.00`
- **Patch 5.4 — `examples/04_hft_order_book.gift` (Lines 32–34):**
  - `bids: BoundedVec<Order, 1024>` -> `var bids: BoundedVec<Order, 1024>`
  - `asks: BoundedVec<Order, 1024>` -> `var asks: BoundedVec<Order, 1024>`
  - `matched_vol: u64 = 0` -> `var matched_vol: U64 = 0`

*(Call-site `var` in `examples/04_hft_order_book.gift` lines 40–41 `match_side(var asks, var bids, ord)?` is already compliant.)*

### 5B. Vertical Column Alignment Violations (M32 Track 8 Zero Column Alignment Law)
- **Patch 5.5 — `examples/02_ai_refund_workflow.gift` (Line 40):**
  - `.PendingHitl(amt)  =>` (2 spaces before `=>` to align with `.AutoApproved(amt) =>`) -> `.PendingHitl(amt) =>` (single space).
- **Patch 5.6 — `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (Lines 60–61):**
  - `export effect Display<T>: !CPS      {` and `export effect ObsSafe<T>: !CPS      {` (6 spaces before `{` to align with `Hash<T>`) -> single space before `{`.

---

## 6. Cross-SSOT Discrepancies (`APPENDIX_A`, `13_...md`, `17_...md`, `18_...md`)

### 6A. `APPENDIX_A_FROZEN_EBNF.ebnf`
1. **Header (Line 2):** Says `(M30 SSOT)` -> update to `(M33 SSOT)` (matching `00_INDEX.md` line 42).
2. **`const` modifier (Lines 45, 48, 90):** `EffectMember`, `FnDecl`, and `LetStmt` omit `"const"?` (currently only in comment line 114). Fold `"const"?` into `FnDecl`, `LetStmt`, and `IfExpr`/`ForExpr` rules.
3. **`DesignMember` & `InitDecl` (Line 63):** Add `InitDecl` (`"init" Block`) to `DesignMember` to match `12_M32` line 11 and `13_...md` line 24.
4. **`OnDecl` (Line 64 vs. Lines 111–113):** Line 64 still has the old M30 production (`OnDecl ::= "on" LowerIdent "(" ParamList? ")" ReturnClause? WhenGuard* Block`), omitting `from` and `with`. Meanwhile, the M32 comment at lines 111–113 uses undefined nonterminals `Type`/`EffList` instead of `TypeRef`/`EffectRow` and accidentally drops `WhenGuard*` (which `examples/01`, `02`, `04` use).
   - **Fix (Line 64):**
     ```ebnf
     OnDecl ::= "on" LowerIdent "(" ParamList? ")" ReturnClause?
                ( "from" UpperIdent ( "|" UpperIdent )* "->" UpperIdent )?
                WithClause? WhenGuard* Block
     ```
5. **`StatesDecl` & `StateNode` (Lines 109–110):** Move from trailing comments into Section 6 (`design`), and replace `FieldDecl*` with `RecordMember*`.
6. **`Arg` & Split `FOLLOW_TYPE_ARGS` (Lines 116, 119, 120):** Fold `Arg ::= ( LowerIdent "=" )? ( "var" PlaceExpr | Expr )` and the `STRICT_FOLLOW` / `BINOP_FOLLOW` (arity == 1) note into Section 8, and remove the redundant M32/M33 trailing delta block once folded.

### 6B. `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`
1. **Line 3 (`100% LL(1)`):** Contradicts `APPENDIX_A` line 121 and `00_INDEX.md` line 42 (`100% LL(2)` disjoint per `18_...md` `G-CTX-4` for contextual `const`, `states`, `from`, `decide`).
   - **Fix:** Update `100% LL(1)` -> `100% LL(2)` in `13_...md:3` (and align `17_...md:14, 84`, `15_...md:154`, and `ADR_PART1:481, 588, 668`).
2. **Line 31 (Invalid checked-op return type):**
   `export fn total(items: Vec<Money<Usd>>) -> Money<Usd> { items |> fold(Money.zero(), (a, b) => a +? b) }`
   Uses `+?` without `! Overflow` (triggers `E-TYP-CHECKED-OP-OUTSIDE-RESULT`).
   - **Fix:** Change return signature to `-> Money<Usd> ! Overflow`.
3. **Line 24 (Contextual keywords):** Add `any`, `err`, `smt`, `induction`, `rank`, `dst`, `trust` (used contextually in `APPENDIX_A` lines 78–80).

### 6C. `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (Missing 7 M33 Codes + Aliases)
1. **Integrate the 7 New M33 Codes from `18_...md` §9 (Lines 488–494):**
   `17_...md` currently stops at **65 codes** (`57 E-* + 8 W-*`). Add entries `66`–`72` to §3 and full specification blocks + `gift.diag.v1` JSON examples:
   - `66`: `E-STATE-STALE-ACROSS-YIELD` (`E`, `P2.5`, `Manual`)
   - `67`: `E-WIRE-STATE-EVOLUTION-BREAK` (`E`, `P3.0`, `Manual`)
   - `68`: `E-IFC-SECRET-SIZE-LEAK` (`E`, `P3.75`, `Manual`)
   - `69`: `E-REC-COMPENSATE-IN-TX` (`E`, `P3.0`, `Manual`)
   - `70`: `E-SYN-VAR-ARG-NOT-PLACE` (`E`, `P0.5`, `MachineApplicable`)
   - `71`: `E-TYP-BREAK-VAL-IN-COND-WHILE` (`E`, `P1.0`, `MachineApplicable`)
   - `72`: `W-STATE-VACUOUS-TRANSITION` (`W`, `P6`, `Manual`)
2. **Update Catalog Count (`65` -> `72`):** Update `17_...md` (§3 line 100, Appendix A line 2397: `63 E-* + 9 W-* = 72`), `00_INDEX.md` (lines 4, 31), and `APPENDIX_C_MILESTONE_1_TO_33_LEDGER.md` (line 21).
3. **Reconcile Cross-Doc Code ID Aliases:**
   - `01_...md:4`: Replace legacy `E-SYN-NO-AT-ATTRS` with canonical `E-LEX-NO-AT`.
   - `17_...md` Appendix A: Add tombstone aliases `E-SYN-NO-PIPE-LAMBDA` -> `E-SYN-NO-PIPE-CLOSURE` and `E-MVS-MISSING-CALLSITE-VAR` -> `E-SYN-CALLSITE-VAR-REQUIRED` (matching `ADR_PART1`).
   - `18_...md:378`: Replace generic `E-TYP-MISMATCH` with canonical `E-TYP-CURRENCY-MISMATCH`.
4. **Sanitize Internal Path Leak:**
   - `17_...md:2381`: Replace `/working_dir/c_35bd07e1cb000349/artifacts/spec_bundle/gift_vnext_master_spec_m1_m32/` with `gift_vnext_master_spec_m1_m32/`.

---

## Final M34 Readiness Verdict

Once the **6 patch groups** above are applied during M34 ZIP assembly, `gift_vnext_master_spec_m1_m34/` will achieve **100% SSOT consistency** across all 31 files, all 4 crown-jewel `.gift` examples, `APPENDIX_A_FROZEN_EBNF.ebnf`, `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, and the 72-code `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`.
