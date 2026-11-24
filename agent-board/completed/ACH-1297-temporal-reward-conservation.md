# ACH-1297: Test temporal economy rewards against accounting exploits

Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1297. Priority: P1.

## Root closure, November 13

Accepted after expanded source controls and qualified provenance claims. All six pure tests compile and pass against pinned current Core libraries. Native generation-counter provenance and nanoframe filtering remain Host preconditions; sacrifice authorization is not modeled by this API. No weights or production reward code changed.

Root review-wave verification: **284 Python tests and 15 pure Rust source tests
pass**. The Rust tests construct no World. This closes a source/tool delivery,
not Native qualification, useful learning, promotion or a new simulation allowance.

Next action: none for this accepted delivery. Future integration or experiments
remain outside its reviewed source scope. Blocking dependency: none.

## Earlier delivery and review history

Claimed paths (new files only): `crates/ach-core/tests/opening_temporal_conservation.rs`, `agent-board/ACH-1297-conservation-analysis.md`. Existing source, profiles, and weights remain untouched.

Delivered:
- Added 6 differential/metamorphic accounting conservation tests in [`crates/ach-core/tests/opening_temporal_conservation.rs`](../../crates/ach-core/tests/opening_temporal_conservation.rs) covering earlier vs delayed generation & combat readiness, terminal-tick release and nanoframe zeroing, starting stock/overflow/unconfirmed-refund/spend-for-spending exploits, duplicate/skipped/non-monotone observation immutability, exact 30 Hz vs 60 Hz tick-partition offset and linear rate homogeneity, and 1-tick unit replacement vs surviving asset attribution.
- Documented exact conventions and algebraic tick-partition identity in [`agent-board/ACH-1297-conservation-analysis.md`](ACH-1297-conservation-analysis.md).
- Verified with `cargo test -j 8 -p ach-core --test opening_temporal_conservation`: `6 passed; 0 failed; 0 ignored`.

Next action: Root review of `crates/ach-core/tests/opening_temporal_conservation.rs` and `agent-board/ACH-1297-conservation-analysis.md`.

Next action: add targeted source-level differential/metamorphic tests around
existing temporal accounting and score composition; do not retune weights.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [temporal evidence](../../crates/ach-core/src/opening_temporal.rs),
[opening temporal tests](../../crates/ach-core/tests/opening_temporal.rs), and
[training reward rules](../../design-docs/AI-Training-Workflow-v2.md). Own new test
files and a focused analysis; production repairs require a minimal reproduced
defect and coordination with the module owner.

Prove that earlier useful generation and combat readiness score sensibly while
starting stock, refunds, transfers, nanoframes, terminal-tick releases and lost
units cannot manufacture income/army-time. Test overflow, duplicate observations,
different tick partitions, unit replacement and incomplete histories. Compare
authorized sacrifice and useful defense separately from raw remaining value.

Acceptance: each property identifies its accounting convention and expected
boundary behavior. Do not count metal integral and income rate twice or reward
spending merely for spending. Fixtures use pure records and explicit times;
no native episodes or current campaign outcomes. Deliver reproducible failures
or passing evidence, and preserve all existing score/profile versions.


## Independent acceptance after coverage repair (Codex review_queue_20261113, November 13)

Accepted for archival at pure accounting/source-test scope. Root authorized edits only to the newly
delivered test module. Added productive surviving/lost/unknown/unproductive controls, exact support-loss
accounting, substituted/foreign/team-total evidence refusals, completion/activation gates, negative and
infinite input cases, hidden-state immutability after rejection, the energy partition offset and exact
four-channel total 0.4384. Final source SHA256:
1076c5ed18240966c72912476779ddb04698ba830997df9effda085a340fd714.
Root's isolated rustc receipts show all six expanded tests pass against the immutable current Core.
This reviewer independently checked canonical/source-copy equality, the receipt/log and 46 dependency
pins; did not rerun compilation or the bounded test binary. No World, Native episode, Cargo, production
source/weight/profile change or training occurred.

The analysis now distinguishes Core counter-zero validation from Native provenance. Starting stock,
refunds and transfers must be excluded by the host; these aggregate records cannot authenticate that
boundary. The nanoframe fixture supplies zero combat and does not exercise a Native roster filter.
Support loss and exact protected-asset outcomes remain separate accounting facts; no sacrifice
authorization/utility field exists, so usefulness or authorization of sacrifice is unproven.
