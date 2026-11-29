// SPDX-License-Identifier: MPL-2.0
//! Pure deterministic systems, security, and state-machine VM intrinsics:
//! `std.crypto`, `std.security`, `std.auth`, `std.cps`, `std.mem`,
//! `std.observe`, `std.reconcile`, and `std.saga`.

use std::collections::BTreeMap;

use super::{
    StdError, StdVal, expect_bool, expect_int, expect_record, expect_str, rec_bool, rec_int,
    rec_record, rec_str,
};

// ---- Pure-safe FIPS 180-4 SHA-256 (zero external deps, zero slice indexing) ----

const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
    0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
    0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
    0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
    0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
    0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
    0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
    0xc671_78f2,
];

fn sha256_compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0_u32; 64];
    for (idx, chunk) in block.chunks_exact(4).take(16).enumerate() {
        if let (Some(&b0), Some(&b1), Some(&b2), Some(&b3), Some(slot)) = (
            chunk.first(),
            chunk.get(1),
            chunk.get(2),
            chunk.get(3),
            w.get_mut(idx),
        ) {
            *slot = u32::from_be_bytes([b0, b1, b2, b3]);
        }
    }
    for i in 16..64 {
        let w15 = w.get(i - 15).copied().unwrap_or(0);
        let w2 = w.get(i - 2).copied().unwrap_or(0);
        let w16 = w.get(i - 16).copied().unwrap_or(0);
        let w7 = w.get(i - 7).copied().unwrap_or(0);
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        if let Some(slot) = w.get_mut(i) {
            *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
        }
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (ki, wi) in SHA256_K.iter().zip(w.iter()) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(*ki)
            .wrapping_add(*wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    let [s0, s1, s2, s3, s4, s5, s6, s7] = state;
    *s0 = s0.wrapping_add(a);
    *s1 = s1.wrapping_add(b);
    *s2 = s2.wrapping_add(c);
    *s3 = s3.wrapping_add(d);
    *s4 = s4.wrapping_add(e);
    *s5 = s5.wrapping_add(f);
    *s6 = s6.wrapping_add(g);
    *s7 = s7.wrapping_add(h);
}

fn sha256_digest(input: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(input.len() + 72);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks_exact(64) {
        sha256_compress(&mut state, block);
    }
    let mut out = [0_u8; 32];
    for (idx, word) in state.iter().enumerate() {
        let bytes = word.to_be_bytes();
        let base = idx * 4;
        if let Some(dst) = out.get_mut(base..base + 4) {
            dst.copy_from_slice(&bytes);
        }
    }
    out
}

fn hex_encode_32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        let hi = usize::from(b >> 4);
        let lo = usize::from(b & 0x0F);
        if let Some(&c) = HEX.get(hi) {
            out.push(char::from(c));
        }
        if let Some(&c) = HEX.get(lo) {
            out.push(char::from(c));
        }
    }
    out
}

fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn build_domain_payload(domain: &BTreeMap<String, StdVal>, payload: &str, ctx: &str) -> Result<(String, Vec<u8>), StdError> {
    let prefix = rec_str(domain, "prefix", ctx)?;
    let version = rec_int(domain, "version", ctx)?;
    if prefix.is_empty() {
        return Err(StdError::Trap(format!("{ctx}: empty domain separator")));
    }
    if version < 1 {
        return Err(StdError::Trap(format!(
            "{ctx}: invalid domain version {version}"
        )));
    }
    let mut buf = Vec::with_capacity(prefix.len() + payload.len() + 18);
    buf.extend_from_slice(prefix.as_bytes());
    buf.push(0x00);
    buf.extend_from_slice(&version.to_be_bytes());
    buf.push(0x00);
    buf.extend_from_slice(payload.as_bytes());
    Ok((prefix.to_string(), buf))
}

// ---- Security / Auth / Observe / Saga enum decoders ----

fn conf_rank_val(val: Option<&StdVal>, ctx: &str) -> Result<i128, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Public" => Ok(0),
            "Internal" => Ok(1),
            "Secret" => Ok(2),
            other => Err(StdError::Trap(format!("{ctx}: unknown ConfLevel `{other}`"))),
        },
        Some(StdVal::Enum { tag, .. }) if *tag <= 2 => Ok(i128::from(*tag)),
        Some(StdVal::Int(n)) if (0..=2).contains(n) => Ok(*n),
        other => Err(StdError::Trap(format!(
            "{ctx}: expected ConfLevel, got {other:?}"
        ))),
    }
}

fn integ_rank_val(val: Option<&StdVal>, ctx: &str) -> Result<i128, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Untrusted" => Ok(0),
            "Verified" => Ok(1),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown IntegLevel `{other}`"
            ))),
        },
        Some(StdVal::Enum { tag, .. }) if *tag <= 1 => Ok(i128::from(*tag)),
        Some(StdVal::Int(n)) if (0..=1).contains(n) => Ok(*n),
        other => Err(StdError::Trap(format!(
            "{ctx}: expected IntegLevel, got {other:?}"
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Viewer,
    Operator,
    Auditor,
    Admin,
}

fn parse_role(val: Option<&StdVal>, ctx: &str) -> Result<Role, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Viewer" => Ok(Role::Viewer),
            "Operator" => Ok(Role::Operator),
            "Auditor" => Ok(Role::Auditor),
            "Admin" => Ok(Role::Admin),
            other => Err(StdError::Trap(format!("{ctx}: unknown Role `{other}`"))),
        },
        Some(StdVal::Enum { tag, .. }) => match tag {
            0 => Ok(Role::Viewer),
            1 => Ok(Role::Operator),
            2 => Ok(Role::Auditor),
            3 => Ok(Role::Admin),
            other => Err(StdError::Trap(format!("{ctx}: unknown Role tag {other}"))),
        },
        Some(StdVal::Int(n)) => match n {
            0 => Ok(Role::Viewer),
            1 => Ok(Role::Operator),
            2 => Ok(Role::Auditor),
            3 => Ok(Role::Admin),
            other => Err(StdError::Trap(format!("{ctx}: unknown Role index {other}"))),
        },
        other => Err(StdError::Trap(format!(
            "{ctx}: expected Role, got {other:?}"
        ))),
    }
}

fn role_rank_num(role: Role) -> i128 {
    match role {
        Role::Viewer | Role::Auditor => 1,
        Role::Operator => 2,
        Role::Admin => 3,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Permission {
    Read,
    Write,
    Approve,
    Administer,
}

fn parse_permission(val: Option<&StdVal>, ctx: &str) -> Result<Permission, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Read" => Ok(Permission::Read),
            "Write" => Ok(Permission::Write),
            "Approve" => Ok(Permission::Approve),
            "Administer" => Ok(Permission::Administer),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown Permission `{other}`"
            ))),
        },
        Some(StdVal::Enum { tag, .. }) => match tag {
            0 => Ok(Permission::Read),
            1 => Ok(Permission::Write),
            2 => Ok(Permission::Approve),
            3 => Ok(Permission::Administer),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown Permission tag {other}"
            ))),
        },
        Some(StdVal::Int(n)) => match n {
            0 => Ok(Permission::Read),
            1 => Ok(Permission::Write),
            2 => Ok(Permission::Approve),
            3 => Ok(Permission::Administer),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown Permission index {other}"
            ))),
        },
        other => Err(StdError::Trap(format!(
            "{ctx}: expected Permission, got {other:?}"
        ))),
    }
}

fn permission_rank_num(perm: Permission) -> i128 {
    match perm {
        Permission::Read => 1,
        Permission::Write | Permission::Approve => 2,
        Permission::Administer => 3,
    }
}

fn permission_label_str(perm: Permission) -> &'static str {
    match perm {
        Permission::Read => "read",
        Permission::Write => "write",
        Permission::Approve => "approve",
        Permission::Administer => "administer",
    }
}

fn check_rbac_impl(role: Role, perm: Permission, ctx: &str) -> Result<(), StdError> {
    let req_r = permission_rank_num(perm);
    match role {
        Role::Auditor => {
            if req_r != 1 {
                return Err(StdError::Trap(format!(
                    "{ctx}: auditor is read-only (required rank {req_r}, actual 1)"
                )));
            }
            Ok(())
        }
        _ => {
            let act_r = role_rank_num(role);
            if act_r < req_r {
                return Err(StdError::Trap(format!(
                    "{ctx}: insufficient privilege (required {req_r}, actual {act_r})"
                )));
            }
            Ok(())
        }
    }
}

fn check_abac_impl(
    principal: &BTreeMap<String, StdVal>,
    perm: Permission,
    abac: &BTreeMap<String, StdVal>,
    ctx: &str,
) -> Result<(), StdError> {
    let active = rec_bool(principal, "active", ctx)?;
    if !active {
        let pid = rec_str(principal, "principal_id", ctx)?;
        return Err(StdError::Trap(format!("{ctx}: inactive principal `{pid}`")));
    }
    let p_tenant = rec_str(principal, "tenant_id", ctx)?;
    let actor_tenant = rec_str(abac, "actor_tenant", ctx)?;
    let resource_tenant = rec_str(abac, "resource_tenant", ctx)?;
    if p_tenant != actor_tenant || actor_tenant != resource_tenant {
        return Err(StdError::Trap(format!(
            "{ctx}: cross-tenant access denied (`{actor_tenant}` -> `{resource_tenant}`)"
        )));
    }
    if permission_rank_num(perm) >= 2 && !rec_bool(abac, "mfa_verified", ctx)? {
        return Err(StdError::Trap(format!(
            "{ctx}: MFA required for action `{}`",
            permission_label_str(perm)
        )));
    }
    Ok(())
}

fn check_rebac_impl(
    req: &BTreeMap<String, StdVal>,
    rel: &BTreeMap<String, StdVal>,
    ctx: &str,
) -> Result<(), StdError> {
    let principal = rec_record(req, "principal", ctx)?;
    let pid = rec_str(principal, "principal_id", ctx)?;
    let res_id = rec_str(req, "resource_id", ctx)?;
    let req_rel = rec_str(req, "required_relation", ctx)?;
    let min_zed = rec_int(req, "min_zed_token", ctx)?;

    let subj = rec_str(rel, "subject_id", ctx)?;
    let obj = rec_str(rel, "object_id", ctx)?;
    let relation = rec_str(rel, "relation", ctx)?;
    let zed = rec_int(rel, "zed_token", ctx)?;

    if subj != pid || obj != res_id || relation != req_rel {
        return Err(StdError::Trap(format!(
            "{ctx}: ReBAC relation `{req_rel}` missing"
        )));
    }
    if zed < min_zed {
        return Err(StdError::Trap(format!(
            "{ctx}: stale ZedToken {zed} < {min_zed}"
        )));
    }
    Ok(())
}

fn is_valid_alignment_pure(align_bytes: i128) -> bool {
    align_bytes > 0 && (align_bytes & (align_bytes - 1)) == 0
}

fn abs_diff_pure(left: i128, right: i128) -> Result<i128, StdError> {
    let diff = if left >= right {
        left.checked_sub(right)
    } else {
        right.checked_sub(left)
    };
    diff.ok_or_else(|| StdError::Trap("std.reconcile.abs_diff: overflow".to_string()))
}

fn compute_three_way_drift_pure(snap: &BTreeMap<String, StdVal>, ctx: &str) -> Result<i128, StdError> {
    let internal = rec_int(snap, "internal_minor", ctx)?;
    let rail = rec_int(snap, "rail_minor", ctx)?;
    let bank = rec_int(snap, "bank_minor", ctx)?;
    let d1 = abs_diff_pure(internal, rail)?;
    let d2 = abs_diff_pure(rail, bank)?;
    let d3 = abs_diff_pure(internal, bank)?;
    Ok(d1.max(d2).max(d3))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BelnapTruth {
    Neither,
    TrueOnly,
    FalseOnly,
    BothConflict,
}

fn parse_belnap(val: Option<&StdVal>, ctx: &str) -> Result<BelnapTruth, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Neither" => Ok(BelnapTruth::Neither),
            "TrueOnly" => Ok(BelnapTruth::TrueOnly),
            "FalseOnly" => Ok(BelnapTruth::FalseOnly),
            "BothConflict" => Ok(BelnapTruth::BothConflict),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown BelnapTruth `{other}`"
            ))),
        },
        Some(StdVal::Enum { tag, .. }) => match tag {
            0 => Ok(BelnapTruth::Neither),
            1 => Ok(BelnapTruth::TrueOnly),
            2 => Ok(BelnapTruth::FalseOnly),
            3 => Ok(BelnapTruth::BothConflict),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown BelnapTruth tag {other}"
            ))),
        },
        Some(StdVal::Int(n)) => match n {
            0 => Ok(BelnapTruth::Neither),
            1 => Ok(BelnapTruth::TrueOnly),
            2 => Ok(BelnapTruth::FalseOnly),
            3 => Ok(BelnapTruth::BothConflict),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown BelnapTruth index {other}"
            ))),
        },
        other => Err(StdError::Trap(format!(
            "{ctx}: expected BelnapTruth, got {other:?}"
        ))),
    }
}

fn belnap_to_str(t: BelnapTruth) -> &'static str {
    match t {
        BelnapTruth::Neither => "Neither",
        BelnapTruth::TrueOnly => "TrueOnly",
        BelnapTruth::FalseOnly => "FalseOnly",
        BelnapTruth::BothConflict => "BothConflict",
    }
}

pub(crate) fn dispatch(module: &str, func: &str, args: &[StdVal]) -> Result<StdVal, StdError> {
    match (module, func) {
        // ---- std.crypto ----
        ("std.crypto", "validate_domain") => {
            let domain = expect_record(args, 0, "std.crypto.validate_domain")?;
            let prefix = rec_str(domain, "prefix", "std.crypto.validate_domain")?;
            let version = rec_int(domain, "version", "std.crypto.validate_domain")?;
            if prefix.is_empty() {
                return Err(StdError::Trap(
                    "std.crypto.validate_domain: empty domain separator".to_string(),
                ));
            }
            if version < 1 {
                return Err(StdError::Trap(format!(
                    "std.crypto.validate_domain: invalid version {version}"
                )));
            }
            Ok(StdVal::Record(domain.clone()))
        }
        ("std.crypto", "hash_sha256_domain") => {
            let domain = expect_record(args, 0, "std.crypto.hash_sha256_domain")?;
            let payload = expect_str(args, 1, "std.crypto.hash_sha256_domain")?;
            let (prefix, buf) =
                build_domain_payload(domain, payload, "std.crypto.hash_sha256_domain")?;
            let digest = sha256_digest(&buf);
            let mut rec = BTreeMap::new();
            rec.insert("algorithm".to_string(), StdVal::Str("Sha256".to_string()));
            rec.insert("domain_prefix".to_string(), StdVal::Str(prefix));
            rec.insert("byte_len".to_string(), StdVal::Int(32));
            rec.insert(
                "hex_value".to_string(),
                StdVal::Str(hex_encode_32(&digest)),
            );
            Ok(StdVal::Record(rec))
        }
        ("std.crypto", "hash_blake3_domain") => {
            let domain = expect_record(args, 0, "std.crypto.hash_blake3_domain")?;
            let payload = expect_str(args, 1, "std.crypto.hash_blake3_domain")?;
            let (prefix, buf) =
                build_domain_payload(domain, payload, "std.crypto.hash_blake3_domain")?;
            let hash = blake3::hash(&buf);
            let mut rec = BTreeMap::new();
            rec.insert("algorithm".to_string(), StdVal::Str("Blake3".to_string()));
            rec.insert("domain_prefix".to_string(), StdVal::Str(prefix));
            rec.insert("byte_len".to_string(), StdVal::Int(32));
            rec.insert(
                "hex_value".to_string(),
                StdVal::Str(hex_encode_32(hash.as_bytes())),
            );
            Ok(StdVal::Record(rec))
        }
        ("std.crypto", "verify_digest_ct") => {
            let (lhs, rhs) = match (args.first(), args.get(1)) {
                (Some(StdVal::Record(a)), Some(StdVal::Record(b))) => (
                    rec_str(a, "hex_value", "std.crypto.verify_digest_ct")?,
                    rec_str(b, "hex_value", "std.crypto.verify_digest_ct")?,
                ),
                (Some(StdVal::Str(a)), Some(StdVal::Str(b))) => (a.as_str(), b.as_str()),
                _ => {
                    return Err(StdError::Trap(
                        "std.crypto.verify_digest_ct: expected two Digest records or two hex Strs"
                            .to_string(),
                    ));
                }
            };
            if ct_eq_bytes(lhs.as_bytes(), rhs.as_bytes()) {
                Ok(StdVal::Bool(true))
            } else {
                Err(StdError::Trap(
                    "std.crypto.verify_digest_ct: digest mismatch".to_string(),
                ))
            }
        }

        // ---- std.security ----
        ("std.security", "conf_rank") => Ok(StdVal::Int(conf_rank_val(
            args.first(),
            "std.security.conf_rank",
        )?)),
        ("std.security", "integ_rank") => Ok(StdVal::Int(integ_rank_val(
            args.first(),
            "std.security.integ_rank",
        )?)),
        ("std.security", "join_conf") => {
            let l = conf_rank_val(args.first(), "std.security.join_conf")?;
            let r = conf_rank_val(args.get(1), "std.security.join_conf")?;
            let label = match l.max(r) {
                0 => "Public",
                1 => "Internal",
                _ => "Secret",
            };
            Ok(StdVal::Str(label.to_string()))
        }
        ("std.security", "join_integ") => {
            let l = integ_rank_val(args.first(), "std.security.join_integ")?;
            let r = integ_rank_val(args.get(1), "std.security.join_integ")?;
            let label = if l.min(r) == 0 {
                "Untrusted"
            } else {
                "Verified"
            };
            Ok(StdVal::Str(label.to_string()))
        }
        ("std.security", "check_flow_non_interference") => {
            let sc = conf_rank_val(args.first(), "std.security.check_flow_non_interference")?;
            let dc = conf_rank_val(args.get(1), "std.security.check_flow_non_interference")?;
            if sc > dc {
                return Err(StdError::Trap(format!(
                    "std.security.check_flow_non_interference: confidentiality downgrade {sc} -> {dc}"
                )));
            }
            let si = integ_rank_val(args.get(2), "std.security.check_flow_non_interference")?;
            let di = integ_rank_val(args.get(3), "std.security.check_flow_non_interference")?;
            if si < di {
                return Err(StdError::Trap(format!(
                    "std.security.check_flow_non_interference: integrity downgrade {si} -> {di}"
                )));
            }
            Ok(StdVal::Bool(true))
        }
        ("std.security", "wrap_secret") => {
            let Some(val) = args.first() else {
                return Err(StdError::Trap(
                    "std.security.wrap_secret: missing value".to_string(),
                ));
            };
            let mut rec = BTreeMap::new();
            rec.insert("payload".to_string(), val.clone());
            rec.insert("conf_rank".to_string(), StdVal::Int(2));
            rec.insert("integ_rank".to_string(), StdVal::Int(1));
            Ok(StdVal::Record(rec))
        }
        ("std.security", "wrap_untrusted") => {
            let Some(val) = args.first() else {
                return Err(StdError::Trap(
                    "std.security.wrap_untrusted: missing value".to_string(),
                ));
            };
            let mut rec = BTreeMap::new();
            rec.insert("payload".to_string(), val.clone());
            rec.insert("conf_rank".to_string(), StdVal::Int(0));
            rec.insert("integ_rank".to_string(), StdVal::Int(0));
            Ok(StdVal::Record(rec))
        }
        ("std.security", "endorse_verified") => {
            let input = expect_record(args, 0, "std.security.endorse_verified")?;
            let validator_passed = expect_bool(args, 1, "std.security.endorse_verified")?;
            if !validator_passed {
                return Err(StdError::Trap(
                    "std.security.endorse_verified: validator failed (integrity downgrade)"
                        .to_string(),
                ));
            }
            let payload = input.get("payload").cloned().ok_or_else(|| {
                StdError::Trap("std.security.endorse_verified: missing payload field".to_string())
            })?;
            let mut rec = BTreeMap::new();
            rec.insert("payload".to_string(), payload);
            rec.insert("conf_rank".to_string(), StdVal::Int(0));
            rec.insert("integ_rank".to_string(), StdVal::Int(1));
            Ok(StdVal::Record(rec))
        }
        ("std.security", "validate_principal_clearance") => {
            let principal = expect_record(args, 0, "std.security.validate_principal_clearance")?;
            let required =
                conf_rank_val(args.get(1), "std.security.validate_principal_clearance")?;
            if !rec_bool(principal, "active", "std.security.validate_principal_clearance")? {
                return Err(StdError::Trap(
                    "std.security.validate_principal_clearance: inactive principal".to_string(),
                ));
            }
            let actual = conf_rank_val(
                principal.get("clearance"),
                "std.security.validate_principal_clearance",
            )?;
            if actual < required {
                return Err(StdError::Trap(format!(
                    "std.security.validate_principal_clearance: insufficient clearance {actual} < {required}"
                )));
            }
            Ok(StdVal::Bool(true))
        }
        ("std.security", "validate_authz_proof") => {
            let proof = expect_record(args, 0, "std.security.validate_authz_proof")?;
            let now_ms = expect_int(args, 1, "std.security.validate_authz_proof")?;
            let issued = rec_int(proof, "issued_at_ms", "std.security.validate_authz_proof")?;
            let expires = rec_int(proof, "expires_at_ms", "std.security.validate_authz_proof")?;
            if now_ms < issued || now_ms >= expires {
                return Err(StdError::Trap(format!(
                    "std.security.validate_authz_proof: proof expired (now={now_ms}, window=[{issued}, {expires}))"
                )));
            }
            Ok(StdVal::Record(proof.clone()))
        }

        // ---- std.auth ----
        ("std.auth", "role_rank") => {
            let role = parse_role(args.first(), "std.auth.role_rank")?;
            Ok(StdVal::Int(role_rank_num(role)))
        }
        ("std.auth", "permission_rank") => {
            let perm = parse_permission(args.first(), "std.auth.permission_rank")?;
            Ok(StdVal::Int(permission_rank_num(perm)))
        }
        ("std.auth", "_permission_label") => {
            let perm = parse_permission(args.first(), "std.auth._permission_label")?;
            Ok(StdVal::Str(permission_label_str(perm).to_string()))
        }
        ("std.auth", "check_rbac") => {
            let role = parse_role(args.first(), "std.auth.check_rbac")?;
            let perm = parse_permission(args.get(1), "std.auth.check_rbac")?;
            check_rbac_impl(role, perm, "std.auth.check_rbac")?;
            Ok(StdVal::Bool(true))
        }
        ("std.auth", "check_abac") => {
            let principal = expect_record(args, 0, "std.auth.check_abac")?;
            let perm = parse_permission(args.get(1), "std.auth.check_abac")?;
            let abac = expect_record(args, 2, "std.auth.check_abac")?;
            check_abac_impl(principal, perm, abac, "std.auth.check_abac")?;
            Ok(StdVal::Bool(true))
        }
        ("std.auth", "check_rebac") => {
            let req = expect_record(args, 0, "std.auth.check_rebac")?;
            let rel = expect_record(args, 1, "std.auth.check_rebac")?;
            check_rebac_impl(req, rel, "std.auth.check_rebac")?;
            Ok(StdVal::Bool(true))
        }
        ("std.auth", "adjudicate_access") => {
            let req = expect_record(args, 0, "std.auth.adjudicate_access")?;
            let rel = expect_record(args, 1, "std.auth.adjudicate_access")?;
            let role = parse_role(req.get("role"), "std.auth.adjudicate_access")?;
            let perm = parse_permission(req.get("perm"), "std.auth.adjudicate_access")?;
            let principal = rec_record(req, "principal", "std.auth.adjudicate_access")?;
            let abac = rec_record(req, "abac", "std.auth.adjudicate_access")?;
            check_rbac_impl(role, perm, "std.auth.adjudicate_access")?;
            check_abac_impl(principal, perm, abac, "std.auth.adjudicate_access")?;
            check_rebac_impl(req, rel, "std.auth.adjudicate_access")?;

            let now_ms = rec_int(abac, "now_ms", "std.auth.adjudicate_access")?;
            let ttl_ms = rec_int(req, "ttl_ms", "std.auth.adjudicate_access")?;
            if ttl_ms <= 0 {
                return Err(StdError::Trap(
                    "std.auth.adjudicate_access: ttl_ms must be positive".to_string(),
                ));
            }
            let expires_at_ms = now_ms.checked_add(ttl_ms).ok_or_else(|| {
                StdError::Trap("std.auth.adjudicate_access: expires_at_ms overflow".to_string())
            })?;
            let mut proof = BTreeMap::new();
            proof.insert(
                "principal_id".to_string(),
                StdVal::Str(rec_str(principal, "principal_id", "std.auth.adjudicate_access")?.to_string()),
            );
            proof.insert(
                "tenant_id".to_string(),
                StdVal::Str(rec_str(principal, "tenant_id", "std.auth.adjudicate_access")?.to_string()),
            );
            proof.insert(
                "action".to_string(),
                StdVal::Str(permission_label_str(perm).to_string()),
            );
            proof.insert(
                "resource_id".to_string(),
                StdVal::Str(rec_str(req, "resource_id", "std.auth.adjudicate_access")?.to_string()),
            );
            proof.insert("issued_at_ms".to_string(), StdVal::Int(now_ms));
            proof.insert("expires_at_ms".to_string(), StdVal::Int(expires_at_ms));
            proof.insert(
                "zed_token".to_string(),
                StdVal::Int(rec_int(rel, "zed_token", "std.auth.adjudicate_access")?),
            );
            let mut decision = BTreeMap::new();
            decision.insert("decision".to_string(), StdVal::Str("Allow".to_string()));
            decision.insert("proof".to_string(), StdVal::Record(proof));
            Ok(StdVal::Record(decision))
        }

        // ---- std.cps ----
        ("std.cps", "verify_snapshot_integrity") => {
            let snap = expect_record(args, 0, "std.cps.verify_snapshot_integrity")?;
            let active = expect_record(args, 1, "std.cps.verify_snapshot_integrity")?;
            let wf_id = rec_str(snap, "workflow_id", "std.cps.verify_snapshot_integrity")?;
            if wf_id.is_empty() {
                return Err(StdError::Trap(
                    "std.cps.verify_snapshot_integrity: empty workflow_id".to_string(),
                ));
            }
            let snap_epoch = rec_int(snap, "epoch", "std.cps.verify_snapshot_integrity")?;
            let active_gen = rec_int(active, "generation", "std.cps.verify_snapshot_integrity")?;
            if snap_epoch < active_gen {
                return Err(StdError::Trap(format!(
                    "std.cps.verify_snapshot_integrity: epoch regression {snap_epoch} < {active_gen}"
                )));
            }
            let snap_hash = rec_str(snap, "schema_hash", "std.cps.verify_snapshot_integrity")?;
            let active_hash = rec_str(active, "schema_hash", "std.cps.verify_snapshot_integrity")?;
            if snap_hash != active_hash {
                return Err(StdError::Trap(format!(
                    "std.cps.verify_snapshot_integrity: schema hash mismatch `{snap_hash}` != `{active_hash}`"
                )));
            }
            Ok(StdVal::Bool(true))
        }

        // ---- std.mem ----
        ("std.mem", "is_valid_alignment") => {
            let align = expect_int(args, 0, "std.mem.is_valid_alignment")?;
            Ok(StdVal::Bool(is_valid_alignment_pure(align)))
        }
        ("std.mem", "align_up") => {
            let offset = expect_int(args, 0, "std.mem.align_up")?;
            let align = expect_int(args, 1, "std.mem.align_up")?;
            if offset < 0 {
                return Err(StdError::Trap(format!(
                    "std.mem.align_up: negative offset {offset}"
                )));
            }
            if !is_valid_alignment_pure(align) {
                return Err(StdError::Trap(format!(
                    "std.mem.align_up: invalid power-of-two alignment {align}"
                )));
            }
            let rem = offset % align;
            if rem == 0 {
                Ok(StdVal::Int(offset))
            } else {
                let aligned = offset
                    .checked_add(align - rem)
                    .ok_or_else(|| StdError::Trap("std.mem.align_up: overflow".to_string()))?;
                Ok(StdVal::Int(aligned))
            }
        }
        ("std.mem", "verify_disjoint_spans") => {
            let left = expect_record(args, 0, "std.mem.verify_disjoint_spans")?;
            let right = expect_record(args, 1, "std.mem.verify_disjoint_spans")?;
            let l_off = rec_int(left, "offset", "std.mem.verify_disjoint_spans")?;
            let l_len = rec_int(left, "len", "std.mem.verify_disjoint_spans")?;
            let r_off = rec_int(right, "offset", "std.mem.verify_disjoint_spans")?;
            let r_len = rec_int(right, "len", "std.mem.verify_disjoint_spans")?;
            let l_end = l_off.checked_add(l_len).ok_or_else(|| {
                StdError::Trap("std.mem.verify_disjoint_spans: left end overflow".to_string())
            })?;
            let r_end = r_off.checked_add(r_len).ok_or_else(|| {
                StdError::Trap("std.mem.verify_disjoint_spans: right end overflow".to_string())
            })?;
            if l_end <= r_off || r_end <= l_off {
                Ok(StdVal::Bool(true))
            } else {
                Err(StdError::Trap(format!(
                    "std.mem.verify_disjoint_spans: overlapping spans [{l_off}, {l_end}) and [{r_off}, {r_end})"
                )))
            }
        }
        ("std.mem", "check_slab_handle") => {
            let handle = expect_record(args, 0, "std.mem.check_slab_handle")?;
            let cap = expect_int(args, 1, "std.mem.check_slab_handle")?;
            let idx = rec_int(handle, "slot_index", "std.mem.check_slab_handle")?;
            if idx < 0 || idx >= cap {
                return Err(StdError::Trap(format!(
                    "std.mem.check_slab_handle: slot {idx} out of bounds [0, {cap})"
                )));
            }
            Ok(StdVal::Bool(true))
        }

        // ---- std.observe ----
        ("std.observe", "severity_rank") => {
            let rank = match args.first() {
                Some(StdVal::Str(s)) => match s.as_str() {
                    "Debug" => 0,
                    "Info" => 1,
                    "Warn" => 2,
                    "Error" => 3,
                    "Audit" => 4,
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.observe.severity_rank: unknown LogSeverity `{other}`"
                        )));
                    }
                },
                Some(StdVal::Enum { tag, .. }) if *tag <= 4 => i128::from(*tag),
                Some(StdVal::Int(n)) if (0..=4).contains(n) => *n,
                other => {
                    return Err(StdError::Trap(format!(
                        "std.observe.severity_rank: expected LogSeverity, got {other:?}"
                    )));
                }
            };
            Ok(StdVal::Int(rank))
        }
        ("std.observe", "check_log_redaction") => {
            let entry = expect_record(args, 0, "std.observe.check_log_redaction")?;
            let max_conf = conf_rank_val(
                entry.get("max_conf"),
                "std.observe.check_log_redaction",
            )?;
            if max_conf >= 2 {
                return Err(StdError::Trap(
                    "std.observe.check_log_redaction: Secret data blocked from log sink"
                        .to_string(),
                ));
            }
            let trace_id = rec_str(entry, "trace_id", "std.observe.check_log_redaction")?;
            if trace_id.is_empty() {
                return Err(StdError::Trap(
                    "std.observe.check_log_redaction: empty trace_id".to_string(),
                ));
            }
            Ok(StdVal::Record(entry.clone()))
        }

        // ---- std.reconcile ----
        ("std.reconcile", "abs_diff") => {
            let left = expect_int(args, 0, "std.reconcile.abs_diff")?;
            let right = expect_int(args, 1, "std.reconcile.abs_diff")?;
            Ok(StdVal::Int(abs_diff_pure(left, right)?))
        }
        ("std.reconcile", "max_int") => {
            let left = expect_int(args, 0, "std.reconcile.max_int")?;
            let right = expect_int(args, 1, "std.reconcile.max_int")?;
            Ok(StdVal::Int(left.max(right)))
        }
        ("std.reconcile", "compute_three_way_drift") => {
            let snap = expect_record(args, 0, "std.reconcile.compute_three_way_drift")?;
            Ok(StdVal::Int(compute_three_way_drift_pure(
                snap,
                "std.reconcile.compute_three_way_drift",
            )?))
        }
        ("std.reconcile", "classify_tri_snapshot") => {
            let snap = expect_record(args, 0, "std.reconcile.classify_tri_snapshot")?;
            let threshold = expect_record(args, 1, "std.reconcile.classify_tri_snapshot")?;
            let batch_id = rec_str(snap, "batch_id", "std.reconcile.classify_tri_snapshot")?;
            let halt_drift = rec_int(
                threshold,
                "halt_drift_minor",
                "std.reconcile.classify_tri_snapshot",
            )?;
            let drift =
                compute_three_way_drift_pure(snap, "std.reconcile.classify_tri_snapshot")?;
            let (state, verdict) = if drift == 0 {
                ("ThreeWayMatched", "Cleared")
            } else if drift >= halt_drift {
                ("ConflictHalted", "HaltForAudit")
            } else {
                ("DriftWarning", "CanaryAlert")
            };
            let mut rec = BTreeMap::new();
            rec.insert("batch_id".to_string(), StdVal::Str(batch_id.to_string()));
            rec.insert("state".to_string(), StdVal::Str(state.to_string()));
            rec.insert("verdict".to_string(), StdVal::Str(verdict.to_string()));
            rec.insert("max_drift_minor".to_string(), StdVal::Int(drift));
            Ok(StdVal::Record(rec))
        }

        // ---- std.saga ----
        ("std.saga", "belnap_join") => {
            let left = parse_belnap(args.first(), "std.saga.belnap_join")?;
            let right = parse_belnap(args.get(1), "std.saga.belnap_join")?;
            let joined = match (left, right) {
                (BelnapTruth::Neither, r) => r,
                (l, BelnapTruth::Neither) => l,
                (BelnapTruth::BothConflict, _) | (_, BelnapTruth::BothConflict) => {
                    BelnapTruth::BothConflict
                }
                (BelnapTruth::TrueOnly, BelnapTruth::FalseOnly)
                | (BelnapTruth::FalseOnly, BelnapTruth::TrueOnly) => BelnapTruth::BothConflict,
                (BelnapTruth::TrueOnly, BelnapTruth::TrueOnly) => BelnapTruth::TrueOnly,
                (BelnapTruth::FalseOnly, BelnapTruth::FalseOnly) => BelnapTruth::FalseOnly,
            };
            Ok(StdVal::Str(belnap_to_str(joined).to_string()))
        }
        ("std.saga", "evaluate_ctd_action") => {
            let voucher = expect_record(args, 0, "std.saga.evaluate_ctd_action")?;
            let action = match voucher.get("state") {
                Some(StdVal::Str(s)) => match s.as_str() {
                    "UnknownDisconnect" => "HoldForReconcile",
                    "HaltedConflict" => "EscalateHalt",
                    "Confirmed" | "Compensating" => "ExecuteCompensation",
                    "Pending" | "Compensated" => "Proceed",
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.saga.evaluate_ctd_action: unknown VoucherState `{other}`"
                        )));
                    }
                },
                Some(StdVal::Enum { tag, .. }) => match tag {
                    0 | 4 => "Proceed",
                    1 | 3 => "ExecuteCompensation",
                    2 => "HoldForReconcile",
                    5 => "EscalateHalt",
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.saga.evaluate_ctd_action: unknown VoucherState tag {other}"
                        )));
                    }
                },
                other => {
                    return Err(StdError::Trap(format!(
                        "std.saga.evaluate_ctd_action: expected VoucherState, got {other:?}"
                    )));
                }
            };
            Ok(StdVal::Str(action.to_string()))
        }
        _ => Err(StdError::Unimplemented {
            module: module.to_string(),
            func: func.to_string(),
        }),
    }
}
