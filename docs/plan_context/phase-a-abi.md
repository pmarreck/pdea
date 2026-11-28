# Phase-A WASM ABI, version 2

The Elm kernel and this core share one 376-byte scratch. The wire value is
the canonical triple, little-endian, not the packed word. Equal numbers are
equal records, so Elm's structural `==` matches numeric equality. Every
writer goes through the same encoder. Binary operations do not repair a
non-canonical input.

Phase A is the library only. The compiler emits no exact literals yet.
`pdea_from_decimal` is `Exact.fromString`. `pdea_from_ratio` is `fromInt`
and `fromFraction` for integers of at most 53 bits, with the kernel copying
those bits through `BigInt`. `negate` and `abs` stay in the kernel: they
flip or clear the sign and keep zero's sign at 0.

## Profiles

`exact128-e8` is the default build. `exact128-e12` is the other
compile-time build (`--no-default-features --features profile-e12`, Nix
package `pdea-wasm-e12`). One module per profile. No runtime dispatch. The
40-byte record does not change between them.

A value is portable only between builds that write the same profile
descriptor. Anything that serializes a record should carry that descriptor
with it.

`pdea_profile` returns the exponent width, 8 or 12. That return is not a
status. It writes 24 bytes at OUT and zeros the rest of the 40-byte region:

| Offset | Type | Field |
| --- | --- | --- |
| 0 | u32 | word bits (128) |
| 4 | u32 | exponent bits |
| 8 | u32 | length bits (7) |
| 12 | u32 | payload bits |
| 16 | i32 | `exp_min` |
| 20 | i32 | `exp_max` |

Elm derives MAX and MIN from those fields. For the default profile, MAX is
(2^107 − 1) × 2^127 and MIN is 2^−128 / (2^107 − 1).

## Memory

No imports. Memory is exported as `memory`. The kernel instantiates with an
empty import object. One static scratch, not re-entrant. Each Web Worker
holds its own instance. The kernel is synchronous and does not call back
into the module.

| Region | Offset | Length |
| --- | --- | --- |
| TEXT | 0 | 256 |
| A | 256 | 40 |
| B | 296 | 40 |
| OUT | 336 | 40 |

Named limits: `pdea_text_cap` is 256, `pdea_record_len` is 40,
`pdea_scratch_len` is 376, `pdea_scratch` is the byte offset of the
scratch, `pdea_abi_version` is 2. The kernel refuses any other version.

A record is `n` as u128 at 0, `d` as u128 at 16, `exp` as i32 at 32, and
`sign` as u32 at 36 (`0` or `1`). Canonical zero is `n = 0`, `d = 1`,
`exp = 0`, `sign = 0`. A negative zero is invalid.

## Status

| Code | Meaning | OUT |
| --- | --- | --- |
| 0 | exact | valid canonical record |
| 1 | division by zero, including 0/0 | `0xFF` |
| 2 | does not fit | `0xFF` |
| 3 | invalid input | `0xFF` |
| 4 | inexact: rounded or saturated | valid canonical record |
| 5 | internal (the fixed buffer was too small) | `0xFF` |

`pdea_to_string` uses the same codes as negative lengths, and fills TEXT
with `0xFF` on failure. Checked `pdea_add`, `pdea_sub`, `pdea_mul`, and
`pdea_div` return 2 when the exact result does not fit. The total exports
`pdea_add_total`, `pdea_sub_total`, `pdea_mul_total`, and `pdea_div_total`
return 0 or 4, except `pdea_div_total` by zero, which returns 1 with OUT
filled with `0xFF`. `pdea_compare` writes i32 −1, 0, or 1 at OUT+0 and
zeros the rest. Constructors stay checked: they do not round.

## Total policy

For whichever profile was compiled: a result above +MAX or below −MAX
becomes ±MAX. A nonzero magnitude smaller than MIN becomes ±MIN with the
same sign. An in-range value that does not fit becomes the closest value
that profile can represent. A tie takes the smaller reduced denominator,
then the value nearer zero. The reduced denominator is the integer
denominator after absorbing 2^e.

## Text and binary64

Decimal text is an optional sign, digits, an optional `.` and more digits,
and an optional `e` or `E` and an exponent. `.5`, `5.`, whitespace, and
hex are rejected. A terminating value is spelled as a decimal. Anything
else is `n/d`, or `n/d*2^e` when the fraction does not fit TEXT.

`pdea_from_binary64` reads 8 little-endian bits at A+0. NaN and infinities
are status 3. Both signed zeros are canonical zero. A finite value whose
canonical exponent is outside the built profile is status 2. The smallest
subnormal (2^−1074) and the smallest normal (2^−1022) do not fit
exact128-e8. Both fit exact128-e12.

`pdea_to_binary64` writes the nearest binary64, ties to even, as 8
little-endian bytes at OUT+0 and zeros the rest. Overflow past the largest
finite double is status 2, and so is a nonzero value that rounds to zero.

## What `./test` checks

The Nix check builds both modules, rejects any import, requires the memory
export, requires `pdea_abi_version` 2, requires `pdea_profile` to return 8
or 12, requires `pdea_selftest` 0, and runs
`crates/pdea-wasm/abi-harness.wat` against each module with
`wasmtime run --preload`. On the commit that added this contract the
release modules were 109470 bytes (exact128-e8) and 109446 bytes
(exact128-e12). After the total-underflow fix they were 116020 and
115996 bytes.

Cold start and the cost of a call across the kernel boundary are not
measured yet. The spec's full golden-vector set is not this ABI.
