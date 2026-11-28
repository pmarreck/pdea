//! Canonical `(n, d, e)` arithmetic.
//!
//! Components of a packed value fit in `u128`. The narrow path stays there.
//! When a sum's shifted cross-product does not, the wide path uses [`Nat`]
//! and then accepts the result only if the canonical form fits the profile.

use crate::nat::Nat;
use core::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    DivisionByZero,
    /// The canonical result is outside this packed profile.
    DoesNotFit,
    /// A bit pattern or argument is not a canonical packed value.
    Invalid,
    /// The fixed intermediate buffer was too small. Supported profiles size
    /// the buffer for their worst case, so this is a defect if a profile
    /// that passed the layout check returns it.
    ScratchExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub negative: bool,
    pub n: u128,
    pub d: u128,
    pub e: i32,
}

impl Parts {
    pub const ZERO: Self = Self {
        negative: false,
        n: 0,
        d: 1,
        e: 0,
    };

    pub fn is_zero(self) -> bool {
        self.n == 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub exp_min: i32,
    pub exp_max: i32,
    pub payload_bits: u32,
}

pub fn middle_len(bit_len: u32) -> u32 {
    if bit_len <= 1 {
        0
    } else {
        bit_len - 2
    }
}

pub fn bit_len_u128(v: u128) -> u32 {
    if v == 0 {
        0
    } else {
        128 - v.leading_zeros()
    }
}

pub fn from_i128(n: i128, limits: Limits) -> Result<Parts, Error> {
    from_i128_ratio(n, 1, limits)
}

pub fn from_i128_ratio(n: i128, d: i128, limits: Limits) -> Result<Parts, Error> {
    if d == 0 {
        return Err(Error::DivisionByZero);
    }
    let negative = n != 0 && ((n < 0) ^ (d < 0));
    normalize_u128(negative, abs_i128(n), abs_i128(d), 0, limits)
}

pub fn add(a: &Parts, b: &Parts, limits: Limits) -> Result<Parts, Error> {
    if a.is_zero() {
        return Ok(*b);
    }
    if b.is_zero() {
        return Ok(*a);
    }
    let e = a.e.min(b.e);
    let shift_a = exp_delta(a.e, e)?;
    let shift_b = exp_delta(b.e, e)?;
    let g = gcd_u128(a.d, b.d);
    let u = b.d / g;
    let v = a.d / g;
    if let Some(done) = try_add_narrow(a, b, e, shift_a, shift_b, u, v, limits) {
        return done;
    }
    add_wide(a, b, e, shift_a, shift_b, u, v, limits)
}

pub fn sub(a: &Parts, b: &Parts, limits: Limits) -> Result<Parts, Error> {
    let mut flipped = *b;
    if !flipped.is_zero() {
        flipped.negative = !flipped.negative;
    }
    add(a, &flipped, limits)
}

pub fn mul(a: &Parts, b: &Parts, limits: Limits) -> Result<Parts, Error> {
    if a.is_zero() || b.is_zero() {
        return Ok(Parts::ZERO);
    }
    let g1 = gcd_u128(a.n, b.d);
    let g2 = gcd_u128(b.n, a.d);
    let negative = a.negative ^ b.negative;
    let e = a.e.checked_add(b.e).ok_or(Error::DoesNotFit)?;
    let n = (a.n / g1).checked_mul(b.n / g2).ok_or(Error::DoesNotFit)?;
    let d = (a.d / g2).checked_mul(b.d / g1).ok_or(Error::DoesNotFit)?;
    normalize_u128(negative, n, d, e, limits)
}

pub fn div(a: &Parts, b: &Parts, limits: Limits) -> Result<Parts, Error> {
    if b.is_zero() {
        return Err(Error::DivisionByZero);
    }
    if a.is_zero() {
        return Ok(Parts::ZERO);
    }
    let g1 = gcd_u128(a.n, b.n);
    let g2 = gcd_u128(a.d, b.d);
    let negative = a.negative ^ b.negative;
    let e = a.e.checked_sub(b.e).ok_or(Error::DoesNotFit)?;
    // (n1/d1) / (n2/d2) = (n1*d2) / (d1*n2), after canceling g1 and g2.
    let n = (a.n / g1).checked_mul(b.d / g2).ok_or(Error::DoesNotFit)?;
    let d = (a.d / g2).checked_mul(b.n / g1).ok_or(Error::DoesNotFit)?;
    normalize_u128(negative, n, d, e, limits)
}

pub fn cmp_total(a: &Parts, b: &Parts) -> Result<Ordering, Error> {
    match (a.negative && !a.is_zero(), b.negative && !b.is_zero()) {
        (true, false) => Ok(Ordering::Less),
        (false, true) => Ok(Ordering::Greater),
        (false, false) => cmp_mag(a, b),
        (true, true) => cmp_mag(b, a),
    }
}

pub fn cmp_mag(a: &Parts, b: &Parts) -> Result<Ordering, Error> {
    if a.is_zero() && b.is_zero() {
        return Ok(Ordering::Equal);
    }
    if a.is_zero() {
        return Ok(Ordering::Less);
    }
    if b.is_zero() {
        return Ok(Ordering::Greater);
    }
    let e = a.e.min(b.e);
    let shift_a = exp_delta(a.e, e)?;
    let shift_b = exp_delta(b.e, e)?;
    cmp_shifted(a.n, b.d, shift_a, b.n, a.d, shift_b)
}

pub fn normalize_u128(
    negative: bool,
    mut n: u128,
    mut d: u128,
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
    let g = gcd_u128(n, d);
    n /= g;
    d /= g;
    accept(negative, n, d, e, limits)
}

fn accept(negative: bool, n: u128, d: u128, e: i32, limits: Limits) -> Result<Parts, Error> {
    if n == 0 {
        return Ok(Parts::ZERO);
    }
    let used = middle_len(bit_len_u128(n)) + middle_len(bit_len_u128(d));
    if used > limits.payload_bits || e < limits.exp_min || e > limits.exp_max {
        Err(Error::DoesNotFit)
    } else {
        Ok(Parts { negative, n, d, e })
    }
}

fn try_add_narrow(
    a: &Parts,
    b: &Parts,
    e: i32,
    shift_a: u32,
    shift_b: u32,
    u: u128,
    v: u128,
    limits: Limits,
) -> Option<Result<Parts, Error>> {
    let term_a = mul_shl(a.n, u, shift_a)?;
    let term_b = mul_shl(b.n, v, shift_b)?;
    let d = a.d.checked_mul(u)?;
    let (negative, n) = combine_u128(a.negative, term_a, b.negative, term_b)?;
    Some(normalize_u128(negative, n, d, e, limits))
}

fn add_wide(
    a: &Parts,
    b: &Parts,
    e: i32,
    shift_a: u32,
    shift_b: u32,
    u: u128,
    v: u128,
    limits: Limits,
) -> Result<Parts, Error> {
    let term_a = mul_shl_nat(a.n, u, shift_a)?;
    let term_b = mul_shl_nat(b.n, v, shift_b)?;
    let d = Nat::from_u128(a.d)
        .mul(&Nat::from_u128(u))
        .ok_or(Error::ScratchExceeded)?;
    let (negative, n) = combine_nat(a.negative, term_a, b.negative, term_b)?;
    normalize_nat(negative, n, d, e, limits)
}

/// Canonical `(n, d, e)` before the profile's fit check. `n` is zero only
/// for canonical zero.
pub struct Reduced {
    pub negative: bool,
    pub n: Nat,
    pub d: Nat,
    pub e: i32,
}

pub fn reduce_wide(negative: bool, mut n: Nat, mut d: Nat, mut e: i32) -> Result<Reduced, Error> {
    if d.is_zero() {
        return Err(Error::Invalid);
    }
    if n.is_zero() {
        return Ok(Reduced {
            negative: false,
            n,
            d: Nat::from_u64(1),
            e: 0,
        });
    }
    let zeros_n = n.ctz();
    let zeros_d = d.ctz();
    n = n.shr(zeros_n);
    d = d.shr(zeros_d);
    e = e
        .checked_add(zeros_n as i32)
        .and_then(|e| e.checked_sub(zeros_d as i32))
        .ok_or(Error::DoesNotFit)?;
    let g = Nat::gcd(n, d).ok_or(Error::ScratchExceeded)?;
    n = n.div_exact(&g).ok_or(Error::ScratchExceeded)?;
    d = d.div_exact(&g).ok_or(Error::ScratchExceeded)?;
    Ok(Reduced {
        negative: negative && !n.is_zero(),
        n,
        d,
        e,
    })
}

pub(crate) fn normalize_nat(
    negative: bool,
    n: Nat,
    d: Nat,
    e: i32,
    limits: Limits,
) -> Result<Parts, Error> {
    let reduced = reduce_wide(negative, n, d, e)?;
    if reduced.n.is_zero() {
        return Ok(Parts::ZERO);
    }
    let n128 = reduced.n.to_u128().ok_or(Error::DoesNotFit)?;
    let d128 = reduced.d.to_u128().ok_or(Error::DoesNotFit)?;
    accept(reduced.negative, n128, d128, reduced.e, limits)
}

fn combine_u128(sign_a: bool, a: u128, sign_b: bool, b: u128) -> Option<(bool, u128)> {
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

fn combine_nat(sign_a: bool, a: Nat, sign_b: bool, b: Nat) -> Result<(bool, Nat), Error> {
    if sign_a == sign_b {
        let n = a.add(&b).ok_or(Error::ScratchExceeded)?;
        Ok((sign_a && !n.is_zero(), n))
    } else {
        match a.cmp_nat(&b) {
            Ordering::Greater => Ok((sign_a, a.sub(&b).ok_or(Error::ScratchExceeded)?)),
            Ordering::Less => Ok((sign_b, b.sub(&a).ok_or(Error::ScratchExceeded)?)),
            Ordering::Equal => Ok((false, Nat::zero())),
        }
    }
}

fn mul_shl(a: u128, b: u128, shift: u32) -> Option<u128> {
    if a == 0 || b == 0 {
        return Some(0);
    }
    let prod = a.checked_mul(b)?;
    if shift == 0 {
        return Some(prod);
    }
    if shift >= 128 || (prod >> (128 - shift)) != 0 {
        return None;
    }
    Some(prod << shift)
}

fn mul_shl_nat(a: u128, b: u128, shift: u32) -> Result<Nat, Error> {
    Nat::from_u128(a)
        .mul(&Nat::from_u128(b))
        .ok_or(Error::ScratchExceeded)?
        .shl(shift)
        .ok_or(Error::ScratchExceeded)
}

fn cmp_shifted(
    n1: u128,
    d1: u128,
    shift1: u32,
    n2: u128,
    d2: u128,
    shift2: u32,
) -> Result<Ordering, Error> {
    if let (Some(left), Some(right)) = (mul_shl(n1, d1, shift1), mul_shl(n2, d2, shift2)) {
        return Ok(left.cmp(&right));
    }
    let left = mul_shl_nat(n1, d1, shift1)?;
    let right = mul_shl_nat(n2, d2, shift2)?;
    Ok(left.cmp_nat(&right))
}

fn exp_delta(high: i32, low: i32) -> Result<u32, Error> {
    let delta = i64::from(high) - i64::from(low);
    u32::try_from(delta).map_err(|_| Error::Invalid)
}

fn abs_i128(v: i128) -> u128 {
    if v >= 0 {
        v as u128
    } else if v == i128::MIN {
        1u128 << 127
    } else {
        v.unsigned_abs()
    }
}

pub fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    if a == 0 {
        return b;
    }
    if b == 0 {
        return a;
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
            debug_assert!(shift < 128);
            return a << shift;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide_limits() -> Limits {
        Limits {
            exp_min: -2048,
            exp_max: 2047,
            payload_bits: 101,
        }
    }

    #[test]
    fn known_rationals_and_the_wide_sum_that_does_not_fit() {
        let limits = wide_limits();
        let tenth = from_i128_ratio(1, 10, limits).unwrap();
        assert_eq!(
            tenth,
            Parts {
                negative: false,
                n: 1,
                d: 5,
                e: -1
            }
        );
        let sum = add(&tenth, &from_i128_ratio(1, 5, limits).unwrap(), limits).unwrap();
        assert_eq!(
            sum,
            Parts {
                negative: false,
                n: 3,
                d: 5,
                e: -1
            }
        );
        let huge = Parts {
            negative: false,
            n: 1,
            d: 1,
            e: 200,
        };
        let one = from_i128(1, limits).unwrap();
        assert_eq!(add(&huge, &one, limits), Err(Error::DoesNotFit));
        let doubled = add(&huge, &huge, limits).unwrap();
        assert_eq!(
            doubled,
            Parts {
                negative: false,
                n: 1,
                d: 1,
                e: 201
            }
        );
    }

    #[test]
    fn cancellation_of_a_shared_large_denominator() {
        let limits = wide_limits();
        let p = (1u128 << 70) + 1;
        let low = Parts {
            negative: false,
            n: 1,
            d: p,
            e: 0,
        };
        let high = Parts {
            negative: false,
            n: 1,
            d: p,
            e: 70,
        };
        assert_eq!(
            add(&low, &high, limits).unwrap(),
            from_i128(1, limits).unwrap()
        );
    }
}
