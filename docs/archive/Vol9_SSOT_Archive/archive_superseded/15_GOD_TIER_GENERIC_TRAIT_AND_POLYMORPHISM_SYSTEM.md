# 15. Generic Polymorphism, Coherent Contracts, Type-Level Bounds & Monomorphization Architecture

**Pure Unified Gift v1.0 — Master Specification (Milestone 33)**  
**Status:** Frozen Normative Specification  
**Invariants:** 7 Top-Level Constructs (`use, type, effect, fn, handle, spec, design`) · 30 Global Reserved Words · Zero `trait`/`impl`/`where` Keywords · Zero `@` Attributes · Guaranteed-$O(N)$ LL(1) Parsing · 0% Vtable Overhead in Zone A (`core_m0`) · +0 LOC to Wall 2 TCB

---

## Executive Summary

Gift v1.0 eliminates the traditional split between **typeclasses/traits** (`Eq`, `Ord`, `Hash`, `Codec`) and **capabilities/effects** (`Db`, `Http`, `Auth`, `Clock`) through **Algebraic-Effect-as-Typeclass Unification**:

1. **One Abstraction (`effect`)**: Both pure algebraic contracts (`Eq<T>`, `Ord<T>`, `Hash<T>`, `Codec<T>`, `Display<T>`, `Default<T>`, `ObsSafe<T>`, `Into<Src, Dst>`, `Currency`) and scoped runtime capabilities (`Db`, `Http`, `Session<out Role: RoleSpec>`, `Tenant`, `Clock`) are declared with `effect`.
2. **Two Resolution Disciplines (`coherent handle` vs. scoped `handle`/`with`)**:
   - **Coherent Canonical Contracts** (`coherent handle`): strictly `!CPS`, `Pure`, globally unique per type via per-`PkgId` Ordered Covered-Type Orphan Rules, statically monomorphized to **0% vtable overhead**.
   - **Scoped Capability Effects** (`handle` + `with`): lexically scoped, exempt from orphan rules, 100% mockable in `gift test --dst`, supporting covariant role attenuation and rank-2 tenant branding.
3. **Macro-Free Structural `derive`**: Standard contracts desugar at `P1` and evaluate via `P3.75` `const` + read-only `std.reflect` inside air-gapped `gift-vm` Role 4 — zero proc-macros, zero `@` attributes, zero RTTI, +0 LOC to Wall 2 TCB.
4. **Provable Termination & Zero-`unsafe` Codegen**: Static polymorphic recursion detection (`P1.5`, `E-TYP-POLY-RECURSION`) guarantees finite monomorphization; 3-layer const-generic/phantom erasure compiles `Money<C: Currency>`, `BoundedVec<T, N>`, and `coherent handle` to `-F unsafe_code` Rust-0 static generics.

| Dimension | Rust (`trait`/`impl`) | Haskell (`class`/`instance`) | Scala 3 (`given`/`using`) | Koka / Effekt | **Gift v1.0 (`effect` + `coherent handle`)** |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Keywords** | `trait`, `impl`, `where`, `async`, `dyn` | `class`, `instance`, `data`, monads | `trait`, `given`, `using`, `inline` | `effect`, `handler`, `with` | **`effect`, `handle`, `with`** (+ contextual `coherent`, `out`, `const`, `derive`) |
| **Global Coherence** | Yes (orphan rules) | Fragile | No (lexical priority) | No (all lexical) | **Yes for `coherent handle`** (`PkgId` orphan + open-world overlap ban) |
| **Scoped Mocking / DST** | Manual DI / `dyn` | ReaderT / Effect libs | Lexical `given` | Native `with` | **Native lexical `with`** (`Auth`/`Db`/`Sim` zero-ceremony mocking) |
| **Specialization** | Unstable / unsound corners | `OVERLAPPING` | Priority rules | Shadowing | **Permanently banned** (parametricity & SMT determinism) |
| **Structural Deriving** | Proc-macros (RCE risk) | GHC Generics / TH | `derives` + mirrors | N/A | **Air-gapped `P3.75` `const` + `std.reflect`** (zero proc-macros) |
| **Zone A Dispatch** | 0% (monomorphized) | Dictionary passing | Vtable / inline | Evidence passing | **0% vtable overhead** (full evidence erasure in `core_m0`) |

---

## 1. Algebraic-Effect-as-Typeclass Unification (`effect` + `coherent handle`)

### 1.1 Formal Foundation in Core $\lambda_{\text{Gift}}$

In Core $\lambda_{\text{Gift}}$, every effect $E\langle\vec{\alpha}\rangle$ is a typed signature of operations and optional compile-time constants:
$$
\text{effect } E\langle\vec{\alpha}\rangle : \vec{S} \;\triangleq\; \{ \overline{\text{const } C_i : \kappa_i};\; \overline{\text{fn } m_j : \forall\vec{\beta}.\, \vec{\sigma}_j \xrightarrow{\varepsilon_j} \rho_j} \}
$$
Under Gift's **Evidence-Passing Translation** (inspired by Koka/Effekt, restricted to LL(1) syntax and affine-with-cancel-finalizer continuations):
- `fn f<T: Eq + Ord>(a: T, b: T) -> Bool` lowers in `L1-CIR` to an explicit evidence-receiving function:
  $$f : \forall T.\; \text{Ev}(\text{Eq}\langle T\rangle) \to \text{Ev}(\text{Ord}\langle T\rangle) \to T \to T \to \text{Bool}$$
- **Core Unification**: A pure typeclass dictionary is *mathematically identical* to a zero-shot, `Pure`, `!CPS` algebraic effect handler whose evidence record is **globally canonical** (uniquely determined by `(EffectId, GroundTypeArgs)`).
- Because a `coherent handle` is globally unique per ground instantiation, `P3.5` monomorphization resolves `Ev(Eq<T>)` **statically** and erases the evidence parameter completely (`size_of(Ev) == 0`).

### 1.2 Pure Algebraic Contracts as `effect` Declarations

```gift
// Core contracts in std.prim (zero `trait` keyword)
export effect Eq<T>: !CPS {
    fn eq(a: T, b: T) -> Bool
    fn ne(a: T, b: T) -> Bool { !Eq.eq(a, b) }
}
export effect Ord<T>: Eq<T> + !CPS {
    fn cmp(a: T, b: T) -> Ordering
    fn lt(a: T, b: T) -> Bool { Ord.cmp(a, b) == .Less }
    fn le(a: T, b: T) -> Bool { Ord.cmp(a, b) != .Greater }
}
export effect Hash<T>: Eq<T> + !CPS { fn hash(val: T, var h: Hasher) -> Unit }
export effect Default<T>: !CPS      { fn default() -> T }
export effect Display<T>: !CPS { fn fmt(val: T, var out: TextBuf) -> Unit }
export effect ObsSafe<T>: !CPS { fn fmt_obs(val: T, var out: TextBuf) -> Unit }
export effect Codec<T>: !CPS {
    fn encode(val: T, var enc: Encoder) -> Unit ! CodecErr
    fn decode(var dec: Decoder) -> Untrusted<T> ! CodecErr
}
export effect Into<Src, Dst>: !CPS  { fn into(src: Src) -> Dst }
export effect Currency: !CPS {
    const SCALE: U8
    const ISO_CODE: Str<3>
}
```

- **Super-Effect Diamond Deduplication**: `<T: Ord + Hash>` deduplicates shared super-effect `Eq<T>` by canonical key `(EffectId, NormalizedTypeArgs)` at `L1-CIR` — guaranteeing zero diamond ambiguity.
- **Carrier Normalization**: Zero-parameter contracts (`effect Currency`) normalize in `L1-CIR` to `effect Currency<Self>`, matching `<C: Currency>`, `coherent handle for Currency<Usd>`, and `C::SCALE`.
- **Operator Desugaring**: `a == b` $\to$ `Eq.eq(a, b)`; `a < b` $\to$ `Ord.lt(a, b)`; postfix `?` invokes `Into.into(err)` against the enclosing return error type.

### 1.3 Implementing Contracts with `coherent handle` (Zero `impl` Keyword)

```gift
export type Usd = {}
export type Jpy = {}

export coherent handle for Currency<Usd> {
    const SCALE: U8 = 2
    const ISO_CODE: Str<3> = "USD"
}
export coherent handle for Currency<Jpy> {
    const SCALE: U8 = 0
    const ISO_CODE: Str<3> = "JPY"
}

// Single reflexive blanket in std.prim (no From/Into duality)
export coherent handle<T> for Into<T, T> { fn into(src: T) -> T { src } }

// Legal downstream error conversion in user package `billing`
export coherent handle for Into<DepErr, BillingErr> {
    fn into(src: DepErr) -> BillingErr { .Upstream(src) }
}
```

---

## 2. Coherent Canonical Contracts vs. Scoped Capability Effects

Gift partitions all effects into **two disjoint semantic classes**:

| Property | **Coherent Canonical Contracts** | **Scoped Capability Effects** |
| :--- | :--- | :--- |
| **Examples** | `Eq`, `Ord`, `Hash`, `Codec`, `Display`, `Default`, `ObsSafe`, `Into`, `Currency` | `Db`, `Http`, `Clock`, `Rand`, `Observe`, `Auth`, `Session<out Role>`, `Tenant`, `Sim`, `Yield<T>`, `Fail<E>` |
| **Implementation** | Top-level `coherent handle<...> for E<...>` (or `derive(...)`) | Named `handle Name for E` or inline `with Expr { ... }` |
| **Call-Site Binding** | Type bounds `<T: Eq + Ord>`, `<C: Currency>` (resolved by type) | Effect row `with Db + Session<Admin>` (resolved by lexical scope) |
| **Global Uniqueness** | **Mandatory** ($\le 1$ impl per `(EffectId, GroundTypeArgs)`) | **None** (`PgDb`, `MemDb`, `FaultyDb` coexist) |
| **Orphan / Overlap** | **Strictly enforced** (`E-COH-ORPHAN`, `E-COH-OVERLAP`) | **Exempt** |
| **Local `with` Override** | **Banned** (`E-COH-LOCAL-ONLY`, `E-COH-NO-LOCAL-SHADOW`) | **Primary mechanism** (`with Auth.authenticate(req)? { ... }`) |
| **Purity & CPS** | **Strictly `Pure` + `!CPS`** (`E-COH-IMPURE-HANDLER`) | May perform I/O, yield to `PersistedCps`, or carry `!CPS` barriers |
| **DST Mockability** | Deterministic by construction | **100% mockable** in `spec simulate` / `gift test --dst` |
| **Dispatch** | **100% static monomorphization** (0% vtable in Zones A/B/C) | Zone A: ZST/static; Zone B/C: monomorphized or scoped handler ref |

### 2.1 Coherent Contract Laws & Escape Hatches
- **Collection Soundness**: `BoundedMap<K: Ord, V, N>` and `Set<T: Hash>` require identical `Ord`/`Hash` semantics across every module boundary.
- **Strict Purity (`E-COH-IMPURE-HANDLER`)**: `coherent handle` bodies are checked under `with []` (except `Codec` allowing 0-shot `! CodecErr`).
- **No Local Shadowing (`E-COH-LOCAL-ONLY` / `E-COH-NO-LOCAL-SHADOW`)**: Local `coherent handle` inside `fn`/`design` and `with CustomOrd { ... }` are statically forbidden. Use zero-cost newtypes (`type Reverse<T> = { value: T }`) or explicit comparators (`sort_by(xs, cmp)`).

### 2.2 Scoped Capabilities: Lexical Flow & DST
```gift
fn handle_refund(req: HttpReq, cmd: RefundCmd) with Http + Db + Auth -> Receipt ! AppErr {
    with Auth.authenticate(req)? {           // installs Session<Role> + rank-2 branded Tenant
        with Db.tx(idempotency: cmd.key) {   // !CPS transaction barrier
            process_refund(cmd)?
        }
    }
}
```
- **DST Swapability**: `spec simulate` runs the identical function under `with SimDb.new(), SimClock.at(t0), SimAuth.as_admin(t) { ... }`.
- **Rank-2 Tenant Brand**: `Tenant` enforces non-shadowing (`Tenant ∉ Δ`, `E-EFF-SHADOWED-TENANT`) and rank-2 brand non-escape (`E-EFF-TENANT-BRAND-MISMATCH`); cross-tenant switching requires audited `with Tenant.impersonate(target, reason: "...")` under `Session<SystemAdmin>`.

### 2.3 Per-`PkgId` Ordered Covered-Type Orphan Rule & Open-World Overlap Check

Enforced in `gift-check` (`P1`) strictly per `PkgId` (even inside multi-package workspaces) after expanding all type aliases.
- **Local Type**: $\mathrm{is\_local}(P, \tau)$ holds iff $\tau$'s head is a nominal `type` owned by $P$. The `@fundamental` set is **empty** (`Option`, `Vec`, `Result`, `BoundedVec` are NOT fundamental). Associated/opaque types count as uncovered.
- **Ordered Covered-Type Orphan Rule (`E-COH-ORPHAN`)**: `coherent handle<α₁..αₘ> for E<T₁..Tₙ>` in package $P$ is valid iff:
  1. $\mathrm{owner}(E) = P$, **OR**
  2. $\exists k \in \{1..n\}$ such that $\mathrm{is\_local}(P, T_k)$ **AND** $\forall j < k$, $T_j$ contains **no uncovered type parameter**.
- **Single `Into<Src, Dst>` Consequences**:
  - `coherent handle for Into<DepErr, MyErr>` in `pkg_b`: **VALID** ($k=2$: `MyErr` is local, $T_1 = \text{DepErr}$ has no uncovered type param).
  - `coherent handle<T> for Into<T, MyErr>`: **REJECTED (`E-COH-ORPHAN`)** ($T_1 = T$ uncovered).
  - `coherent handle<T: Display> for Into<T, MyErr>`: **REJECTED (`E-COH-OVERLAP`)** against `Into<T, T>`.
- **Open-World Overlap Check (`E-COH-OVERLAP`)**: `CoherenceIndex` merges transitive `.gift_iface` coherent impls (unconditionally exported). Pure first-order Robinson unification runs on normalized `(T₁..Tₙ)` **ignoring all bounds**; any unifiable pair is `E-COH-OVERLAP`.

---

## 3. Formal Syntax, Bounds, Associated Constants, Structural `derive`, Variance & Anti-Specialization

### 3.1 Frozen Grammar Extensions (100% LL(2), Zero New Global Keywords)

```ebnf
TypeParams      ::= "<" TypeParam ( "," TypeParam )* ","? ">"
TypeParam       ::= "const" UpperIdent ":" TypeRef
                  | Variance? UpperIdent ( ":" BoundList )?
Variance        ::= "out" | "in"                      (* `out` contextual; `in` global keyword *)
BoundList       ::= BoundAtom ( "+" BoundAtom )*
BoundAtom       ::= Path TypeArgs?                    (* Eq, Ord, Into<AppErr>, RoleSpec *)

EffectMember    ::= "const" UpperIdent ":" TypeRef ( "=" ConstExpr )? Semi
                  | "fn" LowerIdent TypeParams? "(" ParamList? ")" WithClause? ReturnClause? ( Block | Semi )
HandlerMember   ::= "const" UpperIdent ":" TypeRef "=" ConstExpr Semi | FnDecl | LetStmt
HandleDecl      ::= "handle" TypeParams?
                    ( "for" Path TypeArgs? | UpperIdent TypeParams? ( "(" ParamList? ")" )? "for" Path TypeArgs? )
                    WithClause? ( "by" "extern" StrLit StrLit | "{" HandlerMember* "}" )
TypeDecl        ::= "type" UpperIdent TypeParams? ( "as" StrLit )? "=" TypeBody
                    ( "when" PureExpr )? ( "derive" "(" Path ( "," Path )* ","? ")" )? Semi
AssocConstProj  ::= UpperIdent "::" UpperIdent        (* ONLY in TypeArg / ConstExpr, e.g. C::SCALE *)
```

- **Zero-Turbofish `<T>`**: Direct `f<T>(x)` parses in guaranteed $O(N)$ via 1-bit `failed_lt` memoization, `UpperIdent` stratification, atomic `Gt` lexer fusion, and M32 extended `FOLLOW_TYPE_ARGS` (`+`, `-`, `*`, `==`, `&&`, `?`, `as`, `is`, `==>`).
- **`C::SCALE` vs. Banned `::` Paths**: Module paths strictly use `.` (`std.money.Usd`; `a::b` $\to$ `E-SYN-NO-PATH-COLONCOLON`; `f::<T>()` $\to$ `E-SYN-TURBOFISH`). `UpperIdent "::" UpperIdent` is valid **exclusively** in `TypeArg`/`ConstExpr` position for associated-constant projection.

### 3.2 Bounds & Associated Constants (`Money<C: Currency>`)

$$
\frac{(C : \text{Currency}) \in \Delta \quad (\text{const SCALE} : \kappa) \in \text{sig}(\text{Currency})}{\Delta \vdash C\text{::SCALE} : \kappa}
\qquad
\frac{\Theta \vdash \text{coherent handle for } E\langle\tau\rangle \text{ defines } (\text{const } K : \kappa = v)}{\Delta \vdash \tau\text{::}K \equiv v : \kappa}
$$

```gift
export type Money<C: Currency> = { amount: Decimal<C::SCALE> } derive(Eq, Ord, Hash, Codec, ObsSafe)

export fn add<C: Currency>(a: Money<C>, b: Money<C>) -> Money<C> ! ArithErr {
    Money { amount: a.amount +? b.amount }
}
```
`Money<Usd> + Money<Eur>` fails statically (`E-TYP-MISMATCH`); `C::SCALE` folds to `U8` (`2` for `Usd`, `0` for `Jpy`) during `P3.5` prior to `P6` SMT and `P7` codegen.

### 3.3 Variance (`out` / `in` / Invariant) & `Session<out Role: RoleSpec>`

| Modifier | Variance | Subtyping ($A <: B$) | Legal Positions |
| :--- | :--- | :--- | :--- |
| *(none)* | Invariant (`Inv`) | $A \equiv B$ | Any position, including `var` mutable fields |
| `out T` | Covariant (`Cov`) | $F\langle A\rangle <: F\langle B\rangle$ | Strictly positive (return types, immutable fields) |
| `in T` | Contravariant (`Contra`) | $F\langle B\rangle <: F\langle A\rangle$ | Strictly negative (function parameters) |

Composition obeys $\text{Cov} \otimes v = v$, $\text{Contra} \otimes \text{Contra} = \text{Cov}$, $\text{Contra} \otimes \text{Cov} = \text{Contra}$, $\text{Inv} \otimes v = \text{Inv}$; `var` forces `Inv`. Violations emit **`E-VAR-POSITION-VIOLATION`**.

```gift
export effect RoleSpec: !CPS { const LEVEL: U8 }
export effect Session<out Role: RoleSpec>: !CPS {
    fn actor_id() -> ActorId
    fn role() -> Role
}
```
Given `SystemAdmin <: OrgAdmin <: Member <: Viewer`, `Session<OrgAdmin>` satisfies a callee requiring `with Session<Member>` automatically (covariant attenuation), while `Session<Member>` calling `with Session<OrgAdmin>` is rejected with **`E-EFF-ROLE-ESCALATION`**.

### 3.4 Macro-Free Structural `derive` via `P3.75` `const` + `std.reflect`

1. **`P1` Registration**: `derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)` desugars into `CoherentImplItem` (`ImplOrigin::Derived`) bound via `LangItems` (`GlobalDefId`, immune to lexical shadowing) with minimal structural bounds on non-phantom type params. Manual+derived duplicates trigger `E-COH-OVERLAP`.
2. **`P3.75` Air-Gapped Evaluation**: Standard `const fn` generators over `std.reflect` (`type_info<T>()`, `fields_of<T>()`, `variants_of<T>()`) unroll via `const for` inside `gift-vm` Role 4 (`with []`, zero I/O, fuel-bounded, `SafeBumpSlab`, `BLAKE3("GIFT:CONST:V1\0")`), then erase completely before `P6`/`P8` (zero RTTI `E-REFLECT-RUNTIME-ESCAPE`, **+0 LOC Wall 2 TCB**).
3. **Firewalls**:
   - `opaque type` firewall (`E-REFLECT-OPAQUE-TYPE`).
   - `Secret<T>` IFC: `derive(Codec)`/`derive(Display)` emit `E-IFC-SECRET-LEAK`; `derive(ObsSafe)` auto-redacts to `"[REDACTED]"`.
   - `F32`/`F64` rejected in `Eq`/`Ord`/`Hash` (`E-DRV-FLOAT-UNORDERED`); linear caps rejected (`E-DRV-LINEAR-FIELD`).
   - Super-effect consistency (`E-DRV-SUPER-MISMATCH`): `derive(Ord)`/`derive(Hash)` require `derive(Eq)` on the same type.
   - **Blanket-Free Std Invariant (`E-STD-DERIVABLE-BLANKET`)** + **3-Layer Acyclic Bootstrap**: `std.prim` (`--bootstrap-std`, zero `derive`) $\to$ `std.collections`/`std.num`/`std.codec`/`std.money` $\to$ `std.prelude` (pure `export use`).

### 3.5 Higher-Order Functions & Implicit Row/Error Polymorphism

Per M32 Track 10 Lock #1 (Wadler's Lock), `! E` is a 0-shot `Fail<E>` row-effect with affine-with-mandatory-cancel-finalizer continuations (`Abort(Cont)` unwinds LIFO `ScopeLease`/`CompensateFrame` on `fail`):
```gift
export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B) -> Vec<B>
export fn filter<A>(xs: Vec<A>, pred: fn(A) -> Bool) -> Vec<A>
export fn fold<A, Acc>(xs: Vec<A>, init: Acc, f: fn(Acc, A) -> Acc) -> Acc
```
- **Implicit Linkage**: When the enclosing `fn` omits `with`, callback `fn(A) -> B` desugars to `fn(A) -> B with .._e ! _err`, linking `_e` and `_err` into the enclosing `fn`. When the enclosing `fn` declares explicit `with`, elided callbacks default to pure `with []`. In `type`/`let` annotations, `fn(A) -> B` is always pure.
- **Safety Locks**: Cyclic row unification fails occurs-check (`E-EFF-RECURSIVE-ROW`). Unconstrained single-error closures default `?E = E1` via `Into<E1, E1>`; multi-error unconstrained closures emit `E-TYP-AMBIGUOUS-ERR`. In Zone A, `for` and `Bounded*` HOFs lower to zero-alloc `BoundedFold`.

### 3.6 Permanent Ban on Specialization & Overlapping Handles

Specialization and overlapping `coherent handle`s are permanently banned to guarantee:
1. **Parametricity & Soundness**: Zero lifetime/zone-erasure soundness holes.
2. **Wall 2 SMT Determinism**: Every generic obligation maps to one canonical axiomatization per ground type.
3. **Salsa 2022 Open-World Stability**: Adding a downstream package can never silently change upstream dispatch.
4. **Zero Cognitive Ambiguity**: Use newtypes, explicit comparators, or closed-module `const if` instead.

---

## 4. Monomorphization Termination, Deduplication & Rust-0 Codegen Mapping

### 4.1 Static Polymorphic Recursion Detection (`P1.5`, `E-TYP-POLY-RECURSION`)

Runs in `P1.5` before `P3.5` monomorphization (catching uncalled library bugs):
1. Build call graph $G_{\text{mono}}$ over all generic `fn`s, `design` methods, `coherent handle` methods, and lifted closures; decompose into deterministic Tarjan SCCs.
2. For each cyclic SCC $C$, build Parameter Flow Graph $G_{\text{param}}(C)$ over `(fn, param_idx)` with edge weights:
   - Ground/closed arg $\implies$ no edge; identity $\tau_j = \alpha_i \implies 0$; nested constructor $F(\dots\alpha_i\dots) \implies +1$; coherent structural reduction $E\langle F(T)\rangle \to E\langle T\rangle \implies -1$; non-identity const-generic cycle (`N+1`, `N-1`) $\implies$ immediate `E-TYP-POLY-RECURSION`.
3. Reject SCC iff $G_{\text{param}}(C)$ has a strictly positive cycle ($O(|V|+|E|)$ nested Tarjan SCC when no $-1$ edges; Bellman-Ford when $-1$ edges exist).
4. **Termination Theorem**: Guarantees finite instantiation depth $\le D_{\text{root}} + |V_C| \cdot D_{\text{ast}}$, backed by `MAX_MONO_DEPTH = 32` in `P3.5` against non-cyclic exponential DAGs.

### 4.2 Zero-`unsafe` 3-Layer Monomorphization Deduplication (`P3.5`)

- **Layer 1 (`Bounded*<..., N>`, `Str<N>`)**: Thin `#[inline(always)]` wrappers coerce `[Option<T>; N]` to slices and delegate to `N`-erased `#[inline(never)]` helpers (`Str<N>` delegates to non-generic `&[u8]` helpers). 100% `-F unsafe_code`.
- **Layer 2 (`Money<C>`, `Decimal<S>`)**: Phantom `C` and const `S` erased into monomorphic `scaled_i128_{mul,div,quantize,fmt}(raw: i128, scale: u8, ...)` helpers.
- **Layer 3 (User `fn` Split)**: `MonoKey` erases unobserved phantom params, `!CPS`, and `()` evidence. User `fn`s $> 40$ SSA ops taking `Bounded*<..., N>` split into a thin `N`-generic shell calling `.as_slice_parts()`/`.as_slice_parts_mut()` into one `N`-erased inner function. Emits `W-CODEGEN-MONO-BLOAT` above 32 instances/fn.

### 4.3 Zone-Stratified Dispatch & Rust-0 Codegen Mapping (`P7`)

| Gift Construct | `P3.5` MonoIR | **Zone A (`core_m0`) Rust-0 Target** | **Zone B/C Target** | Overhead |
| :--- | :--- | :--- | :--- | :--- |
| `effect Eq<T>` + `coherent handle` | Evidence erased | `trait GiftEq` + static `impl GiftEq for T` (zero `dyn`) | Identical static `impl` | **0% vtable, 0 alloc** |
| `coherent handle for Into<DepErr, MyErr>` | Static `?` binding | `impl GiftInto<MyErr> for DepErr` | Identical static `impl` | **0% vtable** |
| `Money<C: Currency>` (`C::SCALE`) | `C::SCALE` folded to `U8` | `#[repr(transparent)] struct Money<C: GiftCurrency>(Decimal<S>, PhantomData<C>)` | Identical 16B struct | **0B for `C`**, 0% vtable |
| `Session<out Role: RoleSpec>` | Attenuation erased | ZST witness / statically specialized call | Scoped `&dyn GiftEffSession` or monomorphized ref | **Zone A: 0%** |
| `with Db.tx(...) { ... }` | Scoped `!CPS` frame | Banned in Zone A (`core_m0` is pure) | `&mut dyn GiftEffDb` / `SqlxTxAdapter` | 1 indirect call/I/O |
| `derive(Eq, Ord, Hash, Codec, ObsSafe)` | `P3.75` unrolled | Plain macro-free `impl Gift*` blocks (zero `#[derive]`) | Identical plain `impl`s | **0% proc-macro/RTTI** |
| `map` / `filter` / `fold` | Row/error monomorphized | Zero-alloc `BoundedFold` loop (inlined closure) | Monomorphized `impl FnMut` | **0% vtable, 0 alloc** |

**Zone A Gate G1 Guarantee**: Generated `core_m0` contains **zero `dyn` tokens**, **zero `unsafe` blocks (`#![forbid(unsafe_code)]`)**, and **zero proc-macros**, ensuring 0% vtable overhead.

---

## 5. Diagnostic Registry & Formal Soundness Theorems

| Code | Phase | Trigger |
| :--- | :--- | :--- |
| `E-COH-ORPHAN` / `E-COH-OVERLAP` | `P1` | Per-`PkgId` orphan violation / bound-ignoring Robinson unification overlap |
| `E-COH-LOCAL-ONLY` / `E-COH-NO-LOCAL-SHADOW` / `E-COH-IMPURE-HANDLER` | `P1` | Local `coherent handle`, `with` shadowing of coherent contract, or impure handler body |
| `E-TYP-POLY-RECURSION` | `P1.5` | Positive cycle in $G_{\text{param}}(C)$ or non-identity const-generic recursion |
| `E-VAR-POSITION-VIOLATION` / `E-EFF-ROLE-ESCALATION` | `P1` | Variance polarity violation / `Session<Role>` privilege escalation |
| `E-EFF-SHADOWED-TENANT` / `E-EFF-TENANT-BRAND-MISMATCH` | `P1` | Unaudited nested `Tenant` / rank-2 tenant brand escape |
| `E-EFF-RECURSIVE-ROW` / `E-TYP-AMBIGUOUS-ERR` | `P1` | Cyclic effect-row occurs-check / multi-error unconstrained closure `?` |
| `E-DRV-SUPER-MISMATCH` / `E-DRV-FLOAT-UNORDERED` / `E-DRV-LINEAR-FIELD` | `P1` | Missing `derive(Eq)` for `Ord`/`Hash`, float field, or linear field in `derive` |
| `E-STD-DERIVABLE-BLANKET` | `P1` | Blanket impl on a derivable contract inside `std` |
| `E-REFLECT-OPAQUE-TYPE` / `E-REFLECT-RUNTIME-ESCAPE` / `E-IFC-SECRET-LEAK` | `P3.75` | Opaque reflection breach / RTTI escape / `Secret<T>` exposure |
| `E-SYN-NO-PATH-COLONCOLON` / `E-SYN-TURBOFISH` | `P0` | `::` path separator or `::<T>` turbofish |
| `W-CODEGEN-MONO-BLOAT` | `P3.5` | $> 32$ monomorphized instances for one generic function |

**Five Proven Invariants**: (1) Global Coherence & Super-Effect Diamond Uniqueness, (2) Declaration-Site Variance & `Session<out Role>` Attenuation Soundness, (3) `P1.5` Monomorphization Termination ($\le D_{\text{root}} + |V_C| \cdot D_{\text{ast}}$), (4) `P3.75` Air-Gapped Metaprogramming Erasure (+0 LOC Wall 2 TCB), and (5) Zone A 0% Vtable Static Dispatch (`-F unsafe_code`, zero `dyn`, zero proc-macros).
