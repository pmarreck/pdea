//! Packed exact rationals.
//!
//! `exact128-e8` is the default profile. `exact128-e12` is the other
//! compile-time build. Exact(64) is still unfrozen. Phase A of the Elm
//! bridge uses the canonical record in [`abi`], not the packed word.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod abi;
mod approx;
mod binary64;
mod decimal;
mod exact;
mod nat;
mod parts;
#[cfg(test)]
mod tests;
mod total;
mod word;

pub use exact::{Exact, Layout};
pub use parts::{Error, Parts};

/// Owner sketch: 64-bit word, 7-bit exponent (−64..=63), 6-bit length fields.
pub type Exact64E7 = Exact<u64, 7, 6>;
/// 64-bit word with one more exponent bit (−128..=127) and one less payload bit.
pub type Exact64E8 = Exact<u64, 8, 6>;
/// 128-bit word, 8-bit exponent (−128..=127), 7-bit length fields.
pub type Exact128E8 = Exact<u128, 8, 7>;
/// 128-bit word, 12-bit exponent (−2048..=2047), 7-bit length fields.
pub type Exact128E12 = Exact<u128, 12, 7>;

/// Identities the native tests and the WASM module both run.
///
/// Returns 0 when every check holds, otherwise the 1-based step that failed.
pub fn selftest() -> u32 {
    let mut step = 1u32;
    if !check_profile::<u64, 7, 6>() {
        return step;
    }
    step += 1;
    if !check_profile::<u64, 8, 6>() {
        return step;
    }
    step += 1;
    if !check_profile::<u128, 8, 7>() {
        return step;
    }
    step += 1;
    if !check_profile::<u128, 12, 7>() {
        return step;
    }
    // 5: the phase-A scratch ABI, same bytes the Elm kernel will see.
    if !abi::probe() {
        return 5;
    }
    0
}

fn check_profile<W, const EXP: u32, const LEN: u32>() -> bool
where
    W: word::Word,
{
    let layout = Exact::<W, EXP, LEN>::layout();
    let zero = Exact::<W, EXP, LEN>::zero();
    if zero.parts() != Ok(Parts::ZERO) {
        return false;
    }
    let Ok(one) = Exact::<W, EXP, LEN>::from_i128(1) else {
        return false;
    };
    let Ok(three) = Exact::<W, EXP, LEN>::from_i128(3) else {
        return false;
    };
    let Ok(third) = Exact::<W, EXP, LEN>::from_ratio_i128(1, 3) else {
        return false;
    };
    let Ok(product) = third.mul(three) else {
        return false;
    };
    if product != one {
        return false;
    }
    let Ok(tenth) = Exact::<W, EXP, LEN>::from_ratio_i128(1, 10) else {
        return false;
    };
    let Ok(fifth) = Exact::<W, EXP, LEN>::from_ratio_i128(1, 5) else {
        return false;
    };
    let Ok(sum) = tenth.add(fifth) else {
        return false;
    };
    // 0.1 + 0.2 = 0.3 = (3, 5, −1)
    if sum.parts()
        != Ok(Parts {
            negative: false,
            n: 3,
            d: 5,
            e: -1,
        })
    {
        return false;
    }
    let Ok(twelve) = Exact::<W, EXP, LEN>::from_i128(12) else {
        return false;
    };
    if twelve.parts()
        != Ok(Parts {
            negative: false,
            n: 3,
            d: 1,
            e: 2,
        })
    {
        return false;
    }
    if Exact::<W, EXP, LEN>::from_ratio_i128(1, 0) != Err(Error::DivisionByZero) {
        return false;
    }
    let Ok(max) = Exact::<W, EXP, LEN>::max_value() else {
        return false;
    };
    let Ok(min) = Exact::<W, EXP, LEN>::min_positive() else {
        return false;
    };
    if max.cmp_mag(min) != Ok(core::cmp::Ordering::Greater) {
        return false;
    }
    if layout.max_component_bits < 2 || layout.balanced_component_bits < 2 {
        return false;
    }
    let too_wide = (1u128 << layout.max_component_bits) - 1;
    // One extra significant bit on an odd numerator cannot pack.
    let wider = (too_wide << 1) | 1;
    if wider <= u128::MAX
        && Exact::<W, EXP, LEN>::try_from_parts(false, wider, 1, 0) != Err(Error::DoesNotFit)
    {
        return false;
    }
    true
}
