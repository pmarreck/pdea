//! Decimal parse and display for the phase-A profile.
//!
//! Parsing follows spec section 11: digits become an integer, the decimal
//! point and the scientific exponent become a scale, and `10^scale` is
//! `2^scale * 5^scale`. A huge scale is rejected before any large power is
//! built. Display prefers an exact decimal when the value terminates, then
//! a reduced fraction, then the compact canonical form.

use crate::nat::Nat;
use crate::parts::{self, Error, Limits, Parts};

const POW_LIMIT: u32 = 302;

pub fn parse_decimal(text: &[u8], limits: Limits) -> Result<Parts, Error> {
    if text.is_empty() || text.len() > crate::abi::TEXT_CAP {
        return Err(Error::Invalid);
    }
    let mut i = 0usize;
    let negative = match text[0] {
        b'+' => {
            i = 1;
            false
        }
        b'-' => {
            i = 1;
            true
        }
        _ => false,
    };
    if i >= text.len() {
        return Err(Error::Invalid);
    }

    let ten = Nat::from_u64(10);
    let mut mag = Nat::zero();
    let mut saw_int = false;
    let mut in_frac = false;
    let mut frac_digits: i32 = 0;
    while i < text.len() {
        let b = text[i];
        if b == b'.' {
            if in_frac || !saw_int {
                return Err(Error::Invalid);
            }
            in_frac = true;
            i += 1;
            continue;
        }
        if !b.is_ascii_digit() {
            break;
        }
        saw_int = true;
        if in_frac {
            frac_digits += 1;
        }
        let digit = Nat::from_u64(u64::from(b - b'0'));
        mag = mag
            .mul(&ten)
            .ok_or(Error::ScratchExceeded)?
            .add(&digit)
            .ok_or(Error::ScratchExceeded)?;
        i += 1;
    }
    if !saw_int || (in_frac && frac_digits == 0) {
        return Err(Error::Invalid);
    }

    let mut exp: i32 = 0;
    let mut exp_huge = false;
    if i < text.len() && (text[i] == b'e' || text[i] == b'E') {
        i += 1;
        if i >= text.len() {
            return Err(Error::Invalid);
        }
        let exp_neg = match text[i] {
            b'+' => {
                i += 1;
                false
            }
            b'-' => {
                i += 1;
                true
            }
            _ => false,
        };
        if i >= text.len() || !text[i].is_ascii_digit() {
            return Err(Error::Invalid);
        }
        let mut digits = 0u32;
        let mut val: i32 = 0;
        while i < text.len() && text[i].is_ascii_digit() {
            digits += 1;
            if digits > 9 {
                exp_huge = true;
            } else {
                val = val * 10 + i32::from(text[i] - b'0');
            }
            i += 1;
        }
        if digits == 0 {
            return Err(Error::Invalid);
        }
        exp = if exp_neg { -val } else { val };
    }
    if i != text.len() {
        return Err(Error::Invalid);
    }
    if mag.is_zero() {
        return Ok(Parts::ZERO);
    }
    if exp_huge {
        return Err(Error::DoesNotFit);
    }

    let scale = exp.checked_sub(frac_digits).ok_or(Error::DoesNotFit)?;
    // 5^47 is 110 bits, past both exact128 profiles. A positive scale puts
    // every one of those fives into the odd part of the numerator. A smaller
    // scale that still misses the built profile fails in normalize.
    if scale >= 47 {
        return Err(Error::DoesNotFit);
    }
    // Trailing decimal zeros in the significand can cancel at most one five
    // per digit. Anything beyond that still exceeds the profile.
    let digit_budget = i32::try_from(text.len()).unwrap_or(i32::MAX);
    if scale < 0 && scale.checked_neg().ok_or(Error::DoesNotFit)? > digit_budget.saturating_add(46)
    {
        return Err(Error::DoesNotFit);
    }

    if scale >= 0 {
        let pow = pow5(scale as u32)?;
        let n = mag.mul(&pow).ok_or(Error::ScratchExceeded)?;
        parts::normalize_nat(negative, n, Nat::from_u64(1), scale, limits)
    } else {
        let pow = pow5(scale.unsigned_abs())?;
        parts::normalize_nat(negative, mag, pow, scale, limits)
    }
}

pub fn write_exact(parts: Parts, out: &mut [u8]) -> Result<usize, Error> {
    if parts.is_zero() {
        return write_into(out, b"0").ok_or(Error::DoesNotFit);
    }
    if let Some(n) = try_decimal(parts, out)? {
        return Ok(n);
    }
    if let Some(n) = try_fraction(parts, out)? {
        return Ok(n);
    }
    write_compact(parts, out)
}

fn try_decimal(parts: Parts, out: &mut [u8]) -> Result<Option<usize>, Error> {
    let (num, den) = reduced(parts)?;
    let twos = den.ctz();
    let mut rest = den.shr(twos);
    let five = Nat::from_u64(5);
    let mut fives = 0u32;
    loop {
        let (quot, rem) = rest.div_rem(&five).ok_or(Error::ScratchExceeded)?;
        if !rem.is_zero() {
            break;
        }
        fives += 1;
        rest = quot;
        if rest.is_zero() {
            return Err(Error::ScratchExceeded);
        }
    }
    if !is_one(rest) {
        return Ok(None);
    }
    let scale = twos.max(fives);
    let mut digits = num;
    if scale > fives {
        digits = digits
            .mul(&pow5(scale - fives)?)
            .ok_or(Error::ScratchExceeded)?;
    } else if scale > twos {
        digits = digits.shl(scale - twos).ok_or(Error::ScratchExceeded)?;
    }
    let mut body = [0u8; 512];
    let n = digits.write_decimal(&mut body).ok_or(Error::DoesNotFit)?;
    let mut pointed = [0u8; 520];
    let spelled = place_point(&body[..n], scale, &mut pointed)?;
    Ok(write_signed(out, parts.negative, spelled))
}

fn try_fraction(parts: Parts, out: &mut [u8]) -> Result<Option<usize>, Error> {
    let (num, den) = reduced(parts)?;
    let mut body = [0u8; 520];
    let mut i = num.write_decimal(&mut body).ok_or(Error::DoesNotFit)?;
    if !is_one(den) {
        if i >= body.len() {
            return Ok(None);
        }
        body[i] = b'/';
        i += 1;
        let dlen = den.write_decimal(&mut body[i..]).ok_or(Error::DoesNotFit)?;
        i += dlen;
    }
    Ok(write_signed(out, parts.negative, &body[..i]))
}

fn write_compact(parts: Parts, out: &mut [u8]) -> Result<usize, Error> {
    let mut body = [0u8; 160];
    let mut i = Nat::from_u128(parts.n)
        .write_decimal(&mut body)
        .ok_or(Error::DoesNotFit)?;
    if !(parts.d == 1 && parts.e == 0) {
        if i >= body.len() {
            return Err(Error::DoesNotFit);
        }
        body[i] = b'/';
        i += 1;
        i += Nat::from_u128(parts.d)
            .write_decimal(&mut body[i..])
            .ok_or(Error::DoesNotFit)?;
    }
    if parts.e != 0 {
        if i + 3 > body.len() {
            return Err(Error::DoesNotFit);
        }
        body[i..i + 3].copy_from_slice(b"*2^");
        i += 3;
        if parts.e < 0 {
            if i >= body.len() {
                return Err(Error::DoesNotFit);
            }
            body[i] = b'-';
            i += 1;
        }
        let exp = u64::from(parts.e.unsigned_abs());
        i += Nat::from_u64(exp)
            .write_decimal(&mut body[i..])
            .ok_or(Error::DoesNotFit)?;
    }
    write_signed(out, parts.negative, &body[..i]).ok_or(Error::DoesNotFit)
}

fn reduced(parts: Parts) -> Result<(Nat, Nat), Error> {
    if parts.d == 0 {
        return Err(Error::Invalid);
    }
    let mut num = Nat::from_u128(parts.n);
    let mut den = Nat::from_u128(parts.d);
    let shift = parts.e.unsigned_abs();
    if parts.e >= 0 {
        num = num.shl(shift).ok_or(Error::ScratchExceeded)?;
    } else {
        den = den.shl(shift).ok_or(Error::ScratchExceeded)?;
    }
    Ok((num, den))
}

fn place_point<'a>(digits: &[u8], scale: u32, buf: &'a mut [u8; 520]) -> Result<&'a [u8], Error> {
    if scale == 0 {
        if digits.len() > buf.len() {
            return Err(Error::DoesNotFit);
        }
        buf[..digits.len()].copy_from_slice(digits);
        return Ok(&buf[..digits.len()]);
    }
    let scale = scale as usize;
    if digits.len() > scale {
        let head = digits.len() - scale;
        let width = head + 1 + scale;
        if width > buf.len() {
            return Err(Error::DoesNotFit);
        }
        buf[..head].copy_from_slice(&digits[..head]);
        buf[head] = b'.';
        buf[head + 1..width].copy_from_slice(&digits[head..]);
        Ok(&buf[..width])
    } else {
        let width = 2 + scale;
        if width > buf.len() {
            return Err(Error::DoesNotFit);
        }
        buf[0] = b'0';
        buf[1] = b'.';
        let zeros = scale - digits.len();
        buf[2..2 + zeros].fill(b'0');
        buf[2 + zeros..width].copy_from_slice(digits);
        Ok(&buf[..width])
    }
}

fn write_signed(out: &mut [u8], negative: bool, body: &[u8]) -> Option<usize> {
    let width = body.len() + usize::from(negative);
    if width > out.len() {
        return None;
    }
    let mut i = 0;
    if negative {
        out[0] = b'-';
        i = 1;
    }
    out[i..i + body.len()].copy_from_slice(body);
    Some(width)
}

fn write_into(out: &mut [u8], bytes: &[u8]) -> Option<usize> {
    write_signed(out, false, bytes)
}

fn is_one(n: Nat) -> bool {
    n.to_u128() == Some(1)
}

fn pow5(k: u32) -> Result<Nat, Error> {
    if k > POW_LIMIT {
        return Err(Error::DoesNotFit);
    }
    let mut result = Nat::from_u64(1);
    let mut base = Nat::from_u64(5);
    let mut exp = k;
    while exp > 0 {
        if exp & 1 == 1 {
            result = result.mul(&base).ok_or(Error::ScratchExceeded)?;
        }
        exp >>= 1;
        if exp > 0 {
            base = base.mul(&base).ok_or(Error::ScratchExceeded)?;
        }
    }
    Ok(result)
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

    fn parse(text: &str) -> Result<Parts, Error> {
        parse_decimal(text.as_bytes(), limits())
    }

    fn spell(parts: Parts) -> String {
        let mut buf = [0u8; 256];
        let n = write_exact(parts, &mut buf).unwrap();
        String::from_utf8(buf[..n].to_vec()).unwrap()
    }

    #[test]
    fn decimals_match_the_canonical_triple() {
        assert_eq!(
            parse("0.1").unwrap(),
            Parts {
                negative: false,
                n: 1,
                d: 5,
                e: -1
            }
        );
        // 0.2 = 1/5. The factor of two in the significand moves into the exponent.
        assert_eq!(
            parse("0.2").unwrap(),
            Parts {
                negative: false,
                n: 1,
                d: 5,
                e: 0
            }
        );
        assert_eq!(
            parse("0.3").unwrap(),
            Parts {
                negative: false,
                n: 3,
                d: 5,
                e: -1
            }
        );
        assert_eq!(
            parse("0.5").unwrap(),
            Parts {
                negative: false,
                n: 1,
                d: 1,
                e: -1
            }
        );
        assert_eq!(parse("5e-1").unwrap(), parse("0.50").unwrap());
        assert_eq!(
            parse("+3").unwrap(),
            Parts {
                negative: false,
                n: 3,
                d: 1,
                e: 0
            }
        );
        assert_eq!(parse("-0").unwrap(), Parts::ZERO);
        assert_eq!(parse("0e99").unwrap(), Parts::ZERO);
        assert_eq!(
            parse("12").unwrap(),
            Parts {
                negative: false,
                n: 3,
                d: 1,
                e: 2
            }
        );
        let hundred = parse("1e2").unwrap();
        assert_eq!(
            hundred,
            Parts {
                negative: false,
                n: 25,
                d: 1,
                e: 2
            }
        );
    }

    #[test]
    fn tenth_plus_fifth_is_the_spelling_of_point_three() {
        let a = parse("0.1").unwrap();
        let b = parse("0.2").unwrap();
        let sum = parts::add(&a, &b, limits()).unwrap();
        assert_eq!(sum, parse("0.3").unwrap());
        assert_eq!(spell(sum), "0.3");
    }

    #[test]
    fn powers_of_ten_stop_at_the_profile() {
        let mut pow = 1u128;
        for _ in 0..46 {
            pow *= 5;
        }
        assert_eq!(
            parse("1e46").unwrap(),
            Parts {
                negative: false,
                n: pow,
                d: 1,
                e: 46
            }
        );
        assert_eq!(parse("1e47"), Err(Error::DoesNotFit));
        assert_eq!(
            spell(parse("1e46").unwrap()),
            format!("1{}", "0".repeat(46))
        );
    }

    #[test]
    fn rejects_malformed_text() {
        for text in [
            "", ".", "1.", ".5", "1e", "1e+", "e10", "1.2.3", " 1", "1 ", "0x10", "1/2", "+",
        ] {
            assert_eq!(parse(text), Err(Error::Invalid), "{text}");
        }
    }

    #[test]
    fn fraction_and_integer_spellings() {
        assert_eq!(
            spell(Parts {
                negative: false,
                n: 1,
                d: 3,
                e: 0
            }),
            "1/3"
        );
        assert_eq!(
            spell(Parts {
                negative: true,
                n: 1,
                d: 3,
                e: 0
            }),
            "-1/3"
        );
        assert_eq!(
            spell(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: 3
            }),
            "8"
        );
        assert_eq!(
            spell(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: 10
            }),
            "1024"
        );
        assert_eq!(spell(Parts::ZERO), "0");
        assert_eq!(
            spell(Parts {
                negative: false,
                n: 1,
                d: 1,
                e: -3
            }),
            "0.125"
        );
    }
}
