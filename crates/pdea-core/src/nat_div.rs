//! Limb long division.
//!
//! The previous remainder walked one bit at a time, so a 4000-bit quotient
//! inside total rounding did thousands of full-buffer shifts per exponent.
//! Knuth's Algorithm D takes a 64-bit limb each step. The borrow through
//! those limbs is a single chain, so the step stays scalar.

use super::{Nat, LIMBS};
use core::cmp::Ordering;

pub(super) fn div_rem(dividend: Nat, divisor: &Nat) -> Option<(Nat, Nat)> {
    if divisor.is_zero() {
        return None;
    }
    if dividend.cmp_nat(divisor) == Ordering::Less {
        return Some((Nat::zero(), dividend));
    }
    let n = divisor.len as usize;
    if n == 1 {
        return div_rem_u64(dividend, divisor.limb[0]);
    }
    div_rem_knuth(dividend, divisor, n)
}

fn div_rem_u64(dividend: Nat, divisor: u64) -> Option<(Nat, Nat)> {
    debug_assert!(divisor != 0);
    let mut quot = Nat::zero();
    let mut rem = 0u128;
    for i in (0..dividend.len as usize).rev() {
        // `rem` is strictly less than `divisor`, so this stays inside u128.
        rem = (rem << 64) | u128::from(dividend.limb[i]);
        let q = rem / u128::from(divisor);
        rem %= u128::from(divisor);
        debug_assert!(q <= u128::from(u64::MAX));
        if q != 0 {
            quot.limb[i] = q as u64;
            // The walk is high limb to low, so the first nonzero limb is the top.
            if quot.len == 0 {
                quot.len = (i as u8) + 1;
            }
        }
    }
    let mut remainder = Nat::zero();
    if rem != 0 {
        remainder.limb[0] = rem as u64;
        remainder.len = 1;
    }
    Some((quot, remainder))
}

fn div_rem_knuth(dividend: Nat, divisor: &Nat, n: usize) -> Option<(Nat, Nat)> {
    let shift = divisor.limb[n - 1].leading_zeros();
    let mut u = [0u64; LIMBS + 2];
    let mut v = [0u64; LIMBS];
    let u_len = shift_up(&mut u, &dividend.limb, dividend.len as usize, shift);
    let v_len = shift_up(&mut v, &divisor.limb, n, shift);
    if v_len != n || u_len < n {
        return None;
    }
    let m = u_len - n;
    if m + 1 > LIMBS {
        return None;
    }
    let v_hi = u128::from(v[n - 1]);
    let v_lo = u128::from(v[n - 2]);
    let mut q_limbs = [0u64; LIMBS];
    for j in (0..=m).rev() {
        let top = (u128::from(u[j + n]) << 64) | u128::from(u[j + n - 1]);
        let mut qhat = top / v_hi;
        let mut rhat = top % v_hi;
        // The normalized estimate is at most two high, and at most one of
        // those survives to the add-back below.
        for _ in 0..3 {
            if qhat < (1u128 << 64) {
                let left = qhat * v_lo;
                let right = (rhat << 64) | u128::from(u[j + n - 2]);
                if left <= right {
                    break;
                }
            }
            qhat = qhat.checked_sub(1)?;
            rhat += v_hi;
            if rhat >= (1u128 << 64) {
                break;
            }
        }
        if qhat > (1u128 << 64) {
            return None;
        }
        if sub_mul(&mut u[j..j + n + 1], &v[..n], qhat) {
            add_back(&mut u[j..j + n + 1], &v[..n]);
            qhat = qhat.checked_sub(1)?;
        }
        if qhat >= (1u128 << 64) {
            return None;
        }
        q_limbs[j] = qhat as u64;
    }
    let quot = nat_from(&q_limbs[..=m]);
    let rem = shr_bits(&u[..n], shift);
    Some((quot, rem))
}

fn shift_up(dst: &mut [u64], src: &[u64], len: usize, shift: u32) -> usize {
    if len == 0 {
        return 0;
    }
    if shift == 0 {
        dst[..len].copy_from_slice(&src[..len]);
        return len;
    }
    let mut carry = 0u64;
    for i in 0..len {
        let w = src[i];
        dst[i] = (w << shift) | carry;
        carry = w >> (64 - shift);
    }
    if carry != 0 {
        dst[len] = carry;
        len + 1
    } else {
        len
    }
}

fn shr_bits(src: &[u64], shift: u32) -> Nat {
    let mut out = Nat::zero();
    if src.is_empty() {
        return out;
    }
    if shift == 0 {
        out.limb[..src.len()].copy_from_slice(src);
        out.len = src.len() as u8;
        out.normalize_len();
        return out;
    }
    let mut incoming = 0u64;
    for i in (0..src.len()).rev() {
        let w = src[i];
        out.limb[i] = (w >> shift) | incoming;
        incoming = w << (64 - shift);
    }
    out.len = src.len() as u8;
    out.normalize_len();
    out
}

fn nat_from(limbs: &[u64]) -> Nat {
    let mut out = Nat::zero();
    out.limb[..limbs.len()].copy_from_slice(limbs);
    out.len = limbs.len() as u8;
    out.normalize_len();
    out
}

/// Subtract `qhat * v` from `acc`. `qhat` is at most 2^64. Returns whether
/// the subtraction borrowed.
fn sub_mul(acc: &mut [u64], v: &[u64], qhat: u128) -> bool {
    let mut carry = 0u128;
    let mut borrow = 0u64;
    for i in 0..v.len() {
        let prod = u128::from(v[i]) * qhat + carry;
        carry = prod >> 64;
        let (d1, b1) = acc[i].overflowing_sub(prod as u64);
        let (d2, b2) = d1.overflowing_sub(borrow);
        acc[i] = d2;
        borrow = u64::from(b1) + u64::from(b2);
    }
    let low = carry as u64;
    let high = (carry >> 64) as u64;
    let (d1, b1) = acc[v.len()].overflowing_sub(low);
    let (d2, b2) = d1.overflowing_sub(borrow);
    acc[v.len()] = d2;
    high + u64::from(b1) + u64::from(b2) != 0
}

fn add_back(acc: &mut [u64], v: &[u64]) {
    let mut carry = 0u128;
    for i in 0..v.len() {
        carry += u128::from(acc[i]) + u128::from(v[i]);
        acc[i] = carry as u64;
        carry >>= 64;
    }
    carry += u128::from(acc[v.len()]);
    acc[v.len()] = carry as u64;
}

#[cfg(test)]
mod tests {
    use super::super::Nat;
    use core::cmp::Ordering;

    fn from_limbs(limbs: &[u64]) -> Nat {
        let mut n = Nat::zero();
        for (i, limb) in limbs.iter().enumerate() {
            n.limb[i] = *limb;
        }
        n.len = limbs.len() as u8;
        n.normalize_len();
        n
    }

    fn xorshift(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    fn div_rem_bits(dividend: Nat, divisor: &Nat) -> Option<(Nat, Nat)> {
        if divisor.is_zero() {
            return None;
        }
        if dividend.cmp_nat(divisor) == Ordering::Less {
            return Some((Nat::zero(), dividend));
        }
        let mut quot = Nat::zero();
        let mut rem = Nat::zero();
        let bits = dividend.bit_len();
        for i in (0..bits).rev() {
            rem = rem.shl(1)?;
            if dividend.bit(i) {
                rem.limb[0] |= 1;
                if rem.len == 0 {
                    rem.len = 1;
                }
            }
            if rem.cmp_nat(divisor) != Ordering::Less {
                rem = rem.sub(divisor)?;
                if !quot.set_bit(i) {
                    return None;
                }
            }
        }
        Some((quot, rem))
    }

    fn assert_identity(dividend: Nat, divisor: Nat) {
        let (q, r) = dividend.div_rem(&divisor).expect("divides");
        assert!(r.cmp_nat(&divisor) == Ordering::Less);
        let back = q.mul(&divisor).unwrap().add(&r).unwrap();
        assert_eq!(back.cmp_nat(&dividend), Ordering::Equal);
    }

    #[test]
    fn limb_division_matches_the_bit_loop_and_rebuilds_the_dividend() {
        assert!(Nat::from_u64(5).div_rem(&Nat::zero()).is_none());
        assert_identity(Nat::from_u128(1u128 << 100), Nat::from_u64(3));
        assert_identity(Nat::from_u128(u128::MAX), Nat::from_u64(u64::MAX));
        assert_identity(Nat::from_u64(7), Nat::from_u64(7));
        let mut state = 0x1234_5678_9abc_def0u64;
        for len_u in 1..=5 {
            for len_v in 1..=len_u {
                for _ in 0..12 {
                    let mut u_limbs = [0u64; 5];
                    let mut v_limbs = [0u64; 5];
                    for limb in u_limbs.iter_mut().take(len_u) {
                        *limb = xorshift(&mut state);
                    }
                    for limb in v_limbs.iter_mut().take(len_v) {
                        *limb = xorshift(&mut state);
                    }
                    u_limbs[len_u - 1] |= 1;
                    v_limbs[len_v - 1] |= 1;
                    let dividend = from_limbs(&u_limbs[..len_u]);
                    let divisor = from_limbs(&v_limbs[..len_v]);
                    if dividend.cmp_nat(&divisor) == Ordering::Less {
                        continue;
                    }
                    let fast = dividend.div_rem(&divisor).unwrap();
                    let slow = div_rem_bits(dividend, &divisor).unwrap();
                    assert_eq!(fast.0.cmp_nat(&slow.0), Ordering::Equal);
                    assert_eq!(fast.1.cmp_nat(&slow.1), Ordering::Equal);
                    assert_identity(dividend, divisor);
                }
            }
        }
        for len in [8usize, 36, 72] {
            let mut u_limbs = [0u64; 72];
            let mut v_limbs = [0u64; 72];
            for limb in u_limbs.iter_mut().take(len) {
                *limb = xorshift(&mut state);
            }
            let v_len = (len / 3).max(1);
            for limb in v_limbs.iter_mut().take(v_len) {
                *limb = xorshift(&mut state);
            }
            u_limbs[len - 1] |= 1u64 << 63;
            v_limbs[v_len - 1] |= 1;
            assert_identity(from_limbs(&u_limbs[..len]), from_limbs(&v_limbs[..v_len]));
        }
    }
}
