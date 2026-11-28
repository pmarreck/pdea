//! Compare products of fixed-buffer naturals without requiring the product
//! itself to fit. A shift that does not fit is larger than every stored value.

use crate::nat::Nat;

pub(super) fn cmp_product(a: &Nat, b: &Nat, c: &Nat, d: &Nat) -> core::cmp::Ordering {
    let mut a = *a;
    let mut b = *b;
    let mut c = *c;
    let mut d = *d;
    // Lamé's bound for a 4608-bit Euclidean algorithm is under 7000 steps.
    for _ in 0..72 * 64 * 2 {
        if let Some(order) = cmp_product_stored(&a, &b, &c, &d) {
            return order;
        }
        let sa = u64::from(a.bit_len()) + u64::from(b.bit_len());
        let sb = u64::from(c.bit_len()) + u64::from(d.bit_len());
        // A nonzero product has bit length `sum - 1` or `sum`, so its value
        // sits in `[2^(sum - 2), 2^sum)`. A gap of two bits decides the order.
        if sa >= sb.saturating_add(2) {
            return core::cmp::Ordering::Greater;
        }
        if sb >= sa.saturating_add(2) {
            return core::cmp::Ordering::Less;
        }
        (a, b, c, d) = cancel_product(a, b, c, d);
        if let Some(order) = cmp_product_stored(&a, &b, &c, &d) {
            return order;
        }
        let (quot_a, rem_a) = match a.div_rem(&c) {
            Some(parts) => parts,
            None => return core::cmp::Ordering::Greater,
        };
        let (quot_d, rem_d) = match d.div_rem(&b) {
            Some(parts) => parts,
            None => return core::cmp::Ordering::Less,
        };
        match quot_a.cmp_nat(&quot_d) {
            core::cmp::Ordering::Equal if rem_a.is_zero() && rem_d.is_zero() => {
                return core::cmp::Ordering::Equal;
            }
            core::cmp::Ordering::Equal => {
                a = rem_a;
                d = c;
                c = rem_d;
            }
            other => return other,
        }
    }
    debug_assert!(false, "product comparison did not shrink");
    core::cmp::Ordering::Equal
}

fn cmp_product_stored(a: &Nat, b: &Nat, c: &Nat, d: &Nat) -> Option<core::cmp::Ordering> {
    match (a.mul(b), c.mul(d)) {
        (Some(left), Some(right)) => Some(left.cmp_nat(&right)),
        (None, Some(_)) => Some(core::cmp::Ordering::Greater),
        (Some(_), None) => Some(core::cmp::Ordering::Less),
        (None, None) => None,
    }
}

/// `(n * bd) * 2^max(delta, 0)` compared with `(bn * d) * 2^max(-delta, 0)`.
pub(super) fn cmp_product_shifted(
    n: &Nat,
    bd: &Nat,
    delta: i64,
    bn: &Nat,
    d: &Nat,
) -> core::cmp::Ordering {
    let (shift_left, shift_right) = if delta > 0 {
        (delta as u64, 0)
    } else {
        (0, (-delta) as u64)
    };
    let left_hi = u64::from(n.bit_len()) + u64::from(bd.bit_len()) + shift_left;
    let right_hi = u64::from(bn.bit_len()) + u64::from(d.bit_len()) + shift_right;
    if left_hi >= right_hi.saturating_add(2) {
        return core::cmp::Ordering::Greater;
    }
    if right_hi >= left_hi.saturating_add(2) {
        return core::cmp::Ordering::Less;
    }
    let (Some(left_scale), Some(right_scale)) = (pow2_nat(shift_left), pow2_nat(shift_right))
    else {
        return left_hi.cmp(&right_hi);
    };
    match (bd.mul(&left_scale), d.mul(&right_scale)) {
        (Some(left), Some(right)) => cmp_product(n, &left, bn, &right),
        _ => left_hi.cmp(&right_hi),
    }
}

fn pow2_nat(bits: u64) -> Option<Nat> {
    if bits == 0 {
        return Some(Nat::from_u64(1));
    }
    Nat::from_u64(1).shl(u32::try_from(bits).ok()?)
}

fn cancel_product(mut a: Nat, mut b: Nat, mut c: Nat, mut d: Nat) -> (Nat, Nat, Nat, Nat) {
    if a.is_zero() || b.is_zero() || c.is_zero() || d.is_zero() {
        return (a, b, c, d);
    }
    let shared = (a.ctz() + b.ctz()).min(c.ctz() + d.ctz());
    (a, b) = shift_zeros(a, b, shared);
    (c, d) = shift_zeros(c, d, shared);
    cancel_pair(&mut a, &mut c);
    cancel_pair(&mut a, &mut d);
    cancel_pair(&mut b, &mut c);
    cancel_pair(&mut b, &mut d);
    (a, b, c, d)
}

fn shift_zeros(mut a: Nat, mut b: Nat, mut zeros: u32) -> (Nat, Nat) {
    let take = zeros.min(a.ctz());
    a = a.shr(take);
    zeros -= take;
    let take = zeros.min(b.ctz());
    b = b.shr(take);
    (a, b)
}

fn cancel_pair(a: &mut Nat, b: &mut Nat) {
    let Some(g) = a.gcd(*b) else {
        return;
    };
    if g.cmp_nat(&Nat::from_u64(1)) == core::cmp::Ordering::Equal {
        return;
    }
    if let (Some(left), Some(right)) = (a.div_exact(&g), b.div_exact(&g)) {
        *a = left;
        *b = right;
    }
}
