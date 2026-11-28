# PDEA v0.2 addendum: Elm language integration and static numeric policies

**Audience:** Agent maintaining the Elm compiler fork and Rust/WASM numeric runtime.  
**Companion:** `policy-driven-exact-arithmetic.md` (v0.1).  
**Status:** Proposed implementation contract; no compiler changes or benchmarks have yet been validated against the fork.

## 1. Precedence and objective

This addendum supersedes v0.1 sections 1.1, 5.2, 10, 12 (Elm milestones), and 15 wherever they conflict on Elm compatibility, policy binding, or surface syntax. Retain the mathematical model, canonicalization, logical bit accounting, symbolic overflow, arithmetic algorithms, execution limits and interoperability contracts in v0.1. In particular, the original §1.1 exclusion of legacy source/semantic compatibility is withdrawn for the Elm extension.

The objective is an additive, opt-in numeric domain, not an incompatible dialect of Elm. Existing Elm programs and packages must retain their numeric behavior without edits. Do not silently change the meaning of Float, Int, number, comparable, literals, operators, conversions or existing package APIs. No module-level or application-level switch may reinterpret existing source. Moving a definition between modules or importing it into another application must not change its numerical contract.

The programmer should see numbers and policies, not numerator/denominator/exponent tuples. Exactness is the default **within the new domain**, not a change to legacy Elm's default domain.

## 2. Proposed user experience

The following is target syntax for the fork, not current Elm syntax:

```elm
type alias Exact64 =
    Exact 64 Symbolic Bignum Explicit

type alias WorldModelValue =
    Exact 128 Symbolic Bignum Explicit

step : WorldModelValue
step = 1 / 60

gravity : WorldModelValue
gravity = 9.80665

delta : WorldModelValue
delta = gravity * step

legacy : Float
legacy = 0.1 + 0.2
```

Here `Exact` is an opaque built-in or trusted-library numeric family. `64` and `128` are logical compressed canonical payload budgets, not fixed physical word widths. The other arguments identify policies. The alias is transparent: two aliases of the same underlying policy type are compatible. Use an opaque wrapper if nominal domain distinction (e.g. money versus distance) is needed.

`step` represents exactly 1/60; `gravity` exactly 196133/20000. `legacy` behaves exactly as stock Elm. A literal in the exact domain must never pass through binary64. No requirement to write `Exact(n,d,e,b)` for ordinary arithmetic.

Provide explicit constructors and component inspection for parsing, testing and interop. Internal representation remains private and may change without affecting source. A potential compact preset, `Exact64`, can be shipped by the trusted numeric package, but the general policy family must remain available.

## 3. Policy placement: normative design

| Concern | Binding location |
|---|---|
| Logical bit budget | Static numeric type/profile |
| Representation overflow behavior | Static numeric type/profile |
| Component storage promotion and permitted word range | Static numeric type/profile |
| Permission to approximate | Static numeric type/profile |
| Rounding target, mode, tolerance | Explicit approximate operation argument |
| Fraction reduction schedule, SIO layout, caches | Internal implementation or performance configuration |
| Intermediate execution limits | Explicit immutable execution context, or fixed documented runtime safety ceiling |
| Legacy number semantics | Fixed compiler contract, not configurable |

Policies that affect observable arithmetic belong in types or explicit inputs. Performance knobs must not alter successful mathematical results or semantic fit decisions. If an optimization changes the chance of exhausting an execution limit, that is an observable resource outcome and must be documented; do not claim identical bounded replay without a defined deterministic meter.

No ambient mutable arithmetic policy. No module-level numerical defaults. Application configuration may set performance and deployment ceilings but cannot reinterpret package source or type aliases. Applications select their preferred numeric profiles by declaring or importing aliases, not by changing the meaning of a literal in a dependency.

The runtime can intern policy descriptors or specialize code; it need not duplicate the full descriptor in each value. A serialized value crossing a trust boundary must carry or be validated against its declared profile. Compile-time metadata is not a substitute for runtime validation at an untyped ABI boundary.

### 3.1 Profile compatibility and coercion

Operators in the exact domain require the same full semantic profile on both operands. Never select the left, right, minimum, maximum or ambient budget implicitly. A literal may adopt the already-constrained profile of its expression. For different profiles, require explicit conversion to a selected destination profile.

Widening an exceeded value preserves exceeded status and origin budget: MAX(32) coerced to the 64-bit profile becomes MAX(64), origin 32. It does not recover a lost finite value. MAX is a display alias for `Exceeded`, not infinity, the largest finite number, or a numerical ordering bound. Preserve v0.1 propagation semantics; resource failure remains distinct from representation failure. Static profile widening must not imply budget promotion during ordinary arithmetic.

Automatic bignum promotion is distinct from increasing the logical bit budget. An operation may promote an internal component while remaining Exact64, provided the canonical result fits. Automatic logical-budget promotion cannot return a different static type behind the compiler's back; expose a dynamic result or require an explicit destination type.

## 4. Implementable baseline using stock Elm type features

Elm has parametric types, but no integer-valued type parameters or general dependent types. Begin with phantom types, private constructors and typed policy witnesses. This makes the type-level experiment possible before changing the compiler's inference rules.

Illustrative signature skeleton (not a complete module):

```elm
type Exact budget overflow promotion approximation
    = Exact InternalValue

type Profile budget overflow promotion approximation
    = Profile InternalPolicy

type Bits64 = Bits64
type Bits128 = Bits128
type Symbolic = Symbolic
type Strict = Strict
type Bignum = Bignum
type FixedWord = FixedWord
type Explicit = Explicit
type Forbidden = Forbidden

type alias Exact64 =
    Exact Bits64 Symbolic Bignum Explicit

type alias WorldModelValue =
    Exact Bits128 Symbolic Bignum Explicit

profile64 : Profile Bits64 Symbolic Bignum Explicit
profile128 : Profile Bits128 Symbolic Bignum Explicit

fromString : Profile b o p a -> String -> Result ArithmeticError (Exact b o p a)
add : Exact b o p a -> Exact b o p a -> Result ArithmeticError (Exact b o p a)
coerce : Profile b2 o2 p2 a2 -> Exact b1 o1 p1 a1 -> Result ArithmeticError (Exact b2 o2 p2 a2)
compare : Exact b o p a -> Exact b o p a -> Result ArithmeticError Order
```

`InternalValue` and `InternalPolicy` are placeholders for trusted immutable implementation objects. Export neither constructor. Only trusted functions can produce a witness for a static profile. Do not expose a function `Int -> Profile b o p a` with unconstrained phantom parameters; it would let a caller assert a false policy. Arbitrary runtime budgets need a separately named dynamic type with explicit checked operations. A typed builder may safely combine separately validated typed witnesses. Runtime metadata must match the phantom type at every constructor and conversion.

Phantom parameters do not materialize into runtime values by themselves. The witness supplies the descriptor, or the compiler emits the descriptor in the later built-in implementation. Elm's normal user-package API cannot directly call synchronous WASM via ports; use a trusted kernel bridge in the fork. This is an integration requirement, not a type-system feature.

## 5. Fork extension: const-like type arguments

Introduce natural-number constants in type argument positions, initially only in the budget slot of the trusted `Exact` family. Do not implement full dependent types or type-level arithmetic as a prerequisite. Use `Unlimited` as a distinct supported budget marker rather than a magic integer. A staged alternative is to synthesize marker types internally for concrete budget constants.

Audit parser, canonical type AST, kind/arity validation, inference/unification, aliases, interface serialization, package cache keys, pretty printing, error reporting and tooling. Distinguish a type-level natural from a term-level integer literal. Reject negative, invalid or unsupported budgets at compile time. Specify supported bounds on the type-level budget itself; a logical budget need not be usable in physical memory. Type equality includes all semantic profile parameters. Alias expansion must preserve them.

Do not admit arbitrary user-defined policy implementations until laws and ABI contracts exist. Start with a closed set of compiler-recognized or trusted-library policy markers. A word-only marker must specify a documented component width/range, not silently depend on host architecture. If the agent prefers one compound profile parameter rather than four separate arguments, it may propose that spelling while preserving the same semantics and typed witnesses.

## 6. Literals, operator inference and compatibility

### 6.1 Literal lowering

Retain original integer/decimal/scientific/hex lexemes through the parser and relevant AST stages. For exact context, parse directly into canonical rationals using the Rust core or a demonstrably conformant compile-time implementation. Never parse with JavaScript Number or a machine-sized compiler integer first. Legacy literal parsing, diagnostics and code generation remain stock-compatible, including any existing overflow behavior.

Context from annotations, expected argument type or another exact operand may select an exact literal's concrete profile. Default unannotated legacy numeric code exactly as stock Elm does. Do not add Exact to the existing `number` constraint globally; legacy generic functions must not gain a new inferred instance inadvertently. A separate internal constraint for exact-aware arithmetic, or explicit typed operator elaboration, is preferable. Generic arithmetic over exact profiles needs a sound witness-passing or specialization scheme; start with monomorphic sites.

If contextual inference cannot resolve a profile, report a useful diagnostic or require an explicit exact constructor/type annotation. Do not invent a default profile based on the application or import order. `Exact.fromString profile64 "0.1"` is a reliable escape hatch. Do not add a new literal suffix unless contextual inference proves inadequate; any such syntax is a later explicit design decision.

### 6.2 Operator lowering

Initially use named checked functions. Then elaborate `+`, `-`, `*`, `/` and unary negation on exact-typed operands to the trusted exact runtime. Legacy calls and higher-order uses retain legacy semantics. Preserve `/`'s stock behavior when inferred as legacy Float. Defer exact `//`, power, modulo, rounding and transcendentals until their contracts are specified. Never silently route exact arithmetic through JS operators.

**Unresolved design gate: operator fallibility.** The attractive example in §2 requires a value-shaped symbolic domain; the checked baseline API returns Result. These are not interchangeable. Choose and document one of the following before operator integration:

- Checked operators return Result, requiring explicit sequencing; honest but less convenient and a new exact-specific operator typing rule.
- Symbolic-profile operators return Exact with a private tagged state that covers representation overflow and any recoverable domain/work failures supported by that operator. Expose a mandatory inspection/validation API and sticky propagation. Strict profiles continue to use checked functions until a sound operator contract exists.

Recommended experiment: implement the checked core first, then value-shaped operators for the symbolic profile only. Extend the state model deliberately if necessary to accommodate division by zero and deterministic work failure, keeping their causes distinct from MAX. Do not throw JS exceptions, silently round, pretend failure is finite, or simply unwrap Result. Host OOM/termination is not guaranteed recoverable. A compiler-known literal that exceeds budget must follow an explicitly chosen consistent policy (symbolic state or diagnostic); constant folding must not silently alter runtime-observable outcomes. Freeze this contract with tests before shipping syntactic sugar.

### 6.3 Equality and ordering

Do not automatically add the new type to Elm `comparable`. Mathematical comparison of exceeded/error states is not total; even finite comparison may hit a work limit. Expose checked `Exact.equal` and `Exact.compare` and an explicit structural state comparison. Audit Elm's generic `==` and `!=`, including polymorphic functions: kernel objects/handles must not be compared by pointer identity or storage layout. Decide whether generic equality has documented structural status semantics or whether an exact-specific compiler restriction is required; the latter must account for polymorphic code and not break valid legacy programs. Never interpret structural equality of two exceeded values as proof their original numbers were equal. No Dict/Set integration until the ordering contract is sound.

## 7. Explicit approximation and interoperability

`Explicit` allows deliberately named approximate operations; `Forbidden` rejects them in the typed API where feasible. Neither permits silent rounding in ordinary exact operators. Approximate outputs should have a distinct type or a marked result so they cannot masquerade as an exact computation result. Use an operation-specific rounding target and mode, not just max_bits. Exact rational square roots may succeed; irrational roots return a typed failure unless an explicit approximate or future symbolic operation is selected.

Provide `fromInt`, `fromFloat`, `fromString`, `fromFraction`, checked `toInt`, and rounded/checked `toFloat`. Float conversion preserves the actual finite binary64 input, not the intended decimal spelling. Handle NaN/infinities as explicit conversion failures; document signed-zero collapse. JSON input must preserve numeric tokens if decimal exactness is requested; do not rely on already-rounded host numbers. Existing JSON decoders and encoders remain unchanged. Expose lossless exact interchange separately, retaining policy and state where required. Use explicit boundaries for DOM, canvas, WebGL, time, ports and legacy packages.

## 8. Rust/WASM implementation correspondence

Rust can express the concrete budget via const generics and other policy parameters via sealed traits. Use a validated dynamic counterpart for runtime-selected budgets, and a distinct marker/profile for unlimited (not a magic numeric const). Illustrative shape:

```rust
pub struct Exact<const BITS: usize, O, P, A> {
    repr: InternalValue,
    policy: core::marker::PhantomData<(O, P, A)>,
}
pub type WorldModelValue = Exact<128, Symbolic, Bignum, Explicit>;
```

The checked constructor and operations enforce sealed policy constraints; the skeleton alone does not. Select a portable budget wire width and validate Rust `usize` conversion on wasm32. Rust's native and WASM paths must share the same canonical arithmetic and policy validation. Use integer operations, checked SIO and bignum fallback, not WASM f64 for the exact domain. Avoid divergent host-specific component policies. Keep immutable value semantics across the bridge; initialize WASM before running code that needs it. Version the ABI and test ownership, release, memory growth and failure behavior. Keep the initial serialized/bounded-buffer ABI from v0.1 until profiling justifies handles.

Legacy Elm JS arithmetic may later move to WASM as a separate compatibility project, but reproducing JavaScript/Elm behavior takes more than using WASM integer and float instructions (NaN, signed zero, remainder, bitwise coercions, rounding and transcendental differences need testing). Do not make that migration a prerequisite.

## 9. Test-first work order for the implementing agent

Do not begin broad compiler refactoring before establishing the baseline. For each milestone, write a failing test, implement the smallest change that passes it, and run the relevant existing suites before proceeding.

1. Inspect the actual fork and record its upstream revision, modifications, build commands, compiler/core/package interfaces and current test status. Do not assume upstream paths still match. Establish reproducible Nix tooling consistent with the repository.
2. Establish stock-versus-fork differential fixtures before changes. Capture existing behavior in both debug and optimized output, including packages, literal defaulting, higher-order arithmetic, `number`, `comparable`, JSON, integer operators and floating-point edge cases. Compare NaN and signed zero appropriately; do not use ordinary equality as the only oracle.
3. Implement or reuse the v0.1 checked Rust arithmetic core; validate native/WASM equivalence and canonical bit accounting using an independent rational oracle. Preserve resource failure distinctions.
4. Introduce the opaque Elm library, typed phantom profiles and kernel bridge. Verify constructors, runtime descriptors, conversions, immutable values and typed policy mismatch. Exercise a small real Elm app before compiler syntax changes.
5. Add concrete natural-budget type arguments and interface round-trip tests. Keep the feature restricted and additive. Check aliases in imported modules and packages.
6. Add context-directed exact literals; compare constant and runtime parsing, including large literals, negative values and scientific notation. No legacy inference changes.
7. Resolve the operator fallibility and generic equality design gates. Add exact operator lowering only after the contracts are frozen and tested. Inspect generated JS to ensure no exact-domain arithmetic falls through to JS Number.
8. Run complete regression and differential suites and benchmark native/WASM/bridge overhead, allocation, small-number fast paths and large rational workloads. Report actual results, not estimated speedups. Only then consider legacy numeric WASM migration or more general type-level features.

## 10. Required acceptance cases (in addition to v0.1)

| Case | Required outcome |
|---|---|
| Existing unmodified Float expression `0.1 + 0.2` | Same as stock Elm |
| Same expression annotated with a sufficient exact profile | Canonical `(3,5,-1)` |
| Exact `1 / 3` followed by multiplication by 3 | Canonical `(1,1,0)` |
| Exact decimal `0.1` vs imported binary64 0.1 | Different finite rationals |
| Two independently declared aliases of the same profile | Compatible |
| Exact64 plus Exact128 | Static rejection for typed operators; explicit conversion resolves |
| Module relocated or imported by different applications | Same profile and arithmetic contract |
| Phantom constructor with inconsistent runtime metadata | Impossible through public typed API; rejected at ABI validation |
| MAX(32) widened to 64 | MAX(64), origin 32 |
| Symbolic state compared mathematically | Explicit unordered/error, not a finite ordering |
| Finite result over budget but near unity | Exceeded, not numeric infinity or saturation |
| Component promotion within budget | Exact value and static profile preserved |
| Exact division by zero | Distinct domain failure, no exception or fabricated finite value |
| Huge compact exponent plus small value | Bounded preflight or work failure without uncontrolled allocation |
| Compiler-folded versus runtime expression | Same specified semantic outcome |
| Legacy generic numeric function imported unchanged | Same inferred types and results as stock Elm |
| Debug versus optimized exact code | Same canonical values and specified failure states |

Include negative compilation fixtures for invalid policy combinations, incompatible profiles and unresolved exact contexts. Add tests for generic equality through records/lists, ABI serialization, cross-target rounding and package interfaces. Where an acceptance case requires syntax not yet implemented, mark it as a later milestone fixture rather than claiming it passes.

## 11. Deliverables and open decisions

Deliver a working checked API and compatibility report first, then a compiler integration proposal or implementation with tests. Report which features are library-only, trusted-kernel extensions or language changes. Keep the project additive; do not turn the entire Elm ecosystem into a migration exercise.

Decisions made for this addendum: static named profiles over ambient policies; no implicit module policy; reduction excluded from the semantic type parameters; opt-in exact literals via contextual typing; closed initial policy marker set; phantom types before const-like arguments. These are design proposals based on the discussion, not verified capabilities of the actual fork. Operator failure shape, generic equality, budget argument implementation, execution-meter semantics and any new syntax beyond the examples remain explicit design gates. Do not resolve them silently just to make a demo compile.
