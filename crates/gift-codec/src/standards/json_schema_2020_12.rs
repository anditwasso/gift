// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! JSON Schema Draft 2020-12 deterministic structural validator and bounded
//! strict JSON parser (zero floating-point non-determinism, exact decimal
//! comparison, bounded depth & error collection).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use crate::protocol_constants::{BUF_CAP_4K, BUF_CAP_64K};

const ERR_SCHEMA_DEPTH_EXCEEDED: &str = "E-CODEC-JSON-SCHEMA-DEPTH-EXCEEDED";
const ERR_SCHEMA_INVALID: &str = "E-CODEC-JSON-SCHEMA-INVALID";
const ERR_JSON_SYNTAX: &str = "E-CODEC-JSON-SYNTAX";
const ERR_JSON_DUPLICATE_KEY: &str = "E-CODEC-JSON-DUPLICATE-KEY";
const ERR_JSON_NUMBER_OVERFLOW: &str = "E-CODEC-JSON-NUMBER-OVERFLOW";

/// Structured error returned by JSON parsing or JSON Schema compilation/validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError {
    pub code: &'static str,
    pub message: String,
}

impl SchemaError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for SchemaError {}

/// Exact normalized decimal number `coeff * 10^(-scale)` with zero IEEE-754 floats.
///
/// Normalization ensures `1.0 == 1` and `0.0 == -0 == 0` per JSON Schema Draft 2020-12
/// numeric equivalence rules.
#[derive(Debug, Clone, Copy, Eq)]
pub struct JsonDecimal {
    coeff: i128,
    scale: u32,
}

impl JsonDecimal {
    /// Creates a normalized [`JsonDecimal`] from an integer.
    #[must_use]
    pub const fn from_int(n: i128) -> Self {
        Self { coeff: n, scale: 0 }
    }

    /// Creates a normalized [`JsonDecimal`] representing `coeff * 10^(-scale)`.
    #[must_use]
    pub fn new(mut coeff: i128, mut scale: u32) -> Self {
        if coeff == 0 {
            return Self { coeff: 0, scale: 0 };
        }
        while scale > 0 && coeff.unsigned_abs().is_multiple_of(10) {
            coeff /= 10;
            scale -= 1;
        }
        Self { coeff, scale }
    }

    /// Returns `true` when this number has zero fractional component (`scale == 0`).
    #[must_use]
    pub const fn is_integer(&self) -> bool {
        self.scale == 0
    }

    #[must_use]
    pub const fn coeff(&self) -> i128 {
        self.coeff
    }

    #[must_use]
    pub const fn scale(&self) -> u32 {
        self.scale
    }

    /// Checks whether `self` is an exact integer multiple of `divisor` (`divisor > 0`).
    #[must_use]
    pub fn is_multiple_of(&self, divisor: &Self) -> bool {
        if divisor.coeff <= 0 {
            return false;
        }
        if self.coeff == 0 {
            return true;
        }
        let target_scale = self.scale.max(divisor.scale);
        let Some(lhs) = scale_i128(self.coeff, target_scale - self.scale) else {
            return false;
        };
        let Some(rhs) = scale_i128(divisor.coeff, target_scale - divisor.scale) else {
            return false;
        };
        if rhs == 0 {
            return false;
        }
        lhs.checked_rem(rhs) == Some(0)
    }
}

fn scale_i128(val: i128, extra_zeros: u32) -> Option<i128> {
    let mut acc = val;
    for _ in 0..extra_zeros {
        acc = acc.checked_mul(10)?;
    }
    Some(acc)
}

impl PartialEq for JsonDecimal {
    fn eq(&self, other: &Self) -> bool {
        self.coeff == other.coeff && self.scale == other.scale
    }
}

impl PartialOrd for JsonDecimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for JsonDecimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self == other {
            return Ordering::Equal;
        }
        match (self.coeff.cmp(&0), other.coeff.cmp(&0)) {
            (Ordering::Less, Ordering::Greater | Ordering::Equal) => return Ordering::Less,
            (Ordering::Greater | Ordering::Equal, Ordering::Less) => return Ordering::Greater,
            (Ordering::Equal, Ordering::Greater) => return Ordering::Less,
            (Ordering::Greater, Ordering::Equal) => return Ordering::Greater,
            _ => {}
        }
        let target_scale = self.scale.max(other.scale);
        if let (Some(a), Some(b)) = (
            scale_i128(self.coeff, target_scale - self.scale),
            scale_i128(other.coeff, target_scale - other.scale),
        ) {
            return a.cmp(&b);
        }
        // Fallback if scaling exceeds i128: compare integer digit counts.
        let a_digits = digit_order_log10(self.coeff.unsigned_abs(), self.scale);
        let b_digits = digit_order_log10(other.coeff.unsigned_abs(), other.scale);
        let abs_ord = a_digits.cmp(&b_digits);
        if self.coeff < 0 {
            abs_ord.reverse()
        } else {
            abs_ord
        }
    }
}

fn digit_order_log10(mut abs_coeff: u128, scale: u32) -> i64 {
    let mut digits = 0i64;
    while abs_coeff >= 10 {
        abs_coeff /= 10;
        digits += 1;
    }
    digits - i64::from(scale)
}

impl fmt::Display for JsonDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.coeff);
        }
        let neg = self.coeff < 0;
        let digits = self.coeff.unsigned_abs().to_string();
        let scale = self.scale as usize;
        if neg {
            f.write_str("-")?;
        }
        if digits.len() <= scale {
            f.write_str("0.")?;
            for _ in 0..(scale - digits.len()) {
                f.write_str("0")?;
            }
            f.write_str(&digits)
        } else {
            let split = digits.len() - scale;
            let (int_part, frac_part) = digits.split_at(split);
            write!(f, "{int_part}.{frac_part}")
        }
    }
}

/// Deterministic JSON value tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(JsonDecimal),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

/// JSON Schema Draft 2020-12 primitive type names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum JsonType {
    Null,
    Boolean,
    Object,
    Array,
    Number,
    String,
    Integer,
}

impl JsonType {
    /// Parses a JSON Schema `type` keyword string.
    pub fn parse(name: &str) -> Result<Self, SchemaError> {
        match name {
            "null" => Ok(Self::Null),
            "boolean" => Ok(Self::Boolean),
            "object" => Ok(Self::Object),
            "array" => Ok(Self::Array),
            "number" => Ok(Self::Number),
            "string" => Ok(Self::String),
            "integer" => Ok(Self::Integer),
            other => Err(SchemaError::new(
                ERR_SCHEMA_INVALID,
                format!("unknown JSON Schema type: {other}"),
            )),
        }
    }

    /// Returns `true` if `val` satisfies this JSON Schema type.
    #[must_use]
    pub fn matches(&self, val: &JsonValue) -> bool {
        match (self, val) {
            (Self::Null, JsonValue::Null) => true,
            (Self::Boolean, JsonValue::Bool(_)) => true,
            (Self::Object, JsonValue::Object(_)) => true,
            (Self::Array, JsonValue::Array(_)) => true,
            (Self::Number, JsonValue::Number(_)) => true,
            (Self::String, JsonValue::String(_)) => true,
            (Self::Integer, JsonValue::Number(d)) => d.is_integer(),
            _ => false,
        }
    }
}

/// Behavior for object properties not matched by `properties`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdditionalProperties {
    Allow(bool),
    Schema(JsonSchema),
}

/// Structural JSON Schema Draft 2020-12 definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsonSchema {
    pub types: Option<Vec<JsonType>>,
    pub required: BTreeSet<String>,
    pub properties: BTreeMap<String, JsonSchema>,
    pub additional_properties: Option<Box<AdditionalProperties>>,
    pub min_properties: Option<usize>,
    pub max_properties: Option<usize>,
    pub items: Option<Box<JsonSchema>>,
    pub prefix_items: Vec<JsonSchema>,
    pub min_items: Option<usize>,
    pub max_items: Option<usize>,
    pub unique_items: bool,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub minimum: Option<JsonDecimal>,
    pub maximum: Option<JsonDecimal>,
    pub exclusive_minimum: Option<JsonDecimal>,
    pub exclusive_maximum: Option<JsonDecimal>,
    pub multiple_of: Option<JsonDecimal>,
    pub enum_values: Option<Vec<JsonValue>>,
    pub const_value: Option<JsonValue>,
    pub all_of: Vec<JsonSchema>,
    pub any_of: Vec<JsonSchema>,
    pub one_of: Vec<JsonSchema>,
    pub not: Option<Box<JsonSchema>>,
}

impl JsonSchema {
    /// Compiles a [`JsonSchema`] from a parsed [`JsonValue`] object (or boolean schema).
    pub fn from_json(val: &JsonValue, max_depth: usize) -> Result<Self, SchemaError> {
        compile_schema_node(val, 0, max_depth)
    }
}

fn compile_schema_node(
    val: &JsonValue,
    depth: usize,
    max_depth: usize,
) -> Result<JsonSchema, SchemaError> {
    if depth > max_depth {
        return Err(SchemaError::new(
            ERR_SCHEMA_DEPTH_EXCEEDED,
            format!("schema nesting depth {depth} exceeds max_depth {max_depth}"),
        ));
    }
    match val {
        JsonValue::Bool(true) => Ok(JsonSchema::default()),
        JsonValue::Bool(false) => Ok(JsonSchema {
            not: Some(Box::new(JsonSchema::default())),
            ..JsonSchema::default()
        }),
        JsonValue::Object(map) => compile_schema_object(map, depth, max_depth),
        _ => Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            "JSON Schema must be a boolean or object",
        )),
    }
}

fn compile_schema_object(
    map: &BTreeMap<String, JsonValue>,
    depth: usize,
    max_depth: usize,
) -> Result<JsonSchema, SchemaError> {
    let mut schema = JsonSchema::default();
    let next_depth = depth + 1;

    if let Some(t_val) = map.get("type") {
        schema.types = Some(parse_type_field(t_val)?);
    }
    if let Some(req_val) = map.get("required") {
        schema.required = parse_string_set(req_val, "required")?;
    }
    if let Some(props_val) = map.get("properties") {
        schema.properties = parse_schema_map(props_val, next_depth, max_depth)?;
    }
    if let Some(add_val) = map.get("additionalProperties") {
        schema.additional_properties = Some(Box::new(match add_val {
            JsonValue::Bool(b) => AdditionalProperties::Allow(*b),
            JsonValue::Object(_) => {
                AdditionalProperties::Schema(compile_schema_node(add_val, next_depth, max_depth)?)
            }
            _ => {
                return Err(SchemaError::new(
                    ERR_SCHEMA_INVALID,
                    "additionalProperties must be boolean or schema object",
                ));
            }
        }));
    }
    schema.min_properties = parse_opt_usize(map.get("minProperties"), "minProperties")?;
    schema.max_properties = parse_opt_usize(map.get("maxProperties"), "maxProperties")?;
    if let Some(items_val) = map.get("items") {
        schema.items = Some(Box::new(compile_schema_node(
            items_val, next_depth, max_depth,
        )?));
    }
    if let Some(pref_val) = map.get("prefixItems") {
        schema.prefix_items = parse_schema_vec(pref_val, next_depth, max_depth, "prefixItems")?;
    }
    schema.min_items = parse_opt_usize(map.get("minItems"), "minItems")?;
    schema.max_items = parse_opt_usize(map.get("maxItems"), "maxItems")?;
    if let Some(u_val) = map.get("uniqueItems") {
        match u_val {
            JsonValue::Bool(b) => schema.unique_items = *b,
            _ => {
                return Err(SchemaError::new(
                    ERR_SCHEMA_INVALID,
                    "uniqueItems must be a boolean",
                ));
            }
        }
    }
    schema.min_length = parse_opt_usize(map.get("minLength"), "minLength")?;
    schema.max_length = parse_opt_usize(map.get("maxLength"), "maxLength")?;
    schema.minimum = parse_opt_decimal(map.get("minimum"), "minimum")?;
    schema.maximum = parse_opt_decimal(map.get("maximum"), "maximum")?;
    schema.exclusive_minimum = parse_opt_decimal(map.get("exclusiveMinimum"), "exclusiveMinimum")?;
    schema.exclusive_maximum = parse_opt_decimal(map.get("exclusiveMaximum"), "exclusiveMaximum")?;
    if let Some(mult) = parse_opt_decimal(map.get("multipleOf"), "multipleOf")? {
        if mult.coeff() <= 0 {
            return Err(SchemaError::new(
                ERR_SCHEMA_INVALID,
                "multipleOf must be strictly positive",
            ));
        }
        schema.multiple_of = Some(mult);
    }
    if let Some(enum_val) = map.get("enum") {
        match enum_val {
            JsonValue::Array(arr) if !arr.is_empty() => schema.enum_values = Some(arr.clone()),
            _ => {
                return Err(SchemaError::new(
                    ERR_SCHEMA_INVALID,
                    "enum must be a non-empty array",
                ));
            }
        }
    }
    if let Some(const_val) = map.get("const") {
        schema.const_value = Some(const_val.clone());
    }
    if let Some(v) = map.get("allOf") {
        schema.all_of = parse_schema_vec(v, next_depth, max_depth, "allOf")?;
    }
    if let Some(v) = map.get("anyOf") {
        schema.any_of = parse_schema_vec(v, next_depth, max_depth, "anyOf")?;
    }
    if let Some(v) = map.get("oneOf") {
        schema.one_of = parse_schema_vec(v, next_depth, max_depth, "oneOf")?;
    }
    if let Some(v) = map.get("not") {
        schema.not = Some(Box::new(compile_schema_node(v, next_depth, max_depth)?));
    }

    Ok(schema)
}

fn parse_type_field(val: &JsonValue) -> Result<Vec<JsonType>, SchemaError> {
    match val {
        JsonValue::String(s) => Ok(vec![JsonType::parse(s)?]),
        JsonValue::Array(arr) if !arr.is_empty() => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let JsonValue::String(s) = item else {
                    return Err(SchemaError::new(
                        ERR_SCHEMA_INVALID,
                        "type array elements must be strings",
                    ));
                };
                out.push(JsonType::parse(s)?);
            }
            Ok(out)
        }
        _ => Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            "type must be a string or non-empty array of strings",
        )),
    }
}

fn parse_string_set(val: &JsonValue, kw: &str) -> Result<BTreeSet<String>, SchemaError> {
    let JsonValue::Array(arr) = val else {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            format!("{kw} must be an array of strings"),
        ));
    };
    let mut set = BTreeSet::new();
    for item in arr {
        let JsonValue::String(s) = item else {
            return Err(SchemaError::new(
                ERR_SCHEMA_INVALID,
                format!("{kw} items must be strings"),
            ));
        };
        if !set.insert(s.clone()) {
            return Err(SchemaError::new(
                ERR_SCHEMA_INVALID,
                format!("{kw} items must be unique"),
            ));
        }
    }
    Ok(set)
}

fn parse_schema_map(
    val: &JsonValue,
    depth: usize,
    max_depth: usize,
) -> Result<BTreeMap<String, JsonSchema>, SchemaError> {
    let JsonValue::Object(map) = val else {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            "properties must be an object",
        ));
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        out.insert(k.clone(), compile_schema_node(v, depth, max_depth)?);
    }
    Ok(out)
}

fn parse_schema_vec(
    val: &JsonValue,
    depth: usize,
    max_depth: usize,
    kw: &str,
) -> Result<Vec<JsonSchema>, SchemaError> {
    let JsonValue::Array(arr) = val else {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            format!("{kw} must be an array of schemas"),
        ));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(compile_schema_node(item, depth, max_depth)?);
    }
    Ok(out)
}

fn parse_opt_usize(val: Option<&JsonValue>, kw: &str) -> Result<Option<usize>, SchemaError> {
    let Some(v) = val else {
        return Ok(None);
    };
    let JsonValue::Number(d) = v else {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            format!("{kw} must be a non-negative integer"),
        ));
    };
    if !d.is_integer() || d.coeff() < 0 {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            format!("{kw} must be a non-negative integer"),
        ));
    }
    usize::try_from(d.coeff())
        .map(Some)
        .map_err(|_| SchemaError::new(ERR_SCHEMA_INVALID, format!("{kw} exceeds usize")))
}

fn parse_opt_decimal(
    val: Option<&JsonValue>,
    kw: &str,
) -> Result<Option<JsonDecimal>, SchemaError> {
    let Some(v) = val else {
        return Ok(None);
    };
    let JsonValue::Number(d) = v else {
        return Err(SchemaError::new(
            ERR_SCHEMA_INVALID,
            format!("{kw} must be a number"),
        ));
    };
    Ok(Some(*d))
}

/// Hard safety limits for JSON Schema Draft 2020-12 structural validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationLimits {
    pub max_depth: usize,
    pub max_errors: usize,
}

impl Default for ValidationLimits {
    fn default() -> Self {
        Self {
            max_depth: 64,
            max_errors: BUF_CAP_4K,
        }
    }
}

/// A single structural validation violation produced against an instance path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaViolation {
    pub instance_path: String,
    pub keyword: &'static str,
    pub message: String,
}

struct ValidationCtx<'a> {
    limits: ValidationLimits,
    violations: Vec<SchemaViolation>,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> ValidationCtx<'a> {
    fn push(&mut self, path: &str, keyword: &'static str, message: impl Into<String>) {
        if self.violations.len() < self.limits.max_errors {
            self.violations.push(SchemaViolation {
                instance_path: path.to_string(),
                keyword,
                message: message.into(),
            });
        }
    }
}

/// Validates `instance` against `schema` under bounded nesting depth and error count.
pub fn validate_schema(
    schema: &JsonSchema,
    instance: &JsonValue,
    limits: &ValidationLimits,
) -> Result<Vec<SchemaViolation>, SchemaError> {
    let mut ctx = ValidationCtx {
        limits: *limits,
        violations: Vec::new(),
        _marker: std::marker::PhantomData,
    };
    validate_node(schema, instance, "", 0, &mut ctx)?;
    Ok(ctx.violations)
}

/// Convenience helper returning `Ok(true)` iff `validate_schema` finds zero violations.
pub fn is_valid(
    schema: &JsonSchema,
    instance: &JsonValue,
    limits: &ValidationLimits,
) -> Result<bool, SchemaError> {
    let violations = validate_schema(schema, instance, limits)?;
    Ok(violations.is_empty())
}

fn validate_node(
    schema: &JsonSchema,
    instance: &JsonValue,
    path: &str,
    depth: usize,
    ctx: &mut ValidationCtx<'_>,
) -> Result<(), SchemaError> {
    if depth > ctx.limits.max_depth {
        return Err(SchemaError::new(
            ERR_SCHEMA_DEPTH_EXCEEDED,
            format!(
                "validation depth {depth} exceeds max_depth {}",
                ctx.limits.max_depth
            ),
        ));
    }

    if let Some(allowed) = &schema.types
        && !allowed.iter().any(|t| t.matches(instance))
    {
        ctx.push(path, "type", "instance does not match allowed schema type");
    }

    if let Some(expected) = &schema.const_value
        && instance != expected
    {
        ctx.push(path, "const", "instance does not equal const value");
    }

    if let Some(variants) = &schema.enum_values
        && !variants.iter().any(|v| v == instance)
    {
        ctx.push(path, "enum", "instance is not in enum set");
    }

    match instance {
        JsonValue::String(s) => validate_string(schema, s, path, ctx),
        JsonValue::Number(d) => validate_number(schema, *d, path, ctx),
        JsonValue::Array(arr) => validate_array(schema, arr, path, depth, ctx)?,
        JsonValue::Object(obj) => validate_object(schema, obj, path, depth, ctx)?,
        JsonValue::Null | JsonValue::Bool(_) => {}
    }

    validate_combinators(schema, instance, path, depth, ctx)
}

fn validate_string(schema: &JsonSchema, s: &str, path: &str, ctx: &mut ValidationCtx<'_>) {
    if schema.min_length.is_none() && schema.max_length.is_none() {
        return;
    }
    let char_len = s.chars().count();
    if let Some(min_len) = schema.min_length
        && char_len < min_len
    {
        ctx.push(
            path,
            "minLength",
            format!("string length {char_len} < minLength {min_len}"),
        );
    }
    if let Some(max_len) = schema.max_length
        && char_len > max_len
    {
        ctx.push(
            path,
            "maxLength",
            format!("string length {char_len} > maxLength {max_len}"),
        );
    }
}

fn validate_number(schema: &JsonSchema, n: JsonDecimal, path: &str, ctx: &mut ValidationCtx<'_>) {
    if let Some(min) = schema.minimum
        && n < min
    {
        ctx.push(path, "minimum", format!("number {n} < minimum {min}"));
    }
    if let Some(max) = schema.maximum
        && n > max
    {
        ctx.push(path, "maximum", format!("number {n} > maximum {max}"));
    }
    if let Some(ex_min) = schema.exclusive_minimum
        && n <= ex_min
    {
        ctx.push(
            path,
            "exclusiveMinimum",
            format!("number {n} <= exclusiveMinimum {ex_min}"),
        );
    }
    if let Some(ex_max) = schema.exclusive_maximum
        && n >= ex_max
    {
        ctx.push(
            path,
            "exclusiveMaximum",
            format!("number {n} >= exclusiveMaximum {ex_max}"),
        );
    }
    if let Some(mult) = schema.multiple_of
        && !n.is_multiple_of(&mult)
    {
        ctx.push(
            path,
            "multipleOf",
            format!("number {n} is not a multiple of {mult}"),
        );
    }
}

fn validate_array(
    schema: &JsonSchema,
    arr: &[JsonValue],
    path: &str,
    depth: usize,
    ctx: &mut ValidationCtx<'_>,
) -> Result<(), SchemaError> {
    if let Some(min_items) = schema.min_items
        && arr.len() < min_items
    {
        ctx.push(
            path,
            "minItems",
            format!("array length {} < minItems {min_items}", arr.len()),
        );
    }
    if let Some(max_items) = schema.max_items
        && arr.len() > max_items
    {
        ctx.push(
            path,
            "maxItems",
            format!("array length {} > maxItems {max_items}", arr.len()),
        );
    }
    if schema.unique_items {
        for (i, left) in arr.iter().enumerate() {
            if let Some(tail) = arr.get(i + 1..)
                && tail.iter().any(|right| right == left)
            {
                ctx.push(path, "uniqueItems", "array contains duplicate items");
                break;
            }
        }
    }

    let next_depth = depth + 1;
    for (idx, item) in arr.iter().enumerate() {
        let item_path = format!("{path}/{idx}");
        if let Some(pref_schema) = schema.prefix_items.get(idx) {
            validate_node(pref_schema, item, &item_path, next_depth, ctx)?;
        } else if let Some(items_schema) = &schema.items {
            validate_node(items_schema, item, &item_path, next_depth, ctx)?;
        }
    }
    Ok(())
}

fn validate_object(
    schema: &JsonSchema,
    obj: &BTreeMap<String, JsonValue>,
    path: &str,
    depth: usize,
    ctx: &mut ValidationCtx<'_>,
) -> Result<(), SchemaError> {
    for req_key in &schema.required {
        if !obj.contains_key(req_key) {
            ctx.push(
                path,
                "required",
                format!("missing required property '{req_key}'"),
            );
        }
    }
    if let Some(min_props) = schema.min_properties
        && obj.len() < min_props
    {
        ctx.push(
            path,
            "minProperties",
            format!(
                "object property count {} < minProperties {min_props}",
                obj.len()
            ),
        );
    }
    if let Some(max_props) = schema.max_properties
        && obj.len() > max_props
    {
        ctx.push(
            path,
            "maxProperties",
            format!(
                "object property count {} > maxProperties {max_props}",
                obj.len()
            ),
        );
    }

    let next_depth = depth + 1;
    for (key, val) in obj {
        let escaped = escape_json_pointer_token(key);
        let child_path = format!("{path}/{escaped}");
        if let Some(prop_schema) = schema.properties.get(key) {
            validate_node(prop_schema, val, &child_path, next_depth, ctx)?;
        } else if let Some(add) = &schema.additional_properties {
            match add.as_ref() {
                AdditionalProperties::Allow(true) => {}
                AdditionalProperties::Allow(false) => {
                    ctx.push(
                        &child_path,
                        "additionalProperties",
                        format!("unexpected additional property '{key}'"),
                    );
                }
                AdditionalProperties::Schema(add_schema) => {
                    validate_node(add_schema, val, &child_path, next_depth, ctx)?;
                }
            }
        }
    }
    Ok(())
}

fn validate_combinators(
    schema: &JsonSchema,
    instance: &JsonValue,
    path: &str,
    depth: usize,
    ctx: &mut ValidationCtx<'_>,
) -> Result<(), SchemaError> {
    let next_depth = depth + 1;
    for sub in &schema.all_of {
        validate_node(sub, instance, path, next_depth, ctx)?;
    }

    if !schema.any_of.is_empty() {
        let mut matched = false;
        for sub in &schema.any_of {
            let mut sub_ctx = ValidationCtx {
                limits: ValidationLimits {
                    max_depth: ctx.limits.max_depth,
                    max_errors: 1,
                },
                violations: Vec::new(),
                _marker: std::marker::PhantomData,
            };
            validate_node(sub, instance, path, next_depth, &mut sub_ctx)?;
            if sub_ctx.violations.is_empty() {
                matched = true;
                break;
            }
        }
        if !matched {
            ctx.push(path, "anyOf", "instance failed all anyOf subschemas");
        }
    }

    if !schema.one_of.is_empty() {
        let mut match_count = 0usize;
        for sub in &schema.one_of {
            let mut sub_ctx = ValidationCtx {
                limits: ValidationLimits {
                    max_depth: ctx.limits.max_depth,
                    max_errors: 1,
                },
                violations: Vec::new(),
                _marker: std::marker::PhantomData,
            };
            validate_node(sub, instance, path, next_depth, &mut sub_ctx)?;
            if sub_ctx.violations.is_empty() {
                match_count += 1;
            }
        }
        if match_count != 1 {
            ctx.push(
                path,
                "oneOf",
                format!("instance matched {match_count} oneOf subschemas, expected exactly 1"),
            );
        }
    }

    if let Some(not_schema) = &schema.not {
        let mut sub_ctx = ValidationCtx {
            limits: ValidationLimits {
                max_depth: ctx.limits.max_depth,
                max_errors: 1,
            },
            violations: Vec::new(),
            _marker: std::marker::PhantomData,
        };
        validate_node(not_schema, instance, path, next_depth, &mut sub_ctx)?;
        if sub_ctx.violations.is_empty() {
            ctx.push(path, "not", "instance unexpectedly matched negated schema");
        }
    }

    Ok(())
}

fn escape_json_pointer_token(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for ch in token.chars() {
        match ch {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            other => out.push(other),
        }
    }
    out
}

/// Strict, zero-float, duplicate-key-rejecting RFC 8259 JSON parser with bounded nesting depth.
pub fn parse_json(input: &str, max_depth: usize) -> Result<JsonValue, SchemaError> {
    if input.len() > BUF_CAP_64K * 16 {
        return Err(SchemaError::new(
            ERR_JSON_SYNTAX,
            "JSON input exceeds parser safety cap",
        ));
    }
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
        max_depth,
    };
    parser.skip_ws();
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(SchemaError::new(
            ERR_JSON_SYNTAX,
            "trailing non-whitespace bytes after JSON value",
        ));
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    max_depth: usize,
}

impl<'a> JsonParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect_bytes(&mut self, literal: &[u8]) -> Result<(), SchemaError> {
        let end = self.pos.saturating_add(literal.len());
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "unexpected EOF in JSON literal"))?;
        if slice != literal {
            return Err(SchemaError::new(ERR_JSON_SYNTAX, "invalid JSON literal"));
        }
        self.pos = end;
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, SchemaError> {
        if depth > self.max_depth {
            return Err(SchemaError::new(
                ERR_SCHEMA_DEPTH_EXCEEDED,
                format!("JSON depth {depth} exceeds max_depth {}", self.max_depth),
            ));
        }
        self.skip_ws();
        let b = self.peek().ok_or_else(|| {
            SchemaError::new(ERR_JSON_SYNTAX, "unexpected EOF expecting JSON value")
        })?;
        match b {
            b'n' => {
                self.expect_bytes(b"null")?;
                Ok(JsonValue::Null)
            }
            b't' => {
                self.expect_bytes(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            b'"' => Ok(JsonValue::String(self.parse_string()?)),
            b'[' => self.parse_array(depth),
            b'{' => self.parse_object(depth),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(SchemaError::new(
                ERR_JSON_SYNTAX,
                format!("unexpected byte 0x{other:02x} in JSON value"),
            )),
        }
    }

    fn parse_string(&mut self) -> Result<String, SchemaError> {
        if self.bump() != Some(b'"') {
            return Err(SchemaError::new(ERR_JSON_SYNTAX, "expected '\"'"));
        }
        let mut out = String::new();
        loop {
            let b = self
                .bump()
                .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "unterminated JSON string"))?;
            match b {
                b'"' => return Ok(out),
                0x00..=0x1F => {
                    return Err(SchemaError::new(
                        ERR_JSON_SYNTAX,
                        "unescaped control character in JSON string",
                    ));
                }
                b'\\' => {
                    let esc = self
                        .bump()
                        .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "unterminated escape"))?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                self.expect_bytes(b"\\u")?;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(SchemaError::new(
                                        ERR_JSON_SYNTAX,
                                        "invalid UTF-16 surrogate pair in JSON string",
                                    ));
                                }
                                let cp = 0x1_0000
                                    + ((u32::from(code) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                let ch = char::from_u32(cp).ok_or_else(|| {
                                    SchemaError::new(ERR_JSON_SYNTAX, "invalid scalar")
                                })?;
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return Err(SchemaError::new(
                                    ERR_JSON_SYNTAX,
                                    "lone low surrogate in JSON string",
                                ));
                            } else {
                                let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                    SchemaError::new(ERR_JSON_SYNTAX, "invalid scalar")
                                })?;
                                out.push(ch);
                            }
                        }
                        _ => {
                            return Err(SchemaError::new(
                                ERR_JSON_SYNTAX,
                                "invalid escape sequence in JSON string",
                            ));
                        }
                    }
                }
                _ => {
                    // Decode UTF-8 sequence starting at `self.pos - 1`.
                    let start = self.pos - 1;
                    let rem = self.bytes.get(start..).ok_or_else(|| {
                        SchemaError::new(ERR_JSON_SYNTAX, "invalid UTF-8 boundary")
                    })?;
                    let char_len = utf8_char_width(b)?;
                    let utf8_slice = rem.get(..char_len).ok_or_else(|| {
                        SchemaError::new(ERR_JSON_SYNTAX, "truncated UTF-8 character")
                    })?;
                    let s = std::str::from_utf8(utf8_slice).map_err(|_| {
                        SchemaError::new(ERR_JSON_SYNTAX, "invalid UTF-8 in JSON string")
                    })?;
                    out.push_str(s);
                    self.pos = start + char_len;
                }
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, SchemaError> {
        let mut val = 0u16;
        for _ in 0..4 {
            let b = self
                .bump()
                .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "truncated \\uXXXX escape"))?;
            let nibble = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => {
                    return Err(SchemaError::new(
                        ERR_JSON_SYNTAX,
                        "non-hex digit in \\uXXXX escape",
                    ));
                }
            };
            val = (val << 4) | nibble;
        }
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<JsonValue, SchemaError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(SchemaError::new(
                        ERR_JSON_SYNTAX,
                        "leading zero in JSON number",
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(SchemaError::new(ERR_JSON_SYNTAX, "invalid JSON number"));
            }
        }

        let int_end = self.pos;
        let mut frac_start = None;
        let mut frac_end = self.pos;
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let f_start = self.pos;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(SchemaError::new(
                    ERR_JSON_SYNTAX,
                    "missing digits after decimal point",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            frac_start = Some(f_start);
            frac_end = self.pos;
        }

        let mut exp: i32 = 0;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            let exp_neg = match self.peek() {
                Some(b'-') => {
                    self.pos += 1;
                    true
                }
                Some(b'+') => {
                    self.pos += 1;
                    false
                }
                _ => false,
            };
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(SchemaError::new(ERR_JSON_SYNTAX, "missing exponent digits"));
            }
            while let Some(d @ b'0'..=b'9') = self.peek() {
                self.pos += 1;
                exp = exp
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(i32::from(d - b'0')))
                    .ok_or_else(|| {
                        SchemaError::new(ERR_JSON_NUMBER_OVERFLOW, "JSON exponent overflow")
                    })?;
            }
            if exp_neg {
                exp = -exp;
            }
            if !(-38..=38).contains(&exp) {
                return Err(SchemaError::new(
                    ERR_JSON_NUMBER_OVERFLOW,
                    "JSON exponent outside exact decimal range [-38, 38]",
                ));
            }
        }

        let raw_int = self
            .bytes
            .get(start..int_end)
            .and_then(|s| std::str::from_utf8(s).ok())
            .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "invalid number slice"))?;
        let is_neg = raw_int.starts_with('-');
        let int_digits = raw_int.strip_prefix('-').unwrap_or(raw_int);
        let frac_digits = match frac_start {
            Some(fs) => self
                .bytes
                .get(fs..frac_end)
                .and_then(|s| std::str::from_utf8(s).ok())
                .ok_or_else(|| SchemaError::new(ERR_JSON_SYNTAX, "invalid fraction slice"))?,
            None => "",
        };

        let mut coeff: i128 = 0;
        for ch in int_digits.bytes().chain(frac_digits.bytes()) {
            coeff = coeff
                .checked_mul(10)
                .and_then(|v| v.checked_add(i128::from(ch - b'0')))
                .ok_or_else(|| {
                    SchemaError::new(ERR_JSON_NUMBER_OVERFLOW, "JSON number exceeds i128 range")
                })?;
        }
        if is_neg {
            coeff = coeff.checked_neg().ok_or_else(|| {
                SchemaError::new(ERR_JSON_NUMBER_OVERFLOW, "JSON number negation overflow")
            })?;
        }
        let frac_len = i32::try_from(frac_digits.len()).map_err(|_| {
            SchemaError::new(ERR_JSON_NUMBER_OVERFLOW, "JSON fraction length overflow")
        })?;
        let net_scale = frac_len - exp;
        if net_scale >= 0 {
            Ok(JsonValue::Number(JsonDecimal::new(coeff, net_scale as u32)))
        } else {
            let scaled = scale_i128(coeff, (-net_scale) as u32).ok_or_else(|| {
                SchemaError::new(ERR_JSON_NUMBER_OVERFLOW, "JSON number scaling overflow")
            })?;
            Ok(JsonValue::Number(JsonDecimal::from_int(scaled)))
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, SchemaError> {
        self.bump();
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth + 1)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => {}
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => return Err(SchemaError::new(ERR_JSON_SYNTAX, "expected ',' or ']'")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, SchemaError> {
        self.bump();
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(b':') {
                return Err(SchemaError::new(ERR_JSON_SYNTAX, "expected ':' after key"));
            }
            let val = self.parse_value(depth + 1)?;
            if map.insert(key.clone(), val).is_some() {
                return Err(SchemaError::new(
                    ERR_JSON_DUPLICATE_KEY,
                    format!("duplicate JSON object key '{key}'"),
                ));
            }
            self.skip_ws();
            match self.bump() {
                Some(b',') => {}
                Some(b'}') => return Ok(JsonValue::Object(map)),
                _ => return Err(SchemaError::new(ERR_JSON_SYNTAX, "expected ',' or '}'")),
            }
        }
    }
}

fn utf8_char_width(first: u8) -> Result<usize, SchemaError> {
    if first < 0x80 {
        Ok(1)
    } else if (0xC2..=0xDF).contains(&first) {
        Ok(2)
    } else if (0xE0..=0xEF).contains(&first) {
        Ok(3)
    } else if (0xF0..=0xF4).contains(&first) {
        Ok(4)
    } else {
        Err(SchemaError::new(
            ERR_JSON_SYNTAX,
            "invalid UTF-8 leading byte in JSON string",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_draft_2020_12_object_with_types_bounds_enum_const() {
        let schema_doc = parse_json(
            r#"{
                "type": "object",
                "required": ["id", "version", "role", "tags"],
                "additionalProperties": false,
                "properties": {
                    "id": { "type": "integer", "minimum": 1, "maximum": 1000 },
                    "version": { "const": "2020-12" },
                    "role": { "enum": ["admin", "reader", "writer"] },
                    "score": { "type": "number", "exclusiveMinimum": 0, "multipleOf": 0.5 },
                    "tags": {
                        "type": "array",
                        "minItems": 1,
                        "uniqueItems": true,
                        "prefixItems": [{ "type": "string", "minLength": 2 }],
                        "items": { "type": "integer" }
                    }
                }
            }"#,
            32,
        )
        .expect("parse schema");
        let schema = JsonSchema::from_json(&schema_doc, 32).expect("compile schema");

        let valid = parse_json(
            r#"{
                "id": 42.0,
                "version": "2020-12",
                "role": "admin",
                "score": 2.5,
                "tags": ["core", 7, 9]
            }"#,
            32,
        )
        .expect("parse valid");
        assert_eq!(
            validate_schema(&schema, &valid, &ValidationLimits::default()),
            Ok(vec![])
        );

        let invalid = parse_json(
            r#"{
                "id": 0,
                "version": "draft-07",
                "role": "guest",
                "score": 0,
                "tags": ["a", 7, 7],
                "extra": true
            }"#,
            32,
        )
        .expect("parse invalid");
        let violations =
            validate_schema(&schema, &invalid, &ValidationLimits::default()).expect("validate");
        assert!(violations.iter().any(|v| v.keyword == "minimum"));
        assert!(violations.iter().any(|v| v.keyword == "const"));
        assert!(violations.iter().any(|v| v.keyword == "enum"));
        assert!(violations.iter().any(|v| v.keyword == "exclusiveMinimum"));
        assert!(violations.iter().any(|v| v.keyword == "minLength"));
        assert!(violations.iter().any(|v| v.keyword == "uniqueItems"));
        assert!(
            violations
                .iter()
                .any(|v| v.keyword == "additionalProperties")
        );
    }

    #[test]
    fn enforces_bounded_validation_depth() {
        let mut schema = JsonSchema {
            types: Some(vec![JsonType::Array]),
            ..JsonSchema::default()
        };
        let deep_schema_inner = JsonSchema {
            types: Some(vec![JsonType::Array]),
            items: Some(Box::new(JsonSchema::default())),
            ..JsonSchema::default()
        };
        schema.items = Some(Box::new(deep_schema_inner));
        let instance = JsonValue::Array(vec![JsonValue::Array(vec![JsonValue::Null])]);
        let tight = ValidationLimits {
            max_depth: 1,
            max_errors: 16,
        };
        assert_eq!(
            validate_schema(&schema, &instance, &tight)
                .unwrap_err()
                .code,
            ERR_SCHEMA_DEPTH_EXCEEDED
        );
    }
}
