use crate::nat::Nat;
use crate::word::Word;
use crate::{Error, Exact, Exact128E12, Exact128E8, Exact64E7, Exact64E8, Parts};
use core::cmp::Ordering;

#[test]
fn selftest_passes() {
    assert_eq!(crate::selftest(), 0);
}

#[test]
fn spec_examples_and_extremes_for_every_candidate() {
    exercise::<u64, 7, 6>();
    exercise::<u64, 8, 6>();
    exercise::<u128, 8, 7>();
    exercise::<u128, 12, 7>();
}

fn exercise<W: Word, const EXP: u32, const LEN: u32>() {
    let layout = Exact::<W, EXP, LEN>::layout();
    assert!(layout.balanced_component_bits < layout.max_component_bits);

    assert_eq!(Exact::<W, EXP, LEN>::from_i128(0).unwrap().parts().unwrap(), Parts::ZERO);
    assert_eq!(Exact::<W, EXP, LEN>::from_ratio_i128(0, -5).unwrap(), Exact::<W, EXP, LEN>::zero());
    assert_eq!(Exact::<W, EXP, LEN>::from_ratio_i128(1, 0), Err(Error::DivisionByZero));
    assert_eq!(Exact::<W, EXP, LEN>::from_ratio_i128(0, 0), Err(Error::DivisionByZero));

    expect::<W, EXP, LEN>(12, 1, false, 3, 1, 2);
    expect::<W, EXP, LEN>(1, 8, false, 1, 1, -3);
    expect::<W, EXP, LEN>(1, 10, false, 1, 5, -1);
    expect::<W, EXP, LEN>(1, 5, false, 1, 5, 0);
    expect::<W, EXP, LEN>(3, 10, false, 3, 5, -1);
    expect::<W, EXP, LEN>(6, 40, false, 3, 5, -2);
    expect::<W, EXP, LEN>(12, 40, false, 3, 5, -1);
    expect::<W, EXP, LEN>(12, -40, true, 3, 5, -1);
    expect::<W, EXP, LEN>(0, 7, false, 0, 1, 0);
    expect::<W, EXP, LEN>(1, 3, false, 1, 3, 0);
    expect::<W, EXP, LEN>(-8, 2, true, 1, 1, 2);

    let third = Exact::<W, EXP, LEN>::from_ratio_i128(1, 3).unwrap();
    let three = Exact::<W, EXP, LEN>::from_i128(3).unwrap();
    assert_eq!(third.mul(three).unwrap(), Exact::<W, EXP, LEN>::from_i128(1).unwrap());
    assert_eq!(third.sub(third).unwrap(), Exact::<W, EXP, LEN>::zero());
    assert_eq!(third.add(Exact::<W, EXP, LEN>::zero()).unwrap(), third);
    assert_eq!(Exact::<W, EXP, LEN>::zero().mul(third).unwrap(), Exact::<W, EXP, LEN>::zero());
    assert_eq!(third.div(Exact::<W, EXP, LEN>::zero()), Err(Error::DivisionByZero));
    assert_eq!(third.neg().unwrap().neg().unwrap(), third);

    let tenth = Exact::<W, EXP, LEN>::from_ratio_i128(1, 10).unwrap();
    let fifth = Exact::<W, EXP, LEN>::from_ratio_i128(1, 5).unwrap();
    assert_eq!(
        tenth.add(fifth).unwrap().parts().unwrap(),
        Parts { negative: false, n: 3, d: 5, e: -1 }
    );

    let step = Exact::<W, EXP, LEN>::from_i128(1).unwrap().div(Exact::<W, EXP, LEN>::from_i128(60).unwrap()).unwrap();
    assert_eq!(step.parts().unwrap(), Parts { negative: false, n: 1, d: 15, e: -2 });

    assert_eq!(
        Exact::<W, EXP, LEN>::try_from_parts(false, 1, 1, layout.exp_max).unwrap().parts().unwrap().e,
        layout.exp_max
    );
    assert_eq!(Exact::<W, EXP, LEN>::try_from_parts(false, 1, 1, layout.exp_max + 1), Err(Error::DoesNotFit));

    let max = Exact::<W, EXP, LEN>::max_value().unwrap();
    let min = Exact::<W, EXP, LEN>::min_positive().unwrap();
    assert_eq!(max.cmp_total(min).unwrap(), Ordering::Greater);
    assert_eq!(min.cmp_total(max).unwrap(), Ordering::Less);
    assert_eq!(max.cmp_total(max).unwrap(), Ordering::Equal);
    assert_eq!(Exact::<W, EXP, LEN>::from_i128(-2).unwrap().cmp_total(Exact::<W, EXP, LEN>::from_i128(-1).unwrap()).unwrap(), Ordering::Less);
    assert_eq!(Exact::<W, EXP, LEN>::from_i128(-1).unwrap().cmp_total(Exact::<W, EXP, LEN>::zero()).unwrap(), Ordering::Less);
    assert_eq!(Exact::<W, EXP, LEN>::zero().cmp_total(Exact::<W, EXP, LEN>::from_i128(1).unwrap()).unwrap(), Ordering::Less);

    let max_parts = max.parts().unwrap();
    assert_eq!(max_parts.n, (1u128 << layout.max_component_bits) - 1);
    assert_eq!(max_parts.d, 1);
    assert_eq!(max_parts.e, layout.exp_max);
    assert!(!max_parts.negative);
    let min_parts = min.parts().unwrap();
    assert_eq!(min_parts.n, 1);
    assert_eq!(min_parts.d, max_parts.n);
    assert_eq!(min_parts.e, layout.exp_min);

    assert_eq!(Exact::<W, EXP, LEN>::from_bits(max.bits()).unwrap(), max);
    assert_eq!(Exact::<W, EXP, LEN>::from_bits(Exact::<W, EXP, LEN>::zero().bits()).unwrap(), Exact::<W, EXP, LEN>::zero());

    let balanced = layout.balanced_component_bits;
    // Same-width pair at the balanced limit: (2^{L-1}+1) and (2^{L-1}+3)
    // are coprime (their difference is 2 and both are odd) and fill the payload.
    let odd = (1u128 << (balanced - 1)) + 1;
    assert!(Exact::<W, EXP, LEN>::try_from_parts(false, odd, odd ^ 0b10, 0).is_ok());
    let too = balanced + 1;
    let left = (1u128 << (too - 1)) + 1;
    let right = left + 2;
    assert_eq!(Exact::<W, EXP, LEN>::try_from_parts(false, left, right, 0), Err(Error::DoesNotFit));

    oracle::<W, EXP, LEN>();
}

fn expect<W: Word, const EXP: u32, const LEN: u32>(
    n: i128,
    d: i128,
    negative: bool,
    cn: u128,
    cd: u128,
    e: i32,
) {
    let got = Exact::<W, EXP, LEN>::from_ratio_i128(n, d).unwrap().parts().unwrap();
    assert_eq!(got, Parts { negative, n: cn, d: cd, e }, "input {n}/{d}");
}

fn oracle<W: Word, const EXP: u32, const LEN: u32>() {
    let mut seed = 0x1234_5678_u64 ^ ((EXP as u64) << 32) ^ LEN as u64;
    for _ in 0..80 {
        let a = rand_ratio(&mut seed);
        let b = rand_ratio(&mut seed);
        let xa = Exact::<W, EXP, LEN>::from_ratio_i128(a.n, a.d).unwrap();
        let xb = Exact::<W, EXP, LEN>::from_ratio_i128(b.n, b.d).unwrap();
        assert_same::<W, EXP, LEN>(xa.add(xb).unwrap(), rat_add(a, b));
        assert_same::<W, EXP, LEN>(xa.sub(xb).unwrap(), rat_sub(a, b));
        assert_same::<W, EXP, LEN>(xa.mul(xb).unwrap(), rat_mul(a, b));
        if b.n != 0 {
            assert_same::<W, EXP, LEN>(xa.div(xb).unwrap(), rat_div(a, b));
        }
        let order = xa.cmp_total(xb).unwrap();
        assert_eq!(order, rat_cmp(a, b));
    }
}

fn assert_same<W: Word, const EXP: u32, const LEN: u32>(value: Exact<W, EXP, LEN>, rat: Rat) {
    let parts = value.parts().unwrap();
    let got = parts_to_rat(parts).expect("oracle domain");
    assert_eq!(got.n, rat.n, "{parts:?} vs {rat:?}");
    assert_eq!(got.d, rat.d);
}

#[test]
fn max_decimal_matches_the_shifted_integer() {
    let mut buf = [0u8; 64];
    let len = Exact64E7::write_max_decimal(&mut buf).unwrap();
    let parsed = parse_decimal(&buf[..len]);
    let expected = Nat::from_u128((1u128 << 46) - 1).shl(63).unwrap();
    assert_eq!(parsed.cmp_nat(&expected), Ordering::Equal);
    assert!(Exact64E8::write_max_decimal(&mut [0u8; 64]).is_some());
    assert!(Exact128E8::write_max_decimal(&mut [0u8; 80]).is_some());
    let mut big = [0u8; 800];
    assert!(Exact128E12::write_max_decimal(&mut big).is_some());
    let mut min_buf = [0u8; 64];
    let min_len = Exact64E7::write_min_fraction(&mut min_buf).unwrap();
    assert_eq!(&min_buf[..min_len], b"2^-64/(2^46-1)");
}

#[test]
fn profile_names_and_field_widths() {
    assert_eq!(Exact64E7::name(), "exact64-e7");
    assert_eq!(Exact64E8::name(), "exact64-e8");
    assert_eq!(Exact128E8::name(), "exact128-e8");
    assert_eq!(Exact128E12::name(), "exact128-e12");
    assert_eq!(Exact64E7::sample_canonical(200, 1).1, 200);

    let e7 = Exact64E7::layout();
    assert_eq!((e7.payload_bits, e7.exp_min, e7.exp_max, e7.max_component_bits, e7.balanced_component_bits), (44, -64, 63, 46, 24));
    let e8 = Exact64E8::layout();
    assert_eq!((e8.payload_bits, e8.exp_min, e8.exp_max, e8.max_component_bits, e8.balanced_component_bits), (43, -128, 127, 45, 23));
    let w8 = Exact128E8::layout();
    assert_eq!((w8.payload_bits, w8.exp_min, w8.exp_max, w8.max_component_bits, w8.balanced_component_bits), (105, -128, 127, 107, 54));
    let w12 = Exact128E12::layout();
    assert_eq!(
        (w12.payload_bits, w12.exp_min, w12.exp_max, w12.max_component_bits, w12.balanced_component_bits),
        (101, -2048, 2047, 103, 52)
    );
}

#[test]
fn signed_minimum_and_a_wide_odd_ratio() {
    // i128::MIN / -1 is +2^127. The 7-bit exponent stops at 63.
    assert_eq!(Exact64E7::from_ratio_i128(i128::MIN, -1), Err(Error::DoesNotFit));
    let as_e8 = Exact64E8::from_ratio_i128(i128::MIN, -1).unwrap().parts().unwrap();
    assert_eq!(as_e8, Parts { negative: false, n: 1, d: 1, e: 127 });
    assert_eq!(Exact128E8::from_ratio_i128(i128::MIN, -1).unwrap().parts().unwrap(), as_e8);
    assert_eq!(Exact128E12::from_ratio_i128(i128::MIN, -1).unwrap().parts().unwrap(), as_e8);

    // (2^32+1)/(2^32-1) is already canonical. Both components are 33 bits,
    // which is past a 64-bit payload and inside a 128-bit payload.
    let n = (1u128 << 32) + 1;
    let d = (1u128 << 32) - 1;
    assert_eq!(Exact64E7::try_from_parts(false, n, d, 0), Err(Error::DoesNotFit));
    assert_eq!(Exact64E8::try_from_parts(false, n, d, 0), Err(Error::DoesNotFit));
    let wide = Exact128E8::try_from_parts(false, n, d, 0).unwrap().parts().unwrap();
    assert_eq!(wide, Parts { negative: false, n, d, e: 0 });
    assert_eq!(Exact128E12::try_from_parts(false, n, d, 0).unwrap().parts().unwrap(), wide);
}

fn parse_decimal(bytes: &[u8]) -> Nat {
    let mut n = Nat::zero();
    for byte in bytes {
        n = n.mul(&Nat::from_u64(10)).unwrap().add(&Nat::from_u64(u64::from(byte - b'0'))).unwrap();
    }
    n
}

#[derive(Clone, Copy, Debug)]
struct Rat {
    n: i128,
    d: i128,
}

fn rand_ratio(seed: &mut u64) -> Rat {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    let n = (*seed as i32 % 401) as i128 - 200;
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    let mut d = (*seed as i32 % 200) as i128 - 100;
    if d == 0 {
        d = 1;
    }
    norm(n, d)
}

fn norm(mut n: i128, mut d: i128) -> Rat {
    if d < 0 {
        n = -n;
        d = -d;
    }
    if n == 0 {
        return Rat { n: 0, d: 1 };
    }
    let g = gcd_i128(n.abs(), d);
    Rat { n: n / g, d: d / g }
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn rat_add(a: Rat, b: Rat) -> Rat {
    norm(a.n * b.d + b.n * a.d, a.d * b.d)
}

fn rat_sub(a: Rat, b: Rat) -> Rat {
    norm(a.n * b.d - b.n * a.d, a.d * b.d)
}

fn rat_mul(a: Rat, b: Rat) -> Rat {
    norm(a.n * b.n, a.d * b.d)
}

fn rat_div(a: Rat, b: Rat) -> Rat {
    norm(a.n * b.d, a.d * b.n)
}

fn rat_cmp(a: Rat, b: Rat) -> Ordering {
    (a.n * b.d).cmp(&(b.n * a.d))
}

fn parts_to_rat(parts: Parts) -> Option<Rat> {
    if parts.e >= 0 {
        let factor = 1i128.checked_shl(parts.e as u32)?;
        let n = i128::try_from(parts.n).ok()?.checked_mul(factor)?;
        let d = i128::try_from(parts.d).ok()?;
        let n = if parts.negative { n.checked_neg()? } else { n };
        Some(norm(n, d))
    } else {
        let factor = 1i128.checked_shl((-parts.e) as u32)?;
        let n = i128::try_from(parts.n).ok()?;
        let d = i128::try_from(parts.d).ok()?.checked_mul(factor)?;
        let n = if parts.negative { n.checked_neg()? } else { n };
        Some(norm(n, d))
    }
}
