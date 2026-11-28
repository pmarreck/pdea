use super::*;

fn wide_limits() -> Limits {
    Limits {
        exp_min: -2048,
        exp_max: 2047,
        payload_bits: 101,
    }
}

#[test]
fn known_rationals_and_the_wide_sum_that_does_not_fit() {
    let limits = wide_limits();
    let tenth = from_i128_ratio(1, 10, limits).unwrap();
    assert_eq!(
        tenth,
        Parts {
            negative: false,
            n: 1,
            d: 5,
            e: -1
        }
    );
    let sum = add(&tenth, &from_i128_ratio(1, 5, limits).unwrap(), limits).unwrap();
    assert_eq!(
        sum,
        Parts {
            negative: false,
            n: 3,
            d: 5,
            e: -1
        }
    );
    let huge = Parts {
        negative: false,
        n: 1,
        d: 1,
        e: 200,
    };
    let one = from_i128(1, limits).unwrap();
    assert_eq!(add(&huge, &one, limits), Err(Error::DoesNotFit));
    let doubled = add(&huge, &huge, limits).unwrap();
    assert_eq!(
        doubled,
        Parts {
            negative: false,
            n: 1,
            d: 1,
            e: 201
        }
    );
}

#[test]
fn cancellation_of_a_shared_large_denominator() {
    let limits = wide_limits();
    let p = (1u128 << 70) + 1;
    let low = Parts {
        negative: false,
        n: 1,
        d: p,
        e: 0,
    };
    let high = Parts {
        negative: false,
        n: 1,
        d: p,
        e: 70,
    };
    assert_eq!(
        add(&low, &high, limits).unwrap(),
        from_i128(1, limits).unwrap()
    );
}

#[test]
fn small_components_follow_the_u64_path_and_wide_sums_still_round_trip() {
    let limits = wide_limits();
    let third = from_i128_ratio(1, 3, limits).unwrap();
    let fifth = from_i128_ratio(1, 5, limits).unwrap();
    assert_eq!(
        add(&third, &fifth, limits).unwrap(),
        Parts {
            negative: false,
            n: 1,
            d: 15,
            e: 3
        }
    );
    let neg_third = Parts {
        negative: true,
        ..third
    };
    assert_eq!(
        add(&neg_third, &fifth, limits).unwrap(),
        Parts {
            negative: true,
            n: 1,
            d: 15,
            e: 1
        }
    );
    // (2^63-1) + (2^63-1) does not fit in u64, so the limb path runs.
    // The sum is 2^64-2 = (2^63-1)·2^1.
    let wide_odd = (1u128 << 63) - 1;
    let wide = Parts {
        negative: false,
        n: wide_odd,
        d: 1,
        e: 0,
    };
    assert_eq!(
        add(&wide, &wide, limits).unwrap(),
        Parts {
            negative: false,
            n: wide_odd,
            d: 1,
            e: 1
        }
    );
    let fifty = (1u128 << 50) + 1;
    let wide50 = Parts {
        negative: false,
        n: fifty,
        d: 1,
        e: 0,
    };
    assert_eq!(
        mul(&wide50, &wide50, limits).unwrap(),
        Parts {
            negative: false,
            n: (1u128 << 100) + (1u128 << 51) + 1,
            d: 1,
            e: 0
        }
    );
    assert_eq!(
        div(
            &from_i128(1, limits).unwrap(),
            &from_i128(60, limits).unwrap(),
            limits
        )
        .unwrap(),
        Parts {
            negative: false,
            n: 1,
            d: 15,
            e: -2
        }
    );
    assert_eq!(
        cmp_mag(&third, &fifth).unwrap(),
        core::cmp::Ordering::Greater
    );
}
