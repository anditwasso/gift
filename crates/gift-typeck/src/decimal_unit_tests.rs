// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `decimal_unit`.

use super::*;

#[test]
fn reject_scale_greater_than_18() {
    let d = Decimal::new(100, 2).expect("scale 2 is valid");
    for (res, scale) in [
        (Decimal::new(1, 19), 19),
        (Decimal::zero(25), 25),
        (d.rescale(19, RoundingMode::HalfEven), 19),
        (Decimal::parse("0.1234567890123456789"), 19),
    ] {
        assert_eq!(res, Err(DecimalError::ScaleOutOfRange { scale, max: 18 }));
    }
    let max_scale = Decimal::parse("0.123456789012345678").expect("scale 18 is valid");
    assert_eq!(max_scale.scale(), 18);
    assert_eq!(max_scale.to_string(), "0.123456789012345678");
}

#[test]
fn overflow_detection_across_operations() {
    let (max, min) = (
        Decimal::new(i128::MAX, 0).expect("valid"),
        Decimal::new(i128::MIN, 0).expect("valid"),
    );
    let (one, two) = (
        Decimal::new(1, 0).expect("valid"),
        Decimal::new(2, 0).expect("valid"),
    );
    let tiny = Decimal::parse("0.01").expect("valid");
    for res in [
        max.checked_add(one),
        min.checked_sub(one),
        min.checked_neg(),
        max.checked_mul(two, RoundingMode::Trunc),
        max.checked_div_to_scale(tiny, 0, RoundingMode::Trunc),
        max.rescale(1, RoundingMode::Trunc),
    ] {
        assert_eq!(res, Err(DecimalError::Overflow));
    }
    let zero = Decimal::zero(2).expect("valid");
    assert_eq!(
        one.checked_div(zero, RoundingMode::HalfEven),
        Err(DecimalError::DivisionByZero)
    );
}

#[test]
fn bankers_rounding_and_all_rounding_modes() {
    const CASES: &[(&str, RoundingMode, &str)] = &[
        ("2.5", RoundingMode::HalfEven, "2"),
        ("3.5", RoundingMode::HalfEven, "4"),
        ("-2.5", RoundingMode::HalfEven, "-2"),
        ("-3.5", RoundingMode::HalfEven, "-4"),
        ("2.5", RoundingMode::HalfUp, "3"),
        ("-2.5", RoundingMode::HalfUp, "-3"),
        ("2.1", RoundingMode::Floor, "2"),
        ("-2.1", RoundingMode::Floor, "-3"),
        ("2.1", RoundingMode::Ceil, "3"),
        ("-2.1", RoundingMode::Ceil, "-2"),
        ("-2.9", RoundingMode::Trunc, "-2"),
    ];
    for &(input, mode, expected) in CASES {
        assert_eq!(
            Decimal::parse(input)
                .unwrap()
                .rescale(0, mode)
                .unwrap()
                .to_string(),
            expected
        );
    }
}

#[test]
fn parse_format_and_arithmetic_exactness() {
    let (a, b) = (
        Decimal::parse("12.34").unwrap(),
        Decimal::parse("5.6").unwrap(),
    );
    assert_eq!(a.checked_add(b).unwrap().to_string(), "17.94");
    assert_eq!(a.checked_sub(b).unwrap().to_string(), "6.74");

    let one = Decimal::parse("1.00").unwrap();
    for (lhs, expected) in [("1.005", "1.00"), ("1.015", "1.02")] {
        assert_eq!(
            Decimal::parse(lhs)
                .unwrap()
                .checked_mul_to_scale(one, 2, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            expected
        );
    }
    let d2 = Decimal::from_i128(2);
    for (num, expected) in [(5, "2"), (7, "4")] {
        assert_eq!(
            Decimal::from_i128(num)
                .checked_div(d2, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            expected
        );
    }
    let neg_zero = Decimal::parse("-0.00").unwrap();
    assert_eq!(neg_zero.mantissa(), 0);
    assert_eq!(neg_zero.to_string(), "0.00");
    assert_eq!(Decimal::parse("-0.05").unwrap().to_string(), "-0.05");
    for bad in ["", ".", "1.2.3", "12a"] {
        assert_eq!(Decimal::parse(bad), Err(DecimalError::InvalidFormat));
    }
}

#[test]
fn dimensional_algebra_mismatch_and_overflow() {
    let (m, s, kg) = (UnitExpr::meter(), UnitExpr::second(), UnitExpr::kilogram());
    for (res, op) in [(m.add(s), "add"), (m.sub(s), "sub")] {
        assert_eq!(
            res,
            Err(UnitError::DimensionMismatch {
                op,
                lhs: Dimension::LENGTH,
                rhs: Dimension::TIME
            })
        );
    }
    assert_eq!(m.add(m), Ok(m));

    let velocity = m.div(s).expect("m / s must succeed");
    assert_eq!(velocity.dimension(), Dimension::new([1, 0, -1, 0, 0, 0, 0]));
    assert_eq!(velocity.to_string(), "m*s^-1");

    let force = kg
        .mul(m)
        .unwrap()
        .div(s.pow(2).expect("s^2"))
        .expect("kg*m/s^2");
    assert_eq!(force.dimension(), Dimension::new([1, 1, -2, 0, 0, 0, 0]));

    let huge = UnitExpr::new(Dimension::new([100, 0, 0, 0, 0, 0, 0]));
    let neg_huge = UnitExpr::new(Dimension::new([-100, 0, 0, 0, 0, 0, 0]));
    for (res, lhs, rhs, op) in [
        (huge.mul(huge), 100, 100, "mul"),
        (huge.pow(2), 100, 2, "pow"),
        (neg_huge.div(huge), -100, 100, "div"),
    ] {
        assert_eq!(
            res,
            Err(UnitError::ExponentOverflow {
                base: SiBase::Length,
                lhs,
                rhs,
                op
            })
        );
    }
}
