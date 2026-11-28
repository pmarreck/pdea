//! Total policy for one packed profile.
//!
//! A result outside ±MAX saturates. A nonzero result inside ±MIN saturates
//! to ±MIN. An in-range result that does not fit becomes the closest
//! representable value. Ties take the smaller reduced denominator, then the
//! value nearer zero. The search starts near the target's magnitude and
//! walks both directions. A direction stops once every remaining value on
//! that side is strictly farther than the best candidate.

use crate::nat::Nat;
use crate::parts::{self, Error, Limits, Parts, Reduced};

#[path = "total_product.rs"]
mod product;

use product::{cmp_product, cmp_product_shifted};

pub fn add(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    match parts::add(a, b, limits) {
        Ok(parts) => Ok((parts, true)),
        Err(Error::DoesNotFit) => add_wide(a, b, limits),
        Err(err) => Err(err),
    }
}

pub fn sub(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    match parts::sub(a, b, limits) {
        Ok(parts) => Ok((parts, true)),
        Err(Error::DoesNotFit) => {
            let mut flipped = *b;
            if !flipped.is_zero() {
                flipped.negative = !flipped.negative;
            }
            add_wide(a, &flipped, limits)
        }
        Err(err) => Err(err),
    }
}

pub fn mul(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    match parts::mul(a, b, limits) {
        Ok(parts) => Ok((parts, true)),
        Err(Error::DoesNotFit) => mul_wide(a, b, limits),
        Err(err) => Err(err),
    }
}

pub fn div(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    match parts::div(a, b, limits) {
        Ok(parts) => Ok((parts, true)),
        Err(Error::DoesNotFit) => div_wide(a, b, limits),
        Err(err) => Err(err),
    }
}

fn add_wide(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    let e = a.e.min(b.e);
    let shift_a = u32::try_from(a.e - e).map_err(|_| Error::ScratchExceeded)?;
    let shift_b = u32::try_from(b.e - e).map_err(|_| Error::ScratchExceeded)?;
    let g = parts::gcd_u128(a.d, b.d);
    let u = b.d / g;
    let v = a.d / g;
    let term_a = mul_shift(a.n, u, shift_a)?;
    let term_b = mul_shift(b.n, v, shift_b)?;
    let d = Nat::from_u128(a.d)
        .mul(&Nat::from_u128(u))
        .ok_or(Error::ScratchExceeded)?;
    let (negative, n) = combine(a.negative, term_a, b.negative, term_b)?;
    settle(parts::reduce_wide(negative, n, d, e)?, limits)
}

fn mul_wide(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    let e = i64::from(a.e) + i64::from(b.e);
    let g1 = parts::gcd_u128(a.n, b.d);
    let g2 = parts::gcd_u128(b.n, a.d);
    let n = Nat::from_u128(a.n / g1)
        .mul(&Nat::from_u128(b.n / g2))
        .ok_or(Error::ScratchExceeded)?;
    let d = Nat::from_u128(a.d / g2)
        .mul(&Nat::from_u128(b.d / g1))
        .ok_or(Error::ScratchExceeded)?;
    let negative = (a.negative ^ b.negative) && !n.is_zero();
    settle_exp(negative, n, d, e, limits)
}

fn div_wide(a: &Parts, b: &Parts, limits: Limits) -> Result<(Parts, bool), Error> {
    if b.is_zero() {
        return Err(Error::DivisionByZero);
    }
    if a.is_zero() {
        return Ok((Parts::ZERO, true));
    }
    let e = i64::from(a.e) - i64::from(b.e);
    let g1 = parts::gcd_u128(a.n, b.n);
    let g2 = parts::gcd_u128(a.d, b.d);
    let n = Nat::from_u128(a.n / g1)
        .mul(&Nat::from_u128(b.d / g2))
        .ok_or(Error::ScratchExceeded)?;
    let d = Nat::from_u128(a.d / g2)
        .mul(&Nat::from_u128(b.n / g1))
        .ok_or(Error::ScratchExceeded)?;
    let negative = (a.negative ^ b.negative) && !n.is_zero();
    settle_exp(negative, n, d, e, limits)
}

fn settle_exp(
    negative: bool,
    n: Nat,
    d: Nat,
    e: i64,
    limits: Limits,
) -> Result<(Parts, bool), Error> {
    if let Ok(e) = i32::try_from(e) {
        return settle(parts::reduce_wide(negative, n, d, e)?, limits);
    }
    // The exponent itself does not fit in i32, so the magnitude is past
    // every profile this crate can describe.
    let max_odd = max_component(limits);
    if e > 0 {
        Ok((
            Parts {
                negative,
                n: max_odd,
                d: 1,
                e: limits.exp_max,
            },
            false,
        ))
    } else if n.is_zero() {
        Ok((Parts::ZERO, true))
    } else {
        Ok((
            Parts {
                negative,
                n: 1,
                d: max_odd,
                e: limits.exp_min,
            },
            false,
        ))
    }
}

fn settle(reduced: Reduced, limits: Limits) -> Result<(Parts, bool), Error> {
    if reduced.n.is_zero() {
        return Ok((Parts::ZERO, true));
    }
    if let (Some(n), Some(d)) = (reduced.n.to_u128(), reduced.d.to_u128()) {
        if let Ok(parts) = parts::normalize_u128(reduced.negative, n, d, reduced.e, limits) {
            return Ok((parts, true));
        }
    }
    Ok((approximate(reduced, limits)?, false))
}

fn approximate(reduced: Reduced, limits: Limits) -> Result<Parts, Error> {
    let max_odd = max_component(limits);
    if cmp_terms(
        &reduced.n,
        &reduced.d,
        reduced.e,
        &Nat::from_u128(max_odd),
        &Nat::from_u64(1),
        limits.exp_max,
    )? == core::cmp::Ordering::Greater
    {
        return Ok(Parts {
            negative: reduced.negative,
            n: max_odd,
            d: 1,
            e: limits.exp_max,
        });
    }
    if cmp_terms(
        &reduced.n,
        &reduced.d,
        reduced.e,
        &Nat::from_u64(1),
        &Nat::from_u128(max_odd),
        limits.exp_min,
    )? == core::cmp::Ordering::Less
    {
        return Ok(Parts {
            negative: reduced.negative,
            n: 1,
            d: max_odd,
            e: limits.exp_min,
        });
    }
    let mut best: Option<Parts> = None;
    let mut e = exponent_near(&reduced, limits);
    search_exponent(&reduced, e, limits, &mut best)?;
    let mut up = e;
    while up < limits.exp_max {
        up += 1;
        if let Some(best_parts) = best {
            if higher_exponents_are_worse(&reduced, up, best_parts, limits)? {
                break;
            }
        }
        search_exponent(&reduced, up, limits, &mut best)?;
    }
    while e > limits.exp_min {
        e -= 1;
        if let Some(best_parts) = best {
            if lower_exponents_are_worse(&reduced, e, best_parts, limits)? {
                break;
            }
        }
        search_exponent(&reduced, e, limits, &mut best)?;
    }
    let mut parts = best.ok_or(Error::ScratchExceeded)?;
    parts.negative = reduced.negative;
    Ok(parts)
}

fn search_exponent(
    target: &Reduced,
    e: i32,
    limits: Limits,
    best: &mut Option<Parts>,
) -> Result<(), Error> {
    consider(
        target,
        Parts {
            negative: false,
            n: 1,
            d: 1,
            e,
        },
        limits,
        best,
    )?;
    let (num, den) = scaled(target, e)?;
    crate::approx::emit_candidates(num, den, limits, |n, d| {
        consider(
            target,
            Parts {
                negative: false,
                n,
                d,
                e,
            },
            limits,
            best,
        )
    })
}

fn consider(
    target: &Reduced,
    cand: Parts,
    limits: Limits,
    best: &mut Option<Parts>,
) -> Result<(), Error> {
    if cand.n % 2 == 0 || cand.d % 2 == 0 || parts::gcd_u128(cand.n, cand.d) != 1 {
        return Ok(());
    }
    if parts::normalize_u128(false, cand.n, cand.d, cand.e, limits).ok() != Some(cand) {
        return Ok(());
    }
    let replace = match *best {
        None => true,
        Some(old) => prefer(target, cand, old)?,
    };
    if replace {
        *best = Some(cand);
    }
    Ok(())
}

fn prefer(target: &Reduced, new: Parts, old: Parts) -> Result<bool, Error> {
    let (cross_new, den_new) = cross(target, new)?;
    let (cross_old, den_old) = cross(target, old)?;
    Ok(
        match cmp_product(&cross_new, &den_old, &cross_old, &den_new) {
            core::cmp::Ordering::Less => true,
            core::cmp::Ordering::Greater => false,
            core::cmp::Ordering::Equal => match den_new.cmp_nat(&den_old) {
                core::cmp::Ordering::Less => true,
                core::cmp::Ordering::Greater => false,
                core::cmp::Ordering::Equal => {
                    cmp_terms(
                        &Nat::from_u128(new.n),
                        &Nat::from_u128(new.d),
                        new.e,
                        &Nat::from_u128(old.n),
                        &Nat::from_u128(old.d),
                        old.e,
                    )? == core::cmp::Ordering::Less
                }
            },
        },
    )
}

/// `|target - candidate| = cross / (target_den * den)`, and `den` is the
/// candidate's reduced denominator.
fn cross(target: &Reduced, cand: Parts) -> Result<(Nat, Nat), Error> {
    let (tn, td) = absorb(&target.n, &target.d, target.e)?;
    let (cn, cd) = absorb(&Nat::from_u128(cand.n), &Nat::from_u128(cand.d), cand.e)?;
    let left = tn.mul(&cd).ok_or(Error::ScratchExceeded)?;
    let right = td.mul(&cn).ok_or(Error::ScratchExceeded)?;
    let diff = match left.cmp_nat(&right) {
        core::cmp::Ordering::Less => right.sub(&left).ok_or(Error::ScratchExceeded)?,
        _ => left.sub(&right).ok_or(Error::ScratchExceeded)?,
    };
    Ok((diff, cd))
}

fn absorb(n: &Nat, d: &Nat, e: i32) -> Result<(Nat, Nat), Error> {
    let shift = e.unsigned_abs();
    if e >= 0 {
        Ok((n.shl(shift).ok_or(Error::ScratchExceeded)?, *d))
    } else {
        Ok((*n, d.shl(shift).ok_or(Error::ScratchExceeded)?))
    }
}

fn scaled(target: &Reduced, e: i32) -> Result<(Nat, Nat), Error> {
    let delta = i64::from(target.e) - i64::from(e);
    if delta >= 0 {
        let shift = u32::try_from(delta).map_err(|_| Error::ScratchExceeded)?;
        Ok((target.n.shl(shift).ok_or(Error::ScratchExceeded)?, target.d))
    } else {
        let shift = u32::try_from(-delta).map_err(|_| Error::ScratchExceeded)?;
        Ok((target.n, target.d.shl(shift).ok_or(Error::ScratchExceeded)?))
    }
}

fn cmp_terms(
    n: &Nat,
    d: &Nat,
    e: i32,
    bn: &Nat,
    bd: &Nat,
    be: i32,
) -> Result<core::cmp::Ordering, Error> {
    let delta = i64::from(e) - i64::from(be);
    let Some(left) = n.mul(bd) else {
        return Ok(cmp_product_shifted(n, bd, delta, bn, d));
    };
    let Some(right) = bn.mul(d) else {
        return Ok(cmp_product_shifted(n, bd, delta, bn, d));
    };
    if delta > 0 {
        Ok(cmp_shl(left, delta, right))
    } else if delta < 0 {
        Ok(cmp_shl(right, -delta, left).reverse())
    } else {
        Ok(left.cmp_nat(&right))
    }
}

/// `(value << bits)` compared with `other`. A shift the buffer cannot hold is
/// larger than every stored natural: the buffer is every smaller magnitude.
fn cmp_shl(value: Nat, bits: i64, other: Nat) -> core::cmp::Ordering {
    if value.is_zero() {
        return if other.is_zero() {
            core::cmp::Ordering::Equal
        } else {
            core::cmp::Ordering::Less
        };
    }
    let Ok(bits) = u32::try_from(bits) else {
        return core::cmp::Ordering::Greater;
    };
    match value.shl(bits) {
        Some(shifted) => shifted.cmp_nat(&other),
        None => core::cmp::Ordering::Greater,
    }
}

fn exponent_near(reduced: &Reduced, limits: Limits) -> i32 {
    let mag =
        i64::from(reduced.e) + i64::from(reduced.n.bit_len()) - i64::from(reduced.d.bit_len());
    let clamped = mag.clamp(i64::from(limits.exp_min), i64::from(limits.exp_max));
    clamped as i32
}

fn lower_exponents_are_worse(
    target: &Reduced,
    e: i32,
    best: Parts,
    limits: Limits,
) -> Result<bool, Error> {
    let max_odd = max_component(limits);
    let below = cmp_terms(
        &Nat::from_u128(max_odd),
        &Nat::from_u64(1),
        e,
        &target.n,
        &target.d,
        target.e,
    );
    if below != Ok(core::cmp::Ordering::Less) {
        return Ok(false);
    }
    let pmax = Parts {
        negative: false,
        n: max_odd,
        d: 1,
        e,
    };
    match error_cmp(target, pmax, best) {
        Ok(core::cmp::Ordering::Greater) => Ok(true),
        Ok(_) => Ok(false),
        Err(Error::ScratchExceeded) => Ok(false),
        Err(err) => Err(err),
    }
}

fn higher_exponents_are_worse(
    target: &Reduced,
    e: i32,
    best: Parts,
    limits: Limits,
) -> Result<bool, Error> {
    let pmin_d = max_component(limits);
    let above = cmp_terms(
        &Nat::from_u64(1),
        &Nat::from_u128(pmin_d),
        e,
        &target.n,
        &target.d,
        target.e,
    );
    if above != Ok(core::cmp::Ordering::Greater) {
        return Ok(false);
    }
    let pmin = Parts {
        negative: false,
        n: 1,
        d: pmin_d,
        e,
    };
    match error_cmp(target, pmin, best) {
        Ok(core::cmp::Ordering::Greater) => Ok(true),
        Ok(_) => Ok(false),
        Err(Error::ScratchExceeded) => Ok(false),
        Err(err) => Err(err),
    }
}

fn error_cmp(target: &Reduced, a: Parts, b: Parts) -> Result<core::cmp::Ordering, Error> {
    let (cross_a, den_a) = cross(target, a)?;
    let (cross_b, den_b) = cross(target, b)?;
    Ok(cmp_product(&cross_a, &den_b, &cross_b, &den_a))
}

fn max_bits(limits: Limits) -> u32 {
    limits.payload_bits + 2
}

fn max_component(limits: Limits) -> u128 {
    (1u128 << max_bits(limits)) - 1
}

fn mul_shift(a: u128, b: u128, shift: u32) -> Result<Nat, Error> {
    Nat::from_u128(a)
        .mul(&Nat::from_u128(b))
        .ok_or(Error::ScratchExceeded)?
        .shl(shift)
        .ok_or(Error::ScratchExceeded)
}

fn combine(sign_a: bool, a: Nat, sign_b: bool, b: Nat) -> Result<(bool, Nat), Error> {
    if sign_a == sign_b {
        let n = a.add(&b).ok_or(Error::ScratchExceeded)?;
        Ok((sign_a && !n.is_zero(), n))
    } else {
        match a.cmp_nat(&b) {
            core::cmp::Ordering::Greater => Ok((sign_a, a.sub(&b).ok_or(Error::ScratchExceeded)?)),
            core::cmp::Ordering::Less => Ok((sign_b, b.sub(&a).ok_or(Error::ScratchExceeded)?)),
            core::cmp::Ordering::Equal => Ok((false, Nat::zero())),
        }
    }
}

#[cfg(test)]
#[path = "total_tests.rs"]
mod tests;
