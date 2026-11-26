// @spec(SPEC-M5)
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use gift_cli::{cmd_build_legacy as cmd_build, cmd_check_legacy as cmd_check};

fn example_path(file_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/v1_0_programs")
        .join(file_name)
}

#[test]
fn gate44_order_fsm_check_and_differential_rust_equivalence() {
    let source_path = example_path("10_order_state_machine.gift");
    assert!(
        source_path.exists(),
        "expected order state machine example program to exist at {}",
        source_path.display()
    );

    // 1. Verify Record + Enum + nested exhaustive Match all pass gift_cli::cmd_check.
    let check_res = cmd_check(&source_path, false);
    assert!(
        check_res.is_ok(),
        "expected cmd_check(10_order_state_machine.gift, false) to succeed, got Err({:?})",
        check_res.err()
    );

    // 2. Build Rust-0 output into an isolated temp directory.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate44_order_fsm_diff_{}_{}",
        std::process::id(),
        nanos
    ));
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).expect("failed to clean stale temp output directory");
    }
    fs::create_dir_all(&out_dir).expect("failed to create temp output directory");

    let build_res = cmd_build(&source_path, &out_dir);
    assert!(
        build_res.is_ok(),
        "expected cmd_build(10_order_state_machine.gift) to succeed, got Err({:?})",
        build_res.err()
    );

    let lib_rs_path = out_dir.join("src").join("lib.rs");
    assert!(
        lib_rs_path.exists(),
        "expected generated src/lib.rs at {}",
        lib_rs_path.display()
    );

    let generated_rust = fs::read_to_string(&lib_rs_path)
        .expect("failed to read generated src/lib.rs from cmd_build");

    // 3. Assert #![forbid(unsafe_code)] header is emitted in generated Rust-0 code.
    assert!(
        generated_rust.contains("#![forbid(unsafe_code)]"),
        "expected generated src/lib.rs to contain '#![forbid(unsafe_code)]', got:\n{}",
        generated_rust
    );

    // Strip crate-level inner #![forbid(unsafe_code)] lines so the generated code
    // can be embedded cleanly inside `mod gift_gen` under the combined binary's
    // own `#![forbid(unsafe_code)]` root attribute (avoiding any `fn main` clash).
    let module_body: String = generated_rust
        .lines()
        .filter(|line| line.trim() != "#![forbid(unsafe_code)]")
        .collect::<Vec<_>>()
        .join("\n");

    let driver_src = format!(
        r#"#![forbid(unsafe_code)]

#[allow(dead_code)]
mod gift_gen {{
{module_body}
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefOrderStatus {{
    Draft,
    Paid,
    Shipped,
    Refunded,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefOrderEvent {{
    Pay,
    Ship,
    Refund,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RefOrder {{
    status: RefOrderStatus,
    amount: i128,
    paid: i128,
}}

fn ref_next_status(cur: RefOrderStatus, ev: RefOrderEvent) -> RefOrderStatus {{
    match cur {{
        RefOrderStatus::Draft => match ev {{
            RefOrderEvent::Pay => RefOrderStatus::Paid,
            RefOrderEvent::Ship => RefOrderStatus::Draft,
            RefOrderEvent::Refund => RefOrderStatus::Draft,
        }},
        RefOrderStatus::Paid => match ev {{
            RefOrderEvent::Pay => RefOrderStatus::Paid,
            RefOrderEvent::Ship => RefOrderStatus::Shipped,
            RefOrderEvent::Refund => RefOrderStatus::Refunded,
        }},
        RefOrderStatus::Shipped => match ev {{
            RefOrderEvent::Pay => RefOrderStatus::Shipped,
            RefOrderEvent::Ship => RefOrderStatus::Shipped,
            RefOrderEvent::Refund => RefOrderStatus::Refunded,
        }},
        RefOrderStatus::Refunded => match ev {{
            RefOrderEvent::Pay => RefOrderStatus::Refunded,
            RefOrderEvent::Ship => RefOrderStatus::Refunded,
            RefOrderEvent::Refund => RefOrderStatus::Refunded,
        }},
    }}
}}

fn ref_next_paid(cur: RefOrderStatus, ev: RefOrderEvent, amount: i128, paid: i128) -> i128 {{
    match cur {{
        RefOrderStatus::Draft => match ev {{
            RefOrderEvent::Pay => amount,
            RefOrderEvent::Ship => paid,
            RefOrderEvent::Refund => paid,
        }},
        RefOrderStatus::Paid => match ev {{
            RefOrderEvent::Pay => paid,
            RefOrderEvent::Ship => paid,
            RefOrderEvent::Refund => 0_i128,
        }},
        RefOrderStatus::Shipped => match ev {{
            RefOrderEvent::Pay => paid,
            RefOrderEvent::Ship => paid,
            RefOrderEvent::Refund => 0_i128,
        }},
        RefOrderStatus::Refunded => match ev {{
            RefOrderEvent::Pay => paid,
            RefOrderEvent::Ship => paid,
            RefOrderEvent::Refund => paid,
        }},
    }}
}}

fn ref_apply_event(o: RefOrder, ev: RefOrderEvent) -> RefOrder {{
    let ns = ref_next_status(o.status, ev);
    let np = ref_next_paid(o.status, ev, o.amount, o.paid);
    RefOrder {{
        status: ns,
        amount: o.amount,
        paid: np,
    }}
}}

fn ref_status_code(s: RefOrderStatus) -> i128 {{
    match s {{
        RefOrderStatus::Draft => 0_i128,
        RefOrderStatus::Paid => 1_i128,
        RefOrderStatus::Shipped => 2_i128,
        RefOrderStatus::Refunded => 3_i128,
    }}
}}

fn gift_status_to_ref(s: gift_gen::OrderStatus) -> RefOrderStatus {{
    match s {{
        gift_gen::OrderStatus::Draft => RefOrderStatus::Draft,
        gift_gen::OrderStatus::Paid => RefOrderStatus::Paid,
        gift_gen::OrderStatus::Shipped => RefOrderStatus::Shipped,
        gift_gen::OrderStatus::Refunded => RefOrderStatus::Refunded,
    }}
}}

fn xorshift64(state: &mut u64) -> u64 {{
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}}

fn main() {{
    let mut rng_state: u64 = 0xD1B5_4A32_D192_ED03_u64;
    let mut sequences_passed: u64 = 0;

    for seq_idx in 0..1000_u64 {{
        let amount = ((xorshift64(&mut rng_state) % 10_000_000) as i128) + 1_i128;
        let seq_len = (xorshift64(&mut rng_state) % 12) + 1;

        let mut ref_order = RefOrder {{
            status: RefOrderStatus::Draft,
            amount,
            paid: 0_i128,
        }};
        let mut gift_order = gift_gen::Order {{
            status: gift_gen::OrderStatus::Draft,
            amount,
            paid: 0_i128,
        }};

        for step_idx in 0..seq_len {{
            let ev_sel = xorshift64(&mut rng_state) % 3;
            let (ref_ev, gift_ev) = match ev_sel {{
                0 => (RefOrderEvent::Pay, gift_gen::OrderEvent::Pay),
                1 => (RefOrderEvent::Ship, gift_gen::OrderEvent::Ship),
                _ => (RefOrderEvent::Refund, gift_gen::OrderEvent::Refund),
            }};

            let ref_ns = ref_next_status(ref_order.status, ref_ev);
            let gift_ns = gift_gen::next_status(gift_order.status, gift_ev);
            assert_eq!(
                gift_status_to_ref(gift_ns),
                ref_ns,
                "seq {{seq_idx}} step {{step_idx}}: next_status mismatch"
            );

            ref_order = ref_apply_event(ref_order, ref_ev);
            gift_order = gift_gen::apply_event(gift_order, gift_ev);

            let gift_status_ref = gift_status_to_ref(gift_order.status);
            assert_eq!(
                gift_status_ref, ref_order.status,
                "seq {{seq_idx}} step {{step_idx}}: status mismatch"
            );
            assert_eq!(
                gift_gen::status_code(gift_order.status),
                ref_status_code(ref_order.status),
                "seq {{seq_idx}} step {{step_idx}}: status_code mismatch"
            );
            assert_eq!(
                gift_order.amount, ref_order.amount,
                "seq {{seq_idx}} step {{step_idx}}: amount mismatch"
            );
            assert_eq!(
                gift_order.paid, ref_order.paid,
                "seq {{seq_idx}} step {{step_idx}}: paid mismatch"
            );

            // Assert order payment invariant across every transition.
            assert_eq!(
                gift_order.amount, amount,
                "seq {{seq_idx}} step {{step_idx}}: order amount mutated"
            );
            let expected_paid = match gift_status_ref {{
                RefOrderStatus::Draft | RefOrderStatus::Refunded => 0_i128,
                RefOrderStatus::Paid | RefOrderStatus::Shipped => amount,
            }};
            assert_eq!(
                gift_order.paid, expected_paid,
                "seq {{seq_idx}} step {{step_idx}}: payment invariant violated"
            );
        }}

        sequences_passed += 1;
    }}

    assert_eq!(sequences_passed, 1000);
    println!("ORDER_FSM_DIFF_EQUIV_1000_PASS");
}}
"#
    );

    let driver_rs_path = out_dir.join("diff_driver.rs");
    let bin_path = out_dir.join("diff_driver_bin");
    fs::write(&driver_rs_path, driver_src)
        .expect("failed to write combined differential driver Rust source");

    // 4. Compile combined differential binary with real `rustc --edition 2024`.
    let rustc_out = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("-o")
        .arg(&bin_path)
        .arg(&driver_rs_path)
        .output()
        .expect("failed to invoke rustc --edition 2024 on differential driver");

    assert!(
        rustc_out.status.success(),
        "rustc --edition 2024 failed to compile {} (status: {:?})\nstdout:\n{}\nstderr:\n{}",
        driver_rs_path.display(),
        rustc_out.status.code(),
        String::from_utf8_lossy(&rustc_out.stdout),
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    // 5. Execute the compiled native binary and assert exit 0 + ORDER_FSM_DIFF_EQUIV_1000_PASS.
    let run_out = Command::new(&bin_path)
        .output()
        .expect("failed to execute compiled differential equivalence binary");

    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    let run_stderr = String::from_utf8_lossy(&run_out.stderr);
    assert!(
        run_out.status.success(),
        "differential binary exited with non-zero status {:?}\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        run_stdout,
        run_stderr
    );
    assert!(
        run_stdout.contains("ORDER_FSM_DIFF_EQUIV_1000_PASS"),
        "expected differential binary stdout to contain 'ORDER_FSM_DIFF_EQUIV_1000_PASS', got:\n{}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&out_dir);
}
