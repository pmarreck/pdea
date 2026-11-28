//! Phase-A call ABI for the built exact128 profile.
//!
//! The Elm kernel and this module share one 376-byte scratch. A record is
//! the canonical triple, little-endian, not the packed word. Equal numbers
//! are equal records. The 40-byte record is the same for exact128-e8 and
//! exact128-e12. Version 2 is this layout.

use crate::binary64;
use crate::decimal;
use crate::parts::{self, Error, Limits, Parts};
use crate::total;

pub const ABI_VERSION: i32 = 2;
pub const TEXT_CAP: usize = 256;
pub const RECORD_LEN: usize = 40;
pub const OFF_TEXT: usize = 0;
pub const OFF_A: usize = 256;
pub const OFF_B: usize = 296;
pub const OFF_OUT: usize = 336;
pub const SCRATCH_LEN: usize = 376;

pub const OK: i32 = 0;
pub const ERR_DIV0: i32 = 1;
pub const ERR_FIT: i32 = 2;
pub const ERR_BAD: i32 = 3;
/// A total operation wrote a rounded or saturated record. OUT is valid.
pub const ERR_INEXACT: i32 = 4;
/// The fixed buffer could not hold an intermediate. A defect for this profile.
pub const ERR_INTERNAL: i32 = 5;

const _: () = assert!(OFF_A + RECORD_LEN == OFF_B);
const _: () = assert!(OFF_B + RECORD_LEN == OFF_OUT);
const _: () = assert!(OFF_OUT + RECORD_LEN == SCRATCH_LEN);
const _: () = assert!(TEXT_CAP == OFF_A);

#[derive(Clone, Copy)]
pub enum Op {
    FromDecimal,
    FromRatio,
    Add,
    Sub,
    Mul,
    Div,
    AddTotal,
    SubTotal,
    MulTotal,
    DivTotal,
    Compare,
    ToString,
    FromBinary64,
    ToBinary64,
    Profile,
}

pub fn call(scratch: &mut [u8], op: Op, arg: i32) -> i32 {
    if scratch.len() < SCRATCH_LEN {
        return ERR_INTERNAL;
    }
    let limits = profile_limits();
    let result = match op {
        Op::FromDecimal => from_decimal(scratch, arg, limits),
        Op::FromRatio => from_ratio_out(scratch, limits),
        Op::Add => arith(scratch, limits, parts::add),
        Op::Sub => arith(scratch, limits, parts::sub),
        Op::Mul => arith(scratch, limits, parts::mul),
        Op::Div => arith(scratch, limits, parts::div),
        Op::AddTotal => total_arith(scratch, limits, total::add),
        Op::SubTotal => total_arith(scratch, limits, total::sub),
        Op::MulTotal => total_arith(scratch, limits, total::mul),
        Op::DivTotal => total_arith(scratch, limits, total::div),
        Op::Compare => compare(scratch),
        Op::ToString => to_string(scratch),
        Op::FromBinary64 => from_binary64(scratch, limits),
        Op::ToBinary64 => to_binary64(scratch),
        Op::Profile => write_profile(scratch),
    };
    match result {
        Ok(n) => n,
        Err(err) => {
            let status = status_code(err);
            if matches!(op, Op::ToString) {
                scratch[OFF_TEXT..OFF_TEXT + TEXT_CAP].fill(0xff);
                -status
            } else {
                scratch[OFF_OUT..OFF_OUT + RECORD_LEN].fill(0xff);
                status
            }
        }
    }
}

pub fn probe() -> bool {
    let mut scratch = [0u8; SCRATCH_LEN];
    if !load_decimal(&mut scratch, b"0.1") {
        return false;
    }
    let tenth = snapshot(&scratch);
    if !load_decimal(&mut scratch, b"0.2") {
        return false;
    }
    let fifth = snapshot(&scratch);
    put_record(&mut scratch, OFF_A, &tenth);
    put_record(&mut scratch, OFF_B, &fifth);
    if call(&mut scratch, Op::Add, 0) != OK {
        return false;
    }
    let sum = snapshot(&scratch);
    if !load_decimal(&mut scratch, b"0.3") {
        return false;
    }
    if snapshot(&scratch) != sum {
        return false;
    }
    put_record(&mut scratch, OFF_A, &sum);
    if call(&mut scratch, Op::ToString, 0) != 3 {
        return false;
    }
    &scratch[OFF_TEXT..OFF_TEXT + 3] == b"0.3"
}

fn load_decimal(scratch: &mut [u8; SCRATCH_LEN], text: &[u8]) -> bool {
    scratch[OFF_TEXT..OFF_TEXT + text.len()].copy_from_slice(text);
    call(scratch, Op::FromDecimal, text.len() as i32) == OK
}

fn snapshot(scratch: &[u8]) -> [u8; RECORD_LEN] {
    let mut out = [0u8; RECORD_LEN];
    out.copy_from_slice(&scratch[OFF_OUT..OFF_OUT + RECORD_LEN]);
    out
}

fn put_record(scratch: &mut [u8], at: usize, record: &[u8; RECORD_LEN]) {
    scratch[at..at + RECORD_LEN].copy_from_slice(record);
}

#[inline(never)]
fn from_decimal(scratch: &mut [u8], len: i32, limits: Limits) -> Result<i32, Error> {
    if len < 0 || len > TEXT_CAP as i32 {
        return Err(Error::Invalid);
    }
    let text = &scratch[OFF_TEXT..OFF_TEXT + len as usize];
    let parts = decimal::parse_decimal(text, limits)?;
    write_record(&mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN], &parts);
    Ok(OK)
}

fn from_ratio(scratch: &[u8], limits: Limits) -> Result<Parts, Error> {
    let (negative, n, d, e) = read_fields(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    if d == 0 {
        return Err(Error::DivisionByZero);
    }
    parts::normalize_u128(negative, n, d, e, limits)
}

/// Kept out of [`call`]. Inlining every arm gave that function a 9584-byte
/// Wasm frame, which `pdea_add` paid on the way in.
#[inline(never)]
fn arith(
    scratch: &mut [u8],
    limits: Limits,
    op: fn(&Parts, &Parts, Limits) -> Result<Parts, Error>,
) -> Result<i32, Error> {
    let a = decode_canonical(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    let b = decode_canonical(&scratch[OFF_B..OFF_B + RECORD_LEN])?;
    let parts = op(&a, &b, limits)?;
    write_record(&mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN], &parts);
    Ok(OK)
}

#[inline(never)]
fn total_arith(
    scratch: &mut [u8],
    limits: Limits,
    op: fn(&Parts, &Parts, Limits) -> Result<(Parts, bool), Error>,
) -> Result<i32, Error> {
    let a = decode_canonical(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    let b = decode_canonical(&scratch[OFF_B..OFF_B + RECORD_LEN])?;
    let (parts, exact) = op(&a, &b, limits)?;
    write_record(&mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN], &parts);
    Ok(if exact { OK } else { ERR_INEXACT })
}

#[inline(never)]
fn compare(scratch: &mut [u8]) -> Result<i32, Error> {
    let a = decode_canonical(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    let b = decode_canonical(&scratch[OFF_B..OFF_B + RECORD_LEN])?;
    let order = match parts::cmp_total(&a, &b)? {
        core::cmp::Ordering::Less => -1i32,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    };
    scratch[OFF_OUT..OFF_OUT + RECORD_LEN].fill(0);
    scratch[OFF_OUT..OFF_OUT + 4].copy_from_slice(&order.to_le_bytes());
    Ok(OK)
}

#[inline(never)]
fn to_string(scratch: &mut [u8]) -> Result<i32, Error> {
    let parts = decode_canonical(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    let n = decimal::write_exact(parts, &mut scratch[OFF_TEXT..OFF_TEXT + TEXT_CAP])?;
    scratch[OFF_TEXT + n..OFF_TEXT + TEXT_CAP].fill(0);
    i32::try_from(n).map_err(|_| Error::ScratchExceeded)
}

#[inline(never)]
fn from_binary64(scratch: &mut [u8], limits: Limits) -> Result<i32, Error> {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&scratch[OFF_A..OFF_A + 8]);
    let parts = binary64::from_bits(u64::from_le_bytes(raw), limits)?;
    write_record(&mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN], &parts);
    Ok(OK)
}

#[inline(never)]
fn to_binary64(scratch: &mut [u8]) -> Result<i32, Error> {
    let parts = decode_canonical(&scratch[OFF_A..OFF_A + RECORD_LEN])?;
    let bits = binary64::to_bits(parts)?;
    scratch[OFF_OUT..OFF_OUT + RECORD_LEN].fill(0);
    scratch[OFF_OUT..OFF_OUT + 8].copy_from_slice(&bits.to_le_bytes());
    Ok(OK)
}

#[inline(never)]
fn from_ratio_out(scratch: &mut [u8], limits: Limits) -> Result<i32, Error> {
    let parts = from_ratio(scratch, limits)?;
    write_record(&mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN], &parts);
    Ok(OK)
}

#[cfg(all(feature = "profile-e8", feature = "profile-e12"))]
compile_error!("enable only one of profile-e8 or profile-e12");

#[cfg(not(any(feature = "profile-e8", feature = "profile-e12")))]
compile_error!("enable profile-e8 or profile-e12");

fn selected_layout() -> crate::exact::Layout {
    #[cfg(feature = "profile-e12")]
    {
        return crate::Exact128E12::layout();
    }
    #[cfg(feature = "profile-e8")]
    {
        crate::Exact128E8::layout()
    }
}

pub(crate) fn profile_limits() -> Limits {
    let layout = selected_layout();
    Limits {
        exp_min: layout.exp_min,
        exp_max: layout.exp_max,
        payload_bits: layout.payload_bits,
    }
}

/// Writes the built profile at OUT and returns its exponent width.
/// OUT is 24 bytes: word bits, exponent bits, length bits, payload bits,
/// then `exp_min` and `exp_max` as little-endian i32. A value is portable
/// only between builds that write the same descriptor.
fn write_profile(scratch: &mut [u8]) -> Result<i32, Error> {
    let layout = selected_layout();
    let out = &mut scratch[OFF_OUT..OFF_OUT + RECORD_LEN];
    out.fill(0);
    out[0..4].copy_from_slice(&layout.width.to_le_bytes());
    out[4..8].copy_from_slice(&layout.exp_bits.to_le_bytes());
    out[8..12].copy_from_slice(&layout.len_bits.to_le_bytes());
    out[12..16].copy_from_slice(&layout.payload_bits.to_le_bytes());
    out[16..20].copy_from_slice(&layout.exp_min.to_le_bytes());
    out[20..24].copy_from_slice(&layout.exp_max.to_le_bytes());
    i32::try_from(layout.exp_bits).map_err(|_| Error::ScratchExceeded)
}

fn decode_canonical(bytes: &[u8]) -> Result<Parts, Error> {
    let (negative, n, d, e) = read_fields(bytes)?;
    match parts::normalize_u128(negative, n, d, e, profile_limits()) {
        Ok(norm) if norm.negative == negative && norm.n == n && norm.d == d && norm.e == e => {
            Ok(norm)
        }
        Ok(_) => Err(Error::Invalid),
        Err(Error::DoesNotFit) => Err(Error::Invalid),
        Err(other) => Err(other),
    }
}

fn read_fields(bytes: &[u8]) -> Result<(bool, u128, u128, i32), Error> {
    if bytes.len() != RECORD_LEN {
        return Err(Error::Invalid);
    }
    let sign = u32::from_le_bytes(bytes[36..40].try_into().unwrap());
    let negative = match sign {
        0 => false,
        1 => true,
        _ => return Err(Error::Invalid),
    };
    let n = read_u128(&bytes[0..16]);
    let d = read_u128(&bytes[16..32]);
    let e = i32::from_le_bytes(bytes[32..36].try_into().unwrap());
    Ok((negative, n, d, e))
}

fn write_record(out: &mut [u8], parts: &Parts) {
    out.fill(0);
    write_u128(&mut out[0..16], parts.n);
    write_u128(&mut out[16..32], parts.d);
    out[32..36].copy_from_slice(&parts.e.to_le_bytes());
    let sign: u32 = u32::from(parts.negative);
    out[36..40].copy_from_slice(&sign.to_le_bytes());
}

fn read_u128(bytes: &[u8]) -> u128 {
    let mut value = 0u128;
    for (i, byte) in bytes.iter().enumerate() {
        value |= u128::from(*byte) << (8 * i);
    }
    value
}

fn write_u128(out: &mut [u8], value: u128) {
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = (value >> (8 * i)) as u8;
    }
}

fn status_code(err: Error) -> i32 {
    match err {
        Error::DivisionByZero => ERR_DIV0,
        Error::DoesNotFit => ERR_FIT,
        Error::Invalid => ERR_BAD,
        Error::ScratchExceeded => ERR_INTERNAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(negative: bool, n: u128, d: u128, e: i32) -> [u8; RECORD_LEN] {
        let mut bytes = [0u8; RECORD_LEN];
        write_record(&mut bytes, &Parts { negative, n, d, e });
        bytes
    }

    #[test]
    fn equal_values_are_equal_bytes() {
        let mut scratch = [0u8; SCRATCH_LEN];
        for text in [
            b"0.5".as_slice(),
            b"0.50".as_slice(),
            b"5e-1".as_slice(),
            b"+0.5".as_slice(),
        ] {
            assert!(load_decimal(&mut scratch, text), "{text:?}");
            let got = snapshot(&scratch);
            let mut via_ratio = [0u8; SCRATCH_LEN];
            put_record(&mut via_ratio, OFF_A, &record(false, 1, 2, 0));
            assert_eq!(call(&mut via_ratio, Op::FromRatio, 0), OK);
            assert_eq!(got, snapshot(&via_ratio), "{text:?}");
        }
    }

    #[test]
    fn division_by_zero_and_a_noncanonical_add_are_errors() {
        let mut scratch = [0u8; SCRATCH_LEN];
        put_record(&mut scratch, OFF_A, &record(false, 1, 0, 0));
        assert_eq!(call(&mut scratch, Op::FromRatio, 0), ERR_DIV0);
        assert!(scratch[OFF_OUT..OFF_OUT + RECORD_LEN]
            .iter()
            .all(|b| *b == 0xff));

        put_record(&mut scratch, OFF_A, &record(false, 2, 1, 0));
        put_record(&mut scratch, OFF_B, &record(false, 1, 1, 0));
        assert_eq!(call(&mut scratch, Op::Add, 0), ERR_BAD);
        assert!(scratch[OFF_OUT..OFF_OUT + RECORD_LEN]
            .iter()
            .all(|b| *b == 0xff));
    }

    #[test]
    fn compare_orders_and_binary64_one_round_trips() {
        let mut scratch = [0u8; SCRATCH_LEN];
        assert!(load_decimal(&mut scratch, b"1"));
        let one = snapshot(&scratch);
        put_record(&mut scratch, OFF_A, &one);
        put_record(&mut scratch, OFF_B, &one);
        assert_eq!(call(&mut scratch, Op::Compare, 0), OK);
        assert_eq!(
            i32::from_le_bytes(scratch[OFF_OUT..OFF_OUT + 4].try_into().unwrap()),
            0
        );

        assert!(load_decimal(&mut scratch, b"0.5"));
        let half = snapshot(&scratch);
        put_record(&mut scratch, OFF_A, &half);
        put_record(&mut scratch, OFF_B, &one);
        assert_eq!(call(&mut scratch, Op::Compare, 0), OK);
        assert_eq!(
            i32::from_le_bytes(scratch[OFF_OUT..OFF_OUT + 4].try_into().unwrap()),
            -1
        );

        scratch[OFF_A..OFF_A + 8].copy_from_slice(&0x3ff0_0000_0000_0000u64.to_le_bytes());
        assert_eq!(call(&mut scratch, Op::FromBinary64, 0), OK);
        assert_eq!(snapshot(&scratch), one);
        put_record(&mut scratch, OFF_A, &one);
        assert_eq!(call(&mut scratch, Op::ToBinary64, 0), OK);
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&scratch[OFF_OUT..OFF_OUT + 8]);
        assert_eq!(u64::from_le_bytes(raw), 0x3ff0_0000_0000_0000);
        assert!(scratch[OFF_OUT + 8..OFF_OUT + RECORD_LEN]
            .iter()
            .all(|b| *b == 0));
    }

    #[test]
    fn binary64_edges_follow_the_built_profile_and_text_is_capped() {
        let mut scratch = [0u8; SCRATCH_LEN];
        // Smallest subnormal is 2^-1074. Smallest normal is 2^-1022.
        // exact128-e8 rejects both. exact128-e12 holds both.
        expect_power_of_two(&mut scratch, 1, -1074);
        expect_power_of_two(&mut scratch, 0x0010_0000_0000_0000, -1022);
        assert_eq!(call(&mut scratch, Op::FromDecimal, 257), ERR_BAD);
        assert_eq!(call(&mut scratch, Op::FromDecimal, -1), ERR_BAD);
        assert!(probe());
    }

    fn expect_power_of_two(scratch: &mut [u8; SCRATCH_LEN], bits: u64, exp: i32) {
        scratch.fill(0);
        scratch[OFF_A..OFF_A + 8].copy_from_slice(&bits.to_le_bytes());
        let limits = profile_limits();
        let status = call(scratch, Op::FromBinary64, 0);
        if (limits.exp_min..=limits.exp_max).contains(&exp) {
            assert_eq!(status, OK, "2^{exp}");
            assert_eq!(snapshot(scratch), record(false, 1, 1, exp));
        } else {
            assert_eq!(status, ERR_FIT, "2^{exp}");
            assert!(scratch[OFF_OUT..OFF_OUT + RECORD_LEN]
                .iter()
                .all(|b| *b == 0xff));
        }
    }

    #[test]
    fn profile_descriptor_matches_the_built_layout() {
        let mut scratch = [0u8; SCRATCH_LEN];
        let layout = selected_layout();
        let exp = call(&mut scratch, Op::Profile, 0);
        assert_eq!(exp, i32::try_from(layout.exp_bits).unwrap());
        assert_eq!(
            u32::from_le_bytes(scratch[OFF_OUT..OFF_OUT + 4].try_into().unwrap()),
            layout.width
        );
        assert_eq!(
            u32::from_le_bytes(scratch[OFF_OUT + 4..OFF_OUT + 8].try_into().unwrap()),
            layout.exp_bits
        );
        assert_eq!(
            u32::from_le_bytes(scratch[OFF_OUT + 8..OFF_OUT + 12].try_into().unwrap()),
            layout.len_bits
        );
        assert_eq!(
            u32::from_le_bytes(scratch[OFF_OUT + 12..OFF_OUT + 16].try_into().unwrap()),
            layout.payload_bits
        );
        assert_eq!(
            i32::from_le_bytes(scratch[OFF_OUT + 16..OFF_OUT + 20].try_into().unwrap()),
            layout.exp_min
        );
        assert_eq!(
            i32::from_le_bytes(scratch[OFF_OUT + 20..OFF_OUT + 24].try_into().unwrap()),
            layout.exp_max
        );
    }

    #[test]
    fn total_mul_keeps_a_canonical_record_and_div_zero_does_not() {
        let mut scratch = [0u8; SCRATCH_LEN];
        let pow = record(false, 1, 1, profile_limits().exp_max);
        put_record(&mut scratch, OFF_A, &pow);
        put_record(&mut scratch, OFF_B, &pow);
        assert_eq!(call(&mut scratch, Op::MulTotal, 0), ERR_INEXACT);
        let out = decode_canonical(&scratch[OFF_OUT..OFF_OUT + RECORD_LEN])
            .expect("inexact OUT is canonical");
        assert!(!out.negative);
        assert_ne!(out, Parts::ZERO);

        assert_eq!(call(&mut scratch, Op::Mul, 0), ERR_FIT);
        assert!(scratch[OFF_OUT..OFF_OUT + RECORD_LEN]
            .iter()
            .all(|b| *b == 0xff));

        put_record(&mut scratch, OFF_A, &record(false, 1, 1, 0));
        put_record(&mut scratch, OFF_B, &record(false, 0, 1, 0));
        assert_eq!(call(&mut scratch, Op::DivTotal, 0), ERR_DIV0);
        assert!(scratch[OFF_OUT..OFF_OUT + RECORD_LEN]
            .iter()
            .all(|b| *b == 0xff));
    }
}
