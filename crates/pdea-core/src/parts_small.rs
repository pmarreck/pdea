//! Arithmetic that stays on `u64` when every component fits there.
//!
//! A `u128` multiply, divide, or variable shift lowers to a compiler-rt
//! helper (`__multi3`, `__udivti3`, `__lshrti3` / `__ashlti3`). The WAT for
//! the phase-A module calls those helpers even when the high half is zero,
//! and `parts::add` inlines the 72-limb fallback, so every small add enters
//! with a 9 KiB frame. Callers keep that fallback out of line and come here
//! first.
//!
//! One rational is a chain of dependent integer steps. Wasm SIMD has no
//! widening 64-bit divide, and a single value has no second lane, so this
//! path stays scalar. A product or shift that does not fit in `u128` returns
//! `None` and the caller uses [`Nat`](crate::nat::Nat).

use super::{accept, exp_delta, normalize_u128_wide, Error, Limits, Parts};

#[inline]
pub(super) fn try_add(a: &Parts, b: &Parts, limits: Limits) -> Option<Result<Parts, Error>> {
    let an = u64::try_from(a.n).ok()?;
    let ad = u64::try_from(a.d).ok()?;
    let bn = u64::try_from(b.n).ok()?;
    let bd = u64::try_from(b.d).ok()?;
    let e = a.e.min(b.e);
    let shift_a = match exp_delta(a.e, e) {
        Ok(shift) => shift,
        Err(err) => return Some(Err(err)),
    };
    let shift_b = match exp_delta(b.e, e) {
        Ok(shift) => shift,
        Err(err) => return Some(Err(err)),
    };
    let g = gcd_u64(ad, bd);
    let u = bd / g;
    let v = ad / g;
    let term_a = mul_shl(an, u, shift_a)?;
    let term_b = mul_shl(bn, v, shift_b)?;
    let d = widening_mul(ad, u);
    let (negative, n) = combine(a.negative, term_a, b.negative, term_b)?;
    Some(finish(negative, n, d, e, limits))
}

#[inline]
pub(super) fn try_mul(a: &Parts, b: &Parts, limits: Limits) -> Option<Result<Parts, Error>> {
    let an = u64::try_from(a.n).ok()?;
    let ad = u64::try_from(a.d).ok()?;
    let bn = u64::try_from(b.n).ok()?;
    let bd = u64::try_from(b.d).ok()?;
    let g1 = gcd_u64(an, bd);
    let g2 = gcd_u64(bn, ad);
    let negative = a.negative ^ b.negative;
    let e = match a.e.checked_add(b.e) {
        Some(e) => e,
        None => return Some(Err(Error::DoesNotFit)),
    };
    let n = widening_mul(an / g1, bn / g2);
    let d = widening_mul(ad / g2, bd / g1);
    Some(finish(negative, n, d, e, limits))
}

#[inline]
pub(super) fn try_div(a: &Parts, b: &Parts, limits: Limits) -> Option<Result<Parts, Error>> {
    let an = u64::try_from(a.n).ok()?;
    let ad = u64::try_from(a.d).ok()?;
    let bn = u64::try_from(b.n).ok()?;
    let bd = u64::try_from(b.d).ok()?;
    let g1 = gcd_u64(an, bn);
    let g2 = gcd_u64(ad, bd);
    let negative = a.negative ^ b.negative;
    let e = match a.e.checked_sub(b.e) {
        Some(e) => e,
        None => return Some(Err(Error::DoesNotFit)),
    };
    // (n1/d1) / (n2/d2) = (n1*d2) / (d1*n2), after canceling g1 and g2.
    let n = widening_mul(an / g1, bd / g2);
    let d = widening_mul(ad / g2, bn / g1);
    Some(finish(negative, n, d, e, limits))
}

#[inline]
pub(super) fn try_cmp_mag(a: &Parts, b: &Parts) -> Option<Result<core::cmp::Ordering, Error>> {
    let an = u64::try_from(a.n).ok()?;
    let ad = u64::try_from(a.d).ok()?;
    let bn = u64::try_from(b.n).ok()?;
    let bd = u64::try_from(b.d).ok()?;
    let e = a.e.min(b.e);
    let shift_a = match exp_delta(a.e, e) {
        Ok(shift) => shift,
        Err(err) => return Some(Err(err)),
    };
    let shift_b = match exp_delta(b.e, e) {
        Ok(shift) => shift,
        Err(err) => return Some(Err(err)),
    };
    let left = mul_shl(an, bd, shift_a)?;
    let right = mul_shl(bn, ad, shift_b)?;
    Some(Ok(left.cmp(&right)))
}

#[inline]
pub(super) fn normalize_u64(
    negative: bool,
    mut n: u64,
    mut d: u64,
    mut e: i32,
    limits: Limits,
) -> Result<Parts, Error> {
    if d == 0 {
        return Err(Error::Invalid);
    }
    if n == 0 {
        return Ok(Parts::ZERO);
    }
    let zeros_n = n.trailing_zeros();
    let zeros_d = d.trailing_zeros();
    n >>= zeros_n;
    d >>= zeros_d;
    e = e
        .checked_add(zeros_n as i32)
        .and_then(|e| e.checked_sub(zeros_d as i32))
        .ok_or(Error::DoesNotFit)?;
    let g = gcd_u64(n, d);
    if g != 1 {
        n /= g;
        d /= g;
    }
    accept(negative, u128::from(n), u128::from(d), e, limits)
}

#[inline]
pub(super) fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    if a == 0 {
        return b;
    }
    if b == 0 {
        return a;
    }
    if a == 1 || b == 1 {
        return 1;
    }
    let shift = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    loop {
        b >>= b.trailing_zeros();
        if a > b {
            core::mem::swap(&mut a, &mut b);
        }
        b -= a;
        if b == 0 {
            return a << shift;
        }
    }
}

#[inline]
fn finish(negative: bool, n: u128, d: u128, e: i32, limits: Limits) -> Result<Parts, Error> {
    if let (Ok(n64), Ok(d64)) = (u64::try_from(n), u64::try_from(d)) {
        normalize_u64(negative, n64, d64, e, limits)
    } else {
        normalize_u128_wide(negative, n, d, e, limits)
    }
}

/// `a * b << shift` when the mathematical value fits in `u128`.
/// `None` means the caller must use the limb buffer.
#[inline]
fn mul_shl(a: u64, b: u64, shift: u32) -> Option<u128> {
    if a == 0 || b == 0 {
        return Some(0);
    }
    if shift >= 128 {
        return None;
    }
    let (lo, hi) = widening_halves(a, b);
    if shift == 0 {
        return Some(from_halves(lo, hi));
    }
    if hi != 0 {
        // A shifted 65-to-128-bit product rarely fits, and the variable
        // `u128` shift is the libcall this path exists to avoid.
        return None;
    }
    shl_u64(lo, shift)
}

#[inline]
fn shl_u64(value: u64, shift: u32) -> Option<u128> {
    if shift == 0 {
        return Some(u128::from(value));
    }
    if shift >= 128 {
        return None;
    }
    if shift < 64 {
        // The low half keeps the bits that stay in 64; the high half takes
        // the ones that cross. `wrapping_shl` is the split, not a loss.
        let lo = value.wrapping_shl(shift);
        let hi = value >> (64 - shift);
        return Some(from_halves(lo, hi));
    }
    let high_shift = shift - 64;
    if high_shift == 0 {
        return Some(from_halves(0, value));
    }
    if high_shift < 64 && value >> (64 - high_shift) != 0 {
        return None;
    }
    Some(from_halves(0, value << high_shift))
}

#[inline]
fn widening_mul(a: u64, b: u64) -> u128 {
    let (lo, hi) = widening_halves(a, b);
    from_halves(lo, hi)
}

/// 64×64→128 using four 32×32 multiplies. `u64::widening_mul` is still
/// unstable on rustc 1.99, and `u128` multiplication lowers to `__multi3`.
#[inline]
fn widening_halves(a: u64, b: u64) -> (u64, u64) {
    let a0 = u64::from(a as u32);
    let a1 = a >> 32;
    let b0 = u64::from(b as u32);
    let b1 = b >> 32;
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 32) + (p01 & 0xffff_ffff) + (p10 & 0xffff_ffff);
    let lo = (p00 & 0xffff_ffff) | ((mid & 0xffff_ffff) << 32);
    let hi = p11 + (p01 >> 32) + (p10 >> 32) + (mid >> 32);
    (lo, hi)
}

#[inline]
fn from_halves(lo: u64, hi: u64) -> u128 {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&lo.to_le_bytes());
    bytes[8..].copy_from_slice(&hi.to_le_bytes());
    u128::from_le_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::widening_mul;

    #[test]
    fn widening_product_matches_u128_multiplication() {
        let pairs = [
            (0u64, 0u64),
            (1, 1),
            (3, 5),
            (1 << 20, 1 << 20),
            (1 << 50, 1 << 50),
            (u64::MAX, 1),
            (u64::MAX, u64::MAX),
            (0xffff_ffff, 0xffff_ffff),
        ];
        for (a, b) in pairs {
            assert_eq!(
                widening_mul(a, b),
                u128::from(a) * u128::from(b),
                "{a} * {b}"
            );
        }
    }
}

#[inline]
fn combine(sign_a: bool, a: u128, sign_b: bool, b: u128) -> Option<(bool, u128)> {
    if sign_a == sign_b {
        let n = a.checked_add(b)?;
        Some((sign_a && n != 0, n))
    } else if a >= b {
        let n = a - b;
        Some((sign_a && n != 0, n))
    } else {
        Some((sign_b, b - a))
    }
}
