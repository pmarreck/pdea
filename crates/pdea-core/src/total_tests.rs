use super::*;
use crate::{Exact128E12, Exact128E8};

fn limits_of_128() -> Limits {
    let layout = Exact128E8::layout();
    Limits {
        exp_min: layout.exp_min,
        exp_max: layout.exp_max,
        payload_bits: layout.payload_bits,
    }
}

fn tiny() -> Limits {
    Limits {
        exp_min: -1,
        exp_max: 1,
        payload_bits: 3,
    }
}

fn fits_limits(n: u128, d: u128, e: i32, limits: Limits) -> bool {
    n % 2 == 1
        && d % 2 == 1
        && parts::gcd_u128(n, d) == 1
        && parts::normalize_u128(false, n, d, e, limits).is_ok()
}

fn brute(target_n: i128, target_d: i128, limits: Limits) -> Parts {
    let max = max_component(limits);
    let mut best: Option<(i128, i128, Parts)> = None;
    for e in limits.exp_min..=limits.exp_max {
        let mut n = 1u128;
        while n <= max {
            let mut d = 1u128;
            while d <= max {
                if fits_limits(n, d, e, limits) {
                    let (cn, cd) = ratio_i128(n, d, e);
                    let mag_n = target_n.unsigned_abs() as i128;
                    let mag_d = target_d.unsigned_abs() as i128;
                    let cross = i128::try_from((mag_n * cd - mag_d * cn).unsigned_abs())
                        .expect("tiny error fits");
                    let better = match best {
                        None => true,
                        Some((old_cross, old_cd, old)) => {
                            let left = cross * old_cd;
                            let right = old_cross * cd;
                            left < right
                                || (left == right
                                    && (cd < old_cd
                                        || (cd == old_cd
                                            && cn.abs() < ratio_i128(old.n, old.d, old.e).0.abs())))
                        }
                    };
                    if better {
                        best = Some((
                            cross,
                            cd,
                            Parts {
                                negative: target_n < 0,
                                n,
                                d,
                                e,
                            },
                        ));
                    }
                }
                d += 2;
            }
            n += 2;
        }
    }
    best.unwrap().2
}

fn wider() -> Limits {
    Limits {
        exp_min: -2,
        exp_max: 2,
        payload_bits: 5,
    }
}

fn ratio_i128(n: u128, d: u128, e: i32) -> (i128, i128) {
    if e >= 0 {
        ((n as i128) << e, d as i128)
    } else {
        (n as i128, (d as i128) << (-e))
    }
}

#[test]
fn tiny_profile_matches_an_enumeration() {
    for n in 1..=40 {
        for d in 1..=40 {
            check_tiny(n, d);
        }
    }
    for (n, d) in [
        (100i128, 1i128),
        (1, 100),
        (1000, 1),
        (1, 1000),
        (-8, 1),
        (22, 7),
    ] {
        check_tiny(n, d);
    }
}

fn check_tiny(n: i128, d: i128) {
    let reduced = parts::reduce_wide(
        n < 0,
        Nat::from_u128(n.unsigned_abs()),
        Nat::from_u128(d.unsigned_abs()),
        0,
    )
    .unwrap();
    let got = settle(reduced, tiny()).unwrap();
    let expect = brute(n, d, tiny());
    assert_eq!(
        (got.0.negative, got.0.n, got.0.d, got.0.e),
        (expect.negative, expect.n, expect.d, expect.e),
        "{n}/{d}"
    );
}

#[test]
fn a_wider_tiny_profile_matches_the_same_enumeration() {
    let limits = wider();
    for n in [1i128, 2, 3, 7, 8, 9, 15, 17, 31, 33, 63, 100, 255, 256] {
        for d in [1i128, 3, 5, 7, 9, 11, 15, 17, 21] {
            let reduced = parts::reduce_wide(
                false,
                Nat::from_u128(n as u128),
                Nat::from_u128(d as u128),
                0,
            )
            .unwrap();
            let got = settle(reduced, limits).unwrap();
            let expect = brute(n, d, limits);
            assert_eq!(
                (got.0.negative, got.0.n, got.0.d, got.0.e),
                (expect.negative, expect.n, expect.d, expect.e),
                "{n}/{d}"
            );
        }
    }
}

#[test]
fn profile_edges_saturate_and_exact_ops_stay_exact() {
    let limits = limits_of_128();
    let third = parts::normalize_u128(false, 1, 3, 0, limits).unwrap();
    let fifth = parts::normalize_u128(false, 1, 5, 0, limits).unwrap();
    let (sum, exact) = add(&third, &fifth, limits).unwrap();
    assert!(exact);
    assert_eq!(sum, parts::add(&third, &fifth, limits).unwrap());

    let max =
        parts::normalize_u128(false, max_component(limits), 1, limits.exp_max, limits).unwrap();
    let (saturated, exact) = add(&max, &max, limits).unwrap();
    assert!(!exact);
    assert_eq!(saturated, max);

    let min =
        parts::normalize_u128(false, 1, max_component(limits), limits.exp_min, limits).unwrap();
    let two = parts::normalize_u128(false, 1, 1, 1, limits).unwrap();
    let (under, exact) = div(&min, &two, limits).unwrap();
    assert!(!exact);
    assert_eq!(under, min);

    let pow = parts::normalize_u128(false, 1, 1, 64, limits).unwrap();
    let (squared, exact) = mul(&pow, &pow, limits).unwrap();
    assert!(!exact);
    let three = parts::normalize_u128(false, 3, 1, 126, limits).unwrap();
    assert!(closer_to_pow2(&squared, &three, 128));
}

#[test]
fn wide_exponent_underflow_is_inexact_and_canonical() {
    for layout in [Exact128E8::layout(), Exact128E12::layout()] {
        let limits = Limits {
            exp_min: layout.exp_min,
            exp_max: layout.exp_max,
            payload_bits: layout.payload_bits,
        };
        let min = canonical(1, max_component(limits), limits.exp_min, limits);
        let max = canonical(max_component(limits), 1, limits.exp_max, limits);
        assert_eq!(parts::mul(&min, &min, limits), Err(Error::DoesNotFit));
        assert_eq!(rounded_mul(&min, &min, limits), min);

        let mut negative_min = min;
        negative_min.negative = true;
        let mut got = rounded_mul(&negative_min, &min, limits);
        assert!(got.negative);
        got.negative = false;
        assert_eq!(got, min);

        assert_eq!(rounded_div(&min, &max, limits), min);
        let lo = canonical(1, 1, limits.exp_min, limits);
        let hi = canonical(1, 1, limits.exp_max, limits);
        assert_eq!(rounded_mul(&lo, &lo, limits), min);
        assert_eq!(rounded_div(&lo, &hi, limits), min);
        let two = canonical(1, 1, 1, limits);
        assert_eq!(rounded_div(&min, &two, limits), min);

        // 2^(exp_min - 1), just below the lowest power of two, still above MIN.
        // The closest pair is the tie between (2^(L-1) - 1) / (2^L - 1) at
        // exp_min and 1 / (2^L - 1) one component-width higher. The smaller
        // absorbed denominator wins, which is the second of those.
        let bits = limits.payload_bits + 2;
        let half = limits.exp_min / 2;
        let low = canonical(1, 1, half, limits);
        let lower = canonical(1, 1, half - 1, limits);
        let expect = canonical(
            1,
            (1u128 << bits) - 1,
            limits.exp_min + bits as i32 - 1,
            limits,
        );
        assert_eq!(parts::mul(&low, &lower, limits), Err(Error::DoesNotFit));
        assert_eq!(rounded_mul(&low, &lower, limits), expect);
    }
}

fn canonical(n: u128, d: u128, e: i32, limits: Limits) -> Parts {
    parts::normalize_u128(false, n, d, e, limits).unwrap()
}

fn rounded_mul(a: &Parts, b: &Parts, limits: Limits) -> Parts {
    let (got, exact) = mul(a, b, limits).unwrap();
    assert!(!exact);
    got
}

fn rounded_div(a: &Parts, b: &Parts, limits: Limits) -> Parts {
    let (got, exact) = div(a, b, limits).unwrap();
    assert!(!exact);
    got
}

fn limits_of(layout: crate::Layout) -> Limits {
    Limits {
        exp_min: layout.exp_min,
        exp_max: layout.exp_max,
        payload_bits: layout.payload_bits,
    }
}

fn must_parts(negative: bool, n: u128, d: u128, e: i32, limits: Limits) -> Parts {
    parts::normalize_u128(negative, n, d, e, limits).expect("case is canonical")
}

fn assert_total(
    op: fn(&Parts, &Parts, Limits) -> Result<(Parts, bool), Error>,
    a: Parts,
    b: Parts,
    limits: Limits,
    negative: bool,
    n: u128,
    d: u128,
    e: i32,
) {
    let (got, exact) = op(&a, &b, limits).unwrap();
    assert!(!exact);
    assert_eq!((got.negative, got.n, got.d, got.e), (negative, n, d, e));
}

/// Records captured from the full exponent scan, then locked so a shorter
/// search cannot drift. These are the totals the Elm bridge timed.
#[test]
fn elm_reported_totals_round_to_the_captured_records() {
    let e8 = limits_of(Exact128E8::layout());
    let e12 = limits_of(Exact128E12::layout());
    let min12 = canonical(1, max_component(e12), e12.exp_min, e12);
    let a = must_parts(false, 977483609, 3861540458357609, -70, e12);
    let b = must_parts(true, 693, 1, 0, e12);
    let c = must_parts(false, 3, 1, 2038, e12);
    let d = must_parts(true, 67108863, 67108865, 7, e12);
    let f = must_parts(true, 4619, 12451, -35, e12);
    let g = must_parts(false, 5577, 79122919649845, -3, e12);
    let h = must_parts(false, 253241341621, 11488531218339, 0, e12);
    assert_total(
        sub,
        a,
        b,
        e8,
        false,
        54905116622385185952325957582865,
        1,
        -96,
    );
    assert_total(add, a, b, e8, true, 4243, 60635839384564138601985386233, 93);
    assert_total(
        sub,
        a,
        b,
        e12,
        false,
        109,
        199385159343256861130073087137,
        100,
    );
    assert_total(add, c, d, e12, false, 3, 1, 2038);
    assert_total(sub, f, min12, e12, true, 4619, 12451, -35);
    assert_total(
        mul,
        g,
        h,
        e12,
        false,
        6496644232361558364903445187647,
        3,
        -143,
    );
}

fn closer_to_pow2(got: &Parts, other: &Parts, exp: i32) -> bool {
    let target = Reduced {
        negative: false,
        n: Nat::from_u64(1),
        d: Nat::from_u64(1),
        e: exp,
    };
    let limits = limits_of_128();
    prefer(&target, *got, *other).unwrap()
        || parts::normalize_u128(false, got.n, got.d, got.e, limits).unwrap() == *other
}
