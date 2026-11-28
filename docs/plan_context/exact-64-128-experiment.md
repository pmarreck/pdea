# Exact(64) and Exact(128) packing experiment

Measured 2026-11-28, before the layout decision. You later froze exact128-e8 as the default packed profile and kept exact128-e12 buildable beside it. Exact(64) is still unfrozen. The specification files are unchanged. These packed words sit beside the spec's logical bit budget as a separate versioned budget profile (spec section 3.1). The wire format is the phase-A canonical record, not the packed word ([phase-a-abi.md](phase-a-abi.md)).

## Encoding

One `u64` or `u128` word, from the low bits:

1. Payload. The middle bits of the odd numerator, then the middle bits of the odd denominator.
2. `d_len`, the full bit length of the denominator.
3. `n_len`, the full bit length of the numerator. Zero means the canonical zero, and that word is all zeros.
4. Biased exponent. The bias is `1 << (exp_bits - 1)`, so a 7-bit field is −64..=63.
5. Sign in the top bit. Zero is never negative.

Both components of a nonzero value are odd and at least 1, so each stored body omits the leading 1 and the trailing 1. The length field is what makes `1` (no middle bits) distinct from `3` (also no middle bits). A component of bit length `L` stores `max(L - 2, 0)` middle bits. The two lengths share one payload: `middle(L_n) + middle(L_d)` must fit. One side can use the whole payload when the other side is `1` or `3`. That one-sided maximum length is `payload + 2`. The balanced length, both sides equal, is `payload / 2 + 2`.

A value that does not fit returns `DoesNotFit`. There is no saturation to ±MAX or ±MIN yet. Division by zero, including `0/0`, is `DivisionByZero`. A non-canonical bit pattern is `Invalid` and is not repaired on decode.

## The four profiles

| Profile | Word | Exponent | Payload | One-sided max | Balanced | Exponent range |
|---|---|---|---|---|---|---|
| exact64-e7 | 64 | 7 | 44 | 46 | 24 | −64..=63 |
| exact64-e8 | 64 | 8 | 43 | 45 | 23 | −128..=127 |
| exact128-e8 | 128 | 8 | 105 | 107 | 54 | −128..=127 |
| exact128-e12 | 128 | 12 | 101 | 103 | 52 | −2048..=2047 |

`exact64-e7` is the sketch from 2026-11-27: 7 exponent bits and about 6 bits to record each length. The other three move one boundary at a time. `exact64-e8` spends one payload bit on a wider exponent. `exact128-e8` keeps that exponent and spends the extra word on the mantissa. `exact128-e12` gives four mantissa bits back for exponents out to ±2047.

MAX is `(2^L - 1) * 2^exp_max` with `d = 1`. MIN is `2^exp_min / (2^L - 1)`. The CLI's decimal spelling of all four MAX values matched an independent `bc` evaluation of that formula.

| Profile | MAX |
|---|---|
| exact64-e7 | 649037107316844230194275186376704 |
| exact64-e8 | 5986310706507208211778832605574163561206983811923968 |
| exact128-e8 | (2^107 − 1) × 2^127 |
| exact128-e12 | (2^103 − 1) × 2^2047 |

A balanced pair is two odd integers of the balanced length: about 7 decimal digits each on a 64-bit word (23 or 24 bits) and about 16 on a 128-bit word (52 or 54 bits). A 64-bit word can still hold a one-sided odd integer up to 45 or 46 bits, with the other component only `1` or `3`.

`1/10^k` is `(1, 5^k, −k)` when that denominator fits. Bit lengths below were computed independently with `bc`.

| Profile | Largest k | Why the next one fails |
|---|---|---|
| exact64-e7 | 19 | 5^19 is 45 bits; 5^20 is 47 |
| exact64-e8 | 19 | 5^19 is 45 bits, the whole one-sided budget |
| exact128-e8 | 46 | 5^46 is 107 bits; 5^47 is 110 |
| exact128-e12 | 44 | 5^44 is 103 bits; 5^45 is 105. The exponent field would have allowed a much larger k |

So a 64-bit word covers about 19 decimal places of a terminating decimal whose other factor is a power of two, and dyadic exponents only to 63 or 127. `exact128-e8` covers 46 decimal places and exponents to 127. `exact128-e12` gives up two decimal places of that fraction in exchange for exponents to 2047, which is the profile that can represent something like `2^200 + 1` failing cleanly and `2^200 + 2^200 = 2^201` succeeding.

## How many patterns

`pdea bounds` counts structural field patterns, including pairs that are not coprime, plus the one zero word. It is an upper bound on the distinct rationals. A separate sample draws 20,000 length-valid patterns with seed `0x517A` and counts how many decode as canonical.

| Profile | Structural patterns | Canonical in the sample |
|---|---|---|
| exact64-e7 | 414331165718085633 | 16212/20000 |
| exact64-e8 | 405323966463344641 | 16205/20000 |
| exact128-e8 | 4444606110905812450022104857812402177 | 16219/20000 |
| exact128-e12 | 4278452611432697965909128975277359105 | 16173/20000 |

About 81% of that sample was coprime. The sample is not an exact census.

## Speed

Optimized release, `opt-level = 3`, LTO, one codegen unit, and overflow checks left on. These times include Rust's overflow checks. The harness builds the inputs before the loop, discards two warmup rounds of 10,000 calls, then takes five samples of 200,000 calls. The reported figure is the median. Spread is `(max − min) / median` of those five. The clock is `std::time::Instant` (monotonic wall time) inside the process. It excludes process startup and Wasmtime startup. A separate CPU-time clock was not recorded.

The same CLI was timed natively (static musl, `PF=linux-amd64 VARIANT=musl`) and as `wasm32-wasip1` under Wasmtime 50.0.1. The bench line says `target=wasm32` because it prints the architecture. `pdea about` on that module says `target=wasm32-wasip1`. Guest environment `PERFORMANCE_CORES` was passed with `wasmtime run --env`.

Host: AMD Ryzen Threadripper 3990X, 128 hardware threads, CPUs 0–127 online. Frequency was not pinned. Affinity was `taskset -c 0` and `taskset -c 0-11`. The 12-core case is there to show whether anything inside the process spreads out. The kernel is one rational at a time. The two affinities agree on the stable rows, and the 12-core run is not faster.

`mul_50bit` is `(2^50 + 1)^2`. Both 64-bit profiles reject that numerator, so they have no row. The other operations use values that fit every profile: `1/3 + 1/5`, `(1/3) * 3`, `1/60`, and `(2^20 + 1)^2`.

Nanoseconds per operation. A spread above 0.10 is marked. Where the one-core and 12-core medians disagree by more than the spreads, both numbers are in the table and the larger one should not be treated as a property of the profile.

### Native

| Profile | cores | add_small | mul_third | div_step | mul_20bit | mul_50bit | cmp_small |
|---|---|---|---|---|---|---|---|
| exact64-e7 | 1 | 129.14 | 90.78 | 131.24 | 122.94 | n/a | 42.52 |
| exact64-e7 | 12 | 133.52 | 90.20 | 132.17 | 123.72 | n/a | 41.80 |
| exact64-e8 | 1 | 130.28 | 106.37 (0.127) | 144.62 | 134.85 | n/a | 41.09 |
| exact64-e8 | 12 | 129.10 | 103.36 | 144.05 | 136.74 | n/a | 41.10 (0.184) |
| exact128-e8 | 1 | 138.32 | 108.84 | 153.56 | 143.91 | 205.23 (0.295) | 68.87 (0.301) |
| exact128-e8 | 12 | 138.11 | 108.47 | 152.37 | 144.36 | 165.31 | 48.10 |
| exact128-e12 | 1 | 205.06 | 183.96 (0.108) | 232.78 (0.257) | 145.70 | 162.32 | 48.77 |
| exact128-e12 | 12 | 137.92 | 110.53 | 155.15 | 146.78 | 164.09 | 51.58 |

The one-core `exact128-e12` adds and the one-core `exact128-e8` multiply of a 50-bit value moved between samples. The 12-core rerun puts every profile's small add in a 129–138 ns band and the 50-bit multiply at about 165 ns. On that stabler run, a 128-bit word does not cost a measurable premium for these small values. The 50-bit multiply is the case a 64-bit word cannot represent; it costs about 165 ns, in the same band as a small division.

### Wasmtime, wasm32-wasip1

| Profile | cores | add_small | mul_third | div_step | mul_20bit | mul_50bit | cmp_small |
|---|---|---|---|---|---|---|---|
| exact64-e7 | 1 | 334.70 | 237.25 (0.165) | 282.16 | 273.60 (0.100) | n/a | 120.07 |
| exact64-e7 | 12 | 325.44 | 232.80 (0.109) | 285.45 | 274.23 | n/a | 119.96 |
| exact64-e8 | 1 | 311.58 | 344.62 | 410.57 | 366.25 | n/a | 127.41 |
| exact64-e8 | 12 | 310.99 | 380.16 | 448.89 | 415.28 | n/a | 130.36 |
| exact128-e8 | 1 | 323.91 | 299.79 | 407.26 | 370.68 | 377.16 (0.165) | 126.87 |
| exact128-e8 | 12 | 318.90 | 354.38 | 438.36 | 425.86 | 410.10 | 137.43 (0.136) |
| exact128-e12 | 1 | 327.62 | 323.26 | 394.10 | 388.26 | 376.88 | 131.59 |
| exact128-e12 | 12 | 311.22 | 369.10 (0.107) | 401.07 | 413.69 | 420.99 | 133.84 |

Wasmtime's steady state is about 2× to 3× the native time on these operations, for both word widths. A 128-bit profile is not a further large penalty on values of a few dozen bits. `u128` is a pair of `i64`s in Wasm, and that shows up as the mild gap on `mul_20bit`: `exact64-e7` stays near 274 ns while the other three profiles sit around 370–425 ns. `mul_50bit` on the 128-bit profiles is about 380–420 ns.

`parts::mul` in the native binary uses XMM registers for 16-byte copies (`movaps` / `movups`). The multiply and the gcd are scalar. Batch SIMD is deferred until an operation works on many values at once. There is no data-parallel loop here to vectorize.

## What the build proved

`./test` is a Nix check. On 2026-11-28 it passed: release tests of the static musl crate (including an `i128` rational oracle and the spec's small examples on every profile), `wasm-tools validate` on the `wasm32-unknown-unknown` module, Wasmtime `pdea_abi_version` returning 1, Wasmtime `pdea_selftest` returning 0, and a byte-for-byte match of `pdea digest` between the native binary and the wasip1 CLI. The native binary is statically linked and contains no Nix store path string. The smoke module is 43,473 bytes. The wasip1 CLI, which includes formatting and the benchmark harness, is 439,681 bytes.

At the time of this measurement the smoke exports were `pdea_abi_version` and `pdea_selftest` only, and `pdea_abi_version` returned 1. ABI version 2, saturation, and best-rational rounding landed afterward ([phase-a-abi.md](phase-a-abi.md)). The timings above belong to that earlier build.

## Reading for the open choice

A 64-bit word holds a balanced fraction of about 7 decimal digits, or a one-sided integer of 45–46 bits, with a dyadic exponent to 63 (7-bit field) or 127 (8-bit field). A 128-bit word holds a balanced fraction of about 16 digits, or a one-sided integer past 100 bits. On this host the small operations stay near 90–160 ns natively and near 230–450 ns in Wasmtime either way. The width cost that shows up in the range does not show up as a stable time cost on these inputs.

`exact128-e8` is the profile that matches the "128 bits, machine word, exponent still a byte" leaning and reaches `1/10^46`. You froze it as the default on 2026-11-28. `exact128-e12` stays buildable for a wider exponent at the cost of four payload bits. Exact(64) is still your call.
