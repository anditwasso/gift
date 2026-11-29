// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use gift_numerics::{
    CANONICAL_NAN_BITS, Decimal, DimVec, NEG_ZERO_BITS, NumericError, POS_ZERO_BITS, Qty,
    TotalF64Bits, dim_div, dim_inv, dim_mul, dim_one, transfer_double_entry,
};

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn gate31_decimal_double_entry_conservation() {
    let alice: Decimal<2> = Decimal::from_mantissa(10_000); // 100.00
    let bob: Decimal<2> = Decimal::from_mantissa(5_000); // 50.00
    let amt: Decimal<2> = Decimal::from_mantissa(2_575); // 25.75

    let initial_sum = alice.checked_add(bob).expect("initial sum fits");
    let (alice_after, bob_after) =
        transfer_double_entry(alice, bob, amt).expect("double-entry transfer succeeds");

    assert_eq!(alice_after, Decimal::from_mantissa(74_25));
    assert_eq!(bob_after, Decimal::from_mantissa(75_75));

    let final_sum = alice_after.checked_add(bob_after).expect("final sum fits");
    assert_eq!(initial_sum, final_sum);

    // Multi-hop conservation across 3 accounts
    let charlie: Decimal<2> = Decimal::zero();
    let (bob_after_2, charlie_after) =
        transfer_double_entry(bob_after, charlie, Decimal::from_mantissa(10_50))
            .expect("second transfer succeeds");
    let total_3 = alice_after
        .checked_add(bob_after_2)
        .unwrap()
        .checked_add(charlie_after)
        .unwrap();
    assert_eq!(total_3, initial_sum);

    // Checked overflow & negation bounds
    assert_eq!(
        Decimal::<2>::from_mantissa(i128::MAX).checked_add(Decimal::from_mantissa(1)),
        Err(NumericError::Overflow)
    );
    assert_eq!(
        Decimal::<2>::from_mantissa(i128::MIN).checked_neg(),
        Err(NumericError::Overflow)
    );
    assert_eq!(
        transfer_double_entry(
            Decimal::<2>::from_mantissa(0),
            Decimal::<2>::from_mantissa(i128::MAX),
            Decimal::<2>::from_mantissa(1),
        ),
        Err(NumericError::Overflow)
    );

    // Exact decimal formatting
    assert_eq!(alice_after.to_string(), "74.25");
    assert_eq!(Decimal::<2>::from_mantissa(-5).to_string(), "-0.05");
}

#[test]
fn gate31_total_f64_bits_canonical_zero_nan_and_btreeset_transitivity() {
    // -0.0 == +0.0 canonical equality & hash coherence
    let neg_zero = TotalF64Bits::from_bits(NEG_ZERO_BITS);
    let pos_zero = TotalF64Bits::from_bits(POS_ZERO_BITS);
    let neg_zero_f64 = TotalF64Bits::from_f64(-0.0_f64);
    let pos_zero_f64 = TotalF64Bits::from_f64(0.0_f64);

    assert_eq!(neg_zero, pos_zero);
    assert_eq!(neg_zero_f64, pos_zero_f64);
    assert_eq!(neg_zero.to_bits(), POS_ZERO_BITS);
    assert_eq!(hash_of(&neg_zero), hash_of(&pos_zero));

    // All NaN bit patterns (quiet, signaling, negative, custom payloads) canonicalize identically
    let qnan_pos = TotalF64Bits::from_bits(0x7ff8_0000_0000_0000);
    let qnan_neg = TotalF64Bits::from_bits(0xfff8_0000_0000_0001);
    let snan_pos = TotalF64Bits::from_bits(0x7ff0_0000_0000_0001);
    let snan_neg = TotalF64Bits::from_bits(0xfff0_0000_0000_0001);
    let max_nan = TotalF64Bits::from_bits(0xffff_ffff_ffff_ffff);
    let std_nan = TotalF64Bits::from_f64(f64::NAN);

    let all_nans = [qnan_pos, qnan_neg, snan_pos, snan_neg, max_nan, std_nan];
    for nan in all_nans {
        assert!(nan.is_nan());
        assert_eq!(nan.to_bits(), CANONICAL_NAN_BITS);
        assert_eq!(nan, qnan_pos);
        assert_eq!(hash_of(&nan), hash_of(&qnan_pos));
    }

    // Strict total order & transitivity in BTreeSet
    let neg_inf = TotalF64Bits::from_f64(f64::NEG_INFINITY);
    let neg_big = TotalF64Bits::from_f64(-1.0e300);
    let neg_two = TotalF64Bits::from_f64(-2.0);
    let neg_one = TotalF64Bits::from_f64(-1.0);
    let neg_sub = TotalF64Bits::from_bits(0x8000_0000_0000_0001);
    let pos_sub = TotalF64Bits::from_bits(0x0000_0000_0000_0001);
    let pos_one = TotalF64Bits::from_f64(1.0);
    let pos_two = TotalF64Bits::from_f64(2.0);
    let pos_big = TotalF64Bits::from_f64(1.0e300);
    let pos_inf = TotalF64Bits::from_f64(f64::INFINITY);

    let mut set = BTreeSet::new();
    for v in [
        max_nan, pos_two, neg_zero, neg_inf, pos_inf, snan_neg, pos_sub, neg_one, pos_zero,
        neg_sub, pos_big, neg_big, pos_one, neg_two, qnan_pos,
    ] {
        set.insert(v);
    }

    let expected_order = vec![
        neg_inf, neg_big, neg_two, neg_one, neg_sub, pos_zero, pos_sub, pos_one, pos_two, pos_big,
        pos_inf, qnan_pos,
    ];
    let actual_order: Vec<TotalF64Bits> = set.iter().copied().collect();
    assert_eq!(actual_order, expected_order);

    // Exhaustive reflexivity, antisymmetry, and strict transitivity check
    for (i, a) in actual_order.iter().enumerate() {
        assert_eq!(a.cmp(a), std::cmp::Ordering::Equal);
        for (j, b) in actual_order.iter().enumerate() {
            assert_eq!(a.cmp(b), i.cmp(&j));
            for (k, c) in actual_order.iter().enumerate() {
                if a < b && b < c {
                    assert!(a < c, "transitivity violated for indices ({i}, {j}, {k})");
                }
            }
        }
    }
}

#[test]
fn gate31_dimvec_and_qty_dimensional_safety() {
    // Z^7 abelian group laws on DimVec
    let velocity_dim = dim_div(DimVec::METER, DimVec::SECOND).expect("valid velocity dim");
    assert_eq!(
        velocity_dim,
        DimVec {
            m: 1,
            kg: 0,
            s: -1,
            a: 0,
            k: 0,
            mol: 0,
            cd: 0,
        }
    );
    assert_eq!(dim_mul(velocity_dim, dim_one()), Ok(velocity_dim));
    let inv_velocity_dim = dim_inv(velocity_dim).expect("valid inverse velocity dim");
    assert_eq!(dim_mul(velocity_dim, inv_velocity_dim), Ok(dim_one()));
    assert_eq!(dim_div(velocity_dim, velocity_dim), Ok(dim_one()));

    // Rejects mismatched dimensions on addition: m + s -> Err(DimensionMismatch)
    let distance = Qty::new(100, DimVec::METER);
    let duration = Qty::new(4, DimVec::SECOND);
    assert_eq!(
        distance.checked_add(duration),
        Err(NumericError::DimensionMismatch)
    );

    // Allows same-dimension addition: m + m -> Ok(m)
    let extra_distance = Qty::new(25, DimVec::METER);
    assert_eq!(
        distance.checked_add(extra_distance),
        Ok(Qty::new(125, DimVec::METER))
    );

    // Valid velocity calculation: 100 m / 4 s = 25 m/s
    let velocity = distance.checked_div(duration).expect("valid velocity");
    assert_eq!(velocity, Qty::new(25, velocity_dim));

    // Valid force calculation: 10 kg * (25 m/s / 5 s) = 50 kg*m/s^2
    let accel = velocity
        .checked_div(Qty::new(5, DimVec::SECOND))
        .expect("valid acceleration");
    let force = Qty::new(10, DimVec::KILOGRAM)
        .checked_mul(accel)
        .expect("valid force");
    assert_eq!(
        force,
        Qty::new(
            50,
            DimVec {
                m: 1,
                kg: 1,
                s: -2,
                a: 0,
                k: 0,
                mol: 0,
                cd: 0,
            }
        )
    );

    // Division by zero & exponent overflow checks
    assert_eq!(
        distance.checked_div(Qty::new(0, DimVec::SECOND)),
        Err(NumericError::DivisionByZero)
    );
    let max_m = Qty::new(
        1,
        DimVec {
            m: i8::MAX,
            ..dim_one()
        },
    );
    assert_eq!(
        max_m.checked_mul(Qty::new(1, DimVec::METER)),
        Err(NumericError::Overflow)
    );
}

#[test]
fn total_f64_ieee754_total_order_totality_antisymmetry_transitivity() {
    let neg_inf = TotalF64Bits::from_f64(f64::NEG_INFINITY);
    let neg_max = TotalF64Bits::from_f64(-f64::MAX);
    let neg_one = TotalF64Bits::from_f64(-1.0);
    let neg_min_pos = TotalF64Bits::from_f64(-f64::MIN_POSITIVE);
    let neg_sub_max = TotalF64Bits::from_bits(0x800f_ffff_ffff_ffff);
    let neg_sub_min = TotalF64Bits::from_bits(0x8000_0000_0000_0001);
    let neg_zero = TotalF64Bits::from_f64(-0.0);
    let pos_zero = TotalF64Bits::from_f64(0.0);
    let pos_sub_min = TotalF64Bits::from_bits(0x0000_0000_0000_0001);
    let pos_sub_max = TotalF64Bits::from_bits(0x000f_ffff_ffff_ffff);
    let pos_min_pos = TotalF64Bits::from_f64(f64::MIN_POSITIVE);
    let pos_one = TotalF64Bits::from_f64(1.0);
    let pos_max = TotalF64Bits::from_f64(f64::MAX);
    let pos_inf = TotalF64Bits::from_f64(f64::INFINITY);
    let qnan = TotalF64Bits::from_f64(f64::NAN);
    let snan_neg = TotalF64Bits::from_bits(0xfff0_0000_0000_0001);
    let nan_payload = TotalF64Bits::from_bits(0x7ff8_1234_5678_9abc);

    // Canonical zero and NaN equivalences under TotalF64Bits
    assert_eq!(neg_zero.cmp(&pos_zero), Ordering::Equal);
    assert_eq!(neg_zero, pos_zero);
    assert_eq!(qnan, snan_neg);
    assert_eq!(qnan, nan_payload);

    // Strict canonical chain: -Inf < -1.0 < -subnormal < (-0.0 == +0.0) < +subnormal < 1.0 < +Inf < NaN
    let strict_chain = [
        neg_inf,
        neg_max,
        neg_one,
        neg_min_pos,
        neg_sub_max,
        neg_sub_min,
        pos_zero,
        pos_sub_min,
        pos_sub_max,
        pos_min_pos,
        pos_one,
        pos_max,
        pos_inf,
        qnan,
    ];
    for window in strict_chain.windows(2) {
        assert!(window[0] < window[1]);
        assert!(window[0].order_key() < window[1].order_key());
    }

    // Exhaustive reflexivity, totality, antisymmetry, and transitivity across all special values
    let corpus = [
        neg_inf,
        neg_max,
        neg_one,
        neg_min_pos,
        neg_sub_max,
        neg_sub_min,
        neg_zero,
        pos_zero,
        pos_sub_min,
        pos_sub_max,
        pos_min_pos,
        pos_one,
        pos_max,
        pos_inf,
        qnan,
        snan_neg,
        nan_payload,
    ];
    for &a in &corpus {
        assert_eq!(a.cmp(&a), Ordering::Equal);
        assert_eq!(a.partial_cmp(&a), Some(Ordering::Equal));
        for &b in &corpus {
            let ord_ab = a.cmp(&b);
            let ord_ba = b.cmp(&a);
            assert_eq!(a.partial_cmp(&b), Some(ord_ab));
            assert_eq!(ord_ab, a.order_key().cmp(&b.order_key()));
            assert_eq!(ord_ab, ord_ba.reverse());
            if a <= b && b <= a {
                assert_eq!(a, b);
            }
            for &c in &corpus {
                if a <= b && b <= c {
                    assert!(a <= c);
                }
                if a < b && b < c {
                    assert!(a < c);
                }
            }
        }
    }
}

#[test]
fn total_f64_deterministic_hash_and_btreemap_key_consistency() {
    let neg_inf = TotalF64Bits::from_f64(f64::NEG_INFINITY);
    let neg_one = TotalF64Bits::from_f64(-1.0);
    let neg_sub = TotalF64Bits::from_bits(0x8000_0000_0000_0001);
    let neg_zero = TotalF64Bits::from_bits(NEG_ZERO_BITS);
    let pos_zero = TotalF64Bits::from_bits(POS_ZERO_BITS);
    let pos_sub = TotalF64Bits::from_bits(0x0000_0000_0000_0001);
    let pos_one = TotalF64Bits::from_f64(1.0);
    let pos_inf = TotalF64Bits::from_f64(f64::INFINITY);
    let qnan_pos = TotalF64Bits::from_bits(CANONICAL_NAN_BITS);
    let snan_neg = TotalF64Bits::from_bits(0xfff0_0000_0000_0001);
    let nan_custom = TotalF64Bits::from_bits(0x7ff8_dead_beef_cafe);

    // Canonical zero and distinct NaN bit patterns collapse to identical map keys and hashes
    let mut map_a: BTreeMap<TotalF64Bits, &str> = BTreeMap::new();
    map_a.insert(pos_inf, "pos_inf");
    map_a.insert(neg_zero, "neg_zero_initial");
    map_a.insert(pos_zero, "canonical_zero");
    map_a.insert(neg_inf, "neg_inf");
    map_a.insert(snan_neg, "snan_initial");
    map_a.insert(nan_custom, "canonical_nan");
    map_a.insert(pos_one, "pos_one");
    map_a.insert(neg_sub, "neg_sub");
    map_a.insert(pos_sub, "pos_sub");
    map_a.insert(neg_one, "neg_one");

    assert_eq!(map_a.len(), 8);
    assert_eq!(map_a.get(&neg_zero), Some(&"canonical_zero"));
    assert_eq!(
        map_a.get(&TotalF64Bits::from_f64(-0.0)),
        Some(&"canonical_zero")
    );
    assert_eq!(map_a.get(&pos_zero), Some(&"canonical_zero"));
    assert_eq!(map_a.get(&qnan_pos), Some(&"canonical_nan"));
    assert_eq!(map_a.get(&snan_neg), Some(&"canonical_nan"));
    assert_eq!(
        map_a.get(&TotalF64Bits::from_f64(f64::NAN)),
        Some(&"canonical_nan")
    );

    // Reverse insertion order yields identical deterministic BTreeMap and BTreeSet key order
    let mut map_b: BTreeMap<TotalF64Bits, &str> = BTreeMap::new();
    let mut set_b: BTreeSet<TotalF64Bits> = BTreeSet::new();
    let entries = [
        (neg_one, "neg_one"),
        (pos_sub, "pos_sub"),
        (neg_sub, "neg_sub"),
        (pos_one, "pos_one"),
        (qnan_pos, "canonical_nan"),
        (neg_inf, "neg_inf"),
        (neg_zero, "canonical_zero"),
        (pos_inf, "pos_inf"),
    ];
    for (k, v) in entries {
        map_b.insert(k, v);
        set_b.insert(k);
    }

    let expected_keys = [
        neg_inf, neg_one, neg_sub, pos_zero, pos_sub, pos_one, pos_inf, qnan_pos,
    ];
    let keys_a: Vec<TotalF64Bits> = map_a.keys().copied().collect();
    let keys_b: Vec<TotalF64Bits> = map_b.keys().copied().collect();
    let keys_set: Vec<TotalF64Bits> = set_b.iter().copied().collect();
    assert_eq!(keys_a, expected_keys);
    assert_eq!(keys_b, expected_keys);
    assert_eq!(keys_set, expected_keys);

    // Hash coherence: equal canonical values always produce identical hashes
    let all_values = [
        neg_inf, neg_one, neg_sub, neg_zero, pos_zero, pos_sub, pos_one, pos_inf, qnan_pos,
        snan_neg, nan_custom,
    ];
    for &x in &all_values {
        for &y in &all_values {
            if x == y {
                assert_eq!(hash_of(&x), hash_of(&y));
                assert_eq!(x.to_bits(), y.to_bits());
            }
        }
    }
}
