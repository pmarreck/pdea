//! Closest odd numerator and odd denominator to a positive rational.
//!
//! A packed value cannot store an even component: those factors already moved
//! into the exponent. The closest legal fraction is therefore not always a
//! continued-fraction convergent. Each candidate here solves
//! `n * den - d * num = ±m * gcd` and keeps the largest one that fits.

use crate::nat::Nat;
use crate::parts::{self, Error, Limits};

pub(crate) fn emit_candidates(
    num: Nat,
    den: Nat,
    limits: Limits,
    mut emit: impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    if den.is_zero() {
        return Err(Error::Invalid);
    }
    let g = num.gcd(den).ok_or(Error::ScratchExceeded)?;
    let p_step = num.div_exact(&g).ok_or(Error::ScratchExceeded)?;
    let q_step = den.div_exact(&g).ok_or(Error::ScratchExceeded)?;
    let (_g_bez, x, y) = egcd(den, num)?;
    emit_cf(num, den, limits, &mut emit)?;
    for m in 1u32..=4 {
        let factor = Nat::from_u64(u64::from(m));
        let sx = zmul_nat(x, &factor)?;
        let sy = zmul_nat(y, &factor)?;
        // n * den - d * num = +m*g, and the same equation for -m*g.
        try_family(sx, sy.neg(), p_step, q_step, limits, &mut emit)?;
        try_family(sx.neg(), sy, p_step, q_step, limits, &mut emit)?;
    }
    Ok(())
}

/// Semi-convergents, their mediants, and one further odd combination.
/// A legal best fit is not always the convergent itself: an even convergent
/// can hide an odd mediant such as 5/7 between 2/3 and 3/4, or 23/3 beside 8/1.
fn emit_cf(
    mut num: Nat,
    mut den: Nat,
    limits: Limits,
    emit: &mut impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut h_prev = [Nat::zero(), Nat::from_u64(1)];
    let mut k_prev = [Nat::from_u64(1), Nat::zero()];
    for _ in 0..512 {
        if den.is_zero() {
            break;
        }
        let (quot, rem) = num.div_rem(&den).ok_or(Error::ScratchExceeded)?;
        if !quot.is_zero() {
            emit_quotient(&quot, h_prev, k_prev, limits, emit)?;
        }
        let (h, k) = lin(&quot, h_prev[1], h_prev[0], k_prev[1], k_prev[0])?;
        h_prev = [h_prev[1], h];
        k_prev = [k_prev[1], k];
        if rem.is_zero() {
            break;
        }
        num = den;
        den = rem;
        if h.bit_len() > limits.payload_bits.saturating_add(8)
            && k.bit_len() > limits.payload_bits.saturating_add(8)
        {
            break;
        }
    }
    Ok(())
}

fn emit_quotient(
    quot: &Nat,
    h_prev: [Nat; 2],
    k_prev: [Nat; 2],
    limits: Limits,
    emit: &mut impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    let one = Nat::from_u64(1);
    let (h1, k1) = lin(&one, h_prev[1], h_prev[0], k_prev[1], k_prev[0])?;
    if !fits(&h1, &k1, limits)
        && h1.bit_len().saturating_add(k1.bit_len()) > limits.payload_bits.saturating_add(6)
    {
        return Ok(());
    }
    let mut lo = one;
    let mut hi = *quot;
    // A partial quotient can be thousands of bits. No fitting m exceeds the
    // component cap, and searching past it walks a Nat that cannot win.
    let cap = component_cap(limits);
    if hi.cmp_nat(&cap) == core::cmp::Ordering::Greater {
        hi = cap;
    }
    if !fits_semi(&hi, h_prev, k_prev, limits) {
        loop {
            let next = lo.add(&one).ok_or(Error::ScratchExceeded)?;
            if next.cmp_nat(&hi) != core::cmp::Ordering::Less {
                break;
            }
            let mid = shr1(lo.add(&hi).ok_or(Error::ScratchExceeded)?);
            if mid.cmp_nat(&lo) == core::cmp::Ordering::Equal {
                break;
            }
            if fits_semi(&mid, h_prev, k_prev, limits) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi = lo;
    }
    // `hi` is the largest m in 1..=quot that fits, or 1 when nothing larger does.
    let mut m = hi;
    for _ in 0..4 {
        emit_semi(&m, h_prev, k_prev, emit)?;
        if m.cmp_nat(&one) == core::cmp::Ordering::Equal {
            break;
        }
        m = m.sub(&one).ok_or(Error::ScratchExceeded)?;
    }
    Ok(())
}

fn emit_semi(
    m: &Nat,
    h_prev: [Nat; 2],
    k_prev: [Nat; 2],
    emit: &mut impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    let (h, k) = lin(m, h_prev[1], h_prev[0], k_prev[1], k_prev[0])?;
    emit_if_odd(&h, &k, emit)?;
    if m.is_zero() {
        return Ok(());
    }
    let prev_m = m.sub(&Nat::from_u64(1)).unwrap_or(Nat::zero());
    let (ph, pk) = lin(&prev_m, h_prev[1], h_prev[0], k_prev[1], k_prev[0])?;
    // Mediant, then the two odd-odd neighbors of an even mediant.
    let med_h = h.add(&ph).ok_or(Error::ScratchExceeded)?;
    let med_k = k.add(&pk).ok_or(Error::ScratchExceeded)?;
    emit_if_odd(&med_h, &med_k, emit)?;
    let left_h = h
        .add(&ph)
        .ok_or(Error::ScratchExceeded)?
        .add(&ph)
        .ok_or(Error::ScratchExceeded)?;
    let left_k = k
        .add(&pk)
        .ok_or(Error::ScratchExceeded)?
        .add(&pk)
        .ok_or(Error::ScratchExceeded)?;
    emit_if_odd(&left_h, &left_k, emit)?;
    let right_h = h
        .add(&h)
        .ok_or(Error::ScratchExceeded)?
        .add(&ph)
        .ok_or(Error::ScratchExceeded)?;
    let right_k = k
        .add(&k)
        .ok_or(Error::ScratchExceeded)?
        .add(&pk)
        .ok_or(Error::ScratchExceeded)?;
    emit_if_odd(&right_h, &right_k, emit)
}

fn emit_if_odd(
    h: &Nat,
    k: &Nat,
    emit: &mut impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    if odd(h) && odd(k) {
        if let (Some(n), Some(d)) = (h.to_u128(), k.to_u128()) {
            emit(n, d)?;
        }
    }
    Ok(())
}

fn fits_semi(m: &Nat, h_prev: [Nat; 2], k_prev: [Nat; 2], limits: Limits) -> bool {
    match lin(m, h_prev[1], h_prev[0], k_prev[1], k_prev[0]) {
        Ok((h, k)) => fits(&h, &k, limits),
        Err(_) => false,
    }
}

fn lin(m: &Nat, h1: Nat, h0: Nat, k1: Nat, k0: Nat) -> Result<(Nat, Nat), Error> {
    let h = m
        .mul(&h1)
        .ok_or(Error::ScratchExceeded)?
        .add(&h0)
        .ok_or(Error::ScratchExceeded)?;
    let k = m
        .mul(&k1)
        .ok_or(Error::ScratchExceeded)?
        .add(&k0)
        .ok_or(Error::ScratchExceeded)?;
    Ok((h, k))
}

fn try_family(
    n_coef: Z,
    d_coef: Z,
    p_step: Nat,
    q_step: Nat,
    limits: Limits,
    emit: &mut impl FnMut(u128, u128) -> Result<(), Error>,
) -> Result<(), Error> {
    let Some((n0, d0)) = first_positive_odd(n_coef, d_coef, p_step, q_step)? else {
        return Ok(());
    };
    // Two kernel steps preserve parity, so every later odd pair stays odd.
    let step_n = p_step.shl(1).ok_or(Error::ScratchExceeded)?;
    let step_d = q_step.shl(1).ok_or(Error::ScratchExceeded)?;
    let Some((n, d)) = largest_fit(n0, d0, step_n, step_d, limits)? else {
        return Ok(());
    };
    emit(n, d)
}

/// `n(t) = n_coef + t * p_step`, `d(t) = d_coef + t * q_step`.
/// Bezout coefficients are at most one kernel step, and `m` is at most 4,
/// so a positive odd pair shows up inside this window when one exists.
fn first_positive_odd(
    n_coef: Z,
    d_coef: Z,
    p_step: Nat,
    q_step: Nat,
) -> Result<Option<(Nat, Nat)>, Error> {
    for t in -16i32..32 {
        let (n, d) = pair_at(n_coef, d_coef, p_step, q_step, t)?;
        if n.is_positive() && d.is_positive() && odd(&n.mag) && odd(&d.mag) {
            return Ok(Some((n.mag, d.mag)));
        }
    }
    Ok(None)
}

fn pair_at(n_coef: Z, d_coef: Z, p_step: Nat, q_step: Nat, t: i32) -> Result<(Z, Z), Error> {
    let n = zadd(n_coef, zmul_i32(Z::from_nat(p_step), t)?)?;
    let d = zadd(d_coef, zmul_i32(Z::from_nat(q_step), t)?)?;
    Ok((n, d))
}

fn largest_fit(
    n0: Nat,
    d0: Nat,
    step_n: Nat,
    step_d: Nat,
    limits: Limits,
) -> Result<Option<(u128, u128)>, Error> {
    if step_n.is_zero() && step_d.is_zero() {
        return Ok(None);
    }
    if !fits(&n0, &d0, limits) {
        return Ok(None);
    }
    let mut lo = Nat::zero();
    let mut hi = Nat::from_u64(1);
    loop {
        let (n, d) = at(n0, d0, step_n, step_d, &hi)?;
        if !fits(&n, &d, limits) || hi.bit_len() > limits.payload_bits.saturating_add(4) {
            break;
        }
        lo = hi;
        hi = hi.shl(1).ok_or(Error::ScratchExceeded)?;
    }
    loop {
        let next = lo.add(&Nat::from_u64(1)).ok_or(Error::ScratchExceeded)?;
        if next.cmp_nat(&hi) != core::cmp::Ordering::Less {
            break;
        }
        let mid = shr1(lo.add(&hi).ok_or(Error::ScratchExceeded)?);
        if mid.cmp_nat(&lo) == core::cmp::Ordering::Equal {
            break;
        }
        let (n, d) = at(n0, d0, step_n, step_d, &mid)?;
        if fits(&n, &d, limits) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (n, d) = at(n0, d0, step_n, step_d, &lo)?;
    match (n.to_u128(), d.to_u128()) {
        (Some(n), Some(d)) => Ok(Some((n, d))),
        _ => Ok(None),
    }
}

fn at(n0: Nat, d0: Nat, step_n: Nat, step_d: Nat, k: &Nat) -> Result<(Nat, Nat), Error> {
    let n = n0
        .add(&k.mul(&step_n).ok_or(Error::ScratchExceeded)?)
        .ok_or(Error::ScratchExceeded)?;
    let d = d0
        .add(&k.mul(&step_d).ok_or(Error::ScratchExceeded)?)
        .ok_or(Error::ScratchExceeded)?;
    Ok((n, d))
}

fn component_cap(limits: Limits) -> Nat {
    let bits = limits.payload_bits.saturating_add(2);
    if bits >= 128 {
        Nat::from_u128(u128::MAX)
    } else {
        Nat::from_u128((1u128 << bits) - 1)
    }
}

fn fits(n: &Nat, d: &Nat, limits: Limits) -> bool {
    if n.is_zero() || d.is_zero() {
        return false;
    }
    parts::middle_len(n.bit_len()) + parts::middle_len(d.bit_len()) <= limits.payload_bits
}

fn odd(n: &Nat) -> bool {
    if n.is_zero() {
        return false;
    }
    // Shifting the low bit off and back on restores an even value only.
    match n.shr(1).shl(1) {
        Some(back) => back.cmp_nat(n) != core::cmp::Ordering::Equal,
        None => false,
    }
}

fn shr1(n: Nat) -> Nat {
    n.shr(1)
}

/// `x * a + y * b = g`, with `a` and `b` positive and `g = gcd(a, b)`.
fn egcd(a: Nat, b: Nat) -> Result<(Nat, Z, Z), Error> {
    let mut old_r = a;
    let mut r = b;
    let mut old_s = Z::from_nat(Nat::from_u64(1));
    let mut s = Z::zero();
    let mut old_t = Z::zero();
    let mut t = Z::from_nat(Nat::from_u64(1));
    while !r.is_zero() {
        let (quot, rem) = old_r.div_rem(&r).ok_or(Error::ScratchExceeded)?;
        let next_s = zsub(old_s, zmul_nat(s, &quot)?)?;
        let next_t = zsub(old_t, zmul_nat(t, &quot)?)?;
        old_r = r;
        r = rem;
        old_s = s;
        s = next_s;
        old_t = t;
        t = next_t;
    }
    Ok((old_r, old_s, old_t))
}

#[derive(Clone, Copy)]
struct Z {
    neg: bool,
    mag: Nat,
}

impl Z {
    fn zero() -> Self {
        Self {
            neg: false,
            mag: Nat::zero(),
        }
    }

    fn from_nat(mag: Nat) -> Self {
        Self { neg: false, mag }
    }

    fn is_positive(self) -> bool {
        !self.neg && !self.mag.is_zero()
    }

    fn neg(self) -> Self {
        if self.mag.is_zero() {
            self
        } else {
            Self {
                neg: !self.neg,
                mag: self.mag,
            }
        }
    }
}

fn zadd(a: Z, b: Z) -> Result<Z, Error> {
    match (a.neg, b.neg) {
        (false, false) => Ok(Z {
            neg: false,
            mag: a.mag.add(&b.mag).ok_or(Error::ScratchExceeded)?,
        }),
        (true, true) => Ok(Z {
            neg: true,
            mag: a.mag.add(&b.mag).ok_or(Error::ScratchExceeded)?,
        }),
        (false, true) => zsub(a, Z::from_nat(b.mag)),
        (true, false) => zsub(b, Z::from_nat(a.mag)),
    }
}

fn zsub(a: Z, b: Z) -> Result<Z, Error> {
    if a.neg == b.neg {
        return match a.mag.cmp_nat(&b.mag) {
            core::cmp::Ordering::Greater => Ok(Z {
                neg: a.neg,
                mag: a.mag.sub(&b.mag).ok_or(Error::ScratchExceeded)?,
            }),
            core::cmp::Ordering::Less => Ok(Z {
                neg: !a.neg && !b.mag.is_zero(),
                mag: b.mag.sub(&a.mag).ok_or(Error::ScratchExceeded)?,
            }),
            core::cmp::Ordering::Equal => Ok(Z::zero()),
        };
    }
    Ok(Z {
        neg: a.neg,
        mag: a.mag.add(&b.mag).ok_or(Error::ScratchExceeded)?,
    })
}

fn zmul_nat(a: Z, k: &Nat) -> Result<Z, Error> {
    if a.mag.is_zero() || k.is_zero() {
        return Ok(Z::zero());
    }
    Ok(Z {
        neg: a.neg,
        mag: a.mag.mul(k).ok_or(Error::ScratchExceeded)?,
    })
}

fn zmul_i32(a: Z, k: i32) -> Result<Z, Error> {
    if k == 0 {
        return Ok(Z::zero());
    }
    let scaled = zmul_nat(a, &Nat::from_u64(k.unsigned_abs().into()))?;
    Ok(if k < 0 { scaled.neg() } else { scaled })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezout_hits_the_gcd() {
        let samples = [(1u64, 8u64), (8, 1), (15, 7), (22, 7), (9, 6), (1, 1)];
        for (a, b) in samples {
            let (g, x, y) = egcd(Nat::from_u64(a), Nat::from_u64(b)).unwrap();
            let left = zmul_nat(x, &Nat::from_u64(a)).unwrap();
            let right = zmul_nat(y, &Nat::from_u64(b)).unwrap();
            let sum = zadd(left, right).unwrap();
            let same = !sum.neg && sum.mag.cmp_nat(&g) == core::cmp::Ordering::Equal;
            let gcd = Nat::from_u64(a).gcd(Nat::from_u64(b)).unwrap();
            assert!(
                same && g.cmp_nat(&gcd) == core::cmp::Ordering::Equal,
                "{a},{b}"
            );
        }
    }
}
