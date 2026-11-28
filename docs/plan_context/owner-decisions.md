# Owner decisions and open questions

The owner (Peter) supplied the specification on 2026-11-27 and decided the
following the same evening, while it was being folded into the Elm fork's
plan. These amend the specification where they conflict with it; the
specification files themselves are kept as given.

## Decided (2026-11-27)

- **Policies decide totality.** "The spec says that you can define a
  policy, and the policy could (and should) be able to enforce decisions
  such as this. If it doesn't, we should modify the spec to make it
  possible." "This" is the Elm consumer's requirement that `+`, `-`, `*`
  and comparisons always return a number, never a Maybe or Result. So:
  - section 3.3's per-operation execution limit must allow "none" for a
    total policy (running out of memory is then a host failure, as for any
    program);
  - section 5.1's saturation must be allowed to return a plain value of the
    type (not a marked clipped result) under a total policy;
  - a total policy may offer an infallible comparison.
- **Example total policy to support:** every result is finite and between
  -MAX and +MAX; a result beyond them saturates to ±MAX; a nonzero result
  smaller in magnitude than MIN becomes ±MIN.
- **In-range results that do not fit** (for example 1/3 times a large odd
  number) round to the **best rational approximation** whose components
  fit, the continued-fraction best approximation, with a fixed tie rule.
- **Binary exponent**, as the spec says (odd numerator and denominator times
  2^e). No comparison of decimal or base-256 exponents.
- **Exact carries a numerator and a denominator** (and the exponent).
- **The math is in Rust, compiled to WASM**, called from the Elm fork's
  new interface through a thin kernel bridge.
- **Fast paths for 16, 32, 64 and 128 bits**; the unlimited profile uses a
  bignum for the mantissas.
- **This core has its own repository** (this one), consumed by the Elm
  fork as a pinned flake input.
- **Consider Rust's own proof tooling before Lean 4.** "Rust has some proof
  tooling of its own now; that might help without having to reach for Lean
  4." Evaluate verifiers that check the Rust code itself (for example Verus,
  Kani, Creusot, Prusti) against proving a Lean model tied to the Rust by
  differential testing, and recommend one with evidence.
- **Experiment with Exact(64) and Exact(128)** before freezing the layout.

## Leaning, to confirm

- **Width means total storage, aligned with machine words.** The spec's
  budget counts all bits together (`2 + bits(n) + bits(d) + bits(|e|)`), so
  2^64 - 1 does not fit a 64-bit budget. The owner then described a packed
  word: a signed exponent field (7 bits for 64, giving -64..+63) and the
  rest for the mantissa. With a numerator and a denominator sharing the
  mantissa, the packing must also record where the numerator ends (about
  6 bits for 64), partly paid back because both are odd and start with a 1
  bit. The owner felt 64 bits is cramped and asked whether **128 bits
  should be the default**, lining up with machine words for speed. Proposed
  answer: yes, default 128 (two 64-bit words, native `u128` in Rust; WASM
  has only 64-bit integers, so 128-bit operations cost more there), and
  measure 64 against 128 before freezing it. The spec allows such a packed
  layout as a distinct, versioned budget profile (section 3.1).

## Decided (2026-11-28)

- **exact128-e8 is the default packed profile.** Freeze stands: a 128-bit
  word, an 8-bit exponent (−128..=127), a 105-bit payload, one-sided
  maximum 107 bits. MAX is (2^107 − 1) × 2^127. MIN is 2^−128 / (2^107 − 1).
  Exact(64) stays unfrozen.
- **exact128-e12 stays buildable.** Same word and length fields, a 12-bit
  exponent (−2048..=2047), a 101-bit payload, one-sided maximum 103 bits.
  The split is a compile-time choice lowered to constants. One WASM module
  per profile, no runtime dispatch. A value is portable only between builds
  of the same profile.
- **Total policy for whichever 128-bit profile is built.** Above +MAX or
  below −MAX saturates to ±MAX. A nonzero magnitude smaller than MIN
  saturates to ±MIN with the same sign. An in-range miss becomes the
  closest representable value. A tie takes the smaller reduced denominator
  (the integer denominator after absorbing 2^e), then the value nearer
  zero. The search domain is exactly the values that profile can represent.
  Checked operations stay exact and return DoesNotFit. Constructors stay
  checked.
- **Phase-A ABI version 2** is the 40-byte canonical record, shared by both
  profiles. The contract is [phase-a-abi.md](phase-a-abi.md).
- **The GitHub repository is public.** `pmarreck/pdea`, branch `yolo`.
  Mechatron Prime builds `checks.x86_64-linux.pdea`. The flake does not
  yet build the other four platforms.

## Measured 2026-11-28, before the freeze

Four candidate words were implemented and timed. The write-up is
[exact-64-128-experiment.md](exact-64-128-experiment.md). Short version:
a 64-bit word balances at about 7 decimal digits per component (one-sided
maximum 45 or 46 bits); a 128-bit word balances at about 16 digits
(one-sided maximum 103 or 107 bits). On a Threadripper 3990X the small
operations landed near 90–160 ns natively and near 230–450 ns under
Wasmtime 50, with no stable extra penalty for the 128-bit word on those
inputs. `1/10^k` fits through k=19 in both 64-bit profiles and through
k=46 in exact128-e8. Overflow in that experiment returned `DoesNotFit`.
The total policy and ABI version 2 are recorded above.

## Open questions for the owner

- The Exact(64) packed layout. exact128-e8 is frozen as the default, and
  exact128-e12 remains a second build. The 64-bit candidates are in
  [exact-64-128-experiment.md](exact-64-128-experiment.md).
- Whether fixed-width profiles replace the spec's logical budget or sit
  beside it as another profile kind.
