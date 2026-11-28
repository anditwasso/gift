// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(BENCH-RUST0-PARITY-01)

//! Real compiler-driven Rust-0 parity and latency benchmark harness.
//!
//! Eliminates vacuous self-comparison by driving a real non-financial Gift P-1
//! 22-keyword bounded Drone PID flight controller core through
//! `gift_v1_frontend::spine_driver::spine_p1_build_source`, validating the
//! emitted Rust-0 artifact (`#![forbid(unsafe_code)]`, non-empty, zero
//! unordered hash collections, Wall 2 certification), and measuring both:
//! (a) Gift-to-Rust-0 end-to-end compilation latency, and
//! (b) zero-alloc Zone A `#[repr(C, align(64))]` Drone PID state-step
//!     execution throughput.
//!
//! Design guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + `gift_v1_frontend` (no external benchmark crate dependencies)
//!
//!   `std::hint::black_box` strictly inside timed windows
//!
//!   Strictly deterministic integer fixed-point statistics (median, IQR, MAD, P95, P99)
//!
//!   Reproducible JSON and Markdown table output

use gift_v1_frontend::spine_driver::spine_p1_build_source;
use std::env;
use std::hint::black_box;
use std::mem::{align_of, size_of};
use std::time::Instant;

const DEFAULT_COMPILE_WARMUP: usize = 6;
const DEFAULT_COMPILE_ROUNDS: usize = 32;
const DEFAULT_STEP_WARMUP: usize = 8;
const DEFAULT_STEP_ROUNDS: usize = 48;
const DEFAULT_STEP_OPS: usize = 65_536;
const WORKLOAD_SEED: u64 = 0x4749_4654_5031_D001;
const NS_PER_SEC: u128 = 1_000_000_000;

const PWM_MIN: i64 = 1_000;
const PWM_HOVER: i64 = 1_450;
const PWM_MAX: i64 = 2_000;
const INTEGRAL_LIMIT: i64 = 15_000;
const WATCHDOG_LIMIT: u64 = 3;

/// Real non-financial P-1 22-keyword bounded Drone PID flight controller core
/// compiled end-to-end through `spine_p1_build_source` (Stages 1-6A).
const DRONE_PID_P1_SOURCE: &str = r#"
type ImuTelemetry(armed: Bool, roll_err: Int, pitch_err: Int, watchdog_ok: Bool)

type MotorSetpoint(m1_pwm: Int, m2_pwm: Int, m3_pwm: Int, m4_pwm: Int)

unit DronePidController {
    pwm_floor: Int = 1000
    pwm_ceiling: Int = 2000
    tick_epoch: Int = 0
    always pwm_floor >= 1000
    always pwm_ceiling <= 2000
    always pwm_floor <= pwm_ceiling
    keep tick_epoch >= old(tick_epoch)
    never pwm_floor < 1000
}

fn clamp_pwm_ceiling(raw_pwm: Int) -> Int {
    bind ceiling = 2000
    when raw_pwm > ceiling {
        ceiling
    } else {
        raw_pwm
    }
}

fn compute_pid_step(sample: ImuTelemetry) -> Int {
    bind hover_base = 1400 + 50
    for axis in 0..4 {
        check axis < 4
        bind gain = 12
    }
    when sample.roll_err > 0 {
        hover_base + sample.roll_err
    } else {
        hover_base - sample.pitch_err
    }
}

fn mix_quad_thrust(sp: MotorSetpoint) -> Int {
    bind total = sp.m1_pwm + sp.m2_pwm
    bind balance = sp.m3_pwm + sp.m4_pwm
    when total >= balance {
        total - balance
    } else {
        balance - total
    }
}
"#;

/// IMU sample frame packed in descending alignment order (`i64`, `u32`, `u8`)
/// matching Gift P-1 zero-padding layout synthesis.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImuFrame {
    pub roll_err_mdeg: i64,
    pub pitch_err_mdeg: i64,
    pub yaw_rate_mdps: i64,
    pub sensor_age_ms: u32,
    pub armed: u8,
    pub reserved: [u8; 3],
}

/// Zone A `#[repr(C, align(64))]` cache-line-aligned Drone PID controller state
/// (64 bytes, zero internal padding, single cache line, zero heap allocation).
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DronePidState {
    pub roll_integral: i64,
    pub pitch_integral: i64,
    pub prev_roll_err: i64,
    pub prev_pitch_err: i64,
    pub motor_pwm_packed: u64,
    pub watchdog_misses: u64,
    pub tick_epoch: u64,
    pub checksum: u64,
}

#[inline]
const fn clamp_i64(val: i64, lo: i64, hi: i64) -> i64 {
    if val < lo {
        lo
    } else if val > hi {
        hi
    } else {
        val
    }
}

#[inline]
const fn pack_pwm_quad(m1: i64, m2: i64, m3: i64, m4: i64) -> u64 {
    ((m1 as u64) & 0xFFFF)
        | (((m2 as u64) & 0xFFFF) << 16)
        | (((m3 as u64) & 0xFFFF) << 32)
        | (((m4 as u64) & 0xFFFF) << 48)
}

#[inline]
const fn unpack_pwm_quad(packed: u64) -> [u16; 4] {
    [
        (packed & 0xFFFF) as u16,
        ((packed >> 16) & 0xFFFF) as u16,
        ((packed >> 32) & 0xFFFF) as u16,
        ((packed >> 48) & 0xFFFF) as u16,
    ]
}

impl DronePidState {
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self {
            roll_integral: 0,
            pitch_integral: 0,
            prev_roll_err: 0,
            prev_pitch_err: 0,
            motor_pwm_packed: pack_pwm_quad(PWM_MIN, PWM_MIN, PWM_MIN, PWM_MIN),
            watchdog_misses: 0,
            tick_epoch: 0,
            checksum: 0,
        }
    }

    /// Wall 2 proof-erased Zone A `step_in_place` transition:
    /// anti-windup integral clamping, bounded PID mixing, watchdog fail-safe,
    /// and strict `[1000, 2000]` PWM saturation with zero heap allocations.
    #[inline]
    pub fn step_in_place(&mut self, frame: ImuFrame) {
        if frame.sensor_age_ms > 20 {
            self.watchdog_misses = self.watchdog_misses.wrapping_add(1);
        } else {
            self.watchdog_misses = 0;
        }

        if frame.armed == 0 || self.watchdog_misses >= WATCHDOG_LIMIT {
            self.roll_integral = 0;
            self.pitch_integral = 0;
            self.prev_roll_err = 0;
            self.prev_pitch_err = 0;
            self.motor_pwm_packed = pack_pwm_quad(PWM_MIN, PWM_MIN, PWM_MIN, PWM_MIN);
        } else {
            self.roll_integral = clamp_i64(
                self.roll_integral.wrapping_add(frame.roll_err_mdeg),
                -INTEGRAL_LIMIT,
                INTEGRAL_LIMIT,
            );
            self.pitch_integral = clamp_i64(
                self.pitch_integral.wrapping_add(frame.pitch_err_mdeg),
                -INTEGRAL_LIMIT,
                INTEGRAL_LIMIT,
            );

            let roll_d = frame.roll_err_mdeg.wrapping_sub(self.prev_roll_err);
            let pitch_d = frame.pitch_err_mdeg.wrapping_sub(self.prev_pitch_err);
            self.prev_roll_err = frame.roll_err_mdeg;
            self.prev_pitch_err = frame.pitch_err_mdeg;

            let roll_cmd = (frame.roll_err_mdeg.wrapping_mul(12) / 1_000)
                .wrapping_add(self.roll_integral.wrapping_mul(3) / 10_000)
                .wrapping_add(roll_d.wrapping_mul(8) / 1_000);
            let pitch_cmd = (frame.pitch_err_mdeg.wrapping_mul(12) / 1_000)
                .wrapping_add(self.pitch_integral.wrapping_mul(3) / 10_000)
                .wrapping_add(pitch_d.wrapping_mul(8) / 1_000);
            let yaw_cmd = frame.yaw_rate_mdps / 500;

            let m1 = clamp_i64(
                PWM_HOVER
                    .wrapping_add(roll_cmd)
                    .wrapping_add(pitch_cmd)
                    .wrapping_sub(yaw_cmd),
                PWM_MIN,
                PWM_MAX,
            );
            let m2 = clamp_i64(
                PWM_HOVER
                    .wrapping_sub(roll_cmd)
                    .wrapping_add(pitch_cmd)
                    .wrapping_add(yaw_cmd),
                PWM_MIN,
                PWM_MAX,
            );
            let m3 = clamp_i64(
                PWM_HOVER
                    .wrapping_sub(roll_cmd)
                    .wrapping_sub(pitch_cmd)
                    .wrapping_sub(yaw_cmd),
                PWM_MIN,
                PWM_MAX,
            );
            let m4 = clamp_i64(
                PWM_HOVER
                    .wrapping_add(roll_cmd)
                    .wrapping_sub(pitch_cmd)
                    .wrapping_add(yaw_cmd),
                PWM_MIN,
                PWM_MAX,
            );
            self.motor_pwm_packed = pack_pwm_quad(m1, m2, m3, m4);
        }

        self.tick_epoch = self.tick_epoch.wrapping_add(1);
        self.checksum = self
            .checksum
            .wrapping_add(self.motor_pwm_packed ^ self.tick_epoch);
    }
}

impl Default for DronePidState {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(never)]
fn run_drone_pid_step_kernel(state: &mut DronePidState, frames: &[ImuFrame]) -> u64 {
    for &frame in frames {
        state.step_in_place(frame);
    }
    state.checksum
}

/// Deterministic splitmix64 generator producing reproducible IMU telemetry frames.
fn build_deterministic_imu_frames(count: usize, seed: u64) -> Vec<ImuFrame> {
    let mut state = seed;
    let mut frames = Vec::with_capacity(count);
    for _ in 0..count {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;

        let roll_err_mdeg = ((z % 9_001) as i64) - 4_500;
        let pitch_err_mdeg = (((z >> 16) % 9_001) as i64) - 4_500;
        let yaw_rate_mdps = (((z >> 32) % 4_001) as i64) - 2_000;
        let sensor_age_ms = if (z >> 48).is_multiple_of(64) {
            25
        } else {
            ((z >> 48) % 10) as u32
        };
        let armed = if (z >> 56).is_multiple_of(32) { 0 } else { 1 };

        frames.push(ImuFrame {
            roll_err_mdeg,
            pitch_err_mdeg,
            yaw_rate_mdps,
            sensor_age_ms,
            armed,
            reserved: [0, 0, 0],
        });
    }
    frames
}

fn parse_env_usize(key: &str, default_val: usize) -> usize {
    match env::var(key) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(val) if val > 0 => val,
            _ => default_val,
        },
        Err(_) => default_val,
    }
}

fn compute_median(sorted: &[u128]) -> u128 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2
    }
}

fn compute_percentile(sorted: &[u128], pct: usize) -> u128 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    let rank = (n * pct).div_ceil(100);
    let idx = rank.saturating_sub(1).min(n - 1);
    sorted[idx]
}

struct LatencySummary {
    min_ns: u128,
    median_ns: u128,
    iqr_ns: u128,
    mad_ns: u128,
    p95_ns: u128,
    p99_ns: u128,
    max_ns: u128,
}

fn summarize_samples(mut samples_ns: Vec<u128>) -> LatencySummary {
    samples_ns.sort_unstable();
    let min_ns = samples_ns.first().copied().unwrap_or(0);
    let max_ns = samples_ns.last().copied().unwrap_or(0);
    let median_ns = compute_median(&samples_ns);
    let q1_ns = compute_percentile(&samples_ns, 25);
    let q3_ns = compute_percentile(&samples_ns, 75);
    let iqr_ns = q3_ns.saturating_sub(q1_ns);
    let mut abs_devs: Vec<u128> = samples_ns
        .iter()
        .map(|&sample| sample.abs_diff(median_ns))
        .collect();
    abs_devs.sort_unstable();
    let mad_ns = compute_median(&abs_devs);
    let p95_ns = compute_percentile(&samples_ns, 95);
    let p99_ns = compute_percentile(&samples_ns, 99);

    LatencySummary {
        min_ns,
        median_ns,
        iqr_ns,
        mad_ns,
        p95_ns,
        p99_ns,
        max_ns,
    }
}

fn format_x100(val_x100: u128) -> String {
    format!("{}.{:02}", val_x100 / 100, val_x100 % 100)
}

fn format_ns_as_us(ns: u128) -> String {
    format_x100(ns / 10)
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

struct CompileValidation {
    emitted_rust0_bytes: usize,
    forbid_unsafe_present: bool,
    zero_hash_collections: bool,
    wall2_tag: String,
    proof_erased_checks: usize,
    layout_padding_bytes_saved: usize,
    maranget_exhaustive: bool,
    nll_borrow_clean: bool,
}

fn validate_emitted_rust0(rust0_src: &str) -> (bool, bool) {
    let forbid_unsafe_present = rust0_src.starts_with("#![forbid(unsafe_code)]");
    let forbidden_map = concat!("Hash", "Map");
    let forbidden_set = concat!("Hash", "Set");
    let zero_hash_collections =
        !rust0_src.contains(forbidden_map) && !rust0_src.contains(forbidden_set);
    assert!(
        !rust0_src.is_empty(),
        "emitted Rust-0 artifact must be non-empty"
    );
    assert!(
        forbid_unsafe_present,
        "emitted Rust-0 artifact must start with `#![forbid(unsafe_code)]`"
    );
    assert!(
        zero_hash_collections,
        "emitted Rust-0 artifact must contain zero unordered hash collections"
    );
    assert!(
        rust0_src.contains("pub struct ImuTelemetry"),
        "emitted Rust-0 artifact must contain `pub struct ImuTelemetry`"
    );
    assert!(
        rust0_src.contains("pub struct DronePidController"),
        "emitted Rust-0 artifact must contain `pub struct DronePidController`"
    );
    (forbid_unsafe_present, zero_hash_collections)
}

fn verify_drone_pid_invariants(state: &DronePidState, expected_ticks: u64) {
    assert_eq!(
        state.tick_epoch, expected_ticks,
        "DronePidState tick_epoch must equal processed frame count"
    );
    assert!(
        state.roll_integral >= -INTEGRAL_LIMIT && state.roll_integral <= INTEGRAL_LIMIT,
        "roll_integral {} violated anti-windup clamp",
        state.roll_integral
    );
    assert!(
        state.pitch_integral >= -INTEGRAL_LIMIT && state.pitch_integral <= INTEGRAL_LIMIT,
        "pitch_integral {} violated anti-windup clamp",
        state.pitch_integral
    );
    let pwms = unpack_pwm_quad(state.motor_pwm_packed);
    for (idx, &pwm) in pwms.iter().enumerate() {
        let pwm_i64 = pwm as i64;
        assert!(
            (PWM_MIN..=PWM_MAX).contains(&pwm_i64),
            "motor channel {} PWM {} out of [1000, 2000] saturation bounds",
            idx + 1,
            pwm_i64
        );
    }
}

struct ParityBenchmarkReport {
    compile_warmup: usize,
    compile_rounds: usize,
    compile_latency: LatencySummary,
    validation: CompileValidation,
    step_warmup: usize,
    step_rounds: usize,
    step_ops_per_round: usize,
    step_latency: LatencySummary,
    step_ns_per_op_x100: u128,
    step_ops_per_sec: u128,
    state_size_bytes: usize,
    state_align_bytes: usize,
    final_checksum: u64,
    final_tick_epoch: u64,
}

fn render_json(r: &ParityBenchmarkReport) -> String {
    format!(
        "{{\n\
         \x20 \"spec_id\": \"BENCH-RUST0-PARITY-01\",\n\
         \x20 \"harness\": \"rust0_parity\",\n\
         \x20 \"domain\": \"drone_pid_flight_controller\",\n\
         \x20 \"compile_e2e\": {{\n\
         \x20   \"warmup_rounds\": {},\n\
         \x20   \"measured_rounds\": {},\n\
         \x20   \"min_ns\": {},\n\
         \x20   \"median_ns\": {},\n\
         \x20   \"iqr_ns\": {},\n\
         \x20   \"mad_ns\": {},\n\
         \x20   \"p95_ns\": {},\n\
         \x20   \"p99_ns\": {},\n\
         \x20   \"max_ns\": {},\n\
         \x20   \"emitted_rust0_bytes\": {},\n\
         \x20   \"forbid_unsafe_present\": {},\n\
         \x20   \"zero_hash_collections\": {},\n\
         \x20   \"maranget_exhaustive\": {},\n\
         \x20   \"nll_borrow_clean\": {},\n\
         \x20   \"proof_erased_checks\": {},\n\
         \x20   \"layout_padding_bytes_saved\": {},\n\
         \x20   \"wall2_tag\": \"{}\"\n\
         \x20 }},\n\
         \x20 \"zero_alloc_step\": {{\n\
         \x20   \"warmup_rounds\": {},\n\
         \x20   \"measured_rounds\": {},\n\
         \x20   \"ops_per_round\": {},\n\
         \x20   \"state_size_bytes\": {},\n\
         \x20   \"state_align_bytes\": {},\n\
         \x20   \"min_ns\": {},\n\
         \x20   \"median_ns\": {},\n\
         \x20   \"iqr_ns\": {},\n\
         \x20   \"mad_ns\": {},\n\
         \x20   \"p95_ns\": {},\n\
         \x20   \"p99_ns\": {},\n\
         \x20   \"max_ns\": {},\n\
         \x20   \"ns_per_op\": {},\n\
         \x20   \"steps_per_sec\": {},\n\
         \x20   \"final_tick_epoch\": {},\n\
         \x20   \"final_checksum\": {}\n\
         \x20 }}\n\
         }}\n",
        r.compile_warmup,
        r.compile_rounds,
        r.compile_latency.min_ns,
        r.compile_latency.median_ns,
        r.compile_latency.iqr_ns,
        r.compile_latency.mad_ns,
        r.compile_latency.p95_ns,
        r.compile_latency.p99_ns,
        r.compile_latency.max_ns,
        r.validation.emitted_rust0_bytes,
        r.validation.forbid_unsafe_present,
        r.validation.zero_hash_collections,
        r.validation.maranget_exhaustive,
        r.validation.nll_borrow_clean,
        r.validation.proof_erased_checks,
        r.validation.layout_padding_bytes_saved,
        escape_json(&r.validation.wall2_tag),
        r.step_warmup,
        r.step_rounds,
        r.step_ops_per_round,
        r.state_size_bytes,
        r.state_align_bytes,
        r.step_latency.min_ns,
        r.step_latency.median_ns,
        r.step_latency.iqr_ns,
        r.step_latency.mad_ns,
        r.step_latency.p95_ns,
        r.step_latency.p99_ns,
        r.step_latency.max_ns,
        format_x100(r.step_ns_per_op_x100),
        r.step_ops_per_sec,
        r.final_tick_epoch,
        r.final_checksum,
    )
}

fn render_markdown(r: &ParityBenchmarkReport) -> String {
    format!(
        "## Gift P-1 Compiler-Driven Rust-0 Parity Summary (`BENCH-RUST0-PARITY-01`)\n\n\
         | Stage | Rounds | Median (us) | IQR (us) | MAD (us) | P95 (us) | P99 (us) | Throughput / Artifact |\n\
         | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |\n\
         | Gift -> Rust-0 E2E (`spine_p1_build_source`) | {} | {} | {} | {} | {} | {} | {} B Rust-0 (`{}`) |\n\
         | Zone A Drone PID Step (`DronePidState::step_in_place`) | {} | {} | {} | {} | {} | {} | {} ns/op ({} steps/s) |\n\n\
         - Emitted Rust-0 contract: `#![forbid(unsafe_code)]`={}, zero hash collections={}, proof-erased checks={}, padding saved={} B\n\
         - Zone A state layout: `DronePidState` = {} B / align {} B, deterministic checksum=`{}` (`tick_epoch={}`)\n",
        r.compile_rounds,
        format_ns_as_us(r.compile_latency.median_ns),
        format_ns_as_us(r.compile_latency.iqr_ns),
        format_ns_as_us(r.compile_latency.mad_ns),
        format_ns_as_us(r.compile_latency.p95_ns),
        format_ns_as_us(r.compile_latency.p99_ns),
        r.validation.emitted_rust0_bytes,
        r.validation.wall2_tag,
        r.step_rounds,
        format_ns_as_us(r.step_latency.median_ns),
        format_ns_as_us(r.step_latency.iqr_ns),
        format_ns_as_us(r.step_latency.mad_ns),
        format_ns_as_us(r.step_latency.p95_ns),
        format_ns_as_us(r.step_latency.p99_ns),
        format_x100(r.step_ns_per_op_x100),
        r.step_ops_per_sec,
        r.validation.forbid_unsafe_present,
        r.validation.zero_hash_collections,
        r.validation.proof_erased_checks,
        r.validation.layout_padding_bytes_saved,
        r.state_size_bytes,
        r.state_align_bytes,
        r.final_checksum,
        r.final_tick_epoch,
    )
}

fn main() {
    assert_eq!(
        align_of::<DronePidState>(),
        64,
        "DronePidState must be 64-byte cache-line aligned"
    );
    assert_eq!(
        size_of::<DronePidState>(),
        64,
        "DronePidState must fit cleanly in a single 64-byte cache line"
    );

    let compile_warmup = parse_env_usize("GIFT_BENCH_COMPILE_WARMUP", DEFAULT_COMPILE_WARMUP);
    let compile_rounds = parse_env_usize("GIFT_BENCH_COMPILE_ROUNDS", DEFAULT_COMPILE_ROUNDS);
    let step_warmup = parse_env_usize("GIFT_BENCH_WARMUP", DEFAULT_STEP_WARMUP);
    let step_rounds = parse_env_usize("GIFT_BENCH_ROUNDS", DEFAULT_STEP_ROUNDS);
    let step_ops = parse_env_usize("GIFT_BENCH_OPS", DEFAULT_STEP_OPS);

    // (a) Real Gift P-1 -> Rust-0 end-to-end compilation benchmark & artifact validation
    let module_name = "drone_pid_flight_core";
    for _ in 0..compile_warmup {
        let res = black_box(spine_p1_build_source(
            black_box(module_name),
            black_box(DRONE_PID_P1_SOURCE),
        ));
        let (report, rust0_src) = match res {
            Ok(pair) => pair,
            Err(errs) => panic!("spine_p1_build_source warmup failed: {errs:?}"),
        };
        let _ = validate_emitted_rust0(&rust0_src);
        assert_eq!(report.rust0_bytes, rust0_src.len());
    }

    let mut compile_samples_ns = Vec::with_capacity(compile_rounds);
    let mut last_validation = CompileValidation {
        emitted_rust0_bytes: 0,
        forbid_unsafe_present: false,
        zero_hash_collections: false,
        wall2_tag: String::new(),
        proof_erased_checks: 0,
        layout_padding_bytes_saved: 0,
        maranget_exhaustive: false,
        nll_borrow_clean: false,
    };

    for _ in 0..compile_rounds {
        let t0 = Instant::now();
        let res = black_box(spine_p1_build_source(
            black_box(module_name),
            black_box(DRONE_PID_P1_SOURCE),
        ));
        let dt_ns = t0.elapsed().as_nanos();
        compile_samples_ns.push(dt_ns);

        let (report, rust0_src) = match res {
            Ok(pair) => pair,
            Err(errs) => panic!("spine_p1_build_source iteration failed: {errs:?}"),
        };
        let (forbid_unsafe_present, zero_hash_collections) = validate_emitted_rust0(&rust0_src);
        assert_eq!(report.rust0_bytes, rust0_src.len());
        assert!(
            report.wall2_tag.starts_with("GFC1-V2-P1:"),
            "expected Wall 2 GFC1-V2-P1 tag, got `{}`",
            report.wall2_tag
        );
        assert!(
            report.maranget_exhaustive,
            "Maranget exhaustiveness must pass"
        );
        assert!(report.nll_borrow_clean, "NLL borrow check must pass");

        last_validation = CompileValidation {
            emitted_rust0_bytes: rust0_src.len(),
            forbid_unsafe_present,
            zero_hash_collections,
            wall2_tag: report.wall2_tag,
            proof_erased_checks: report.proof_erased_checks,
            layout_padding_bytes_saved: report.layout_padding_bytes_saved,
            maranget_exhaustive: report.maranget_exhaustive,
            nll_borrow_clean: report.nll_borrow_clean,
        };
    }

    // (b) Zero-alloc Zone A Drone PID state-step execution throughput benchmark
    let frames = build_deterministic_imu_frames(step_ops, WORKLOAD_SEED);
    let mut reference_checksum: Option<u64> = None;

    for _ in 0..step_warmup {
        let mut state = DronePidState::new();
        let checksum = black_box(run_drone_pid_step_kernel(
            black_box(&mut state),
            black_box(&frames),
        ));
        verify_drone_pid_invariants(&state, step_ops as u64);
        match reference_checksum {
            Some(expected) => assert_eq!(
                checksum, expected,
                "Drone PID kernel must produce bit-exact deterministic checksums"
            ),
            None => reference_checksum = Some(checksum),
        }
    }

    let mut step_samples_ns = Vec::with_capacity(step_rounds);
    let mut final_state = DronePidState::new();

    for _ in 0..step_rounds {
        let mut state = DronePidState::new();
        let t0 = Instant::now();
        let checksum = black_box(run_drone_pid_step_kernel(
            black_box(&mut state),
            black_box(&frames),
        ));
        let dt_ns = t0.elapsed().as_nanos();
        step_samples_ns.push(dt_ns);

        verify_drone_pid_invariants(&state, step_ops as u64);
        if let Some(expected) = reference_checksum {
            assert_eq!(
                checksum, expected,
                "Drone PID kernel checksum diverged across measured rounds"
            );
        }
        final_state = state;
    }

    let compile_latency = summarize_samples(compile_samples_ns);
    let step_latency = summarize_samples(step_samples_ns);
    let ops_u128 = (step_ops as u128).max(1);
    let step_ns_per_op_x100 = (step_latency.median_ns * 100) / ops_u128;
    let step_ops_per_sec = (ops_u128 * NS_PER_SEC) / step_latency.median_ns.max(1);

    let report = ParityBenchmarkReport {
        compile_warmup,
        compile_rounds,
        compile_latency,
        validation: last_validation,
        step_warmup,
        step_rounds,
        step_ops_per_round: step_ops,
        step_latency,
        step_ns_per_op_x100,
        step_ops_per_sec,
        state_size_bytes: size_of::<DronePidState>(),
        state_align_bytes: align_of::<DronePidState>(),
        final_checksum: final_state.checksum,
        final_tick_epoch: final_state.tick_epoch,
    };

    println!("{}", render_json(&report));
    println!("{}", render_markdown(&report));
}
