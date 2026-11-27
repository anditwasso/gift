# Gift 0.1.0 — 5-Minute English Quickstart

This guide gets you from a clean checkout to writing, checking, tracing, and gating a Zone A Gift unit using the four-stage closed-loop engineering workflow.

## 1. Install and Verify the Toolchain

```bash
# Clone the canonical repository
git clone https://github.com/gift-lang/gift.git
cd gift

# Run the pure-Python preflight suite (8/8 checks, zero compiler invocation required)
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
```

To build the `giftc` CLI and independent Wall 2 `gift-verifier` locally (requires Rust 1.85+ / Edition 2024):

```bash
cargo build --workspace --locked
```

## 2. Write Your First Zone A Unit

Save the following as `counter.gift` using Gift's frozen P-1 22-keyword surface (`16` global + `4` contextual + `2` loop-domain; no `;`, no `/* */`, no `@`, no Zone A raw floats):

```gift
// @req(REQ-CTR-01)
unit BoundedCounter {
    count: Int
    limit: Int
    always count >= 0
    always count <= limit

    fn try_inc(delta: Int) -> Outcome<Int, Text> {
        when delta < 0 {
            .Fail("negative_delta")
        } else {
            when count + delta <= limit {
                .Ok(count + delta)
            } else {
                .Fail("limit_exceeded")
            }
        }
    }
}
```

## 3. Run the 4-Stage Closed-Loop Workflow

1. **Stage 1 — Intent & Constraint Trace (`spec-trace`)**:
   ```bash
   giftc spec-trace counter.gift --json
   ```
2. **Stage 2 — Deterministic Guarantee & Evidence Gate (`check` + `evidence-gate`)**:
   ```bash
   giftc check counter.gift --json
   giftc evidence-gate counter.gift --zone-a-min proven --json
   ```
3. **Stage 3 — Proof-Erased Rust-0 Build (`build`)**:
   ```bash
   giftc build counter.gift --out ./build
   ```
4. **Stage 4 — Runtime/Shadow Feedback Back to Constraints (`feedback-ingest`)**:
   ```bash
   giftc feedback-ingest incident_replay.json --out-dir ./feedback_out --json
   ```

## 4. Next Steps

* Read the English architecture & specification overview: [`docs/spec/OVERVIEW_EN.md`](../spec/OVERVIEW_EN.md)
* Read the normative four-stage closed-loop constitution: [`docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
* Explore the interactive browser syntax preview: [`playground/index.html`](../../playground/index.html)
* Install the VS Code LSP client: [`editors/vscode-gift/`](../../editors/vscode-gift/README.md)
