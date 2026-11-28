//! Packed word: sign, biased exponent, two bit-lengths, shared odd payload.
//!
//! Both the numerator and the denominator are odd, so each trailing 1 is
//! omitted. Each also has a leading 1, omitted the same way, except the
//! number 1 whose only bit is that shared 1. The length fields are what
//! make those omitted bits recoverable. `exact128-e8` is the frozen default
//! profile. [`Exact`] stays generic so `exact128-e12` can be built from the
//! same fields. Exact(64) is still unfrozen.

use crate::nat::Nat;
use crate::parts::{self, Error, Limits, Parts};
use crate::word::Word;
use core::cmp::Ordering;
use core::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub exp_bits: u32,
    pub len_bits: u32,
    pub payload_bits: u32,
    pub exp_min: i32,
    pub exp_max: i32,
    pub max_component_bits: u32,
    /// Largest bit length that still fits when the numerator and the
    /// denominator are the same width.
    pub balanced_component_bits: u32,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Exact<W: Word, const EXP: u32, const LEN: u32> {
    bits: W,
}

impl<W: Word, const EXP: u32, const LEN: u32> Exact<W, EXP, LEN> {
    pub const fn name() -> &'static str {
        match (W::BITS, EXP, LEN) {
            (64, 7, 6) => "exact64-e7",
            (64, 8, 6) => "exact64-e8",
            (128, 8, 7) => "exact128-e8",
            (128, 12, 7) => "exact128-e12",
            _ => "exact-custom",
        }
    }

    pub const fn layout() -> Layout {
        assert!(
            EXP >= 2 && EXP <= 20,
            "exponent field width is outside the experiment"
        );
        assert!(
            LEN >= 2 && LEN <= 14,
            "length field width is outside the experiment"
        );
        assert!(
            W::BITS == 64 || W::BITS == 128,
            "only 64-bit and 128-bit words"
        );
        assert!(1 + EXP + 2 * LEN < W::BITS, "fields do not fit in the word");
        let payload_bits = W::BITS - 1 - EXP - 2 * LEN;
        let max_component_bits = payload_bits + 2;
        let field_max = (1u32 << LEN) - 1;
        assert!(
            max_component_bits <= field_max,
            "length field cannot name the longest component"
        );
        assert!(max_component_bits < 128, "a component must fit in u128");
        // Worst shifted sum: two components times a cross factor, plus the
        // full exponent span, plus a few bits of carry. The stack buffer is
        // 72 limbs (4608 bits).
        let span = (1u32 << (EXP - 1)) * 2 - 1;
        let worst = max_component_bits * 2 + span + 8;
        assert!(
            worst <= 72 * 64,
            "intermediate buffer is smaller than this profile"
        );
        let bias = 1i32 << (EXP - 1);
        Layout {
            width: W::BITS,
            exp_bits: EXP,
            len_bits: LEN,
            payload_bits,
            exp_min: -bias,
            exp_max: bias - 1,
            max_component_bits,
            balanced_component_bits: payload_bits / 2 + 2,
        }
    }

    pub fn zero() -> Self {
        let _ = Self::layout();
        Self { bits: W::zero() }
    }

    pub fn from_i128(n: i128) -> Result<Self, Error> {
        Self::pack(parts::from_i128(n, Self::limits())?)
    }

    pub fn from_ratio_i128(n: i128, d: i128) -> Result<Self, Error> {
        Self::pack(parts::from_i128_ratio(n, d, Self::limits())?)
    }

    pub fn try_from_parts(negative: bool, n: u128, d: u128, e: i32) -> Result<Self, Error> {
        Self::pack(parts::normalize_u128(negative, n, d, e, Self::limits())?)
    }

    pub fn from_bits(bits: W) -> Result<Self, Error> {
        let _ = Self::unpack(bits)?;
        Ok(Self { bits })
    }

    pub fn bits(self) -> W {
        self.bits
    }

    pub fn parts(self) -> Result<Parts, Error> {
        Self::unpack(self.bits)
    }

    pub fn add(self, rhs: Self) -> Result<Self, Error> {
        let limits = Self::limits();
        Self::pack(parts::add(&self.parts()?, &rhs.parts()?, limits)?)
    }

    pub fn sub(self, rhs: Self) -> Result<Self, Error> {
        let limits = Self::limits();
        Self::pack(parts::sub(&self.parts()?, &rhs.parts()?, limits)?)
    }

    pub fn mul(self, rhs: Self) -> Result<Self, Error> {
        let limits = Self::limits();
        Self::pack(parts::mul(&self.parts()?, &rhs.parts()?, limits)?)
    }

    pub fn div(self, rhs: Self) -> Result<Self, Error> {
        let limits = Self::limits();
        Self::pack(parts::div(&self.parts()?, &rhs.parts()?, limits)?)
    }

    pub fn neg(self) -> Result<Self, Error> {
        let mut parts = self.parts()?;
        if !parts.is_zero() {
            parts.negative = !parts.negative;
        }
        Self::pack(parts)
    }

    pub fn cmp_total(self, rhs: Self) -> Result<Ordering, Error> {
        parts::cmp_total(&self.parts()?, &rhs.parts()?)
    }

    pub fn cmp_mag(self, rhs: Self) -> Result<Ordering, Error> {
        parts::cmp_mag(&self.parts()?, &rhs.parts()?)
    }

    pub fn max_value() -> Result<Self, Error> {
        let layout = Self::layout();
        let n = (1u128 << layout.max_component_bits) - 1;
        Self::try_from_parts(false, n, 1, layout.exp_max)
    }

    pub fn min_positive() -> Result<Self, Error> {
        let layout = Self::layout();
        let d = (1u128 << layout.max_component_bits) - 1;
        Self::try_from_parts(false, 1, d, layout.exp_min)
    }

    /// Decimal integer for MAX = (2^L − 1) · 2^exp_max.
    pub fn write_max_decimal(out: &mut [u8]) -> Option<usize> {
        let layout = Self::layout();
        let width = layout.max_component_bits + u32::try_from(layout.exp_max).ok()?;
        let big = Nat::from_u64(1).shl(width)?;
        let small = Nat::from_u64(1).shl(u32::try_from(layout.exp_max).ok()?)?;
        big.sub(&small)?.write_decimal(out)
    }

    /// Exact spelling of MIN = 2^exp_min / (2^L − 1).
    pub fn write_min_fraction(out: &mut [u8]) -> Option<usize> {
        let layout = Self::layout();
        let mut cursor = Cursor { data: out, pos: 0 };
        write!(
            cursor,
            "2^{}/(2^{}-1)",
            layout.exp_min, layout.max_component_bits
        )
        .ok()?;
        Some(cursor.pos)
    }

    /// How many bit patterns the fields can hold, including non-canonical
    /// ones and the single zero word. This is an upper bound on the
    /// representable rationals, not a count of them.
    pub fn write_structural_count(out: &mut [u8]) -> Option<usize> {
        let layout = Self::layout();
        let mut total = Nat::from_u64(1);
        let exp_and_sign = layout.exp_bits + 1;
        let mut n_len = 1u32;
        while n_len <= layout.max_component_bits {
            let mut d_len = 1u32;
            while d_len <= layout.max_component_bits {
                let used = parts::middle_len(n_len) + parts::middle_len(d_len);
                if used <= layout.payload_bits {
                    let term = Nat::from_u64(1).shl(used + exp_and_sign)?;
                    total = total.add(&term)?;
                }
                d_len += 1;
            }
            n_len += 1;
        }
        total.write_decimal(out)
    }

    /// Among `samples` structurally valid field patterns, how many are
    /// canonical (coprime odd components). Deterministic in `seed`.
    pub fn sample_canonical(samples: u32, mut seed: u64) -> (u32, u32) {
        if seed == 0 {
            seed = 0xA5A5_1234_F00D_u64;
        }
        let layout = Self::layout();
        let mut seen = 0u32;
        let mut canonical = 0u32;
        while seen < samples {
            seed = xorshift(seed);
            let n_len = 1 + (seed as u32 % layout.max_component_bits);
            seed = xorshift(seed);
            let d_len = 1 + (seed as u32 % layout.max_component_bits);
            let n_mid_len = parts::middle_len(n_len);
            let d_mid_len = parts::middle_len(d_len);
            if n_mid_len + d_mid_len > layout.payload_bits {
                continue;
            }
            let n_mid = rand_bits(&mut seed, n_mid_len);
            let d_mid = rand_bits(&mut seed, d_mid_len);
            seed = xorshift(seed);
            let exp_span = layout.exp_max as i64 - layout.exp_min as i64 + 1;
            let e = layout.exp_min + (seed % exp_span as u64) as i32;
            seed = xorshift(seed);
            let negative = seed & 1 == 1;
            let Ok(bits) = encode_fields::<W, EXP, LEN>(negative, n_len, n_mid, d_len, d_mid, e)
            else {
                continue;
            };
            if Self::from_bits(bits).is_ok() {
                canonical += 1;
            }
            seen += 1;
        }
        (canonical, samples)
    }

    fn limits() -> Limits {
        let layout = Self::layout();
        Limits {
            exp_min: layout.exp_min,
            exp_max: layout.exp_max,
            payload_bits: layout.payload_bits,
        }
    }

    fn pack(parts: Parts) -> Result<Self, Error> {
        let _ = Self::layout();
        if parts.is_zero() {
            return Ok(Self::zero());
        }
        if parts::gcd_u128(parts.n, parts.d) != 1 || parts.n % 2 == 0 || parts.d % 2 == 0 {
            return Err(Error::Invalid);
        }
        let (n_len, n_mid) = split_odd(parts.n).ok_or(Error::Invalid)?;
        let (d_len, d_mid) = split_odd(parts.d).ok_or(Error::Invalid)?;
        let bits =
            encode_fields::<W, EXP, LEN>(parts.negative, n_len, n_mid, d_len, d_mid, parts.e)?;
        Ok(Self { bits })
    }

    fn unpack(bits: W) -> Result<Parts, Error> {
        let layout = Self::layout();
        let payload = bits.extract(0, layout.payload_bits);
        let d_len = bits.extract(layout.payload_bits, LEN) as u32;
        let n_len = bits.extract(layout.payload_bits + LEN, LEN) as u32;
        let exp_field = bits.extract(layout.payload_bits + 2 * LEN, EXP);
        let sign = bits.extract(W::BITS - 1, 1);
        if n_len == 0 {
            return if sign == 0 && exp_field == 0 && d_len == 0 && payload == 0 {
                Ok(Parts::ZERO)
            } else {
                Err(Error::Invalid)
            };
        }
        if d_len == 0 || n_len > layout.max_component_bits || d_len > layout.max_component_bits {
            return Err(Error::Invalid);
        }
        let n_mid_len = parts::middle_len(n_len);
        let d_mid_len = parts::middle_len(d_len);
        if n_mid_len + d_mid_len > layout.payload_bits {
            return Err(Error::Invalid);
        }
        let n_mid = payload & mask(n_mid_len);
        let d_mid = if n_mid_len >= 128 {
            0
        } else {
            (payload >> n_mid_len) & mask(d_mid_len)
        };
        let used = n_mid_len + d_mid_len;
        if used < 128 && (payload >> used) != 0 {
            return Err(Error::Invalid);
        }
        let n = join_odd(n_len, n_mid).ok_or(Error::Invalid)?;
        let d = join_odd(d_len, d_mid).ok_or(Error::Invalid)?;
        if parts::gcd_u128(n, d) != 1 {
            return Err(Error::Invalid);
        }
        let e = (exp_field as i32) - (1i32 << (EXP - 1));
        Ok(Parts {
            negative: sign == 1,
            n,
            d,
            e,
        })
    }
}

fn encode_fields<W: Word, const EXP: u32, const LEN: u32>(
    negative: bool,
    n_len: u32,
    n_mid: u128,
    d_len: u32,
    d_mid: u128,
    e: i32,
) -> Result<W, Error> {
    let layout = Exact::<W, EXP, LEN>::layout();
    if n_len == 0
        || d_len == 0
        || n_len > layout.max_component_bits
        || d_len > layout.max_component_bits
    {
        return Err(Error::DoesNotFit);
    }
    let n_mid_len = parts::middle_len(n_len);
    let d_mid_len = parts::middle_len(d_len);
    if n_mid_len + d_mid_len > layout.payload_bits || e < layout.exp_min || e > layout.exp_max {
        return Err(Error::DoesNotFit);
    }
    if n_mid_len < 128 && n_mid >= 1u128 << n_mid_len {
        return Err(Error::Invalid);
    }
    if d_mid_len < 128 && d_mid >= 1u128 << d_mid_len {
        return Err(Error::Invalid);
    }
    let payload = if n_mid_len >= 128 {
        n_mid
    } else {
        (d_mid << n_mid_len) | n_mid
    };
    let bias = 1i32 << (EXP - 1);
    let mut bits = W::zero();
    bits = bits.insert(0, layout.payload_bits, payload);
    bits = bits.insert(layout.payload_bits, LEN, u128::from(d_len));
    bits = bits.insert(layout.payload_bits + LEN, LEN, u128::from(n_len));
    bits = bits.insert(
        layout.payload_bits + 2 * LEN,
        EXP,
        u128::from((e + bias) as u32),
    );
    if negative {
        bits = bits.insert(W::BITS - 1, 1, 1);
    }
    Ok(bits)
}

fn split_odd(value: u128) -> Option<(u32, u128)> {
    if value == 0 || value % 2 == 0 {
        return None;
    }
    let bit_len = 128 - value.leading_zeros();
    if bit_len == 1 {
        return Some((1, 0));
    }
    let mid_len = bit_len - 2;
    let middle = (value >> 1) & mask(mid_len);
    Some((bit_len, middle))
}

fn join_odd(bit_len: u32, middle: u128) -> Option<u128> {
    if bit_len == 0 || bit_len >= 128 {
        return None;
    }
    if bit_len == 1 {
        return if middle == 0 { Some(1) } else { None };
    }
    let mid_len = bit_len - 2;
    if middle >= 1u128 << mid_len {
        return None;
    }
    Some((1u128 << (bit_len - 1)) | (middle << 1) | 1)
}

fn mask(width: u32) -> u128 {
    if width == 0 {
        0
    } else if width >= 128 {
        u128::MAX
    } else {
        (1u128 << width) - 1
    }
}

fn xorshift(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn rand_bits(seed: &mut u64, width: u32) -> u128 {
    let mut out = 0u128;
    let mut left = width;
    while left > 0 {
        *seed = xorshift(*seed);
        let take = left.min(64);
        let piece = if take == 64 {
            *seed as u128
        } else {
            (*seed as u128) & mask(take)
        };
        out = (out << take) | piece;
        left -= take;
    }
    out
}

struct Cursor<'a> {
    data: &'a mut [u8],
    pos: usize,
}

impl Write for Cursor<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let bytes = text.as_bytes();
        if self.pos + bytes.len() > self.data.len() {
            return Err(fmt::Error);
        }
        self.data[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
        self.pos += bytes.len();
        Ok(())
    }
}

#[cfg(test)]
mod field_tests {
    use super::*;

    #[test]
    fn non_canonical_pair_is_rejected() {
        // 9 and 15 are odd, bit length 4, and share a factor of 3.
        let bits = encode_fields::<u64, 7, 6>(false, 4, 0, 4, 3, 0).unwrap();
        assert_eq!(Exact::<u64, 7, 6>::from_bits(bits), Err(Error::Invalid));
    }

    #[test]
    fn odd_split_roundtrips() {
        let mut n = 1u128;
        while n < 5000 {
            let (len, mid) = split_odd(n).unwrap();
            assert_eq!(join_odd(len, mid), Some(n));
            n += 2;
        }
    }
}

impl<W: Word, const EXP: u32, const LEN: u32> fmt::Debug for Exact<W, EXP, LEN> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.parts() {
            Ok(parts) if parts.is_zero() => f.write_str("0"),
            Ok(parts) => write!(
                f,
                "{}{}/{} * 2^{}",
                if parts.negative { "-" } else { "" },
                parts.n,
                parts.d,
                parts.e
            ),
            Err(_) => write!(f, "Invalid({:?})", self.bits),
        }
    }
}
