# Policy-Driven Exact Arithmetic (PDEA)

**Exploratory specification v0.1**  
**Target environments:** Rust (native and WebAssembly), a fork of Elm, and eventually other languages.  
**Status:** Proposed design and implementation plan, not a claim of an existing implementation or measured performance.

> Exactness by default. Approximation by permission. Resource consumption by policy.

## 1. Motivation and scope

IEEE 754 makes an excellent compromise for hardware throughput and fixed-size storage, but it is not the only sensible default for general-purpose arithmetic. It fixes the allocation of exponent and significand bits, introduces a separate subnormal regime near zero, and usually rounds arithmetic without requiring the caller to acknowledge information loss. For exact decimal inputs, financial calculations, reproducible algorithms, and formal reasoning, these semantics can be undesirable.

PDEA explores a different contract:

- Represent every rational number exactly, subject to an explicit representation and computation budget.
- Allocate bits dynamically among the numerator mantissa, denominator mantissa, and signed binary exponent. There is no fixed exponent/fraction partition, hidden leading bit, or subnormal category.
- Treat representation failure as an observable symbolic state or typed error; never silently substitute an unrelated mathematical value.
- Permit applications to choose exactness, promotion, allocation, approximation, saturation, and resource policies independently where meaningful.
- Keep mathematical value, physical representation, and arithmetic policy separate. The same finite value can have different storage and policy contexts.
- Implement a single deterministic Rust arithmetic core usable natively and through WASM. Elm should use this core for the new numeric domain without relying on JavaScript Number arithmetic for it.
- Preserve Elm's purity and explicit handling of recoverable errors. Do not achieve numerical predictability by introducing hidden mutable application state or routine browser exceptions.

The long-term ambition is to make this a first-class numeric alternative in the Elm fork. A full Elm-to-WASM backend is not a prerequisite; start with an independently testable numeric runtime.

### 1.1 Non-goals for v0.1

A universal computer algebra system, exact arbitrary real numbers, a replacement for hardware floating point in every rendering or signal-processing workload, a fixed 32/64-bit packed wire format, and binary or source compatibility with all existing Elm Float code are not required. The system is not constant-time cryptographic arithmetic. Performance advantages are hypotheses until benchmarked.

## 2. Mathematical model

A finite exact value is represented by the logical tuple:

```text
(numerator, denominator, binary_exponent, max_bits)
```

Its mathematical value is:

```text
x = (n / d) * 2^e
```

where `n` is a signed integer, `d` is a strictly positive integer, and `e` is a signed integer (the exponent is a shift count in bits, not the width of an exponent field). `max_bits` is a bound on the representation, not a factor in the value.

Conceptually this is the ratio of two dyadic numbers, with their exponents combined by subtraction. The denominator need not carry a second exponent. Integers and dyadic rationals are the special cases `d = 1`; decimal rationals and arbitrary rational divisions are supported by the general case.

The exact finite mathematical domain is the rationals, Q. It is closed under addition, subtraction, multiplication, and division by a nonzero rational. With unlimited logical precision, finite rational operations never round. Physical memory and time remain finite, even in an unlimited representation profile.

### 2.1 Canonical form

For nonzero values require:

1. `d > 0`.
2. `n != 0`.
3. `abs(n)` and `d` are odd.
4. `gcd(abs(n), d) = 1`.
5. `e` has a unique signed integer representation, with no negative zero.

Zero has exactly one mathematical encoding: `(0, 1, 0)`. Its budget and policy are independent metadata. Reject zero denominators *before* normalizing a zero numerator.

Normalization algorithm (all exponent operations checked against the execution limits):

```text
normalize(n, d, e):
    if d == 0: return DivisionByZero
    if d < 0: n = -n; d = -d
    if n == 0: return (0, 1, 0)

    a = count_trailing_zero_bits(abs(n))
    b = count_trailing_zero_bits(d)
    n = exact_signed_divide_by_power_of_two(n, a)
    d = d >> b
    e = e + a - b

    g = gcd(abs(n), d)
    return (n / g, d / g, e)
```

This performs a cheap binary-factor reduction before the general GCD. Do not call CTZ on zero. Use magnitudes to avoid signed-minimum overflow. Big integers may require scanning zero limbs; CTZ is not necessarily a single instruction for arbitrarily wide operands.

Examples (omitting the budget):

| Value | Canonical tuple |
|---|---|
| 0 | `(0, 1, 0)` |
| 12 | `(3, 1, 2)` |
| 1/8 | `(1, 1, -3)` |
| 0.1 | `(1, 5, -1)` |
| 0.2 | `(1, 5, 0)` |
| 0.3 | `(3, 5, -1)` |
| 6/40 | `(3, 5, -2)` |
| 1/3 | `(1, 3, 0)` |
| 2^1000000000 | `(1, 1, 1000000000)` |

Uniqueness follows from unique reduced rational form and unique factorization into powers of two and odd factors. Two canonical triples denote the same finite rational exactly when all three components match.

Canonicalize all public finite results in the reference implementation. Later implementations may defer GCD internally, but observable budget checks, equality, hashing, serialization and subsequent operation semantics MUST match the canonical reference. A lazy reduction must not change whether a value is accepted into a budget. Physical allocation limits still apply to unreduced intermediates.

## 3. Representation budget

### 3.1 Normative v0.1 logical bit cost

For a nonnegative integer `k`, define `L(k) = max(1, bit_length(k))`, with `bit_length(0) = 0`. The minimum magnitude width of any component is one bit. For a canonical triple define:

```text
B(n, d, e) = 2 + L(abs(n)) + L(d) + L(abs(e))
```

The extra two bits account for numerator and exponent signs. Denominator sign is implicit. The budget includes all three component magnitudes and these signs. It does **not** include length prefixes, the budget field itself, allocator headers, tags, alignment, or ABI metadata.

This is a proposed portable accounting convention, not a claim that every accepted value literally fits in a machine word or packed file of that size. A fixed-size packed representation would need an independently specified field-boundary encoding; if introduced, give it a distinct budget profile/version and include its overhead. The abstract budget must not silently change when storage optimization changes.

`Budget = Finite(bits >= 5) | Unlimited`. An exact finite value fits if its canonical bit cost does not exceed the finite budget (or the budget is Unlimited) and its independent component restrictions are satisfied. Invalid budgets are rejected. For v0.1 choose a portable unsigned 64-bit range for finite budget metadata; implementations must check conversion to platform-sized indexes. This metadata limit is not a mathematical precision guarantee.

| Value | Logical bit cost | Consequence |
|---|---:|---|
| 0 | 5 | Fits minimum budget |
| 1/3 | 6 | Fits 32-bit budget |
| 2^1000000000 | 34 | Fails 32, fits 64 |
| 2^-1000000000 | 34 | Fails 32, fits 64 |
| 2^1000000000 + 1 | 1000000005 | Fails 64 |

The last number's canonical numerator alone has 1,000,000,001 bits. A naïve expansion would allocate roughly 125 MB just for its magnitude. The implementation should reject this bounded operation before materializing that shift when a sound preflight proves it cannot fit.

The exponent is an ordinary integer, so both extremely small and extremely large values can fit compactly. There is no special normal/subnormal transition, and no mandatory flush-to-zero behavior. A failure of exact representation can happen near zero, near one, or at enormous magnitude.

### 3.2 Additional budget profiles

The compressed logical budget is the recommended default. An optional *expanded magnitude/component* profile may additionally limit the bit length of the numerator and denominator of the ordinary reduced fraction after expanding powers of two. It can be tested without materializing them: for nonzero canonical values the two widths are `L(abs(n)) + max(e, 0)` and `L(d) + max(-e, 0)`. Choose an explicit name and limits for this profile; never conflate it with the compressed budget. Also allow explicit minimum/maximum mathematical magnitude or range if the application needs those guarantees.

### 3.3 Execution budget (separate from representation)

A tiny result can require expensive intermediate work. A compact exponent may be hostile to memory use when expanded. Every constructor, parser, operator, comparison and formatter must be protected by configurable execution limits, such as:

- maximum temporary integer/shift/limb sizes;
- maximum input and output lengths, including numeric literals and exponents;
- deterministic work units (limb-based charges for bounded algorithms), plus optional application-level cancellation/deadlines;
- maximum batch size and managed WASM memory.

Do not use wall-clock time, heap fragmentation, or host architecture to decide *semantic representation fit*. A reproducible work meter requires a specified charging algorithm and operation order, not just a numeric setting; version it if results depend on it. Until a portable meter is implemented, report execution-limit failures separately and document any target-dependent resource behavior. Do not promise recovery from arbitrary allocator OOM or WASM traps: preflight and fallible allocations where supported reduce the risk but cannot guarantee recovery from all host failures.

A proven non-fit is `RepresentationExceeded`. An aborted computation whose exact fit is unknown is `WorkLimitExceeded`. Never pretend the latter is a proof of the former.

## 4. Value states and overflow semantics

Keep finite rationals distinct from exceptional states. Suggested abstract shape:

```text
ExactNumber<B> = Finite(CanonicalRational, B)

Outcome<B> =
    Finite(ExactNumber<B>)
  | Exceeded { current_budget: B, origin_budget, reason, sign_hint? }

ArithmeticError =
    DivisionByZero | InvalidInput | InvalidPolicy | PolicyMismatch
  | RepresentationExceeded | ComponentLimitExceeded
  | WorkLimitExceeded | HostResourceFailure | Unordered | Inexact
  | UnsupportedOperation
```

An operation returns `Result<Outcome, ArithmeticError>` in a unified symbolic-policy API. A narrower strict API may return `Result<ExactNumber, ArithmeticError>` instead. Approximate outcomes use a distinct API/type (section 7). These are illustrative type signatures, not proposed existing Elm syntax.

`MAX(bits)` is a convenient display name for an exceeded representation state, not the largest finite value and not positive infinity. The preferred public constructor is `Exceeded` to prevent confusion. A sign hint may be present only when proven; no sign is inferred from the word MAX. Exceeding a denominator or mantissa budget can occur for a perfectly ordinary magnitude. Do not order exceeded states numerically, equate them to finite values, or use them as bounds.

### 4.1 Coercion

```text
coerce(Finite(x, B1), B2):
    if canonical x fits B2 and target component policy: Finite(x, B2)
    otherwise: apply target overflow policy

coerce(MAX(32), 64) -> MAX(64) [origin_budget = 32]
coerce(MAX(64), 32) -> MAX(32) [origin_budget preserved]
```

Widening a symbolic exceeded state preserves lost-information status; it does not recover the actual value, create a larger numeric value, or retry an operation whose inputs have been lost. Automatic promotion is valid *before* loss of the exact result, or by explicitly rerunning an operation from retained inputs under a wider policy. Do not implicitly retain arbitrary expressions just to make failed operations recoverable.

### 4.2 Propagation and equality

By default, if an operand is an exceeded state, return the propagated exceeded state with the destination budget, retaining the first origin in operand evaluation order. This is sticky information loss, even for `MAX - MAX` or `0 * MAX`. A strict caller may instead reject symbolic operands with a typed error. Invalid policies/arguments are validated first; for valid operands, symbolic propagation precedes numeric domain checks. For two finite operands, division by zero is always a domain error (including 0/0), not saturation or overflow. Document these precedence rules and test them.

Finite equality and hashing ignore budget, storage layout and provenance: `1/3` is the same number in any accepted budget. Comparing an exceeded state as a mathematical value yields `Unordered` (or an equivalent explicit error). Separate structural/state equality may compare status metadata for debugging; it must not claim that the unknown original values were equal.

A finite comparison should use signs, bit lengths, cross-reduction and virtual shifts before allocating large products. A comparison may itself fail due to the execution limit; do not turn failure into false or an arbitrary ordering. Implement an infallible `Ord`/Elm `comparable` interface only for a domain whose comparator genuinely meets that interface's totality requirements.

No separate negative zero, infinity, NaN or subnormal state is required for exact rational arithmetic. IEEE compatibility adapters may recognize these externally and report explicit conversion outcomes.

## 5. Policy system

Policies are immutable values, supplied explicitly or resolved from a fixed application/module profile. A numeric operation must be deterministic with respect to its operands and policy; changing a mutable global configuration must not silently change its result. Policies may be type parameters, runtime configuration, or both.

| Dimension | Candidate choices |
|---|---|
| Representation budget | Finite logical bits / unlimited / optional expanded limits |
| Numerator and denominator storage | Word-only / checked inline-to-bignum promotion |
| Exponent storage | Checked signed word / bignum promotion |
| Representation failure | Error / symbolic exceeded / promote / explicit bounded approximation |
| Mathematical range | None / explicit lower and upper bounds |
| Out-of-range behavior | Error / symbolic status / saturate to explicit bounds |
| Reduction schedule | Eager / lazy internal / threshold-triggered (semantically identical) |
| Approximation | Forbidden / explicit / opt-in automatic, with a specified rounding target |
| Irrational operations | Reject / explicit approximation / future symbolic extension |
| Execution budget | Explicit checked limits, optional deterministic meter |
| Interoperability | Exact-only / explicit rounded conversions / legacy profile |

### 5.1 Policy distinctions and interaction

- Word-only is a storage/component restriction, not an instruction to wrap or truncate bits. Define the width and signed-magnitude or signed integer range; apply it to canonical components. Checked widening scratch arithmetic may be permitted by a separate work policy. A strict no-bignum/no-allocation profile also forbids bignum scratch and must report inability to complete separately if it cannot determine fit.
- Auto-bignum storage promotion preserves the same logical budget and mathematical value. Budget promotion changes the logical budget; neither implies the other. Demotion to inline storage is allowed when the value fits, but demotion of the declared budget is explicit.
- `Promote` uses a declared monotone budget sequence and maximum, e.g. 32 -> 64 -> 128 -> 256, then Error or SymbolicExceeded. It cannot override a forbidden component promotion or execution limit. Promotion returns the actual new budget; a statically bounded type cannot silently return a wider type. Use a dynamic/existential result or an explicit caller-selected output type.
- Saturation is meaningful only with an explicit numeric interval and an established exact out-of-range condition. It returns a marked clipped/approximate result, not the exact result of the original arithmetic. Do not use saturation to handle an arbitrary unrepresentable fraction inside the interval. Bounds must themselves be representable and ordered.
- Wrapping, IEEE-style infinities and silent rounding are not core policies. If needed for compatibility, isolate them in deliberately named modules.

### 5.2 Mixed budgets and application-level policy

For the reference API, the operation receives an explicit destination context. Never infer an output policy from the left operand. Convenience functions may operate on two values of the same policy/profile. Mixed-profile or mixed-budget operators require explicit coercion or a selected destination policy; do not silently choose max/min, because that can accidentally relax an allocation limit or discard precision.

Application profiles may define defaults for literals and operator lowering. Library APIs should state whether they inherit that profile or require a context. Persist a policy/version identifier when replaying computations. Reject invalid combinations, such as exact-only plus automatic rounding, at construction time or compile time where possible.

## 6. Exact arithmetic algorithms

All formulas describe mathematical operations; implement with checked integer operations, cancellation before multiplication, preflight before shifts, and final normalization. Budget acceptance is evaluated on the reduced result, not a naïve intermediate. If work limits prevent evaluation, return the distinct work error. Avoid rejection solely because an intermediate could be big when a cheap cancellation or algebraic identity can prove an exact small result.

Given `a = (n1,d1,e1)` and `b = (n2,d2,e2)`:

### 6.1 Addition/subtraction

```text
e = min(e1, e2)
g = gcd(d1, d2)
u = d2 / g
v = d1 / g
n = (n1 * u << (e1-e)) + (n2 * v << (e2-e))
d = d1 * u
normalize(n,d,e)
```

For subtraction negate the second numerator. Handle zeros and identical/opposite values without giant shifts. Implement sound bit-length/parity bounds to short-circuit provable failures; avoid allocating a shifted value before deciding whether it is feasible. Exponent differences must be computed without overflow; never cast to `usize` before checking. For ambiguous large cases use bounded algorithms or report the work limit.

### 6.2 Multiplication

```text
g1 = gcd(abs(n1), d2)
g2 = gcd(abs(n2), d1)
n = (n1/g1) * (n2/g2)
d = (d1/g2) * (d2/g1)
e = e1 + e2
normalize(n,d,e)
```

For canonical nonzero inputs the result is already reduced after cross-cancellation, but retaining invariant validation in the reference is useful. Zero fast path avoids irrelevant exponent growth.

### 6.3 Division

For finite nonzero divisor, multiply by the reciprocal `(sign(n2)*d2, abs(n2), -e2)`. Cross-cancel before multiplication; do not require the reciprocal to fit the destination budget as an independently materialized intermediate. Compute the net exponent directly when possible (e.g. subtract, rather than negating a signed minimum). A finite zero dividend over a nonzero divisor is canonical zero.

### 6.4 Additional operations

Support `negate`, `abs`, reciprocal, integer powers by exponentiation by squaring, floor/ceiling/truncation, integer quotient/remainder, and exact comparison. For integer power, define nonzero `x^0 = 1`, `0^positive = 0`, `0^negative = DivisionByZero`, and choose `0^0 = 1` as the explicit v0.1 integer-power convention. Negative integer powers require nonzero base. Exponentiation must enforce work limits.

Define `div_rem` on integers with quotient truncated toward zero and remainder having the dividend's sign or zero. Provide Euclidean division as a separately named operation with nonnegative remainder. Specify Elm-compatible `modBy` (remainder with divisor's sign or zero) independently. Division by zero always returns a domain error in the new domain. Bitwise operations are for a separate integer/word API with explicit width, shift and signedness contracts, not for arbitrary rationals.

### 6.5 Algebraic laws and optimization

The unbounded mathematical domain is a field. For successful exact operations, results match the corresponding rational identities. Bounded arithmetic with observable errors, symbolic states, saturation, or intermediate limits is **not** a field of total operations. Reassociation can change which intermediate overflows; e.g. `(M + 1) - 1` can fail while `M + (1 - 1)` fits, for an appropriate M. Do not rewrite, fuse, reorder, or constant-fold across observable policy boundaries unless equivalence of outcomes is proven. Preserve source evaluation semantics in both debug and optimized builds; optimization must not silently reinterpret an error as success.

## 7. Approximation and non-rational mathematics

Rationals cannot exactly represent every real number. Do not claim that representing all fractions solves irrational arithmetic. Keep exact and approximate values distinct.

```text
Exact<B> = canonical finite rational
Approx<B> = { estimate: Exact<B>, method, rounding, error_bound? }
Interval<B> = { lower: Exact<B>, upper: Exact<B> }
```

An error bound, when present, must be rigorous and include input uncertainty; it is not an invented confidence measure. Exact-to-approximate conversion is explicit; approximate-to-exact conversion must not certify the unknown true value. It may explicitly adopt the estimate as a new exact rational (with provenance acknowledged), or return an exact result if exactness can actually be established. A type-safe automatic-approximation policy must return a result that can distinguish exact from approximate outcomes.

### 7.1 Initial approximation policy

Start with rounding to an explicitly chosen dyadic grid of spacing `2^q`, where q is signed. Compute `k = round(x / 2^q)` with integer quotient/remainder and construct `k * 2^q`. Specify `TowardZero`, `TowardNegativeInfinity`, `TowardPositiveInfinity`, and `NearestTiesEven`. For nearest-even, compare twice the absolute remainder with the positive divisor, choosing the even adjacent integer on ties; handle sign symmetrically. Exact decimal quantization (e.g. cents) can use an explicitly chosen positive rational step instead.

A grid and a bit budget are separate choices: normalize the rounded value, check the actual fit, and return a typed failure if it does not fit. Do not invent a universal 'nearest representable rational' algorithm. A future automatic fit policy must define its search domain, selection rule, rounding, tie-breaks and work bounds. No implicit fallback to f64.

### 7.2 Roots and transcendentals

For `sqrt`, detect exact rational squares using integer square roots of `abs(n)` and `d` and even parity of `e`; negative input is outside the real domain. Return an exact square root if it exists and fits; otherwise require an explicit approximation or return `Inexact`. The same reasoning extends to integer nth roots with domain/sign checks. `pi`, `exp`, `log`, `sin`, etc. require certified approximations or symbolic representations beyond the rational core. Defer these until exact arithmetic is stable. If implemented, specify precision, rounding, range reduction, termination and error bounds, and choose deterministic algorithms for the native and WASM targets. Host `Math.sin` is not a portable exact arithmetic implementation.

## 8. Rust reference implementation

### 8.1 Workspace layout (proposed)

```text
pdea/
  crates/pdea-core/        # value, normalization, policy, checked arithmetic
  crates/pdea-wasm/        # small, versioned browser ABI
  crates/pdea-cli/         # conformance vectors, parser, benchmarks driver
  elm/                    # public Elm facade and fork integration notes
  spec/                   # specification, golden vectors, wire version
  tests/                  # cross-target differential and adversarial tests
  flake.nix / flake.lock  # reproducible toolchain and checks
  Cargo.lock
```

The core should be free of JavaScript/browser concerns and initially compatible with `core` + `alloc` where practical. Evaluate pure-Rust big integer libraries `ibig` (IBig/UBig) and `num-bigint` (BigInt/BigUint), pin the selected dependency, and verify native/WASM builds. Choose `ibig` as the initial candidate, not a foregone benchmark winner. Avoid a mandatory GMP/C dependency for the browser build. Isolate integer operations behind a narrow internal abstraction; do not reimplement limb arithmetic unless profiling or resource-control requirements justify it.

### 8.2 Public API shape (illustrative Rust, not implementation)

```rust
pub enum Budget { Bits(u64), Unlimited }
pub struct Context { /* private validated immutable policies */ }
pub struct Exact { /* private canonical components + budget */ }
pub enum Outcome { Finite(Exact), Exceeded(Exceeded) }
pub enum Evaluated { Exact(Exact), Approx(Approx), Exceeded(Exceeded) }

pub fn add(ctx: &Context, a: &Exact, b: &Exact)
    -> Result<Exact, ArithmeticError>;
pub fn add_symbolic(ctx: &Context, a: &Outcome, b: &Outcome)
    -> Result<Outcome, ArithmeticError>;
pub fn add_with_approximation(ctx: &Context, a: &Exact, b: &Exact)
    -> Result<Evaluated, ArithmeticError>;
pub fn coerce(ctx: &Context, value: &Outcome)
    -> Result<Outcome, ArithmeticError>;
```

Implement analogous operations for subtraction, multiplication and division. Strict functions accept only appropriate validated policies; reject mismatched policy categories. All constructors are checked and fields remain private. Avoid standard `Add`/`Div` operator implementations in the initial API if they obscure the destination context or failure semantics; they can be added for fixed policy wrappers that preserve explicit outcomes.

For static profiles, explore a `Rational<const B: u64, P>` wrapper and marker/trait types for policy capabilities, or a separate Unlimited marker. Rust const generics do not automatically provide arbitrary dependent arithmetic proofs. Dynamic promotion returns a dynamically budgeted value unless the destination static type is explicit. Avoid unwarranted `Eq`, `Hash` or `Ord` implementations on mixed finite/error/approximate types. Canonical finite `Eq` and `Hash` should ignore representation budget.

### 8.3 Small integer optimization (SIO)

Start with correct canonical bignum arithmetic; then introduce checked inline representations for numerator, denominator, exponent and common integer/dyadic cases. Evaluate `i64/u64` components with checked `i128/u128` intermediates, a compact tagged fast path, and library-native SIO before adding another layer. Native and wasm32 layouts may differ; externally visible budget fit and results must not. Optimize zero, one, powers of two, identical operands, equal denominators, and dyadic operations; use GCD cross-cancellation to limit growth.

Never allow machine overflow, Rust release-mode wrapping, narrowing cast, signed minimum negation, or platform word width to change the mathematical result. Use checked operations or proven-safe bounds. If scratch storage is exhausted, distinguish that from canonical representation failure.

## 9. WebAssembly boundary

Compile the Rust core to `wasm32-unknown-unknown` for browser deployment. WebAssembly provides integer operations (`i32`, `i64`) and also IEEE floating-point operations (`f32`, `f64`); the latter do not solve the exact arithmetic problem. The exact paths must not depend on floating-point rounding or JS Number arithmetic. Native and WASM should share semantic code, wire fixtures and policy validation.

### 9.1 First ABI

Use simple length-delimited byte buffers in WASM linear memory. For v0.1 it is acceptable to serialize compact canonical values on each call. This trades copying costs for simpler ownership, correctness and memory lifecycle. Do not pass a mathematical exponent or numerator as a JS Number. ABI metadata such as checked wasm32 offsets, lengths, operation identifiers and status codes may use host numbers, not application numeric values.

Suggested ABI operations (names/signatures illustrative; define concrete layouts before implementation):

```text
abi_version()
alloc(length) -> offset or allocation failure
free(offset, length)
eval(opcode, policy_buffer, operands_buffer, output_buffer) -> status/length
```

Specify whether buffers are caller- or callee-owned and how output-size discovery works. Prefer one evaluation plus a bounded result buffer or explicit result ownership; do not perform an expensive operation twice without accounting for its work. Validate lengths, alignment, pointers, maximum input/output sizes, nonoverlap rules, version, and all numeric data before use. No panics/unwinding across the ABI for ordinary failures. Refresh JS typed-array views after possible WASM memory growth. Do not expose raw live pointers as Elm values.

Later optimization candidates: bulk operations, expression batches that preserve intermediate semantics, WASM-resident immutable values with generation-checked handles, reference management or GC integration, and verified immediate fast paths. Handle reuse and lifetime must be safe across persistent Elm model copies and asynchronous browser effects; do not rely on JS finalization timing for correctness or resource guarantees. Profile before selecting a handle strategy. Browser initialization must instantiate WASM before calling pure numeric functions; use a bootstrap step, not asynchronous ports on every operator.

## 10. Elm integration

### 10.1 Upstream audit and integration strategy

Upstream Elm 0.19.1 compiler and elm/core 1.0.5 are reference points, not assumptions about the user's fork. Audit the actual fork before editing. Existing arithmetic is implemented partly in JS kernel functions, but the compiler also specializes calls into direct JS operators. Kernel replacement alone is insufficient. JSON decoding currently receives host numbers, including after `JSON.parse`, which can destroy exact source tokens. The upstream parser also accumulates integer literals into a Haskell `Int`, while its floating literal representation preserves text at that stage. [1-6]

**Phase A: explicit exact numeric library.** Add an opaque `Exact` type, checked functions and parsing/formatting. Compile the Rust runtime to WASM and link a custom trusted Elm kernel bridge in the fork. Existing `Int` and `Float` remain legacy. No existing operators or numeric literals change meaning in this phase. This allows a real application to try the system without a compiler-wide numeric migration.

Illustrative Elm surface:

```elm
-- Proposed API signatures, not a complete Elm module.
type Exact
    = ... -- opaque representation hidden by the module

type Outcome
    = Finite Exact
    | Exceeded ExceededInfo

fromString : Context -> String -> Result ArithmeticError Exact
add : Context -> Exact -> Exact -> Result ArithmeticError Exact
divide : Context -> Exact -> Exact -> Result ArithmeticError Exact
compare : Context -> Exact -> Exact -> Result ArithmeticError Order
addSymbolic : Context -> Outcome -> Outcome -> Result ArithmeticError Outcome
coerce : Context -> Outcome -> Result ArithmeticError Outcome
```

`Exact` is not automatically admitted to Elm's built-in `number` or `comparable` constraints merely because it is a custom type. Use explicit comparison/sorting APIs initially. A bounded comparator may fail; `Dict` and `Set` cannot accept a fallible comparator without redesign. If a specialized exact dictionary is desired, restrict to a provably total comparator domain, use canonical serialized keys for equality-based indexing, or provide explicit fallible operations. Keep arithmetic failures in `Result` or a tagged domain outcome, not JS throws or Elm `Debug.todo`.

**Phase B: compiler-aware numeric domain.** Add opt-in first-class exact literals/operators to the fork. Decide on syntax, inference, literal defaulting and operator signatures only after Phase A results. Keep decimal/scientific literal lexemes until exact parsing (e.g. parse `0.1` as 1/10, not the binary64 value of JS 0.1). Preserve arbitrary integer literal digits or use a checked arbitrary-integer AST representation. Audit unary negatives, hex literals, literal patterns, optimized switches, constant propagation, `number` constraints, generic arithmetic, comparisons and equality. If a literal cannot fit a known context, report a compile-time error where specified; when the context is dynamic use the ordinary checked runtime constructor. Constant folding must use the same canonicalization, policy and error contract as runtime evaluation.

There is a real type-design conflict: existing `+ : number -> number -> number` cannot also report recoverable failures as `Result`. Do not secretly make it throw. Choose a new operator/domain whose result is typed, an explicit checked function, or a distinct infallible-looking symbolic ADT whose statuses must be inspected and whose comparison is not implicitly total. Do not make ordinary finite arithmetic approximate to preserve the old signature. A language-level checked arithmetic effect is a later research option, not a feature of existing Elm.

**Phase C: optional replacement profile.** Consider redefining general-purpose numeric semantics throughout the fork, or defaulting new projects to exact arithmetic while providing explicit legacy `Float64`. This is a deliberate source/semantic compatibility break. Prefer a separate integer/index/bitwise domain (e.g. legacy checked fixed-width words) for arrays, lengths, ports and rendering; converting every loop counter to an allocated rational would be an unnecessary performance risk. An exact integer type can use the same core as the rational type but enforce integrality. Existing `/`, `//`, `^`, `toFloat`, `round`, `truncate`, `modBy`, `isNaN`, `isInfinite` and transcendental APIs must have documented replacements or remain explicitly legacy. A full general Elm WASM backend is a separate compiler project.

### 10.2 Audit checklist for the fork

| Area | Required investigation |
|---|---|
| Parser / AST | `Parse/Number.hs`, source/canonical/optimized literal types, literal patterns; avoid Haskell machine Int overflow and JS literal conversion |
| Code generation | `Generate/JavaScript/Expression.hs` (especially `generateBasicsCall`, `generateBitwiseCall`, literal/case codegen); prevent direct JS arithmetic on new values, including higher-order and optimized paths |
| Type inference | Built-in `number` and `comparable` constraints; literal defaulting, exact/approx type separation, operator fallibility |
| Core arithmetic | `elm/core/src/Basics.elm` and `Elm/Kernel/Basics.js`; integer division, conversions, constants and math functions |
| Equality and ordering | `Elm/Kernel/Utils.js` and compiler equality/comparison specialization; distinguish canonical mathematical equality, state equality and fallible comparison |
| Other numeric kernels | `Bitwise`, `String` numeric parsing/formatting, arrays, lists, random, bytes, time, debug output, graphics and DOM number boundaries; determine whether each is exact-domain or legacy/index-domain |
| JSON and ports | `elm/json` numeric decoders/encoders, raw token preservation or lossless explicit encoding; conversion at JS and browser boundaries |
| Runtime and packages | WASM bootstrap, immutable value wrappers, ABI versioning, debug/optimized modes, package and kernel compatibility |

Do not globally ban JavaScript numbers inside emitted Elm runtime internals: constructor tags, array indexes, offsets and host API values can legitimately use them. Instead verify that no value in the exact numeric domain is silently lowered to JavaScript Number, including literals, optimized comparisons, serialization and port data.

### 10.3 Policy enforcement in Elm

Ordinary Elm has no general dependent types, const generics or Rust-style typeclass system for arbitrary policies. Start with an opaque validated `Context` and explicit functions. Phantom type parameters and separate opaque modules/types can distinguish selected profiles or exact from approximate values, provided constructors remain controlled. More expressive static budget rules, effect tracking or compiler-enforced application defaults are optional fork features. Do not make them prerequisites for the numerical experiment.

## 11. Parsing, interoperability and persistence

Parse decimal/scientific numbers without floating point: concatenate decimal digits into integer c, derive the signed decimal scale s from fractional digits and scientific exponent, and form `c * 10^s`. Factor `10^s` into `2^s * 5^s`, placing the power of five in numerator or denominator as appropriate. Preflight before exponentiation; a short string can encode an astronomically costly decimal exponent. For hex integers, use checked base-16 parsing. Support a separate fraction parser and canonical tuple parser. Define grammar, ASCII digits/sign/whitespace rules and maximum input lengths in conformance tests. No locale-sensitive parsing by default.

For external binary64 values, decode raw sign/exponent/fraction bits exactly, including subnormals, and normalize the resulting dyadic. E.g. the smallest positive binary64 subnormal maps to `(1, 1, -1074)` without special internal semantics. The smallest positive binary64 normal maps to `(1, 1, -1022)`. Imported finite binary64 `0.1` is not exact decimal 1/10. Reject NaN/infinity as unsupported finite inputs or handle them in explicit compatibility types. Signed zero collapses to canonical zero by design. Exact-to-binary64 conversions must either prove exact representability or specify rounding and overflow/underflow behavior; never just cast numerator and denominator separately and divide (double rounding/overflow can corrupt the result).

### 11.1 Proposed canonical value interchange v1

Use a simple, independently testable JSON object for reference interchange before optimizing a binary format:

```json
{"v":1,"n":"1","d":"5","e":"-1"}
```

All component integers are strings in canonical base-10 spelling, no plus signs, leading zeros, negative zero, fractional or exponent notation. `d` is positive. Key order shown is canonical for a writer; define UTF-8, compact whitespace-free output and exact key order for canonical bytes used in golden tests. Strict decoding rejects duplicate/unknown fields, invalid integer spellings, noncanonical triples, and unsupported versions. A separate normalizing parser may accept noncanonical input under limits.

For a budgeted value envelope add a versioned policy/profile identifier and `budget` as a decimal string or `"unlimited"`; for an exceeded state encode tag, current budget, original budget, reason and optional proven sign. Never serialize MAX as a numeric string understood to denote an actual finite number. Keep mathematical value serialization separate from state/provenance serialization. For v0.1 freeze the exact finite value object above; finalize and version the policy and error envelope before committing public compatibility guarantees. A later binary format should use explicit lengths or self-delimiting integers, canonical endianness, and bounded decoding; do not encode raw Rust memory layout.

Plain JSON numeric tokens may be parsed exactly by a token-preserving parser. A JS object already produced by standard `JSON.parse` cannot reconstruct discarded digits. For Elm ports use the tagged string/object format or explicit exact-to-host conversion. For display, provide fraction formatting and exact decimal formatting where terminating (reduced denominator factors only 2 and 5); otherwise require an explicit decimal precision/rounding or render as a fraction. Use compact exponent notation for gigantic values; formatting must not expand them without checking output budgets.

## 12. Test-first implementation roadmap

Every stage starts with a failing test and then the smallest implementation that passes. Keep each stage independently usable. Do not begin the Elm compiler migration before the Rust core and browser ABI pass cross-target conformance.

### M0: Freeze semantics and golden vectors

Write canonical normalization, bit-budget, parser and exceptional-state fixtures; formalize validated policy combinations and work-limit distinction. Test hand-derived vectors against a separate ordinary rational implementation for tractable sizes. Record spec version and decisions. No production arithmetic yet.

### M1: Native exact core

Checked constructors, eager canonicalization, exact `+ - * /`, comparison, sign, bit-cost and errors. Implement strict finite budget and unlimited mode with finite execution caps. Test cancellation and enormous exponents before adding policy breadth. Cross-check with a separate `num-rational`/`num-bigint` oracle (or another independent rational implementation), expanding only safely bounded exponents. If `num-bigint` is selected for production, choose an independent bignum backend for some differential tests as well.

### M2: Policy, coercion and SIO

Introduce symbolic exceeded states, provenance, checked coercion, promotion, word-only constraints and inline-to-bignum promotion/demotion. Include resource preflight and deterministic bounded execution. Compare optimized results to the original reference implementation, including failures, under matching policies. Add approximate quantization only after exact policies are stable.

### M3: WASM and cross-target conformance

Compile the same core to WASM, add versioned serialized ABI and JS bootstrap, fuzz malformed ABI inputs, verify memory ownership and cleanup, and run identical golden vectors natively and in browser engines. No numeric fallback to JS. Use a WASM runtime in CI as well as real browser integration tests. Pin compatible target features and dependencies. Measure module size, cold-start cost, boundary overhead and repeated execution.

### M4: Elm explicit library

Implement opaque `Exact`, checked API and integration into a representative Elm application. Exercise rational inputs, UI rendering conversions, JSON/ports, repeated model updates, failure recovery and purity. Record baseline and modified application performance and bundle size. Do not change existing Int/Float semantics yet.

### M5: Elm compiler experiment

Implement exact literal parsing/codegen and opt-in language-level operators with explicit outcomes. Add type-error and codegen regression tests, including debug and optimized compilation, higher-order use and generic constraints. Verify every supported numeric code path uses the intended runtime. Evaluate an opt-in exact-by-default compilation profile only after these tests pass. Keep a legacy mode during migration.

### M6: Approximation and advanced operations

Add deterministic rational/dyadic quantization, checked integer powers/roots as appropriate, certified interval algorithms if justified, and optional batch execution. Expand tests for rounding, uncertainty, pathological growth and bounded execution. Evaluate symbolic extensions separately.

## 13. Required conformance tests

The following are mathematical expectations and proposed test vectors, not executed implementation test results.

| Test | Expected result |
|---|---|
| Normalize `(12, 40, 0)` | `(3, 5, -1)` |
| Normalize `(12, -40, 0)` | `(-3, 5, -1)` |
| Normalize `(0, 7, -999)` | `(0, 1, 0)` |
| Normalize `(0, 0, 0)` | `DivisionByZero` |
| Parse decimal `0.1` + `0.2` | exactly `(3, 5, -1)` |
| `(1/3) * 3` | exactly `(1, 1, 0)` |
| `1 / 0`, `0 / 0` | typed domain error |
| Import raw binary64 `0x0000000000000001` | `(1, 1, -1074)` |
| Import raw binary64 `0x0010000000000000` | `(1, 1, -1022)` |
| Import `-0.0` | canonical zero |
| `(1,1,1000000000)` at 32 bits | representation exceeded |
| same value at 64 bits | finite, cost 34 |
| add 1 to same 64-bit value | representation exceeded, without huge allocation for this provable case |
| subtract same 64-bit value from itself | exact zero, no huge allocation |
| multiply `2^1000000000` by `2^-1000000000` at 64 bits | exact one |
| `(2^32 + 1)/(2^32 - 1)` at 32 bits | representation exceeded, not a large number or saturation |
| `MAX(32)` coerced to 64 | `MAX(64)`, original budget 32 |
| `MAX(32) - MAX(32)` | symbolic exceeded, not zero |
| Compare finite `1/3` across budgets | equal; same mathematical hash/bytes |
| Compare symbolic MAX with finite value | unordered/error |
| Round `1/2` to integer, nearest-even | 0 (marked approximate) |
| Round `3/2` to integer, nearest-even | 2 (marked approximate) |
| Round `-3/2` to integer, nearest-even | -2 (marked approximate) |
| Exact sqrt of `9/16` | `3/4` |
| Exact sqrt of `2` | `Inexact` |
| Exact literal `9007199254740993` (adequate budget) | retains all digits through Elm codegen and wire format |

Property-based checks:

- Canonicalization is idempotent; equivalent representations normalize identically. For every accepted finite value, denominator positive, odd components except zero, and gcd = 1. Cost formula is independent of backend/layout.
- For unrestricted tractable cases, rational field laws and oracle equivalence hold; for bounded cases, verify mathematical correctness of successes and distinguish proven representation failures from work failures. Reassociation equivalence is NOT assumed for bounded operations.
- Budget acceptance is monotone for an identical canonical value under larger budgets with otherwise unchanged constraints. Widening does not recover discarded information. Round-trip conversion between finite budgets preserves values when it succeeds.
- Multiplication/division cross-cancellation avoids avoidable intermediate growth. Check integer signed minima/maxima, checked shifts, exponent addition/subtraction/negation, zero, huge exponent gaps, huge odd denominators, common factors, and parse/format expansion bombs.
- Fuzz parser, wire/ABI boundary, invalid contexts and malformed lengths. No ordinary numeric input may cause a panic, out-of-bounds access, JS exception or infinite loop within specified resource limits. Host-fatal failure is a separate limitation, not an acceptable routine result.
- Compare native and WASM canonical bytes and outcome tags for the same pinned policy and deterministic work contract; compare Elm debug/optimized outputs. Verify exact decimal literals, partial applications, comparisons, nested values and JSON round trips. Assert no accidental JS Number path for exact-domain values.

Potential proof work after the executable reference stabilizes: formalize normalization uniqueness, each exact operator's equivalence to rational arithmetic, round-to-grid error bounds and monotone representation acceptance in Lean 4. Prove optimized paths refine the reference semantics. Physical allocation, runtime complexity and host failures require separate reasoning.

## 14. Performance and adoption criteria

Benchmark before choosing a default numeric domain. Compare Rust native integer/f64 operations, an ordinary big-rational backend, PDEA with and without SIO, WASM calls and existing Elm/JS numeric code. Compare semantically equivalent exact workloads where possible, and label IEEE benchmarks as a precision/throughput trade-off, not an equivalent exact baseline.

Measure small integers, decimals, powers of two, random rationals, repeated summation, cancellation, rational growth, parsing/formatting, over-budget operations, mixed policies, and representative Elm application traces. Record latency distributions, throughput, allocations/peak memory, cold start, compressed module size, JS/WASM crossing overhead, and UI responsiveness. Compare individual calls with batches; a batch may reduce boundary overhead but may not change failure semantics. No numerical performance targets or speedups are asserted without measurements.

Minimum acceptance: exact arithmetic agrees with the oracle; documented errors and budgets are enforced; ordinary hostile inputs do not provoke unbounded shifts/allocations; native and WASM agree on conformance vectors; the Elm explicit library can be used without silent precision loss; and there is a measured decision about the costs of replacing built-in arithmetic.

Use a pinned Nix flake/devShell, Rust toolchain, WASM build toolchain, Cargo.lock, browser test configuration and compiler/core commits. Keep a single source of versioned fixtures. CI must run unit/property/fuzz regression tests, native/WASM builds, and Elm tests as stages become available. Reproducibility of arithmetic does not automatically imply bit-identical binaries or identical wall-clock resource availability; test those properties independently where needed.

## 15. Open decisions and recommended defaults

| Decision | v0.1 recommendation |
|---|---|
| What does `max_bits` count? | Logical compressed canonical payload, section 3; a packed physical representation remains a separate experiment. |
| Numeric overflow representation? | Typed error by default; opt-in sticky symbolic `MAX(bits)` / `Exceeded`, preserving origin on coercion. |
| Storage? | Pure Rust bignum reference first; checked SIO and component promotion second. |
| Reduction? | Canonical public results; lazy normalization only if observationally equivalent. |
| Policy binding? | Immutable explicit operation context; fixed application profile and type wrappers as optional conveniences. |
| What is saturation? | Explicit mathematical bounds only, with marked information loss. |
| Approximation? | Forbidden in exact API; explicit grid-based rounding in a distinct result domain. |
| Elm migration? | Add opaque exact type before changing syntax/operators or legacy Int/Float. |
| WASM ownership? | Serialized immutable values and bounded buffers first; profile before introducing handles. |
| Work meter and wire envelope? | Freeze portable v1 contracts before claiming fully deterministic bounded replay or stable public compatibility. |

The central research question is whether an exact-first numeric model with explicit bounded policies can provide sufficient everyday performance while eliminating a large class of silent numerical errors. Its value is not merely the absence of IEEE 754 subnormals. It is the ability to choose, audit, and enforce the terms under which numerical information is lost.

## 16. Upstream references and verification scope

Reference implementation links reviewed while drafting this specification (upstream release paths unless noted). The user's Elm fork was not inspected; paths and behavior must be verified against its pinned revision. No compiler changes, Rust implementation, ABI tests or benchmarks have been performed as part of this specification.

1. Elm core 1.0.5, [numeric kernel](https://github.com/elm/core/blob/1.0.5/src/Elm/Kernel/Basics.js) and [public Basics module](https://github.com/elm/core/blob/1.0.5/src/Basics.elm).
2. Elm compiler 0.19.1, [JavaScript expression generation and core-call specialization](https://github.com/elm/compiler/blob/0.19.1/compiler/src/Generate/JavaScript/Expression.hs).
3. Elm compiler 0.19.1, [numeric parser](https://github.com/elm/compiler/blob/0.19.1/compiler/src/Parse/Number.hs).
4. Elm core 1.0.5, [generic equality/comparison kernel](https://github.com/elm/core/blob/1.0.5/src/Elm/Kernel/Utils.js).
5. Elm JSON 1.1.3, [numeric decoding and JSON.parse boundary](https://github.com/elm/json/blob/1.1.3/src/Elm/Kernel/Json.js).
6. Elm core 1.0.5, [Bitwise kernel](https://github.com/elm/core/blob/1.0.5/src/Elm/Kernel/Bitwise.js) and [String kernel](https://github.com/elm/core/blob/1.0.5/src/Elm/Kernel/String.js).
7. [WebAssembly core specification](https://www.w3.org/TR/wasm-core/), numeric types and integer/floating-point instruction semantics.
8. Rust [wasm32-unknown-unknown target documentation](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html).
9. Rust [ibig documentation](https://docs.rs/ibig/latest/ibig/) and [num-bigint documentation](https://docs.rs/num-bigint/latest/num_bigint/) (candidate dependencies; pin chosen versions before implementation).

---

**Instructions for an implementing agent:** Treat this as an experimental specification, not authorization to change an entire compiler at once. Begin with M0, derive independent golden tests, and resolve contradictions in semantics before coding. Implement one feature at a time test-first. Report deviations, unproven resource assumptions and unsupported targets explicitly. No silent rounding, wrapping, promotion, fallback to host floating point, or successful-result claims without tests.
