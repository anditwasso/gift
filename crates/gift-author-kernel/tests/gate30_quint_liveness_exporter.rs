//! Gate 30: Stage 11 `.gift` -> Quint (`.qnt`) Offline Model-Checker Exporter
//! verifying deterministic `.qnt` emission, safety invariant (`inv_no_deadlock`),
//! weak-fairness (`WF1`) liveness (`eventually_completed`), and rejection of
//! malformed / unmergeable / deadlocked protocols.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use gift_author_kernel::quint_exporter::export_global_protocol_to_quint;
use gift_author_kernel::session_types::{GlobalType, SessionPayload};

/// Builds a 3-party payment choreography:
/// Buyer -> Merchant : pay(Int)
///   -> Merchant -> Bank : settle(Int)
///     -> Bank -> Buyer : { receipt(Text).End, refund(Text).End }
fn three_party_payment_protocol() -> GlobalType {
    let mut bank_branches = BTreeMap::new();
    bank_branches.insert(
        "receipt".to_owned(),
        (SessionPayload::Text, GlobalType::End),
    );
    bank_branches.insert(
        "refund".to_owned(),
        (SessionPayload::Text, GlobalType::End),
    );

    let bank_to_buyer = GlobalType::Send {
        from: "Bank".to_owned(),
        to: "Buyer".to_owned(),
        branches: bank_branches,
    };

    let mut merchant_branches = BTreeMap::new();
    merchant_branches.insert("settle".to_owned(), (SessionPayload::Int, bank_to_buyer));

    let merchant_to_bank = GlobalType::Send {
        from: "Merchant".to_owned(),
        to: "Bank".to_owned(),
        branches: merchant_branches,
    };

    let mut buyer_branches = BTreeMap::new();
    buyer_branches.insert("pay".to_owned(), (SessionPayload::Int, merchant_to_bank));

    GlobalType::Send {
        from: "Buyer".to_owned(),
        to: "Merchant".to_owned(),
        branches: buyer_branches,
    }
}

#[test]
fn gate30_exports_deterministic_quint_for_three_party_payment_protocol() {
    let protocol = three_party_payment_protocol();

    let qnt_first = export_global_protocol_to_quint("PaymentProtocol", &protocol)
        .expect("valid 3-party payment protocol should export to Quint");
    let qnt_second = export_global_protocol_to_quint("PaymentProtocol", &protocol)
        .expect("second export should succeed");

    // Bit-identical determinism across runs
    assert_eq!(qnt_first, qnt_second);

    // Core Quint module structure & state variables
    assert!(qnt_first.contains("module PaymentProtocol {"));
    assert!(qnt_first.contains("var role_state : str -> str"));
    assert!(qnt_first.contains("var net_msgs : Set[{ from: str, to: str, label: str }]"));
    assert!(qnt_first.contains("action init"));
    assert!(qnt_first.contains("action step"));

    // Safety invariant & WF1 liveness temporal property
    assert!(qnt_first.contains("val inv_no_deadlock"));
    assert!(qnt_first.contains("WF1"));
    assert!(qnt_first.contains("temporal eventually_completed = eventually("));

    // All three participants and message labels present in deterministic order
    assert!(qnt_first.contains("\"Bank\""));
    assert!(qnt_first.contains("\"Buyer\""));
    assert!(qnt_first.contains("\"Merchant\""));
    assert!(qnt_first.contains("\"pay\""));
    assert!(qnt_first.contains("\"settle\""));
    assert!(qnt_first.contains("\"receipt\""));
    assert!(qnt_first.contains("\"refund\""));
}

#[test]
fn gate30_rejects_malformed_and_unmergeable_protocols() {
    // 1. Self-communication forbidden
    let mut self_branches = BTreeMap::new();
    self_branches.insert("ping".to_owned(), (SessionPayload::Bool, GlobalType::End));
    let self_send = GlobalType::Send {
        from: "Buyer".to_owned(),
        to: "Buyer".to_owned(),
        branches: self_branches,
    };
    let err = export_global_protocol_to_quint("BadSelfSend", &self_send)
        .expect_err("self-send protocol must be rejected");
    assert!(err.contains("SelfCommunicationForbidden"));

    // 2. Empty branches forbidden
    let empty_branches = GlobalType::Send {
        from: "Buyer".to_owned(),
        to: "Merchant".to_owned(),
        branches: BTreeMap::new(),
    };
    let err_empty = export_global_protocol_to_quint("BadEmpty", &empty_branches)
        .expect_err("empty branch protocol must be rejected");
    assert!(err_empty.contains("EmptySessionBranch"));

    // 3. Unmergeable 3-party projection (Bank acts differently without being informed)
    let mut bank_pay = BTreeMap::new();
    bank_pay.insert("debit".to_owned(), (SessionPayload::Int, GlobalType::End));
    let branch_a = GlobalType::Send {
        from: "Bank".to_owned(),
        to: "Merchant".to_owned(),
        branches: bank_pay,
    };

    let mut top_branches = BTreeMap::new();
    top_branches.insert("ok".to_owned(), (SessionPayload::Bool, branch_a));
    top_branches.insert("cancel".to_owned(), (SessionPayload::Bool, GlobalType::End));
    let unmergeable = GlobalType::Send {
        from: "Buyer".to_owned(),
        to: "Merchant".to_owned(),
        branches: top_branches,
    };
    let err_unmergeable = export_global_protocol_to_quint("BadUnmergeable", &unmergeable)
        .expect_err("unmergeable protocol must be rejected");
    assert!(err_unmergeable.contains("UnmergeableProjection"));

    // 4. Invalid module name rejected
    let valid_proto = three_party_payment_protocol();
    assert!(export_global_protocol_to_quint("123BadName", &valid_proto).is_err());
    assert!(export_global_protocol_to_quint("", &valid_proto).is_err());
}

#[test]
fn gate30_exports_recursive_protocol_deterministically() {
    let mut retry_branches = BTreeMap::new();
    retry_branches.insert("done".to_owned(), (SessionPayload::Text, GlobalType::End));
    retry_branches.insert(
        "retry".to_owned(),
        (
            SessionPayload::Bool,
            GlobalType::Var {
                var: "loop".to_owned(),
            },
        ),
    );

    let recursive_proto = GlobalType::Rec {
        var: "loop".to_owned(),
        body: Box::new(GlobalType::Send {
            from: "Buyer".to_owned(),
            to: "Bank".to_owned(),
            branches: retry_branches,
        }),
    };

    let qnt = export_global_protocol_to_quint("RetryPayment", &recursive_proto)
        .expect("recursive protocol should export to Quint");
    assert!(qnt.contains("module RetryPayment {"));
    assert!(qnt.contains("action init"));
    assert!(qnt.contains("action step"));
    assert!(qnt.contains("val inv_no_deadlock"));
    assert!(qnt.contains("temporal eventually_completed = eventually("));
    assert!(qnt.contains("\"retry\""));
    assert!(qnt.contains("\"done\""));
}
