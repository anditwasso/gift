//! @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

fn find_forbidden_keyword(source: &str) -> Option<&'static str> {
    let mut word = String::new();
    for ch in source.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else {
            for kw in FORBIDDEN_P1_KEYWORDS {
                if word == kw {
                    return Some(kw);
                }
            }
            word.clear();
        }
    }
    FORBIDDEN_P1_KEYWORDS
        .into_iter()
        .find(|&kw| word == kw)
        .map(|v| v as _)
}

#[test]
fn test_rust_raft_term_election_lifting() {
    let rust_src = r#"
pub struct RaftNode {
    pub term: u64,
    pub voted_for: Option<u64>,
    pub peers: Vec<u64>,
}

pub fn handle_vote_request(node: RaftNode, candidate_term: u64, quorum: usize) -> bool {
    assert!(quorum > 0);
    if candidate_term > node.term {
        let next_term = candidate_term;
        for peer_idx in 0..quorum {
            let ack = peer_idx;
        }
        return true;
    } else {
        return false;
    }
}
"#;
    let out = lift_source_to_gift("raft_election", SourceDialect::Rust, rust_src);

    assert_eq!(out.dialect, SourceDialect::Rust);
    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 1);
    assert_eq!(out.lifted_invariants, 1);
    assert!(out.decide_holes.is_empty());
    assert!(
        out.gift_source
            .contains("type RaftNode(term: Int, voted_for: Option<Int>, peers: List<Int>)")
    );
    assert!(out.gift_source.contains(
        "fn handle_vote_request(node: RaftNode, candidate_term: Int, quorum: Int) -> Bool"
    ));
    assert!(out.gift_source.contains("always quorum > 0"));
    assert!(out.gift_source.contains("when candidate_term > node.term"));
    assert!(out.gift_source.contains("for peer_idx in 0..quorum"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_unsafe_and_raw_ptr_emits_decide_holes() {
    let rust_src = concat!(
        "\n",
        "static mut GLOBAL_EPOCH: u64 = 0;\n",
        "\n",
        "pub fn read_register(addr: *const u64, fallback: Option<u64>) -> u64 {\n",
        "    unsafe {\n",
        "        let raw = *addr;\n",
        "    }\n",
        "    let val = fallback.un",
        "wrap();\n",
        "    val\n",
        "}\n",
    );
    let out = lift_source_to_gift("hw_reg", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_functions, 1);
    assert!(out.decide_holes.len() >= 3);
    assert!(out.detected_risks.len() >= 3);
    assert!(out.gift_source.contains("decide(\"LIFT-HOLE [hw_reg:5]:"));
    assert!(out.gift_source.contains("decide(\"LIFT-HOLE [hw_reg:8]:"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_go_http_header_check_lifting() {
    let go_src = r#"
package gateway

type HeaderPolicy struct {
    MaxHeaders int
    RequireAuth bool
    AllowedHosts []string
}

func ValidateHeaders(policy HeaderPolicy, count int) bool {
    require(policy.MaxHeaders > 0)
    if count > policy.MaxHeaders {
        return false
    } else {
        for i := 0; i < count; i++ {
            checked := i
        }
        return true
    }
}

func InspectDynamic(v interface{}) bool {
    t := reflect.TypeOf(v)
    return t != nil
}
"#;
    let out = lift_source_to_gift("http_gateway", SourceDialect::Go, go_src);

    assert_eq!(out.dialect, SourceDialect::Go);
    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 2);
    assert_eq!(out.lifted_invariants, 1);
    assert_eq!(out.decide_holes.len(), 1);
    assert_eq!(out.decide_holes[0].source_line, 23);
    assert!(out.gift_source.contains(
        "type HeaderPolicy(MaxHeaders: Int, RequireAuth: Bool, AllowedHosts: List<Text>)"
    ));
    assert!(out.gift_source.contains("for i in 0..count"));
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [http_gateway:23]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_c_drone_pid_clamp_lifting() {
    let c_src = r#"
typedef struct {
    int kp;
    int integral;
    int max_out;
} PidState;

int pid_clamp(PidState state, int error) {
    assert(state.max_out > 0);
    int raw = state.kp * error + state.integral;
    if (raw > state.max_out) {
        return state.max_out;
    } else {
        for (int step = 0; step < 4; step++) {
            int sample = step;
        }
        return raw;
    }
}

void copy_telemetry(void *dst, void *src, int len) {
    memcpy(dst, src, len);
}
"#;
    let out = lift_source_to_gift("drone_pid", SourceDialect::C, c_src);

    assert_eq!(out.dialect, SourceDialect::C);
    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 2);
    assert_eq!(out.lifted_invariants, 1);
    assert!(out.decide_holes.len() >= 3);
    assert!(
        out.gift_source
            .contains("type PidState(kp: Int, integral: Int, max_out: Int)")
    );
    assert!(
        out.gift_source
            .contains("fn pid_clamp(state: PidState, error: Int) -> Int")
    );
    assert!(out.gift_source.contains("always state.max_out > 0"));
    assert!(out.gift_source.contains("for step in 0..4"));
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [drone_pid:22]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_python_scheduler_queue_lifting() {
    let py_src = r#"
@dataclass
class TaskSlot:
    task_id: int
    priority: int
    label: str

def schedule_batch(slot: TaskSlot, budget: int) -> int:
    assert budget >= 0
    if slot.priority > 0:
        for tick in range(budget):
            remaining = budget - tick
        return slot.task_id
    else:
        return 0

def unsafe_eval_hook(expr: str) -> int:
    global ACTIVE_SCHEDULER
    return eval(expr)
"#;
    let out = lift_source_to_gift("task_scheduler", SourceDialect::Python, py_src);

    assert_eq!(out.dialect, SourceDialect::Python);
    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 2);
    assert_eq!(out.lifted_invariants, 1);
    assert_eq!(out.decide_holes.len(), 2);
    assert_eq!(out.decide_holes[0].source_line, 18);
    assert_eq!(out.decide_holes[1].source_line, 19);
    assert!(
        out.gift_source
            .contains("type TaskSlot(task_id: Int, priority: Int, label: Text)")
    );
    assert!(
        out.gift_source
            .contains("fn schedule_batch(slot: TaskSlot, budget: Int) -> Int")
    );
    assert!(out.gift_source.contains("for tick in 0..budget"));
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [task_scheduler:18]:")
    );
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [task_scheduler:19]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_typescript_rate_limiter_lifting() {
    let ts_src = r#"
export interface BucketConfig {
    capacity: number;
    refillRate: number;
    key?: string;
}

export function allowRequest(cfg: BucketConfig, tokens: number, burst: number): boolean {
    require(cfg.capacity > 0);
    if (tokens >= burst) {
        for (let i = 0; i < burst; i++) {
            const consumed = i;
        }
        return true;
    } else {
        return false;
    }
}

export function coercePayload(raw: string): number {
    const casted = raw as any;
    throw new Error("rejected");
}
"#;
    let out = lift_source_to_gift("rate_limiter", SourceDialect::TypeScript, ts_src);

    assert_eq!(out.dialect, SourceDialect::TypeScript);
    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 2);
    assert_eq!(out.lifted_invariants, 1);
    assert_eq!(out.decide_holes.len(), 2);
    assert_eq!(out.decide_holes[0].source_line, 21);
    assert_eq!(out.decide_holes[1].source_line, 22);
    assert!(
        out.gift_source
            .contains("type BucketConfig(capacity: Int, refillRate: Int, key: Option<Text>)")
    );
    assert!(
        out.gift_source
            .contains("fn allowRequest(cfg: BucketConfig, tokens: Int, burst: Int) -> Bool")
    );
    assert!(out.gift_source.contains("for i in 0..burst"));
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [rate_limiter:21]:")
    );
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [rate_limiter:22]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_deterministic_and_forbidden_ident_sanitization() {
    let rust_src = r#"
pub struct Spec {
    pub on: bool,
    pub design: u32,
}

pub fn check_spec(spec: Spec, mut_flag: bool) -> bool {
    if spec.on {
        return true;
    } else {
        return mut_flag;
    }
}
"#;
    let first = lift_source_to_gift("spec", SourceDialect::Rust, rust_src);
    let second = lift_source_to_gift("spec", SourceDialect::Rust, rust_src);

    assert_eq!(first, second);
    assert_eq!(find_forbidden_keyword(&first.gift_source), None);
    assert!(first.gift_source.contains("on_val: Bool"));
    assert!(first.gift_source.contains("design_val: Int"));
}

#[test]
fn test_rust_lifetime_no_corruption() {
    let single_line = "fn parse<'a>(buf: &'a str) -> i32 { if buf.len() > 0 { 1 } else { 0 } }";
    let out = lift_source_to_gift("lifetime_parser", SourceDialect::Rust, single_line);
    assert_eq!(out.lifted_functions, 1);
    assert!(out.decide_holes.is_empty());
    assert!(out.gift_source.contains("fn parse(buf: Text) -> Int"));
    assert!(out.gift_source.contains("when buf.len() > 0"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);

    // Odd number of lifetimes on one line plus genuine char literals (`'{'`, `'\n'`, `'\''`)
    let mut in_block = false;
    let stripped = strip_c_style_comments(
        r"fn f<'a>(a: &'a str, b: &'static str) -> char { let c = '{'; '\n' } // comment",
        &mut in_block,
    );
    assert!(!stripped.contains("comment"));
    assert_eq!(
        brace_delta("fn f<'a>(a: &'a str, b: &'static str) -> char {"),
        1
    );
    assert_eq!(brace_delta(r"let c = '{'; let d = '\''; let e = '\n';"), 0);
}

#[test]
fn test_hole_id_stable_across_line_shifts() {
    let src_a = "pub fn probe(x: i32) -> i32 {\n    unsafe { x }\n}\n";
    let src_b = "\n\n\n\npub fn probe(x: i32) -> i32 {\n    unsafe { x }\n}\n";

    let out_a = lift_source_to_gift("probe_mod", SourceDialect::Rust, src_a);
    let out_b = lift_source_to_gift("probe_mod", SourceDialect::Rust, src_b);

    assert_eq!(out_a.decide_holes.len(), 1);
    assert_eq!(out_b.decide_holes.len(), 1);
    assert_ne!(
        out_a.decide_holes[0].source_line,
        out_b.decide_holes[0].source_line
    );
    assert!(out_a.decide_holes[0].hole_id.starts_with("H-"));
    assert_eq!(out_a.decide_holes[0].hole_id.len(), 18);
    assert_eq!(out_a.decide_holes[0].hole_id, out_b.decide_holes[0].hole_id);
    assert!(out_a.gift_source.contains(&out_a.decide_holes[0].hole_id));
    assert!(out_b.gift_source.contains(&out_b.decide_holes[0].hole_id));
}

#[test]
fn test_rust_multiline_fn_signature_and_attributes() {
    let rust_src = r#"
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "strict",
    must_use
)]
pub struct LedgerEntry {
    #[serde(rename = "txId")]
    pub tx_id: u64,
    pub amount: i64,
    pub tags: Vec<String>,
}

#[inline]
pub(crate) fn apply_entry<'a>(
    entry: &'a LedgerEntry,
    balance: &'a mut i64,
    cap: i64,
) -> Option<i64> {
    assert!(cap > 0);
    let next_balance = balance + entry.amount;
    if next_balance <= cap {
        return next_balance;
    } else {
        return cap;
    }
}
"#;
    let out = lift_source_to_gift("ledger_multiline", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 1);
    assert_eq!(out.lifted_invariants, 1);
    assert!(out.decide_holes.is_empty());
    assert!(
        out.gift_source
            .contains("type LedgerEntry(tx_id: Int, amount: Int, tags: List<Text>)")
    );
    assert!(
        out.gift_source.contains(
            "fn apply_entry(entry: LedgerEntry, balance: Int, cap: Int) -> Option<Int>"
        )
    );
    assert!(out.gift_source.contains("always cap > 0"));
    assert!(
        out.gift_source
            .contains("bind next_balance = balance + entry.amount")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_generic_where_clause_struct_and_fn() {
    let rust_src = r#"
pub struct RingBuffer<T: Clone, const N: usize>
where
    T: Send + Sync,
{
    pub items: Vec<T>,
    pub head: usize,
}

pub fn select_best<T, F>(
    buf: &RingBuffer<T, 16>,
    limit: usize,
) -> Option<T>
where
    T: Clone + PartialOrd,
    F: Fn(T) -> bool + Send,
{
    assert!(limit > 0);
    for idx in 0..limit {
        let slot = idx;
    }
    return buf.head;
}
"#;
    let out = lift_source_to_gift("ring_generic", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 1);
    assert_eq!(out.lifted_invariants, 1);
    assert!(out.decide_holes.is_empty());
    assert!(
        out.gift_source
            .contains("type RingBuffer(items: List<T>, head: Int)")
    );
    assert!(
        out.gift_source
            .contains("fn select_best(buf: RingBuffer, limit: Int) -> Option<T>")
    );
    assert!(out.gift_source.contains("for idx in 0..limit"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_multiline_enum_impl_and_trait() {
    let rust_src = r#"
pub enum ConsensusPhase<T>
where
    T: Clone,
{
    Idle,
    Voting { term: u64, leader: T },
    Committed(u64),
}

pub trait StateValidator<T>
where
    T: Clone,
{
    fn verify_term(&self, term: u64) -> bool;

    fn is_ready(&self) -> bool {
        return true;
    }
}

impl<T> StateValidator<T> for ConsensusPhase<T>
where
    T: Clone,
{
    fn verify_term(
        &self,
        term: u64,
    ) -> bool {
        if term > 0 {
            return true;
        } else {
            return false;
        }
    }
}
"#;
    let out = lift_source_to_gift("consensus_trait", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 3);
    assert_eq!(out.decide_holes.len(), 1);
    assert_eq!(out.decide_holes[0].source_line, 15);
    assert!(out.gift_source.contains("type ConsensusPhase(tag: Int)"));
    assert!(
        out.gift_source
            .contains("fn verify_term(self_state: StateValidator, term: Int) -> Bool")
    );
    assert!(
        out.gift_source
            .contains("fn is_ready(self_state: StateValidator) -> Bool")
    );
    assert!(
        out.gift_source
            .contains("fn verify_term(self_state: ConsensusPhase, term: Int) -> Bool")
    );
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [consensus_trait:15]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_nested_braces_and_string_literals() {
    let rust_src = r##"
pub fn nested_control(limit: usize, flag: bool) -> usize {
    let brace_text = "{ not a block }";
    let raw_brace = r#"also { not } a block"#;
    let ch = '{';
    if flag || limit > 0 {
        {
            for step in 0..limit {
                if step > 1 {
                    let inner = step;
                } else if step == 1 {
                    let mid = step;
                } else {
                    let zero = step;
                }
            }
        }
        return limit;
    } else {
        return 0;
    }
}
"##;
    let out = lift_source_to_gift("nested_braces", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_functions, 1);
    assert!(out.decide_holes.is_empty());
    assert!(out.gift_source.contains("when flag || limit > 0"));
    assert!(out.gift_source.contains("for step in 0..limit"));
    assert!(out.gift_source.contains("bind inner = step"));
    assert!(out.gift_source.contains("bind mid = step"));
    assert!(out.gift_source.contains("bind zero = step"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_nested_block_comments_safe_skip() {
    let rust_src = r#"
/* outer block comment
   /* nested comment with fake decls:
      pub struct FakeStruct { a: u64 }
      pub unsafe fn fake_fn() { unsafe { } }
   */
   still inside outer comment: fn another_fake() {}
*/
pub struct RealConfig {
    /* inline comment { with } braces */
    pub retries: u32,
    pub timeout_ms: u64,
}

pub fn /* comment in header */ compute_budget(
    cfg: RealConfig,
    /* another /* nested */ comment */
    scale: u64,
) -> u64 {
    let total = cfg.timeout_ms * scale;
    return total;
}
"#;
    let out = lift_source_to_gift("block_comments", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_types, 1);
    assert_eq!(out.lifted_functions, 1);
    assert!(out.decide_holes.is_empty());
    assert!(
        out.gift_source
            .contains("type RealConfig(retries: Int, timeout_ms: Int)")
    );
    assert!(
        out.gift_source
            .contains("fn compute_budget(cfg: RealConfig, scale: Int) -> Int")
    );
    assert!(!out.gift_source.contains("FakeStruct"));
    assert!(!out.gift_source.contains("fake_fn"));
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_unsafe_macro_and_closure_exact_line_spans() {
    let rust_src = concat!(
        "pub fn inspect_pipeline(a: bool, b: bool, items: Vec<u64>) -> u64 {\n", // 1
        "    if a || b {\n",                                                     // 2
        "        let ok = 1;\n",                                                 // 3
        "    }\n",                                                               // 4
        "    unsafe {\n",                                                        // 5
        "        let raw = 0;\n",                                                // 6
        "    }\n",                                                               // 7
        "    let collected = vec![\n",                                           // 8
        "        1,\n",                                                          // 9
        "        2,\n",                                                          // 10
        "    ];\n",                                                              // 11
        "    let mapper = move |x: u64| {\n",                                    // 12
        "        x + 1\n",                                                       // 13
        "    };\n",                                                              // 14
        "    return 0;\n",                                                       // 15
        "}\n",                                                                   // 16
    );
    let out = lift_source_to_gift("pipeline_holes", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_functions, 1);
    assert_eq!(out.decide_holes.len(), 3);
    assert_eq!(out.decide_holes[0].source_line, 5);
    assert_eq!(out.decide_holes[1].source_line, 8);
    assert_eq!(out.decide_holes[2].source_line, 12);
    assert!(out.gift_source.contains("when a || b"));
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [pipeline_holes:5]:")
    );
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [pipeline_holes:8]:")
    );
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [pipeline_holes:12]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}

#[test]
fn test_rust_unsafe_impl_trait_and_macro_rules_holes() {
    let rust_src = concat!(
        "macro_rules! gen_flag {\n",                         // 1
        "    ($name:ident) => { const $name: u64 = 1; };\n", // 2
        "}\n",                                               // 3
        "pub unsafe trait RawMarker {\n",                    // 4
        "    fn marker_id(&self) -> u64 {\n",                // 5
        "        return 1;\n",                               // 6
        "    }\n",                                           // 7
        "}\n",                                               // 8
        "unsafe impl RawMarker for u64 {}\n",                // 9
        "pub unsafe fn raw_entry(\n",                        // 10
        "    ptr: u64,\n",                                   // 11
        ") -> u64 {\n",                                      // 12
        "    return ptr;\n",                                 // 13
        "}\n",                                               // 14
    );
    let out = lift_source_to_gift("unsafe_items", SourceDialect::Rust, rust_src);

    assert_eq!(out.lifted_functions, 2);
    assert_eq!(out.decide_holes.len(), 4);
    assert_eq!(out.decide_holes[0].source_line, 1);
    assert_eq!(out.decide_holes[1].source_line, 4);
    assert_eq!(out.decide_holes[2].source_line, 9);
    assert_eq!(out.decide_holes[3].source_line, 10);
    assert!(
        out.gift_source
            .contains("decide(\"LIFT-HOLE [unsafe_items:10]:")
    );
    assert_eq!(find_forbidden_keyword(&out.gift_source), None);
}
