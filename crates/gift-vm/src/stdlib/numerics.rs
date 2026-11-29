// SPDX-License-Identifier: MPL-2.0
//! Pure deterministic numeric VM intrinsics:
//! `std.math`, `std.decimal`, `std.float`, and `std.simd`.

use std::collections::BTreeMap;

use super::{
    CANONICAL_NAN_BITS, EXP_MASK, FRAC_MASK, StdError, StdVal, canonicalize_f64_bits, cmp_to_i128,
    expect_int, expect_record, pow10_i128, rec_bool, rec_int, total_order_key_u64,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoundMode {
    HalfEven,
    Floor,
    Ceil,
    Trunc,
}

fn parse_round_mode(val: Option<&StdVal>, ctx: &str) -> Result<RoundMode, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "HalfEven" => Ok(RoundMode::HalfEven),
            "Floor" => Ok(RoundMode::Floor),
            "Ceil" => Ok(RoundMode::Ceil),
            "Trunc" => Ok(RoundMode::Trunc),
            other => Err(StdError::Trap(format!(
                "std intrinsic `{ctx}` unknown RoundMode `{other}`"
            ))),
        },
        Some(StdVal::Enum { tag, .. }) => match tag {
            0 => Ok(RoundMode::HalfEven),
            1 => Ok(RoundMode::Floor),
            2 => Ok(RoundMode::Ceil),
            3 => Ok(RoundMode::Trunc),
            other => Err(StdError::Trap(format!(
                "std intrinsic `{ctx}` unknown RoundMode tag {other}"
            ))),
        },
        Some(StdVal::Int(n)) => match n {
            0 => Ok(RoundMode::HalfEven),
            1 => Ok(RoundMode::Floor),
            2 => Ok(RoundMode::Ceil),
            3 => Ok(RoundMode::Trunc),
            other => Err(StdError::Trap(format!(
                "std intrinsic `{ctx}` unknown RoundMode index {other}"
            ))),
        },
        other => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected RoundMode, got {other:?}"
        ))),
    }
}

/// Deterministic integer division `num / den` with explicit rounding mode.
/// `den` must be non-zero.
fn div_with_round_mode(
    num: i128,
    den: i128,
    mode: RoundMode,
    ctx: &str,
) -> Result<i128, StdError> {
    if den == 0 {
        return Err(StdError::Trap(format!("{ctx}: division by zero")));
    }
    let quot = num
        .checked_div(den)
        .ok_or_else(|| StdError::Trap(format!("{ctx}: division overflow")))?;
    let rem = num
        .checked_rem(den)
        .ok_or_else(|| StdError::Trap(format!("{ctx}: remainder overflow")))?;
    if rem == 0 {
        return Ok(quot);
    }
    let result_neg = (num < 0) ^ (den < 0);
    match mode {
        RoundMode::Trunc => Ok(quot),
        RoundMode::Floor => {
            if result_neg {
                quot.checked_sub(1)
                    .ok_or_else(|| StdError::Trap(format!("{ctx}: floor underflow")))
            } else {
                Ok(quot)
            }
        }
        RoundMode::Ceil => {
            if !result_neg {
                quot.checked_add(1)
                    .ok_or_else(|| StdError::Trap(format!("{ctx}: ceil overflow")))
            } else {
                Ok(quot)
            }
        }
        RoundMode::HalfEven => {
            let abs_rem = rem.unsigned_abs();
            let abs_den = den.unsigned_abs();
            let twice_rem = abs_rem.saturating_mul(2);
            let round_away = match twice_rem.cmp(&abs_den) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => (quot.unsigned_abs() & 1) == 1,
            };
            if !round_away {
                Ok(quot)
            } else if result_neg {
                quot.checked_sub(1)
                    .ok_or_else(|| StdError::Trap(format!("{ctx}: half-even underflow")))
            } else {
                quot.checked_add(1)
                    .ok_or_else(|| StdError::Trap(format!("{ctx}: half-even overflow")))
            }
        }
    }
}

/// Panic-free decimal rescaling backed by static [`super::POW10_I128`].
pub fn decimal_rescale(unscaled: i128, from_scale: u8, to_scale: u8) -> Result<i128, StdError> {
    if to_scale >= from_scale {
        let diff = usize::from(to_scale - from_scale);
        let factor = pow10_i128(diff).ok_or_else(|| {
            StdError::Trap(format!(
                "std.decimal.rescale: scale delta {diff} exceeds POW10_I128 table"
            ))
        })?;
        unscaled
            .checked_mul(factor)
            .ok_or_else(|| StdError::Trap("std.decimal.rescale: arithmetic overflow".to_string()))
    } else {
        let diff = usize::from(from_scale - to_scale);
        let factor = pow10_i128(diff).ok_or_else(|| {
            StdError::Trap(format!(
                "std.decimal.rescale: scale delta {diff} exceeds POW10_I128 table"
            ))
        })?;
        unscaled
            .checked_div(factor)
            .ok_or_else(|| StdError::Trap("std.decimal.rescale: division overflow".to_string()))
    }
}

fn make_decimal_rec(unscaled: i128, scale: i128) -> StdVal {
    let mut rec = BTreeMap::new();
    rec.insert("unscaled".to_string(), StdVal::Int(unscaled));
    rec.insert("scale".to_string(), StdVal::Int(scale));
    StdVal::Record(rec)
}

fn make_fixed_rec(raw: i128, scale: i128) -> StdVal {
    let mut rec = BTreeMap::new();
    rec.insert("raw".to_string(), StdVal::Int(raw));
    rec.insert("scale".to_string(), StdVal::Int(scale));
    StdVal::Record(rec)
}

fn make_total_f64_rec(bits: u64) -> StdVal {
    let canonical = canonicalize_f64_bits(bits);
    let mut rec = BTreeMap::new();
    rec.insert("bits".to_string(), StdVal::Int(i128::from(canonical)));
    StdVal::Record(rec)
}

fn extract_f64_bits(val: Option<&StdVal>, ctx: &str) -> Result<u64, StdError> {
    let raw_i128 = match val {
        Some(StdVal::Record(rec)) => rec_int(rec, "bits", ctx)?,
        Some(StdVal::Int(v)) => *v,
        other => {
            return Err(StdError::Trap(format!(
                "std intrinsic `{ctx}` expected TotalF64 record or Int bits, got {other:?}"
            )));
        }
    };
    let bits = if raw_i128 < 0 {
        i64::try_from(raw_i128)
            .map(i64::cast_unsigned)
            .map_err(|_| {
                StdError::Trap(format!("{ctx}: float bit pattern {raw_i128} out of 64-bit range"))
            })?
    } else {
        u64::try_from(raw_i128).map_err(|_| {
            StdError::Trap(format!("{ctx}: float bit pattern {raw_i128} out of 64-bit range"))
        })?
    };
    Ok(canonicalize_f64_bits(bits))
}

fn is_f64_nan_bits(bits: u64) -> bool {
    (bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) != 0
}

fn is_f64_inf_bits(bits: u64) -> bool {
    (bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) == 0
}

fn clamp_i32_val(value: i128) -> i128 {
    value.clamp(i128::from(i32::MIN), i128::from(i32::MAX))
}

fn make_lane4_rec(l0: i128, l1: i128, l2: i128, l3: i128) -> StdVal {
    let mut rec = BTreeMap::new();
    rec.insert("l0".to_string(), StdVal::Int(l0));
    rec.insert("l1".to_string(), StdVal::Int(l1));
    rec.insert("l2".to_string(), StdVal::Int(l2));
    rec.insert("l3".to_string(), StdVal::Int(l3));
    StdVal::Record(rec)
}

fn make_lane8_rec(lanes: [i128; 8]) -> StdVal {
    let mut rec = BTreeMap::new();
    for (idx, val) in lanes.iter().enumerate() {
        rec.insert(format!("l{idx}"), StdVal::Int(*val));
    }
    StdVal::Record(rec)
}

fn read_lane8(rec: &BTreeMap<String, StdVal>, ctx: &str) -> Result<[i128; 8], StdError> {
    let mut out = [0_i128; 8];
    for (idx, slot) in out.iter_mut().enumerate() {
        let key = format!("l{idx}");
        *slot = rec_int(rec, &key, ctx)?;
    }
    Ok(out)
}

pub(crate) fn dispatch(module: &str, func: &str, args: &[StdVal]) -> Result<StdVal, StdError> {
    match (module, func) {
        // ---- std.math ----
        ("std.math", "abs_int") => {
            let value = expect_int(args, 0, "std.math.abs_int")?;
            let res = value
                .checked_abs()
                .ok_or_else(|| StdError::Trap("std.math.abs_int: i128::MIN overflow".to_string()))?;
            Ok(StdVal::Int(res))
        }
        ("std.math", "min_int") => {
            let left = expect_int(args, 0, "std.math.min_int")?;
            let right = expect_int(args, 1, "std.math.min_int")?;
            Ok(StdVal::Int(left.min(right)))
        }
        ("std.math", "max_int") => {
            let left = expect_int(args, 0, "std.math.max_int")?;
            let right = expect_int(args, 1, "std.math.max_int")?;
            Ok(StdVal::Int(left.max(right)))
        }
        ("std.math", "clamp_int_bounded") => {
            let value = expect_int(args, 0, "std.math.clamp_int_bounded")?;
            let lo = expect_int(args, 1, "std.math.clamp_int_bounded")?;
            let hi = expect_int(args, 2, "std.math.clamp_int_bounded")?;
            if lo > hi {
                return Err(StdError::Trap(format!(
                    "std.math.clamp_int_bounded: invalid bounds [{lo}, {hi}]"
                )));
            }
            Ok(StdVal::Int(value.clamp(lo, hi)))
        }
        ("std.math", "checked_add") => {
            let left = expect_int(args, 0, "std.math.checked_add")?;
            let right = expect_int(args, 1, "std.math.checked_add")?;
            let min_val = expect_int(args, 2, "std.math.checked_add")?;
            let max_val = expect_int(args, 3, "std.math.checked_add")?;
            if min_val > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_add: invalid bounds [{min_val}, {max_val}]"
                )));
            }
            let sum = left
                .checked_add(right)
                .ok_or_else(|| StdError::Trap("std.math.checked_add: i128 overflow".to_string()))?;
            if sum > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_add: overflow {sum} > {max_val}"
                )));
            }
            if sum < min_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_add: underflow {sum} < {min_val}"
                )));
            }
            Ok(StdVal::Int(sum))
        }
        ("std.math", "checked_sub") => {
            let left = expect_int(args, 0, "std.math.checked_sub")?;
            let right = expect_int(args, 1, "std.math.checked_sub")?;
            let min_val = expect_int(args, 2, "std.math.checked_sub")?;
            let max_val = expect_int(args, 3, "std.math.checked_sub")?;
            if min_val > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_sub: invalid bounds [{min_val}, {max_val}]"
                )));
            }
            let diff = left
                .checked_sub(right)
                .ok_or_else(|| StdError::Trap("std.math.checked_sub: i128 overflow".to_string()))?;
            if diff > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_sub: overflow {diff} > {max_val}"
                )));
            }
            if diff < min_val {
                return Err(StdError::Trap(format!(
                    "std.math.checked_sub: underflow {diff} < {min_val}"
                )));
            }
            Ok(StdVal::Int(diff))
        }
        ("std.math", "saturating_add") => {
            let left = expect_int(args, 0, "std.math.saturating_add")?;
            let right = expect_int(args, 1, "std.math.saturating_add")?;
            let min_val = expect_int(args, 2, "std.math.saturating_add")?;
            let max_val = expect_int(args, 3, "std.math.saturating_add")?;
            if min_val > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.saturating_add: invalid bounds [{min_val}, {max_val}]"
                )));
            }
            let sum = left.saturating_add(right);
            Ok(StdVal::Int(sum.clamp(min_val, max_val)))
        }
        ("std.math", "saturating_sub") => {
            let left = expect_int(args, 0, "std.math.saturating_sub")?;
            let right = expect_int(args, 1, "std.math.saturating_sub")?;
            let min_val = expect_int(args, 2, "std.math.saturating_sub")?;
            let max_val = expect_int(args, 3, "std.math.saturating_sub")?;
            if min_val > max_val {
                return Err(StdError::Trap(format!(
                    "std.math.saturating_sub: invalid bounds [{min_val}, {max_val}]"
                )));
            }
            let diff = left.saturating_sub(right);
            Ok(StdVal::Int(diff.clamp(min_val, max_val)))
        }
        ("std.math", "_pow10_scaled") => {
            let exp = expect_int(args, 0, "std.math._pow10_scaled")?;
            let idx = usize::try_from(exp).map_err(|_| {
                StdError::Trap(format!("std.math._pow10_scaled: negative exponent {exp}"))
            })?;
            let factor = pow10_i128(idx).ok_or_else(|| {
                StdError::Trap(format!(
                    "std.math._pow10_scaled: exponent {exp} exceeds POW10_I128 range"
                ))
            })?;
            Ok(StdVal::Int(factor))
        }
        ("std.math", "fixed_make") => {
            let raw = expect_int(args, 0, "std.math.fixed_make")?;
            let scale = expect_int(args, 1, "std.math.fixed_make")?;
            if !(0..=12).contains(&scale) {
                return Err(StdError::Trap(format!(
                    "std.math.fixed_make: invalid scale {scale} (expected 0..=12)"
                )));
            }
            Ok(make_fixed_rec(raw, scale))
        }
        ("std.math", "fixed_mul_round") => {
            let left = expect_record(args, 0, "std.math.fixed_mul_round")?;
            let right = expect_record(args, 1, "std.math.fixed_mul_round")?;
            let mode = parse_round_mode(args.get(2), "std.math.fixed_mul_round")?;
            let l_raw = rec_int(left, "raw", "std.math.fixed_mul_round")?;
            let l_scale = rec_int(left, "scale", "std.math.fixed_mul_round")?;
            let r_raw = rec_int(right, "raw", "std.math.fixed_mul_round")?;
            let r_scale = rec_int(right, "scale", "std.math.fixed_mul_round")?;
            if l_scale != r_scale {
                return Err(StdError::Trap(format!(
                    "std.math.fixed_mul_round: scale mismatch {l_scale} != {r_scale}"
                )));
            }
            if !(0..=12).contains(&l_scale) {
                return Err(StdError::Trap(format!(
                    "std.math.fixed_mul_round: invalid scale {l_scale}"
                )));
            }
            let scale_idx = usize::try_from(l_scale).map_err(|_| {
                StdError::Trap(format!("std.math.fixed_mul_round: invalid scale {l_scale}"))
            })?;
            let divisor = pow10_i128(scale_idx).ok_or_else(|| {
                StdError::Trap("std.math.fixed_mul_round: scale overflow".to_string())
            })?;
            let prod = l_raw.checked_mul(r_raw).ok_or_else(|| {
                StdError::Trap("std.math.fixed_mul_round: multiplication overflow".to_string())
            })?;
            let rounded = div_with_round_mode(prod, divisor, mode, "std.math.fixed_mul_round")?;
            Ok(make_fixed_rec(rounded, l_scale))
        }
        ("std.math", "fixed_div_round") => {
            let num = expect_record(args, 0, "std.math.fixed_div_round")?;
            let den = expect_record(args, 1, "std.math.fixed_div_round")?;
            let mode = parse_round_mode(args.get(2), "std.math.fixed_div_round")?;
            let n_raw = rec_int(num, "raw", "std.math.fixed_div_round")?;
            let n_scale = rec_int(num, "scale", "std.math.fixed_div_round")?;
            let d_raw = rec_int(den, "raw", "std.math.fixed_div_round")?;
            let d_scale = rec_int(den, "scale", "std.math.fixed_div_round")?;
            if n_scale != d_scale {
                return Err(StdError::Trap(format!(
                    "std.math.fixed_div_round: scale mismatch {n_scale} != {d_scale}"
                )));
            }
            if d_raw == 0 {
                return Err(StdError::Trap(
                    "std.math.fixed_div_round: division by zero".to_string(),
                ));
            }
            if !(0..=12).contains(&n_scale) {
                return Err(StdError::Trap(format!(
                    "std.math.fixed_div_round: invalid scale {n_scale}"
                )));
            }
            let scale_idx = usize::try_from(n_scale).map_err(|_| {
                StdError::Trap(format!("std.math.fixed_div_round: invalid scale {n_scale}"))
            })?;
            let factor = pow10_i128(scale_idx).ok_or_else(|| {
                StdError::Trap("std.math.fixed_div_round: scale overflow".to_string())
            })?;
            let scaled_num = n_raw.checked_mul(factor).ok_or_else(|| {
                StdError::Trap("std.math.fixed_div_round: numerator scale overflow".to_string())
            })?;
            let rounded = div_with_round_mode(scaled_num, d_raw, mode, "std.math.fixed_div_round")?;
            Ok(make_fixed_rec(rounded, n_scale))
        }
        ("std.math", "compare_fixed") => {
            let left = expect_record(args, 0, "std.math.compare_fixed")?;
            let right = expect_record(args, 1, "std.math.compare_fixed")?;
            let l_raw = rec_int(left, "raw", "std.math.compare_fixed")?;
            let l_scale = rec_int(left, "scale", "std.math.compare_fixed")?;
            let r_raw = rec_int(right, "raw", "std.math.compare_fixed")?;
            let r_scale = rec_int(right, "scale", "std.math.compare_fixed")?;
            if l_scale != r_scale {
                return Err(StdError::Trap(format!(
                    "std.math.compare_fixed: scale mismatch {l_scale} != {r_scale}"
                )));
            }
            Ok(StdVal::Int(cmp_to_i128(l_raw.cmp(&r_raw))))
        }

        // ---- std.decimal ----
        ("std.decimal", "decimal_zero") => {
            let scale = expect_int(args, 0, "std.decimal.decimal_zero")?;
            if !(0..=18).contains(&scale) {
                return Err(StdError::Trap(format!(
                    "std.decimal.decimal_zero: invalid scale {scale} (expected 0..=18)"
                )));
            }
            Ok(make_decimal_rec(0, scale))
        }
        ("std.decimal", "decimal_abs") => {
            let d = expect_record(args, 0, "std.decimal.decimal_abs")?;
            let unscaled = rec_int(d, "unscaled", "std.decimal.decimal_abs")?;
            let scale = rec_int(d, "scale", "std.decimal.decimal_abs")?;
            let abs_val = unscaled.checked_abs().ok_or_else(|| {
                StdError::Trap("std.decimal.decimal_abs: i128::MIN overflow".to_string())
            })?;
            Ok(make_decimal_rec(abs_val, scale))
        }
        ("std.decimal", "add_decimal") => {
            let left = expect_record(args, 0, "std.decimal.add_decimal")?;
            let right = expect_record(args, 1, "std.decimal.add_decimal")?;
            let l_u = rec_int(left, "unscaled", "std.decimal.add_decimal")?;
            let l_s = rec_int(left, "scale", "std.decimal.add_decimal")?;
            let r_u = rec_int(right, "unscaled", "std.decimal.add_decimal")?;
            let r_s = rec_int(right, "scale", "std.decimal.add_decimal")?;
            if l_s != r_s {
                return Err(StdError::Trap(format!(
                    "std.decimal.add_decimal: scale mismatch {l_s} != {r_s}"
                )));
            }
            let sum = l_u
                .checked_add(r_u)
                .ok_or_else(|| StdError::Trap("std.decimal.add_decimal: overflow".to_string()))?;
            Ok(make_decimal_rec(sum, l_s))
        }
        ("std.decimal", "sub_decimal") => {
            let left = expect_record(args, 0, "std.decimal.sub_decimal")?;
            let right = expect_record(args, 1, "std.decimal.sub_decimal")?;
            let l_u = rec_int(left, "unscaled", "std.decimal.sub_decimal")?;
            let l_s = rec_int(left, "scale", "std.decimal.sub_decimal")?;
            let r_u = rec_int(right, "unscaled", "std.decimal.sub_decimal")?;
            let r_s = rec_int(right, "scale", "std.decimal.sub_decimal")?;
            if l_s != r_s {
                return Err(StdError::Trap(format!(
                    "std.decimal.sub_decimal: scale mismatch {l_s} != {r_s}"
                )));
            }
            let diff = l_u
                .checked_sub(r_u)
                .ok_or_else(|| StdError::Trap("std.decimal.sub_decimal: overflow".to_string()))?;
            Ok(make_decimal_rec(diff, l_s))
        }
        ("std.decimal", "compare_decimal") => {
            let left = expect_record(args, 0, "std.decimal.compare_decimal")?;
            let right = expect_record(args, 1, "std.decimal.compare_decimal")?;
            let l_u = rec_int(left, "unscaled", "std.decimal.compare_decimal")?;
            let l_s = rec_int(left, "scale", "std.decimal.compare_decimal")?;
            let r_u = rec_int(right, "unscaled", "std.decimal.compare_decimal")?;
            let r_s = rec_int(right, "scale", "std.decimal.compare_decimal")?;
            if l_s != r_s {
                return Err(StdError::Trap(format!(
                    "std.decimal.compare_decimal: scale mismatch {l_s} != {r_s}"
                )));
            }
            Ok(StdVal::Int(cmp_to_i128(l_u.cmp(&r_u))))
        }
        ("std.decimal", "round_decimal") => {
            let val = expect_record(args, 0, "std.decimal.round_decimal")?;
            let mode = parse_round_mode(args.get(1), "std.decimal.round_decimal")?;
            let unscaled = rec_int(val, "unscaled", "std.decimal.round_decimal")?;
            let scale = rec_int(val, "scale", "std.decimal.round_decimal")?;
            if !(0..=18).contains(&scale) {
                return Err(StdError::Trap(format!(
                    "std.decimal.round_decimal: invalid scale {scale}"
                )));
            }
            if scale == 0 {
                return Ok(make_decimal_rec(unscaled, 0));
            }
            let idx = usize::try_from(scale).map_err(|_| {
                StdError::Trap(format!("std.decimal.round_decimal: invalid scale {scale}"))
            })?;
            let factor = pow10_i128(idx).ok_or_else(|| {
                StdError::Trap("std.decimal.round_decimal: scale overflow".to_string())
            })?;
            let whole =
                div_with_round_mode(unscaled, factor, mode, "std.decimal.round_decimal")?;
            let rescaled = whole.checked_mul(factor).ok_or_else(|| {
                StdError::Trap("std.decimal.round_decimal: rescale overflow".to_string())
            })?;
            Ok(make_decimal_rec(rescaled, scale))
        }
        ("std.decimal", "_pow10") => {
            let exp = expect_int(args, 0, "std.decimal._pow10")?;
            let idx = usize::try_from(exp).map_err(|_| {
                StdError::Trap(format!("std.decimal._pow10: negative exponent {exp}"))
            })?;
            let factor = pow10_i128(idx).ok_or_else(|| {
                StdError::Trap(format!(
                    "std.decimal._pow10: exponent {exp} exceeds POW10_I128 range"
                ))
            })?;
            Ok(StdVal::Int(factor))
        }
        ("std.decimal", "rescale") => {
            let unscaled = expect_int(args, 0, "std.decimal.rescale")?;
            let from_s = expect_int(args, 1, "std.decimal.rescale")?;
            let to_s = expect_int(args, 2, "std.decimal.rescale")?;
            let from_u8 = u8::try_from(from_s).map_err(|_| {
                StdError::Trap(format!("std.decimal.rescale: invalid from_scale {from_s}"))
            })?;
            let to_u8 = u8::try_from(to_s).map_err(|_| {
                StdError::Trap(format!("std.decimal.rescale: invalid to_scale {to_s}"))
            })?;
            let res = decimal_rescale(unscaled, from_u8, to_u8)?;
            Ok(StdVal::Int(res))
        }
        ("std.decimal", "mul_round") => {
            let left = expect_record(args, 0, "std.decimal.mul_round")?;
            let right = expect_record(args, 1, "std.decimal.mul_round")?;
            let mode = parse_round_mode(args.get(2), "std.decimal.mul_round")?;
            let l_u = rec_int(left, "unscaled", "std.decimal.mul_round")?;
            let l_s = rec_int(left, "scale", "std.decimal.mul_round")?;
            let r_u = rec_int(right, "unscaled", "std.decimal.mul_round")?;
            let r_s = rec_int(right, "scale", "std.decimal.mul_round")?;
            if l_s != r_s {
                return Err(StdError::Trap(format!(
                    "std.decimal.mul_round: scale mismatch {l_s} != {r_s}"
                )));
            }
            if !(0..=18).contains(&l_s) {
                return Err(StdError::Trap(format!(
                    "std.decimal.mul_round: invalid scale {l_s}"
                )));
            }
            let idx = usize::try_from(l_s).map_err(|_| {
                StdError::Trap(format!("std.decimal.mul_round: invalid scale {l_s}"))
            })?;
            let divisor = pow10_i128(idx).ok_or_else(|| {
                StdError::Trap("std.decimal.mul_round: scale overflow".to_string())
            })?;
            let prod = l_u
                .checked_mul(r_u)
                .ok_or_else(|| StdError::Trap("std.decimal.mul_round: overflow".to_string()))?;
            let rounded = div_with_round_mode(prod, divisor, mode, "std.decimal.mul_round")?;
            Ok(make_decimal_rec(rounded, l_s))
        }
        ("std.decimal", "div_round") => {
            let num = expect_record(args, 0, "std.decimal.div_round")?;
            let den = expect_record(args, 1, "std.decimal.div_round")?;
            let mode = parse_round_mode(args.get(2), "std.decimal.div_round")?;
            let n_u = rec_int(num, "unscaled", "std.decimal.div_round")?;
            let n_s = rec_int(num, "scale", "std.decimal.div_round")?;
            let d_u = rec_int(den, "unscaled", "std.decimal.div_round")?;
            let d_s = rec_int(den, "scale", "std.decimal.div_round")?;
            if n_s != d_s {
                return Err(StdError::Trap(format!(
                    "std.decimal.div_round: scale mismatch {n_s} != {d_s}"
                )));
            }
            if d_u == 0 {
                return Err(StdError::Trap(
                    "std.decimal.div_round: division by zero".to_string(),
                ));
            }
            if !(0..=18).contains(&n_s) {
                return Err(StdError::Trap(format!(
                    "std.decimal.div_round: invalid scale {n_s}"
                )));
            }
            let idx = usize::try_from(n_s).map_err(|_| {
                StdError::Trap(format!("std.decimal.div_round: invalid scale {n_s}"))
            })?;
            let factor = pow10_i128(idx).ok_or_else(|| {
                StdError::Trap("std.decimal.div_round: scale overflow".to_string())
            })?;
            let scaled_num = n_u.checked_mul(factor).ok_or_else(|| {
                StdError::Trap("std.decimal.div_round: numerator scale overflow".to_string())
            })?;
            let rounded = div_with_round_mode(scaled_num, d_u, mode, "std.decimal.div_round")?;
            Ok(make_decimal_rec(rounded, n_s))
        }
        ("std.decimal", "hamilton_split_two") => {
            let total = expect_record(args, 0, "std.decimal.hamilton_split_two")?;
            let w_left = expect_int(args, 1, "std.decimal.hamilton_split_two")?;
            let w_right = expect_int(args, 2, "std.decimal.hamilton_split_two")?;
            let total_u = rec_int(total, "unscaled", "std.decimal.hamilton_split_two")?;
            let scale = rec_int(total, "scale", "std.decimal.hamilton_split_two")?;
            if total_u < 0 {
                return Err(StdError::Trap(format!(
                    "std.decimal.hamilton_split_two: negative amount {total_u}"
                )));
            }
            let w_sum = w_left.checked_add(w_right).ok_or_else(|| {
                StdError::Trap("std.decimal.hamilton_split_two: weight sum overflow".to_string())
            })?;
            if w_left < 0 || w_right < 0 || w_sum <= 0 {
                return Err(StdError::Trap(format!(
                    "std.decimal.hamilton_split_two: invalid weights ({w_left}, {w_right})"
                )));
            }
            let prod = total_u.checked_mul(w_left).ok_or_else(|| {
                StdError::Trap("std.decimal.hamilton_split_two: multiplication overflow".to_string())
            })?;
            let left_raw = prod / w_sum;
            let right_raw = total_u - left_raw;
            let mut pair = BTreeMap::new();
            pair.insert("left".to_string(), make_decimal_rec(left_raw, scale));
            pair.insert("right".to_string(), make_decimal_rec(right_raw, scale));
            Ok(StdVal::Record(pair))
        }

        // ---- std.float ----
        ("std.float", "canonicalize_bits") => {
            let bits = extract_f64_bits(args.first(), "std.float.canonicalize_bits")?;
            Ok(StdVal::Int(i128::from(canonicalize_f64_bits(bits))))
        }
        ("std.float", "from_dec") => {
            let dec = expect_record(args, 0, "std.float.from_dec")?;
            let unscaled = rec_int(dec, "unscaled", "std.float.from_dec")?;
            let scale = rec_int(dec, "scale", "std.float.from_dec")?;
            if !(0..=18).contains(&scale) {
                return Err(StdError::Trap(format!(
                    "std.float.from_dec: invalid scale {scale}"
                )));
            }
            let idx = usize::try_from(scale)
                .map_err(|_| StdError::Trap(format!("std.float.from_dec: invalid scale {scale}")))?;
            let denom = pow10_i128(idx)
                .ok_or_else(|| StdError::Trap("std.float.from_dec: scale overflow".to_string()))?;
            let f = (unscaled as f64) / (denom as f64);
            Ok(make_total_f64_rec(f.to_bits()))
        }
        ("std.float", "total_order_key") => {
            let bits = extract_f64_bits(args.first(), "std.float.total_order_key")?;
            Ok(StdVal::Int(i128::from(total_order_key_u64(bits))))
        }
        ("std.float", "total_cmp") => {
            let l_bits = extract_f64_bits(args.first(), "std.float.total_cmp")?;
            let r_bits = extract_f64_bits(args.get(1), "std.float.total_cmp")?;
            let ord = total_order_key_u64(l_bits).cmp(&total_order_key_u64(r_bits));
            Ok(StdVal::Int(cmp_to_i128(ord)))
        }
        ("std.float", "add") => {
            let l_bits = extract_f64_bits(args.first(), "std.float.add")?;
            let r_bits = extract_f64_bits(args.get(1), "std.float.add")?;
            let res = f64::from_bits(l_bits) + f64::from_bits(r_bits);
            Ok(make_total_f64_rec(res.to_bits()))
        }
        ("std.float", "sub") => {
            let l_bits = extract_f64_bits(args.first(), "std.float.sub")?;
            let r_bits = extract_f64_bits(args.get(1), "std.float.sub")?;
            let res = f64::from_bits(l_bits) - f64::from_bits(r_bits);
            Ok(make_total_f64_rec(res.to_bits()))
        }
        ("std.float", "mul") => {
            let l_bits = extract_f64_bits(args.first(), "std.float.mul")?;
            let r_bits = extract_f64_bits(args.get(1), "std.float.mul")?;
            let res = f64::from_bits(l_bits) * f64::from_bits(r_bits);
            Ok(make_total_f64_rec(res.to_bits()))
        }
        ("std.float", "div") => {
            let l_bits = extract_f64_bits(args.first(), "std.float.div")?;
            let r_bits = extract_f64_bits(args.get(1), "std.float.div")?;
            if r_bits == 0 {
                return Err(StdError::Trap("std.float.div: division by zero".to_string()));
            }
            let res = f64::from_bits(l_bits) / f64::from_bits(r_bits);
            let out_bits = if res.is_nan() {
                CANONICAL_NAN_BITS
            } else {
                canonicalize_f64_bits(res.to_bits())
            };
            Ok(make_total_f64_rec(out_bits))
        }
        ("std.float", "require_finite") => {
            let bits = extract_f64_bits(args.first(), "std.float.require_finite")?;
            let class_rejected = match args.get(1) {
                Some(StdVal::Str(s)) => matches!(
                    s.as_str(),
                    "NegInf" | "PosInf" | "QuietNaN" | "SignalingNaN"
                ),
                Some(StdVal::Enum { tag, .. }) => matches!(tag, 0 | 7 | 8 | 9),
                Some(StdVal::Int(n)) => matches!(n, 0 | 7 | 8 | 9),
                _ => false,
            };
            if class_rejected || is_f64_nan_bits(bits) || is_f64_inf_bits(bits) {
                return Err(StdError::Trap(
                    "std.float.require_finite: non-finite or NaN value rejected".to_string(),
                ));
            }
            Ok(make_total_f64_rec(bits))
        }

        // ---- std.simd ----
        ("std.simd", "clamp_i32") => {
            let value = expect_int(args, 0, "std.simd.clamp_i32")?;
            Ok(StdVal::Int(clamp_i32_val(value)))
        }
        ("std.simd", "splat_i64x4") => {
            let value = expect_int(args, 0, "std.simd.splat_i64x4")?;
            Ok(make_lane4_rec(value, value, value, value))
        }
        ("std.simd", "splat_i32x8") => {
            let value = clamp_i32_val(expect_int(args, 0, "std.simd.splat_i32x8")?);
            Ok(make_lane8_rec([value; 8]))
        }
        ("std.simd", "add_i64x4") => {
            let left = expect_record(args, 0, "std.simd.add_i64x4")?;
            let right = expect_record(args, 1, "std.simd.add_i64x4")?;
            let l0 = rec_int(left, "l0", "std.simd.add_i64x4")?
                .checked_add(rec_int(right, "l0", "std.simd.add_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.add_i64x4: lane 0 overflow".to_string()))?;
            let l1 = rec_int(left, "l1", "std.simd.add_i64x4")?
                .checked_add(rec_int(right, "l1", "std.simd.add_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.add_i64x4: lane 1 overflow".to_string()))?;
            let l2 = rec_int(left, "l2", "std.simd.add_i64x4")?
                .checked_add(rec_int(right, "l2", "std.simd.add_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.add_i64x4: lane 2 overflow".to_string()))?;
            let l3 = rec_int(left, "l3", "std.simd.add_i64x4")?
                .checked_add(rec_int(right, "l3", "std.simd.add_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.add_i64x4: lane 3 overflow".to_string()))?;
            Ok(make_lane4_rec(l0, l1, l2, l3))
        }
        ("std.simd", "mul_i64x4") => {
            let left = expect_record(args, 0, "std.simd.mul_i64x4")?;
            let right = expect_record(args, 1, "std.simd.mul_i64x4")?;
            let l0 = rec_int(left, "l0", "std.simd.mul_i64x4")?
                .checked_mul(rec_int(right, "l0", "std.simd.mul_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.mul_i64x4: lane 0 overflow".to_string()))?;
            let l1 = rec_int(left, "l1", "std.simd.mul_i64x4")?
                .checked_mul(rec_int(right, "l1", "std.simd.mul_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.mul_i64x4: lane 1 overflow".to_string()))?;
            let l2 = rec_int(left, "l2", "std.simd.mul_i64x4")?
                .checked_mul(rec_int(right, "l2", "std.simd.mul_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.mul_i64x4: lane 2 overflow".to_string()))?;
            let l3 = rec_int(left, "l3", "std.simd.mul_i64x4")?
                .checked_mul(rec_int(right, "l3", "std.simd.mul_i64x4")?)
                .ok_or_else(|| StdError::Trap("std.simd.mul_i64x4: lane 3 overflow".to_string()))?;
            Ok(make_lane4_rec(l0, l1, l2, l3))
        }
        ("std.simd", "reduce_sum_i64x4") => {
            let vec = expect_record(args, 0, "std.simd.reduce_sum_i64x4")?;
            let s01 = rec_int(vec, "l0", "std.simd.reduce_sum_i64x4")?
                .checked_add(rec_int(vec, "l1", "std.simd.reduce_sum_i64x4")?)
                .ok_or_else(|| {
                    StdError::Trap("std.simd.reduce_sum_i64x4: pair 0-1 overflow".to_string())
                })?;
            let s23 = rec_int(vec, "l2", "std.simd.reduce_sum_i64x4")?
                .checked_add(rec_int(vec, "l3", "std.simd.reduce_sum_i64x4")?)
                .ok_or_else(|| {
                    StdError::Trap("std.simd.reduce_sum_i64x4: pair 2-3 overflow".to_string())
                })?;
            let total = s01.checked_add(s23).ok_or_else(|| {
                StdError::Trap("std.simd.reduce_sum_i64x4: total overflow".to_string())
            })?;
            Ok(StdVal::Int(total))
        }
        ("std.simd", "lane_select") => {
            let mask = expect_record(args, 0, "std.simd.lane_select")?;
            let on_true = expect_record(args, 1, "std.simd.lane_select")?;
            let on_false = expect_record(args, 2, "std.simd.lane_select")?;
            let l0 = if rec_bool(mask, "m0", "std.simd.lane_select")? {
                rec_int(on_true, "l0", "std.simd.lane_select")?
            } else {
                rec_int(on_false, "l0", "std.simd.lane_select")?
            };
            let l1 = if rec_bool(mask, "m1", "std.simd.lane_select")? {
                rec_int(on_true, "l1", "std.simd.lane_select")?
            } else {
                rec_int(on_false, "l1", "std.simd.lane_select")?
            };
            let l2 = if rec_bool(mask, "m2", "std.simd.lane_select")? {
                rec_int(on_true, "l2", "std.simd.lane_select")?
            } else {
                rec_int(on_false, "l2", "std.simd.lane_select")?
            };
            let l3 = if rec_bool(mask, "m3", "std.simd.lane_select")? {
                rec_int(on_true, "l3", "std.simd.lane_select")?
            } else {
                rec_int(on_false, "l3", "std.simd.lane_select")?
            };
            Ok(make_lane4_rec(l0, l1, l2, l3))
        }
        ("std.simd", "saturating_add_i32x8") => {
            let left = read_lane8(
                expect_record(args, 0, "std.simd.saturating_add_i32x8")?,
                "std.simd.saturating_add_i32x8",
            )?;
            let right = read_lane8(
                expect_record(args, 1, "std.simd.saturating_add_i32x8")?,
                "std.simd.saturating_add_i32x8",
            )?;
            let mut out = [0_i128; 8];
            for (dst, (a, b)) in out.iter_mut().zip(left.iter().zip(right.iter())) {
                *dst = clamp_i32_val(a.saturating_add(*b));
            }
            Ok(make_lane8_rec(out))
        }
        ("std.simd", "extract_lane4") => {
            let vec = expect_record(args, 0, "std.simd.extract_lane4")?;
            let index = expect_int(args, 1, "std.simd.extract_lane4")?;
            let key = match index {
                0 => "l0",
                1 => "l1",
                2 => "l2",
                3 => "l3",
                _ => {
                    return Err(StdError::Trap(format!(
                        "std.simd.extract_lane4: lane index {index} out of bounds (width 4)"
                    )));
                }
            };
            Ok(StdVal::Int(rec_int(vec, key, "std.simd.extract_lane4")?))
        }
        _ => Err(StdError::Unimplemented {
            module: module.to_string(),
            func: func.to_string(),
        }),
    }
}
