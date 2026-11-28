//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Deterministic `SimHostAdapter`, pure crypto/decimal kernels, SSRF guards,
//! and DST parity verification driver for Zone C host adapters.

use super::*;
use crate::{BelnapVoucherState, EffectTier, ProbeResult, VoucherLedger};
use std::sync::{Arc, Mutex};

const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01B3;
const MAX_EVENT_PAYLOAD_BYTES: usize = 1024 * 1024;

// ============================================================================
// 5. Deterministic SplitMix64 & Pure Crypto / Decimal Kernels
// ============================================================================

/// Bit-exact SplitMix64 PRNG matching `dst_1000_harness::SplitMix64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimSplitMix64 {
    state: u64,
}

impl SimSplitMix64 {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    #[inline]
    pub fn chance_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        self.next_range(10_000) < u64::from(bps)
    }

    pub const fn state(&self) -> u64 {
        self.state
    }
}

#[inline]
fn fnv1a_mix_u64(mut acc: u64, word: u64) -> u64 {
    for b in word.to_le_bytes() {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV1A_PRIME);
    }
    acc
}

#[inline]
fn fnv1a_mix_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV1A_PRIME);
    }
    acc
}

/// Pure safe FIPS 180-4 SHA-256 implementation (zero external crate deps, zero floats).
fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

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
    let mut padded = Vec::with_capacity((input.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (word, &bytes) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(bytes);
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

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (&k_i, &w_i) in K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k_i)
                .wrapping_add(w_i);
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

        for (s, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(delta);
        }
    }

    let mut out = [0u8; 32];
    for (slot, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state.iter()) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub(super) fn pow10_i128(exp: u32) -> Result<i128, DecimalPortError> {
    let mut acc: i128 = 1;
    for _ in 0..exp {
        acc = acc.checked_mul(10).ok_or(DecimalPortError::Overflow)?;
    }
    Ok(acc)
}

fn pow10_u128(exp: u32) -> Result<u128, DecimalPortError> {
    let mut acc: u128 = 1;
    for _ in 0..exp {
        acc = acc.checked_mul(10).ok_or(DecimalPortError::Overflow)?;
    }
    Ok(acc)
}

fn align_decimals(
    lhs: FixedDecimal,
    rhs: FixedDecimal,
) -> Result<(i128, i128, u32), DecimalPortError> {
    if lhs.scale > MAX_DECIMAL_SCALE {
        return Err(DecimalPortError::ScaleOutOfRange(lhs.scale));
    }
    if rhs.scale > MAX_DECIMAL_SCALE {
        return Err(DecimalPortError::ScaleOutOfRange(rhs.scale));
    }
    if lhs.scale == rhs.scale {
        return Ok((lhs.mantissa, rhs.mantissa, lhs.scale));
    }
    if lhs.scale < rhs.scale {
        let factor = pow10_i128(rhs.scale - lhs.scale)?;
        let scaled = lhs
            .mantissa
            .checked_mul(factor)
            .ok_or(DecimalPortError::Overflow)?;
        Ok((scaled, rhs.mantissa, rhs.scale))
    } else {
        let factor = pow10_i128(lhs.scale - rhs.scale)?;
        let scaled = rhs
            .mantissa
            .checked_mul(factor)
            .ok_or(DecimalPortError::Overflow)?;
        Ok((lhs.mantissa, scaled, lhs.scale))
    }
}

fn u128_to_signed_i128(mag: u128, negative: bool) -> Result<i128, DecimalPortError> {
    let max_pos = i128::MAX as u128;
    if !negative {
        if mag <= max_pos {
            Ok(mag as i128)
        } else {
            Err(DecimalPortError::Overflow)
        }
    } else if mag == 0 {
        Ok(0)
    } else if mag <= max_pos {
        Ok(-(mag as i128))
    } else if mag == max_pos + 1 {
        Ok(i128::MIN)
    } else {
        Err(DecimalPortError::Overflow)
    }
}

// ============================================================================
// 6. SimHostAdapter (100% Deterministic DST Parity Implementation)
// ============================================================================

/// Fault injection schedule (in basis points `0..=10_000`) for `SimHostAdapter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimFaultConfig {
    pub http_timeout_bps: u16,
    pub db_conflict_bps: u16,
    pub event_drop_bps: u16,
    pub clock_skew_bps: u16,
    pub panic_fault_bps: u16,
    pub max_clock_skew_ms: i64,
}

impl Default for SimFaultConfig {
    fn default() -> Self {
        Self {
            http_timeout_bps: 0,
            db_conflict_bps: 0,
            event_drop_bps: 0,
            clock_skew_bps: 0,
            panic_fault_bps: 0,
            max_clock_skew_ms: 5_000,
        }
    }
}

impl SimFaultConfig {
    /// Chaos profile aligned with `dst_1000_harness::FaultSchedule::default()`.
    pub const fn dst_chaos() -> Self {
        Self {
            http_timeout_bps: 1_200,
            db_conflict_bps: 1_000,
            event_drop_bps: 1_500,
            clock_skew_bps: 1_800,
            panic_fault_bps: 600,
            max_clock_skew_ms: 5_000,
        }
    }
}

#[derive(Debug, Clone)]
struct SimTxState {
    staged_rows: BTreeMap<String, Vec<DbRow>>,
}

#[derive(Debug, Clone)]
struct SimHostState {
    rng: SimSplitMix64,
    faults: SimFaultConfig,
    monotonic_ns: u64,
    utc_ns: i128,
    http_routes: BTreeMap<HttpMethod, BTreeMap<String, HttpResponse>>,
    http_allow_plain_http: bool,
    db_tables: BTreeMap<String, Vec<DbRow>>,
    active_txs: BTreeMap<u64, SimTxState>,
    next_tx_id: u64,
    event_topics: BTreeMap<String, Vec<PolledEvent>>,
    event_read_cursors: BTreeMap<String, usize>,
    seen_event_keys: BTreeSet<String>,
    jwt_registry: BTreeMap<String, AuthClaims>,
    revoked_jtis: BTreeSet<String>,
    tls_peers: BTreeMap<Vec<u8>, TlsPeerIdentity>,
    op_count: u64,
    trace_digest: u64,
}

impl SimHostState {
    fn new(seed: u64, faults: SimFaultConfig) -> Self {
        Self {
            rng: SimSplitMix64::new(seed),
            faults,
            monotonic_ns: 1_000_000,
            utc_ns: 1_700_000_000_000_000_000,
            http_routes: BTreeMap::new(),
            http_allow_plain_http: false,
            db_tables: BTreeMap::new(),
            active_txs: BTreeMap::new(),
            next_tx_id: 1,
            event_topics: BTreeMap::new(),
            event_read_cursors: BTreeMap::new(),
            seen_event_keys: BTreeSet::new(),
            jwt_registry: BTreeMap::new(),
            revoked_jtis: BTreeSet::new(),
            tls_peers: BTreeMap::new(),
            op_count: 0,
            trace_digest: FNV1A_OFFSET_BASIS,
        }
    }

    fn record_trace(&mut self, tag: u64, detail: &[u8]) {
        self.op_count += 1;
        self.trace_digest = fnv1a_mix_u64(self.trace_digest, tag);
        self.trace_digest = fnv1a_mix_u64(self.trace_digest, self.monotonic_ns);
        self.trace_digest = fnv1a_mix_bytes(self.trace_digest, detail);
    }

    fn should_inject_panic(&mut self) -> bool {
        self.rng.chance_bps(self.faults.panic_fault_bps)
    }
}

/// 100% deterministic simulation adapter implementing all 7 Zone C host ports.
///
/// Cloning `SimHostAdapter` shares the same underlying deterministic simulation state,
/// allowing `ZoneCHostAdapterRegistry::from_sim(sim)` to coordinate clock, faults,
/// storage, and trace digests across all 7 ports with exact DST replay parity.
#[derive(Debug, Clone)]
pub struct SimHostAdapter {
    inner: Arc<Mutex<SimHostState>>,
}

impl SimHostAdapter {
    pub fn new(seed: u64, faults: SimFaultConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SimHostState::new(seed, faults))),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, SimHostState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Registers a deterministic HTTP response for `(method, url)`.
    pub fn register_http_route(
        &self,
        method: HttpMethod,
        url: impl Into<String>,
        response: HttpResponse,
    ) {
        let mut st = self.lock_state();
        st.http_routes
            .entry(method)
            .or_default()
            .insert(url.into(), response);
    }

    /// Configures whether plain `http://` URLs are accepted in simulation (defaults to `false`).
    pub fn set_allow_plain_http(&self, allow: bool) {
        let mut st = self.lock_state();
        st.http_allow_plain_http = allow;
    }

    /// Seeds initial rows for a simulated database table.
    pub fn seed_db_table(&self, table: impl Into<String>, rows: Vec<DbRow>) {
        let mut st = self.lock_state();
        st.db_tables.insert(table.into(), rows);
    }

    /// Registers a valid JWT token string and its corresponding claims.
    pub fn register_jwt(&self, token: impl Into<String>, claims: AuthClaims) {
        let mut st = self.lock_state();
        st.jwt_registry.insert(token.into(), claims);
    }

    /// Revokes a JWT by its `jti`.
    pub fn revoke_jti(&self, jti: impl Into<String>) {
        let mut st = self.lock_state();
        st.revoked_jtis.insert(jti.into());
    }

    /// Registers a trusted TLS peer certificate (DER bytes -> identity).
    pub fn register_tls_peer(&self, cert_der: Vec<u8>, identity: TlsPeerIdentity) {
        let mut st = self.lock_state();
        st.tls_peers.insert(cert_der, identity);
    }

    /// Returns the number of active uncommitted database transactions.
    pub fn active_tx_count(&self) -> usize {
        self.lock_state().active_txs.len()
    }

    /// Returns the cumulative deterministic trace digest across all port operations.
    pub fn trace_digest(&self) -> u64 {
        self.lock_state().trace_digest
    }

    /// Returns the total simulated operations recorded on this adapter.
    pub fn op_count(&self) -> u64 {
        self.lock_state().op_count
    }

    /// Returns the current SplitMix64 internal state word.
    pub fn rng_state(&self) -> u64 {
        self.lock_state().rng.state()
    }
}

#[inline]
fn is_blocked_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let [o0, o1, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o0 == 0
        || (o0 == 100 && (o1 & 0b1100_0000) == 64)
}

#[inline]
fn is_blocked_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    let [seg0, seg1, seg2, seg3, seg4, seg5, ..] = ip.segments();
    // Unique local (fc00::/7), link-local (fe80::/10), deprecated site-local (fec0::/10)
    if (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80 || (seg0 & 0xffc0) == 0xfec0 {
        return true;
    }
    // NAT64 well-known prefix (64:ff9b::/96) and local-use prefix (64:ff9b:1::/48)
    if seg0 == 0x0064
        && seg1 == 0xff9b
        && ((seg2 == 0 && seg3 == 0 && seg4 == 0 && seg5 == 0) || seg2 == 0x0001)
    {
        return true;
    }
    // 6to4 (2002::/16) and Teredo (2001::/32)
    if seg0 == 0x2002 || (seg0 == 0x2001 && seg1 == 0x0000) {
        return true;
    }
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(v4);
    }
    if let Some(v4) = ip.to_ipv4() {
        return is_blocked_ipv4(v4);
    }
    false
}

#[inline]
fn is_numeric_label(label: &str) -> bool {
    if label.is_empty() {
        return false;
    }
    if let Some(hex) = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"))
    {
        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        label.bytes().all(|b| b.is_ascii_digit())
    }
}

#[inline]
fn is_obfuscated_ip_host(host: &str) -> bool {
    // Any single-integer or multi-part all-numeric/octal/hex IPv4 literal
    // that failed strict decimal `Ipv4Addr` parsing (e.g. `2130706433`,
    // `0x7f000001`, `0177.0.0.1`, `017700000001`, `127.1`) is blocked.
    let mut count = 0usize;
    for part in host.split('.') {
        count += 1;
        if count > 4 || !is_numeric_label(part) {
            return false;
        }
    }
    count > 0
}

#[inline]
fn eq_or_subdomain_ignore_ascii_case(host: &str, domain: &str) -> bool {
    if host.len() == domain.len() {
        host.eq_ignore_ascii_case(domain)
    } else if host.len() > domain.len() {
        let split = host.len() - domain.len();
        host.as_bytes().get(split - 1).copied() == Some(b'.')
            && host
                .as_bytes()
                .get(split..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(domain.as_bytes()))
    } else {
        false
    }
}

pub(super) fn is_ssrf_blocked_url(url: &str) -> bool {
    if url
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return true;
    }
    let bytes = url.as_bytes();
    let after_scheme = if bytes
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"https://"))
    {
        url.get(8..).unwrap_or("")
    } else if bytes
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http://"))
    {
        url.get(7..).unwrap_or("")
    } else {
        return true;
    };
    let authority = after_scheme
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return true;
    }

    if authority.starts_with('[') {
        let Some(close_idx) = authority.find(']') else {
            return true;
        };
        let Some(ipv6_str) = authority.get(1..close_idx) else {
            return true;
        };
        let Some(rest) = authority.get(close_idx + 1..) else {
            return true;
        };
        if !rest.is_empty() {
            match rest.strip_prefix(':') {
                Some(port_str) if !port_str.is_empty() && port_str.parse::<u16>().is_ok() => {}
                _ => return true,
            }
        }
        if ipv6_str.is_empty() || ipv6_str.contains('%') {
            return true;
        }
        return match ipv6_str.parse::<std::net::Ipv6Addr>() {
            Ok(v6) => is_blocked_ipv6(v6),
            Err(_) => true,
        };
    }

    if authority.contains('[') || authority.contains(']') {
        return true;
    }

    let host = match authority.rsplit_once(':') {
        Some((h, port_str)) => {
            if h.contains(':') || port_str.is_empty() || port_str.parse::<u16>().is_err() {
                return true;
            }
            h
        }
        None => authority,
    };

    let host_clean = host.trim_end_matches('.');
    if host_clean.is_empty()
        || eq_or_subdomain_ignore_ascii_case(host_clean, "localhost")
        || host_clean.eq_ignore_ascii_case("localhost.localdomain")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "metadata.google.internal")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "metadata.goog")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "instance-data")
    {
        return true;
    }

    if let Ok(v4) = host_clean.parse::<std::net::Ipv4Addr>() {
        return is_blocked_ipv4(v4);
    }

    is_obfuscated_ip_host(host_clean)
}

impl HttpHostPort for SimHostAdapter {
    fn execute(
        &mut self,
        request: HttpRequest,
    ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(1_000);
            st.record_trace(0x01, request.url.as_bytes());
            let timeout_bps = st.faults.http_timeout_bps;
            let timeout_hit = st.rng.chance_bps(timeout_bps);
            if st.should_inject_panic() {
                (true, Err(HttpPortError::TransportFailure(String::new())))
            } else if !request.url.starts_with("https://")
                && !(st.http_allow_plain_http && request.url.starts_with("http://"))
            {
                (false, Err(HttpPortError::InvalidScheme(request.url)))
            } else if is_ssrf_blocked_url(&request.url) {
                (false, Err(HttpPortError::SsrfBlocked(request.url)))
            } else if timeout_hit {
                (
                    false,
                    Err(HttpPortError::Timeout {
                        timeout_ms: request.timeout_ms,
                    }),
                )
            } else if let Some(resp) = st
                .http_routes
                .get(&request.method)
                .and_then(|routes| routes.get(request.url.as_str()))
                .cloned()
            {
                let now_ns = st.utc_ns;
                (
                    false,
                    Ok(IngressTainted::new(
                        resp,
                        HostPortKind::Http,
                        request.url,
                        now_ns,
                    )),
                )
            } else {
                (false, Err(HttpPortError::RouteNotFound(request.url)))
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_http_injected_panic");
            #[cfg(not(test))]
            return Err(HttpPortError::TransportFailure(
                "sim_http_injected_fault".to_string(),
            ));
        }
        result
    }
}

impl DbHostPort for SimHostAdapter {
    fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError> {
        let (inject_panic, token) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(500);
            let id = st.next_tx_id;
            st.next_tx_id = st.next_tx_id.wrapping_add(1);
            st.record_trace(0x0201, &id.to_le_bytes());
            if st.should_inject_panic() {
                (true, DbTxToken(0))
            } else {
                let staged_rows = st.db_tables.clone();
                st.active_txs.insert(id, SimTxState { staged_rows });
                (false, DbTxToken(id))
            }
        };
        if inject_panic {
            #[cfg(test)]
            panic!("sim_db_begin_tx_injected_panic");
            #[cfg(not(test))]
            return Err(DbPortError::ConnectionFailed(
                "sim_db_begin_tx_injected_fault".to_string(),
            ));
        }
        Ok(token)
    }

    fn query(&mut self, query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(1_000);
            st.record_trace(0x0202, query.sql.as_bytes());
            let conflict_bps = st.faults.db_conflict_bps;
            let conflict_hit = st.rng.chance_bps(conflict_bps);
            if st.should_inject_panic() {
                (true, Err(DbPortError::SerializationConflict))
            } else if conflict_hit {
                (false, Err(DbPortError::SerializationConflict))
            } else {
                let trimmed = query.sql.trim();
                let mut parts = trimmed.split_whitespace();
                let (Some(verb_raw), Some(table)) = (parts.next(), parts.next()) else {
                    return Err(DbPortError::QueryRejected(
                        "expected '<SELECT|INSERT> <table>'".to_string(),
                    ));
                };
                let now_ns = st.utc_ns;

                if verb_raw.eq_ignore_ascii_case("SELECT") {
                    let rows_opt = match query.tx_id {
                        Some(DbTxToken(tx_id)) => st
                            .active_txs
                            .get(&tx_id)
                            .map(|tx| tx.staged_rows.get(table).cloned().unwrap_or_default()),
                        None => Some(st.db_tables.get(table).cloned().unwrap_or_default()),
                    };
                    match rows_opt {
                        Some(rows) => (
                            false,
                            Ok(IngressTainted::new(
                                DbQueryResult {
                                    rows,
                                    rows_affected: 0,
                                },
                                HostPortKind::Db,
                                format!("db:select:{table}"),
                                now_ns,
                            )),
                        ),
                        None => (
                            false,
                            Err(DbPortError::TxNotFound(query.tx_id.map_or(0, |t| t.0))),
                        ),
                    }
                } else if verb_raw.eq_ignore_ascii_case("INSERT") {
                    if query.read_only {
                        (
                            false,
                            Err(DbPortError::QueryRejected(
                                "INSERT forbidden on read_only query".to_string(),
                            )),
                        )
                    } else {
                        let mut columns = BTreeMap::new();
                        for (idx, val) in query.params.into_iter().enumerate() {
                            columns.insert(format!("p{idx}"), val);
                        }
                        let row = DbRow { columns };
                        match query.tx_id {
                            Some(DbTxToken(tx_id)) => {
                                if let Some(tx) = st.active_txs.get_mut(&tx_id) {
                                    if let Some(rows) = tx.staged_rows.get_mut(table) {
                                        rows.push(row);
                                    } else {
                                        tx.staged_rows.insert(table.to_string(), vec![row]);
                                    }
                                    (
                                        false,
                                        Ok(IngressTainted::new(
                                            DbQueryResult {
                                                rows: Vec::new(),
                                                rows_affected: 1,
                                            },
                                            HostPortKind::Db,
                                            format!("db:insert:{table}"),
                                            now_ns,
                                        )),
                                    )
                                } else {
                                    (false, Err(DbPortError::TxNotFound(tx_id)))
                                }
                            }
                            None => {
                                if let Some(rows) = st.db_tables.get_mut(table) {
                                    rows.push(row);
                                } else {
                                    st.db_tables.insert(table.to_string(), vec![row]);
                                }
                                (
                                    false,
                                    Ok(IngressTainted::new(
                                        DbQueryResult {
                                            rows: Vec::new(),
                                            rows_affected: 1,
                                        },
                                        HostPortKind::Db,
                                        format!("db:insert:{table}"),
                                        now_ns,
                                    )),
                                )
                            }
                        }
                    }
                } else {
                    (
                        false,
                        Err(DbPortError::QueryRejected(format!(
                            "unsupported SQL verb '{}'",
                            verb_raw.to_ascii_uppercase()
                        ))),
                    )
                }
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_db_query_injected_panic");
            #[cfg(not(test))]
            return Err(DbPortError::ConnectionFailed(
                "sim_db_query_injected_fault".to_string(),
            ));
        }
        result
    }

    fn commit_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0203, &tx.0.to_le_bytes());
        let staged = st
            .active_txs
            .remove(&tx.0)
            .ok_or(DbPortError::TxNotFound(tx.0))?;
        st.db_tables = staged.staged_rows;
        Ok(())
    }

    fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(250);
        st.record_trace(0x0204, &tx.0.to_le_bytes());
        st.active_txs
            .remove(&tx.0)
            .ok_or(DbPortError::TxNotFound(tx.0))?;
        Ok(())
    }
}

impl EventBusHostPort for SimHostAdapter {
    fn publish(&mut self, event: EventEnvelope) -> Result<EventPublishReceipt, EventBusPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(500);
            st.record_trace(0x0301, event.topic.as_bytes());
            let drop_bps = st.faults.event_drop_bps;
            let drop_hit = st.rng.chance_bps(drop_bps);
            if st.should_inject_panic() {
                (
                    true,
                    Err(EventBusPortError::BrokerUnavailable(String::new())),
                )
            } else if event.topic.trim().is_empty() {
                (false, Err(EventBusPortError::InvalidTopic(event.topic)))
            } else if event.payload.len() > MAX_EVENT_PAYLOAD_BYTES {
                (
                    false,
                    Err(EventBusPortError::PayloadTooLarge {
                        actual: event.payload.len(),
                        max: MAX_EVENT_PAYLOAD_BYTES,
                    }),
                )
            } else if !event.idempotency_key.is_empty()
                && st.seen_event_keys.contains(&event.idempotency_key)
            {
                (
                    false,
                    Err(EventBusPortError::DuplicateIdempotencyKey(
                        event.idempotency_key,
                    )),
                )
            } else if drop_hit {
                (
                    false,
                    Err(EventBusPortError::BrokerUnavailable(
                        "deterministic_sim_drop".to_string(),
                    )),
                )
            } else {
                if !event.idempotency_key.is_empty() {
                    st.seen_event_keys.insert(event.idempotency_key);
                }
                let partition =
                    (fnv1a_mix_bytes(FNV1A_OFFSET_BASIS, event.partition_key.as_bytes()) % 8)
                        as u32;
                let offset = if let Some(queue) = st.event_topics.get_mut(event.topic.as_str()) {
                    let offset = queue.len() as u64;
                    queue.push(PolledEvent {
                        topic: event.topic.clone(),
                        partition,
                        offset,
                        partition_key: event.partition_key,
                        payload: event.payload,
                        headers: event.headers,
                    });
                    offset
                } else {
                    let queue = vec![PolledEvent {
                        topic: event.topic.clone(),
                        partition,
                        offset: 0,
                        partition_key: event.partition_key,
                        payload: event.payload,
                        headers: event.headers,
                    }];
                    st.event_topics.insert(event.topic.clone(), queue);
                    0
                };
                (
                    false,
                    Ok(EventPublishReceipt {
                        topic: event.topic,
                        partition,
                        offset,
                    }),
                )
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_events_publish_injected_panic");
            #[cfg(not(test))]
            return Err(EventBusPortError::BrokerUnavailable(
                "sim_events_publish_injected_fault".to_string(),
            ));
        }
        result
    }

    fn poll(
        &mut self,
        topic: &str,
        max_records: usize,
    ) -> Result<Vec<IngressTainted<PolledEvent>>, EventBusPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0302, topic.as_bytes());
        if topic.trim().is_empty() {
            return Err(EventBusPortError::InvalidTopic(topic.to_string()));
        }
        let cursor = *st.event_read_cursors.get(topic).unwrap_or(&0);
        let now_ns = st.utc_ns;
        let tainted: Vec<IngressTainted<PolledEvent>> = if let Some(q) = st.event_topics.get(topic)
        {
            let available = q.len().saturating_sub(cursor);
            let take_count = available.min(max_records);
            let mut out = Vec::with_capacity(take_count);
            for ev in q.iter().skip(cursor).take(take_count) {
                let origin = format!("event:{}:{}", ev.topic, ev.offset);
                out.push(IngressTainted::new(
                    ev.clone(),
                    HostPortKind::EventBus,
                    origin,
                    now_ns,
                ));
            }
            out
        } else {
            Vec::new()
        };
        let next_cursor = cursor + tainted.len();
        if let Some(c) = st.event_read_cursors.get_mut(topic) {
            *c = next_cursor;
        } else {
            st.event_read_cursors.insert(topic.to_string(), next_cursor);
        }
        Ok(tainted)
    }
}

impl MonotonicClockPort for SimHostAdapter {
    fn now_monotonic_ns(&mut self) -> Result<MonotonicInstantNs, ClockPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st
            .monotonic_ns
            .checked_add(100)
            .ok_or(ClockPortError::Overflow)?;
        let now = st.monotonic_ns;
        st.record_trace(0x0401, &now.to_le_bytes());
        Ok(MonotonicInstantNs(now))
    }

    fn now_utc_ns(&mut self) -> Result<UtcTimestampNs, ClockPortError> {
        let mut st = self.lock_state();
        let mut skew_ns: i128 = 0;
        let clock_skew_bps = st.faults.clock_skew_bps;
        if st.rng.chance_bps(clock_skew_bps) {
            let bound = st.faults.max_clock_skew_ms.unsigned_abs().max(1);
            let mag_ms = (st.rng.next_range(bound) + 1) as i128;
            let signed_ms = if st.rng.next_range(2) == 0 {
                mag_ms
            } else {
                -mag_ms
            };
            skew_ns = signed_ms * 1_000_000;
        }
        let observed = st
            .utc_ns
            .checked_add(i128::from(st.monotonic_ns))
            .and_then(|v| v.checked_add(skew_ns))
            .ok_or(ClockPortError::Overflow)?;
        st.record_trace(0x0402, &observed.to_le_bytes());
        Ok(UtcTimestampNs(observed))
    }

    fn advance_ns(&mut self, delta_ns: u64) -> Result<MonotonicInstantNs, ClockPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st
            .monotonic_ns
            .checked_add(delta_ns)
            .ok_or(ClockPortError::Overflow)?;
        let now = st.monotonic_ns;
        st.record_trace(0x0403, &delta_ns.to_le_bytes());
        Ok(MonotonicInstantNs(now))
    }
}

impl DecimalHostPort for SimHostAdapter {
    fn parse(&self, raw: &str) -> Result<FixedDecimal, DecimalPortError> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        let (negative, unsigned_str) = if let Some(rest) = s.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            (false, rest)
        } else {
            (false, s)
        };
        if unsigned_str.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }

        let mut parts = unsigned_str.split('.');
        let int_part = parts.next().unwrap_or("");
        let frac_part = parts.next();
        if parts.next().is_some() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }

        let frac_str = frac_part.unwrap_or("");
        if int_part.is_empty() && frac_str.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_str.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        let scale = u32::try_from(frac_str.len()).map_err(|_| DecimalPortError::Overflow)?;
        if scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(scale));
        }

        let mut mag: u128 = 0;
        for b in int_part.bytes().chain(frac_str.bytes()) {
            let d = u128::from(b - b'0');
            mag = mag
                .checked_mul(10)
                .and_then(|v| v.checked_add(d))
                .ok_or(DecimalPortError::Overflow)?;
        }
        let mantissa = u128_to_signed_i128(mag, negative)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn add(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let (a, b, scale) = align_decimals(lhs, rhs)?;
        let mantissa = a.checked_add(b).ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn sub(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let (a, b, scale) = align_decimals(lhs, rhs)?;
        let mantissa = a.checked_sub(b).ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn mul(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let scale = lhs
            .scale
            .checked_add(rhs.scale)
            .ok_or(DecimalPortError::Overflow)?;
        if scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(scale));
        }
        let mantissa = lhs
            .mantissa
            .checked_mul(rhs.mantissa)
            .ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn div(
        &self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
        target_scale: u32,
        mode: RoundingMode,
    ) -> Result<FixedDecimal, DecimalPortError> {
        if rhs.mantissa == 0 {
            return Err(DecimalPortError::DivisionByZero);
        }
        if target_scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(target_scale));
        }
        let negative = (lhs.mantissa < 0) ^ (rhs.mantissa < 0);
        let mut num = lhs.mantissa.unsigned_abs();
        let mut den = rhs.mantissa.unsigned_abs();

        let target_plus_rhs = target_scale
            .checked_add(rhs.scale)
            .ok_or(DecimalPortError::Overflow)?;
        if target_plus_rhs >= lhs.scale {
            let factor = pow10_u128(target_plus_rhs - lhs.scale)?;
            num = num.checked_mul(factor).ok_or(DecimalPortError::Overflow)?;
        } else {
            let factor = pow10_u128(lhs.scale - target_plus_rhs)?;
            den = den.checked_mul(factor).ok_or(DecimalPortError::Overflow)?;
        }

        let q = num / den;
        let r = num % den;
        let rounded_mag = match mode {
            RoundingMode::Truncate => q,
            RoundingMode::Floor => {
                if negative && r != 0 {
                    q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                } else {
                    q
                }
            }
            RoundingMode::Ceil => {
                if !negative && r != 0 {
                    q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                } else {
                    q
                }
            }
            RoundingMode::HalfEven => {
                if r == 0 {
                    q
                } else {
                    match r.cmp(&(den - r)) {
                        std::cmp::Ordering::Greater => {
                            q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                        }
                        std::cmp::Ordering::Equal => {
                            if q % 2 == 1 {
                                q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                            } else {
                                q
                            }
                        }
                        std::cmp::Ordering::Less => q,
                    }
                }
            }
        };

        let mantissa = u128_to_signed_i128(rounded_mag, negative)?;
        Ok(FixedDecimal {
            mantissa,
            scale: target_scale,
        })
    }
}

impl CryptoHostPort for SimHostAdapter {
    fn hash(
        &self,
        algorithm: HashAlgorithm,
        domain: &str,
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError> {
        const MAX_DOMAIN: usize = 256;
        if domain.len() > MAX_DOMAIN {
            return Err(CryptoPortError::DomainTooLong {
                actual: domain.len(),
                max: MAX_DOMAIN,
            });
        }
        let bytes = match algorithm {
            HashAlgorithm::Sha256 => {
                if domain.is_empty() {
                    sha256_bytes(data)
                } else {
                    let mut buf = Vec::with_capacity(8 + domain.len() + data.len());
                    buf.extend_from_slice(&(domain.len() as u64).to_be_bytes());
                    buf.extend_from_slice(domain.as_bytes());
                    buf.extend_from_slice(data);
                    sha256_bytes(&buf)
                }
            }
            HashAlgorithm::Blake3 => {
                let mut hasher = if domain.is_empty() {
                    blake3::Hasher::new()
                } else {
                    blake3::Hasher::new_derive_key(domain)
                };
                hasher.update(data);
                *hasher.finalize().as_bytes()
            }
        };
        Ok(CryptoDigest { algorithm, bytes })
    }

    fn keyed_mac(
        &self,
        algorithm: HashAlgorithm,
        key: &[u8],
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError> {
        if key.is_empty() {
            return Err(CryptoPortError::EmptyKey);
        }
        let bytes = match algorithm {
            HashAlgorithm::Blake3 => {
                let key_32: [u8; 32] = if key.len() == 32 {
                    let mut exact = [0u8; 32];
                    exact.copy_from_slice(key);
                    exact
                } else {
                    *blake3::hash(key).as_bytes()
                };
                let mut hasher = blake3::Hasher::new_keyed(&key_32);
                hasher.update(data);
                *hasher.finalize().as_bytes()
            }
            HashAlgorithm::Sha256 => {
                let mut block_key = [0u8; 64];
                if key.len() > 64 {
                    let hashed = sha256_bytes(key);
                    if let Some(dst) = block_key.get_mut(..32) {
                        dst.copy_from_slice(&hashed);
                    }
                } else if let Some(dst) = block_key.get_mut(..key.len()) {
                    dst.copy_from_slice(key);
                }

                let mut ipad = [0x36u8; 64];
                let mut opad = [0x5cu8; 64];
                for ((ip, op), &bk) in ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter()) {
                    *ip ^= bk;
                    *op ^= bk;
                }

                let mut inner_buf = Vec::with_capacity(64 + data.len());
                inner_buf.extend_from_slice(&ipad);
                inner_buf.extend_from_slice(data);
                let inner_digest = sha256_bytes(&inner_buf);

                let mut outer_buf = [0u8; 96];
                if let Some(dst) = outer_buf.get_mut(..64) {
                    dst.copy_from_slice(&opad);
                }
                if let Some(dst) = outer_buf.get_mut(64..) {
                    dst.copy_from_slice(&inner_digest);
                }
                sha256_bytes(&outer_buf)
            }
        };
        Ok(CryptoDigest { algorithm, bytes })
    }

    fn constant_time_eq(&self, lhs: &[u8], rhs: &[u8]) -> bool {
        if lhs.len() != rhs.len() {
            return false;
        }
        let mut diff: u8 = 0;
        for (&a, &b) in lhs.iter().zip(rhs.iter()) {
            diff |= core::hint::black_box(a) ^ core::hint::black_box(b);
        }
        core::hint::black_box(diff) == 0
    }
}

impl AuthHostPort for SimHostAdapter {
    fn verify_jwt(
        &mut self,
        token: &str,
        expected_audience: &str,
        now_s: i64,
    ) -> Result<IngressTainted<AuthClaims>, AuthPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0701, expected_audience.as_bytes());

        if token.split('.').count() != 3 {
            return Err(AuthPortError::InvalidTokenFormat);
        }
        let claims = st
            .jwt_registry
            .get(token)
            .cloned()
            .ok_or(AuthPortError::SignatureMismatch)?;
        if st.revoked_jtis.contains(&claims.jti) {
            return Err(AuthPortError::RevokedToken(claims.jti));
        }
        if claims.audience != expected_audience {
            return Err(AuthPortError::AudienceMismatch {
                expected: expected_audience.to_string(),
                actual: claims.audience,
            });
        }
        if now_s >= claims.expires_at_s {
            return Err(AuthPortError::TokenExpired {
                expired_at_s: claims.expires_at_s,
                now_s,
            });
        }
        let now_ns = st.utc_ns;
        let origin = format!("jwt:{}", claims.issuer);
        Ok(IngressTainted::new(
            claims,
            HostPortKind::Auth,
            origin,
            now_ns,
        ))
    }

    fn verify_tls_peer(
        &mut self,
        cert_der: &[u8],
        expected_cn: &str,
    ) -> Result<IngressTainted<TlsPeerIdentity>, AuthPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0702, expected_cn.as_bytes());

        let peer = st
            .tls_peers
            .get(cert_der)
            .cloned()
            .ok_or_else(|| AuthPortError::UntrustedPeerCert(expected_cn.to_string()))?;
        if peer.common_name != expected_cn {
            return Err(AuthPortError::UntrustedPeerCert(peer.common_name));
        }
        let now_ns = st.utc_ns;
        let origin = format!("tls:{}", peer.common_name);
        Ok(IngressTainted::new(
            peer,
            HostPortKind::Auth,
            origin,
            now_ns,
        ))
    }
}

// ============================================================================
// 7. DST Parity Verification Driver (Aligned with `dst_1000_harness`)
// ============================================================================

/// Aggregated deterministic verification report across all 7 ports and `VoucherLedger`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimDstParityReport {
    pub seed: u64,
    pub steps_executed: usize,
    pub trace_digest: u64,
    pub telemetry: FirewallTelemetry,
    pub conservation_ok: bool,
    pub committed_vouchers: u64,
    pub aborted_vouchers: u64,
}

/// Runs a deterministic multi-port simulation exercising `ZoneCHostAdapterRegistry`,
/// `IngressTainted`/`verify_ingress`, panic containment, and `VoucherLedger` conservation.
pub fn run_sim_dst_parity_session(
    seed: u64,
    steps: usize,
    faults: SimFaultConfig,
) -> SimDstParityReport {
    let sim = SimHostAdapter::new(seed, faults);
    sim.register_http_route(
        HttpMethod::Post,
        "https://ledger.example.internal/v1/settle",
        HttpResponse {
            status_code: 200,
            headers: BTreeMap::new(),
            body: b"SETTLED".to_vec(),
        },
    );

    let mut scopes = BTreeSet::new();
    scopes.insert("ledger:write".to_string());
    let token = "hdr.payload.sig";
    sim.register_jwt(
        token,
        AuthClaims {
            subject: "svc-ledger".to_string(),
            issuer: "gift-auth".to_string(),
            audience: "gift-ledger".to_string(),
            scopes,
            issued_at_s: 1_700_000_000,
            expires_at_s: 1_900_000_000,
            jti: "jti-dst-001".to_string(),
        },
    );

    let mut registry = ZoneCHostAdapterRegistry::from_sim(sim.clone());
    let Ok(mut ledger) = VoucherLedger::new(1_000_000) else {
        return SimDstParityReport {
            seed,
            steps_executed: 0,
            trace_digest: sim.trace_digest(),
            telemetry: registry.telemetry().clone(),
            conservation_ok: false,
            committed_vouchers: 0,
            aborted_vouchers: 0,
        };
    };
    let mut committed_vouchers: u64 = 0;
    let mut aborted_vouchers: u64 = 0;

    for step in 0..steps {
        let voucher_id = ((u128::from(seed) & 0xFFFF_FFFF) << 32) | (step as u128 + 1);
        let amount: i128 = 250;
        if ledger
            .reserve(voucher_id, EffectTier::IdempotentKeyed, amount)
            .is_err()
        {
            continue;
        }

        // 1. Auth + ingress verification
        let auth_out = registry.auth_verify_jwt(token, "gift-ledger", 1_700_000_100);
        let auth_ok = match auth_out {
            HostAdapterOutcome::Ok(tainted) => {
                verify_ingress(tainted, "policy:ledger-auth", |claims| {
                    if claims.scopes.contains("ledger:write") {
                        Ok(())
                    } else {
                        Err("missing ledger:write scope".to_string())
                    }
                })
                .is_ok()
            }
            _ => false,
        };
        if !auth_ok {
            let _ = ledger.attempt_auto_void(voucher_id);
            aborted_vouchers += 1;
            continue;
        }

        // 2. Clock + Decimal + Crypto deterministic receipt
        let _ = registry.clock_now_monotonic_ns();
        let _ = registry.clock_now_utc_ns();
        let _ = registry.decimal_add(FixedDecimal::new(25_000, 2), FixedDecimal::new(0, 2));
        let receipt_hex = match registry.crypto_hash(
            HashAlgorithm::Sha256,
            "gift.dst.receipt",
            &voucher_id.to_le_bytes(),
        ) {
            HostAdapterOutcome::Ok(d) => d.to_hex(),
            _ => format!("fallback-{voucher_id}"),
        };

        // 3. HTTP settlement call under panic firewall
        let http_out = registry.http_execute(HttpRequest {
            method: HttpMethod::Post,
            url: "https://ledger.example.internal/v1/settle".to_string(),
            headers: BTreeMap::new(),
            body: receipt_hex.as_bytes().to_vec(),
            timeout_ms: 2_500,
            idempotency_key: Some(format!("idem-{voucher_id}")),
        });

        match http_out {
            HostAdapterOutcome::Ok(tainted_resp) => {
                let verified = verify_ingress(tainted_resp, "policy:http-200", |resp| {
                    if resp.status_code == 200 && resp.body == b"SETTLED" {
                        Ok(())
                    } else {
                        Err("unexpected settlement response".to_string())
                    }
                });
                if verified.is_ok() {
                    let _ = ledger.commit(voucher_id, receipt_hex.clone());
                    committed_vouchers += 1;
                    let _ = registry.events_publish(EventEnvelope {
                        topic: "ledger.settled".to_string(),
                        partition_key: format!("v-{voucher_id}"),
                        payload: receipt_hex.into_bytes(),
                        headers: BTreeMap::new(),
                        idempotency_key: format!("ev-{voucher_id}"),
                    });
                } else {
                    let _ = ledger.attempt_auto_void(voucher_id);
                    aborted_vouchers += 1;
                }
            }
            HostAdapterOutcome::TypedErr(_) | HostAdapterOutcome::ContainedPanic(_) => {
                // Indeterminate wire failure or contained host panic -> Belnap UnknownDisconnect
                let _ = ledger.mark_disconnect_unknown(voucher_id);
                let _ = ledger.apply_readonly_probe(
                    voucher_id,
                    ProbeResult::ConfirmedNotExecuted {
                        reason: "sim_host_fault_or_panic".to_string(),
                    },
                );
                if matches!(
                    ledger.state(voucher_id),
                    Some(BelnapVoucherState::Aborted { .. })
                ) {
                    aborted_vouchers += 1;
                }
            }
        }
    }

    SimDstParityReport {
        seed,
        steps_executed: steps,
        trace_digest: sim.trace_digest(),
        telemetry: registry.telemetry().clone(),
        conservation_ok: ledger.verify_budget_conservation(),
        committed_vouchers,
        aborted_vouchers,
    }
}
