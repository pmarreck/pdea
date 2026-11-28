//! Exact conversion between a canonical rational and IEEE binary64.
//!
//! Decoding uses the raw sign, exponent and fraction bits. Encoding rounds
//! to nearest, ties to even, with integer division, so it never rounds twice
//! through an intermediate `f64`.

use crate::nat::Nat;
use crate::parts::{self, Error, Limits, Parts};

const MANT_BITS: i32 = 52;
const EXP_BIAS: i32 = 1023;
const EXP_MAX: i32 = 1023;
const NORMAL_MIN: i32 = -1022;
const SUB_EXP: i32 = -1074;

pub fn from_bits(bits: u64, limits: Limits) -> Result<Parts, Error> {
    let negative = bits >> 63 != 0;
    let field = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    if field == 0x7ff {
        return Err(Error::Invalid);
    }
    if field == 0 && frac == 0 {
        return Ok(Parts::ZERO);
    }
    let (mant, exp) = if field == 0 {
        (frac, SUB_EXP)
    } else {
        ((1u64 << 52) | frac, field - EXP_BIAS - MANT_BITS)
    };
    parts::normalize_u128(negative, u128::from(mant), 1, exp, limits)
}

pub fn to_bits(parts: Parts) -> Result<u64, Error> {
    if parts.d == 0 {
        return Err(Error::Invalid);
    }
    if parts.n == 0 {
        return Ok(0);
    }
    let sign = if parts.negative { 1u64 << 63 } else { 0 };
    let bin_exp = floor_log2(parts)?;
    if bin_exp > EXP_MAX {
        return Err(Error::DoesNotFit);
    }
    if bin_exp < NORMAL_MIN {
        return subnormal(parts, sign);
    }
    let k = i64::from(parts.e) + i64::from(MANT_BITS) - i64::from(bin_exp);
    let mut sig = round_div(parts.n, parts.d, k)?;
    let mut exp = bin_exp;
    if sig == 1u128 << 53 {
        sig = 1u128 << 52;
        exp += 1;
    }
    if exp > EXP_MAX {
        return Err(Error::DoesNotFit);
    }
    if sig < (1u128 << 52) || sig >= (1u128 << 53) {
        return Err(Error::ScratchExceeded);
    }
    let frac = (sig - (1u128 << 52)) as u64;
    let field = (exp + EXP_BIAS) as u64;
    Ok(sign | (field << 52) | frac)
}

fn subnormal(parts: Parts, sign: u64) -> Result<u64, Error> {
    let k = i64::from(parts.e) - i64::from(SUB_EXP);
    let sig = round_div(parts.n, parts.d, k)?;
    if sig == 0 {
        return Err(Error::DoesNotFit);
    }
    if sig < (1u128 << 52) {
        return Ok(sign | sig as u64);
    }
    if sig > (1u128 << 53) {
        return Err(Error::ScratchExceeded);
    }
    let mut exp = NORMAL_MIN;
    let mut kept = sig;
    if kept == (1u128 << 53) {
        kept = 1u128 << 52;
        exp += 1;
    }
    let frac = (kept - (1u128 << 52)) as u64;
    let field = (exp + EXP_BIAS) as u64;
    Ok(sign | (field << 52) | frac)
}

fn floor_log2(parts: Parts) -> Result<i32, Error> {
    if parts.n == 0 || parts.d == 0 {
        return Err(Error::Invalid);
    }
    let n = Nat::from_u128(parts.n);
    let d = Nat::from_u128(parts.d);
    let guess = n.bit_len() as i32 - d.bit_len() as i32;
    let ge = if guess >= 0 {
        let shifted = d.shl(guess as u32).ok_or(Error::ScratchExceeded)?;
        n.cmp_nat(&shifted) != core::cmp::Ordering::Less
    } else {
        let shifted = n.shl((-guess) as u32).ok_or(Error::ScratchExceeded)?;
        shifted.cmp_nat(&d) != core::cmp::Ordering::Less
    };
    let floor_ratio = if ge { guess } else { guess - 1 };
    let full = i64::from(floor_ratio) + i64::from(parts.e);
    i32::try_from(full).map_err(|_| Error::DoesNotFit)
}

/// `round(n / d * 2^k)`, ties to even.
fn round_div(n: u128, d: u128, k: i64) -> Result<u128, Error> {
    if d == 0 {
        return Err(Error::Invalid);
    }
    let numer = Nat::from_u128(n);
    let denom = Nat::from_u128(d);
    let (numer, denom) = if k >= 0 {
        let shift = u32::try_from(k).map_err(|_| Error::ScratchExceeded)?;
        (numer.shl(shift).ok_or(Error::ScratchExceeded)?, denom)
    } else {
        let shift = u32::try_from(-k).map_err(|_| Error::ScratchExceeded)?;
        (numer, denom.shl(shift).ok_or(Error::ScratchExceeded)?)
    };
    let (quot, rem) = numer.div_rem(&denom).ok_or(Error::ScratchExceeded)?;
    let mut q = quot.to_u128().ok_or(Error::ScratchExceeded)?;
    let twice = rem.shl(1).ok_or(Error::ScratchExceeded)?;
    let cmp = twice.cmp_nat(&denom);
    let round_up =
        cmp == core::cmp::Ordering::Greater || (cmp == core::cmp::Ordering::Equal && (q & 1) == 1);
    if round_up {
        q += 1;
    }
    Ok(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Exact128E8;

    fn limits() -> Limits {
        let layout = Exact128E8::layout();
        Limits {
            exp_min: layout.exp_min,
            exp_max: layout.exp_max,
            payload_bits: layout.payload_bits,
        }
    }

    fn pow2(exp: i32) -> u64 {
        ((exp + 1023) as u64) << 52
    }

    #[test]
    fn powers_of_two_round_trip_inside_the_profile() {
        for exp in [-100, -1, 0, 1, 10, 53, 100, 127] {
            let bits = pow2(exp);
            let parts = from_bits(bits, limits()).unwrap();
            assert_eq!(
                parts,
                Parts {
                    negative: false,
                    n: 1,
                    d: 1,
                    e: exp
                },
                "2^{exp}"
            );
            assert_eq!(to_bits(parts).unwrap(), bits);
        }
        let neg = from_bits(0xbff0_0000_0000_0000, limits()).unwrap();
        assert_eq!(
            neg,
            Parts {
                negative: true,
                n: 1,
                d: 1,
                e: 0
            }
        );
        assert_eq!(to_bits(neg).unwrap(), 0xbff0_0000_0000_0000);
    }

    #[test]
    fn signed_zero_nan_and_values_outside_the_profile() {
        assert_eq!(from_bits(0, limits()).unwrap(), Parts::ZERO);
        assert_eq!(
            from_bits(0x8000_0000_0000_0000, limits()).unwrap(),
            Parts::ZERO
        );
        assert_eq!(to_bits(Parts::ZERO).unwrap(), 0);
        assert_eq!(
            from_bits(0x7ff0_0000_0000_0000, limits()),
            Err(Error::Invalid)
        );
        assert_eq!(
            from_bits(0x7ff8_0000_0000_0001, limits()),
            Err(Error::Invalid)
        );
        // Smallest subnormal and smallest normal need exponents below -128.
        assert_eq!(from_bits(1, limits()), Err(Error::DoesNotFit));
        assert_eq!(
            from_bits(0x0010_0000_0000_0000, limits()),
            Err(Error::DoesNotFit)
        );
    }

    #[test]
    fn matches_one_correctly_rounded_division() {
        let samples = [
            (1u128, 1u128),
            (1, 3),
            (1, 10),
            (3, 2),
            (2, 10),
            (355, 113),
            (1, 5),
        ];
        for (n, d) in samples {
            let parts = parts::normalize_u128(false, n, d, 0, limits()).unwrap();
            let expect = ((n as f64) / (d as f64)).to_bits();
            assert_eq!(to_bits(parts).unwrap(), expect, "{n}/{d}");
        }
        let tenth = Parts {
            negative: false,
            n: 1,
            d: 5,
            e: -1,
        };
        assert_eq!(to_bits(tenth).unwrap(), (1.0f64 / 10.0).to_bits());
        assert_eq!((1.0f64 / 10.0).to_bits(), 0x3fb9_9999_9999_999a);
    }

    #[test]
    fn ties_round_to_even() {
        // At 2^53 the ulp is 2. 2^53+1 is the midpoint below an odd integer.
        let down = Parts {
            negative: false,
            n: (1u128 << 53) + 1,
            d: 1,
            e: 0,
        };
        assert_eq!(to_bits(down).unwrap(), pow2(53));
        // 2^53+3 is the next midpoint and the even neighbor is 2^53+4.
        let up = Parts {
            negative: false,
            n: (1u128 << 53) + 3,
            d: 1,
            e: 0,
        };
        assert_eq!(to_bits(up).unwrap(), pow2(53) | 2);
    }

    #[test]
    fn underflow_and_overflow_are_not_a_wrapped_float() {
        assert_eq!(
            to_bits(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: -1075
            }),
            Err(Error::DoesNotFit)
        );
        assert_eq!(
            to_bits(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: -1074
            })
            .unwrap(),
            1
        );
        assert_eq!(
            to_bits(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: 1024
            }),
            Err(Error::DoesNotFit)
        );
        assert_eq!(
            to_bits(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: -1022
            })
            .unwrap(),
            0x0010_0000_0000_0000
        );
    }
}
