# ACH-1304: Diagnose development selection versus final generalization

Status: DONE / ROOT REVIEWED. Owner: Claude board_1304. Priority: P1.

Delivered (new files only): `agent-board/ACH-1304-report.md`, read-only helper
`tools/analyze_development_generalization.py` and `tools/test_analyze_development_generalization.py`.
Coordinator reran `python -B -m unittest test_analyze_development_generalization` from `tools/`: 19 tests OK.
Agent-reported (not rerun): campaign unchanged (7,502 files / 317,517,347 bytes); 8 mutations killed.
Established per report: selection gains are 1.0 and 2.1 development cases (31.25 points each) and lie well
inside a crude stationary-noise null (P 0.97 / 0.89); training signal is flat; credit is negative-biased;
Defend is saturated (64/64 train, 16/16 final); panels are content-disjoint and manifest hashes match; lane 1's
final panel is ridge-heavy (19 of 32) and all three regressions are ridge cases (not shown to be causal).
Unknown: policy entropy and forced decision counts, per-case development outcomes, out-of-sample checkpoint
value, trajectories, engine determinism. Section on the next experiment is DESIGN ONLY and unauthorized (fresh
128-case selection and 256-case sealed final panels, outcome-blind candidates, rule R1, 8,192 episodes, about
45M ticks); R1 numbers are design choices for root. No native, training, checkpoint evaluation or panel
generation occurred; no exposed final panel was re-evaluated.

Root accepted the retrospective analysis and identity/iteration-zero repairs. R1 remains an unapproved, unlaunched future experiment outside this completed analysis.

Claim (new files only): `agent-board/ACH-1304-report.md`, optional read-only helper
`tools/analyze_development_generalization.py` + `tools/test_analyze_development_generalization.py`.
Read-only over the E: campaign.

Next action: analyze existing lane histories and independently frozen panel
inputs, separating model-selection optimism from possible distribution mismatch.

Blocking dependency: none. Follow [wave boundaries](../ready-work-2026-11-12.md)
and the [overnight review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).

The run committed 120/146 updates. Development-selected iterations 75/91 improved
development means by about 31.57/64.74, while final paired deltas were +0.204
and -95.462. Latest development means fell below their initial values. This is
a warning, not an established optimizer or reward bug. Both lanes have 128
training, 32 development and 32 final scenarios; they are independent studies.

Own a new read-only analysis/protocol report and portable analysis tests if
needed. Audit panel disjointness, ancestry, mission/faction/force-value/terrain
distribution, forced versus trainable decisions, credit statistics, entropy and
available reward components. Preserve sampled-training versus greedy-evaluation
semantics. Do not evaluate additional checkpoints on the exposed final panels,
pool lanes, or tune thresholds using their outcomes.

Acceptance: quantify what the recorded histories establish, name unknowns and
propose the smallest controlled next experiment with frozen baselines, explicit
selection rule, finite budget and a fresh final panel. Consider stronger or
stratified development coverage before assuming longer training is the answer.
Deliver preparation/design only; no new training, source-policy change or
native call is needed or authorized by this ticket.


## Independent acceptance (Codex review_queue_20261113, November 13)

Accepted for archival as retrospective analysis and prospective design only. Independently reran
`python -B -m unittest tools.test_analyze_development_generalization`: 22 tests pass. Narrow review repairs
verify raw final-pair scenario/policy hashes and paired identity, handle selected iteration zero correctly,
and return CLI exit 1 for integrity failures. The report now distinguishes scenario-content disjointness
from statistical independence and describes its fitted posthoc null as descriptive, not a calibrated p-value
or causal proof. Proposed R1 uses 2.87 rather than 2.8 for 24 one-sided normal comparisons; that remains an
unapproved design with distributional and zero-SE assumptions to freeze separately.

Independent full analysis globally prohibited subprocess and network creation. All 2,480 manifest pins
(1,240 per lane), all six manifest output hashes, and 64 raw final pairs passed. Panel-content overlap is
empty across 384 used scenarios; six flat maps are shared. No load, history, headroom or output-integrity
problems were reported. Lane 0: 120 updates, selected 75, development gain 31.5659026197, final paired delta
+0.2043592356. Lane 1: 146 updates, selected 91, development gain 64.7357830936, final paired delta
-95.4618571484. Initial policy SHA256 is
`ff1c0ba67127d0d985cffbdacc374a2b0c78e5b472053097354137c387ba3ee9` in both lanes.
The campaign inventory remained 7,502 files / 317,517,347 bytes. No new episode, checkpoint evaluation,
panel generation, training or policy change was performed. The next experiment remains unauthorized.

Root verification: all 22 portable analysis tests pass. This archives the
read-only delivery; no future Native collection is authorized by completion.
