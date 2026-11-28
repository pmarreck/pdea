//! Fixed-capacity little-endian natural numbers.
//!
//! Packed components themselves fit in `u128`. Addition of two packed values
//! can still need a few thousand bits when exponents are far apart, so the
//! slow path keeps the intermediate on the stack instead of calling a heap
//! bignum. Successful products of values that fit these profiles fit in
//! `u128` after cross-cancellation; this buffer exists for the sums that do
//! not, and for printing the decimal form of MAX.

use core::cmp::Ordering;

/// 72 × 64 = 4608 bits. Exact(128) with a 12-bit exponent needs about 4300
/// bits for a fully shifted sum of two maximum components.
const LIMBS: usize = 72;

#[derive(Clone, Copy)]
pub struct Nat {
    len: u8,
    limb: [u64; LIMBS],
}

impl Nat {
    pub const fn zero() -> Self {
        Self { len: 0, limb: [0; LIMBS] }
    }

    pub fn from_u64(v: u64) -> Self {
        let mut n = Self::zero();
        if v != 0 {
            n.limb[0] = v;
            n.len = 1;
        }
        n
    }

    pub fn from_u128(v: u128) -> Self {
        let mut n = Self::zero();
        if v == 0 {
            return n;
        }
        n.limb[0] = v as u64;
        n.limb[1] = (v >> 64) as u64;
        n.len = if n.limb[1] == 0 { 1 } else { 2 };
        n
    }

    pub fn is_zero(self) -> bool {
        self.len == 0
    }

    pub fn to_u128(self) -> Option<u128> {
        match self.len {
            0 => Some(0),
            1 => Some(u128::from(self.limb[0])),
            2 => Some(u128::from(self.limb[0]) | (u128::from(self.limb[1]) << 64)),
            _ => None,
        }
    }

    pub fn bit_len(self) -> u32 {
        if self.len == 0 {
            return 0;
        }
        let top = self.limb[self.len as usize - 1];
        (self.len as u32 - 1) * 64 + (64 - top.leading_zeros())
    }

    pub fn ctz(self) -> u32 {
        debug_assert!(!self.is_zero());
        for i in 0..self.len as usize {
            if self.limb[i] != 0 {
                return i as u32 * 64 + self.limb[i].trailing_zeros();
            }
        }
        unreachable!("normalized nonzero Nat has a nonzero limb");
    }

    fn normalize_len(&mut self) {
        let mut i = self.len as usize;
        while i > 0 && self.limb[i - 1] == 0 {
            i -= 1;
        }
        self.len = i as u8;
    }

    pub fn cmp_nat(self, rhs: &Self) -> Ordering {
        match self.len.cmp(&rhs.len) {
            Ordering::Equal => {
                for i in (0..self.len as usize).rev() {
                    match self.limb[i].cmp(&rhs.limb[i]) {
                        Ordering::Equal => {}
                        other => return other,
                    }
                }
                Ordering::Equal
            }
            other => other,
        }
    }

    pub fn add(self, rhs: &Self) -> Option<Self> {
        let n = self.len.max(rhs.len) as usize;
        let mut out = Self::zero();
        let mut carry = 0u128;
        for i in 0..n {
            carry += u128::from(self.limb[i]) + u128::from(rhs.limb[i]);
            out.limb[i] = carry as u64;
            carry >>= 64;
        }
        if carry != 0 {
            if n >= LIMBS {
                return None;
            }
            out.limb[n] = carry as u64;
            out.len = (n + 1) as u8;
        } else {
            out.len = n as u8;
        }
        Some(out)
    }

    pub fn sub(self, rhs: &Self) -> Option<Self> {
        if self.cmp_nat(rhs) == Ordering::Less {
            return None;
        }
        let mut out = Self::zero();
        let mut borrow = 0u64;
        for i in 0..self.len as usize {
            let bi = rhs.limb[i];
            let (d1, b1) = self.limb[i].overflowing_sub(bi);
            let (d2, b2) = d1.overflowing_sub(borrow);
            out.limb[i] = d2;
            borrow = u64::from(b1 || b2);
        }
        debug_assert_eq!(borrow, 0);
        out.len = self.len;
        out.normalize_len();
        Some(out)
    }

    pub fn shl(self, bits: u32) -> Option<Self> {
        if self.is_zero() || bits == 0 {
            return Some(self);
        }
        let limb_shift = (bits / 64) as usize;
        let bit_shift = (bits % 64) as u32;
        if limb_shift >= LIMBS {
            return None;
        }
        let mut out = Self::zero();
        if bit_shift == 0 {
            if self.len as usize + limb_shift > LIMBS {
                return None;
            }
            for i in 0..self.len as usize {
                out.limb[i + limb_shift] = self.limb[i];
            }
            out.len = self.len + limb_shift as u8;
            return Some(out);
        }
        let mut carry = 0u64;
        for i in 0..self.len as usize {
            let dest = i + limb_shift;
            if dest >= LIMBS {
                return None;
            }
            let v = self.limb[i];
            out.limb[dest] = (v << bit_shift) | carry;
            carry = v >> (64 - bit_shift);
        }
        if carry != 0 {
            let dest = self.len as usize + limb_shift;
            if dest >= LIMBS {
                return None;
            }
            out.limb[dest] = carry;
            out.len = (dest + 1) as u8;
        } else {
            out.len = self.len + limb_shift as u8;
        }
        Some(out)
    }

    pub fn shr(self, bits: u32) -> Self {
        if bits == 0 || self.is_zero() {
            return self;
        }
        let limb_shift = (bits / 64) as usize;
        let bit_shift = (bits % 64) as u32;
        if limb_shift >= self.len as usize {
            return Self::zero();
        }
        let mut out = Self::zero();
        let n = self.len as usize - limb_shift;
        if bit_shift == 0 {
            for i in 0..n {
                out.limb[i] = self.limb[i + limb_shift];
            }
            out.len = n as u8;
            return out;
        }
        for i in 0..n {
            let low = self.limb[i + limb_shift] >> bit_shift;
            let high = if i + limb_shift + 1 < self.len as usize {
                self.limb[i + limb_shift + 1] << (64 - bit_shift)
            } else {
                0
            };
            out.limb[i] = low | high;
        }
        out.len = n as u8;
        out.normalize_len();
        out
    }

    pub fn mul(self, rhs: &Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::zero());
        }
        let mut out = Self::zero();
        for i in 0..self.len as usize {
            let mut carry = 0u128;
            for j in 0..rhs.len as usize {
                let k = i + j;
                if k >= LIMBS {
                    return None;
                }
                let prod = u128::from(out.limb[k])
                    + u128::from(self.limb[i]) * u128::from(rhs.limb[j])
                    + carry;
                out.limb[k] = prod as u64;
                carry = prod >> 64;
            }
            let mut k = i + rhs.len as usize;
            while carry != 0 {
                if k >= LIMBS {
                    return None;
                }
                let prod = u128::from(out.limb[k]) + carry;
                out.limb[k] = prod as u64;
                carry = prod >> 64;
                k += 1;
            }
        }
        out.len = LIMBS as u8;
        out.normalize_len();
        Some(out)
    }

    fn bit(self, index: u32) -> bool {
        let limb = (index / 64) as usize;
        if limb >= self.len as usize {
            return false;
        }
        (self.limb[limb] >> (index % 64)) & 1 == 1
    }

    fn set_bit(&mut self, index: u32) -> bool {
        let limb = (index / 64) as usize;
        if limb >= LIMBS {
            return false;
        }
        self.limb[limb] |= 1u64 << (index % 64);
        if self.len as usize <= limb {
            self.len = (limb + 1) as u8;
        }
        true
    }

    pub fn div_rem(self, divisor: &Self) -> Option<(Self, Self)> {
        if divisor.is_zero() {
            return None;
        }
        if self.cmp_nat(divisor) == Ordering::Less {
            return Some((Self::zero(), self));
        }
        let mut quot = Self::zero();
        let mut rem = Self::zero();
        let bits = self.bit_len();
        for i in (0..bits).rev() {
            rem = rem.shl(1)?;
            if self.bit(i) {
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

    pub fn div_exact(self, divisor: &Self) -> Option<Self> {
        let (quot, rem) = self.div_rem(divisor)?;
        if rem.is_zero() {
            Some(quot)
        } else {
            None
        }
    }

    /// Binary GCD. `None` means the fixed buffer could not hold a shift,
    /// which the sizing argument in `parts` treats as a bug for supported profiles.
    pub fn gcd(mut self, mut other: Self) -> Option<Self> {
        if self.is_zero() {
            return Some(other);
        }
        if other.is_zero() {
            return Some(self);
        }
        let shift = self.ctz().min(other.ctz());
        self = self.shr(self.ctz());
        while !other.is_zero() {
            other = other.shr(other.ctz());
            if self.cmp_nat(&other) == Ordering::Greater {
                core::mem::swap(&mut self, &mut other);
            }
            other = other.sub(&self)?;
        }
        self.shl(shift)
    }

    /// Write the decimal form without a leading zero. Returns the number of
    /// bytes written, or `None` when `out` is too small.
    pub fn write_decimal(self, out: &mut [u8]) -> Option<usize> {
        if self.is_zero() {
            if out.is_empty() {
                return None;
            }
            out[0] = b'0';
            return Some(1);
        }
        let mut digits = [0u8; 1400];
        let mut n = self;
        let mut count = 0usize;
        let ten = Self::from_u64(10);
        while !n.is_zero() {
            let (quot, rem) = n.div_rem(&ten)?;
            let rem_u = rem.to_u128().unwrap_or(0);
            debug_assert!(rem_u < 10);
            if count >= digits.len() {
                return None;
            }
            digits[count] = b'0' + rem_u as u8;
            count += 1;
            n = quot;
        }
        if count > out.len() {
            return None;
        }
        for i in 0..count {
            out[i] = digits[count - 1 - i];
        }
        Some(count)
    }
}

#[cfg(test)]
mod tests {
    use super::Nat;
    use core::cmp::Ordering;

    #[test]
    fn u128_roundtrip_and_schoolbook_matches_the_machine() {
        let samples = [0u128, 1, 2, 3, 9, u64::MAX as u128, (1u128 << 96) + 12345, u128::MAX];
        for a in samples {
            let na = Nat::from_u128(a);
            assert_eq!(na.to_u128(), Some(a));
            assert_eq!(na.bit_len(), if a == 0 { 0 } else { 128 - a.leading_zeros() });
            for b in samples {
                let nb = Nat::from_u128(b);
                assert_eq!(na.cmp_nat(&nb), a.cmp(&b));
                match a.checked_add(b) {
                    Some(sum) => assert_eq!(na.add(&nb).unwrap().to_u128(), Some(sum)),
                    None => {
                        // Two values below 2^128 overflow by exactly one bit.
                        let wrapped = Nat::from_u128(a.wrapping_add(b));
                        let wide = wrapped.add(&Nat::from_u64(1).shl(128).unwrap()).unwrap();
                        assert_eq!(na.add(&nb).unwrap().cmp_nat(&wide), Ordering::Equal);
                    }
                }
                if a >= b {
                    assert_eq!(na.sub(&nb).unwrap().to_u128(), Some(a - b));
                }
                if let Some(prod) = a.checked_mul(b) {
                    assert_eq!(na.mul(&nb).unwrap().to_u128(), Some(prod));
                }
                if b != 0 {
                    let (q, r) = na.div_rem(&nb).unwrap();
                    assert_eq!(q.to_u128(), Some(a / b));
                    assert_eq!(r.to_u128(), Some(a % b));
                }
                if a != 0 && b != 0 {
                    assert_eq!(na.gcd(nb).unwrap().to_u128(), Some(gcd_ref(a, b)));
                }
            }
        }
    }

    #[test]
    fn shift_matches_small_values_and_builds_a_power_of_two() {
        let n = Nat::from_u128(0b1011_0001);
        assert_eq!(n.shl(4).unwrap().to_u128(), Some(0b1011_0001_0000));
        assert_eq!(n.shl(4).unwrap().shr(4).to_u128(), Some(0b1011_0001));
        assert_eq!(n.shr(4).to_u128(), Some(0b1011));
        let big = Nat::from_u64(1).shl(200).unwrap();
        assert_eq!(big.bit_len(), 201);
        assert_eq!(big.ctz(), 200);
        assert!(big.to_u128().is_none());
        assert_eq!(big.shr(200).to_u128(), Some(1));
    }

    #[test]
    fn decimal_of_a_known_value() {
        let mut buf = [0u8; 16];
        let n = Nat::from_u128(2u128.pow(46) - 1);
        let len = n.write_decimal(&mut buf).unwrap();
        assert_eq!(&buf[..len], b"70368744177663");
        assert_eq!(Ordering::Equal, Nat::from_u64(0).cmp_nat(&Nat::zero()));
    }

    fn gcd_ref(mut a: u128, mut b: u128) -> u128 {
        while b != 0 {
            let r = a % b;
            a = b;
            b = r;
        }
        a
    }
}
