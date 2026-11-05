# Side-scoped opening learning

The next learning boundary extends the existing investment-class selector so a
candidate can train against a frozen opponent. A global `investment_policy`
currently changes both sides, even when only one side is converted for PPO.
That remains a supported, honestly labeled shared-policy condition.

## Runtime

Add optional `investment_policy_per_side: [policy|null, policy|null]`, mutually
exclusive with a non-null global policy. An explicit null side disables its
learned selector; it never falls back to the global policy. Absent scoped input
preserves the existing global behavior and serialized configuration.

Each host resolves its own policy and economic configuration. A policy requires
that side's adaptive economy and the existing builder/Operations services. It
retains the fixed decision clock and 256-decision bound. Completion-driven
learning remains rejected until its timing/budget contract is extended.

A side-scoped selector may operate under the existing scripted strategic parent:
the parent still owns budgets, posture and capability requests, and filters
offers before the selector chooses among legal investment classes. This adds no
production command, placement authority or resource authorization. The legacy
unscoped policy remains rejected with a macro parent or per-side economy.

## Evidence

Resolve the focal policy and interval from the consumed manifest. Validate its
model, behavior, exact side, periodic clock, feature/mask/logit/job links and
receipts as before. Disabled focal scope and ambiguous global/scoped inputs
refuse conversion. Existing shared-policy fixtures remain valid.

## Pilot driver

Support `policy_scope: candidate_side_fixed_opponent` alongside the existing
`shared_policy_both_sides_focal_side_converted`. Fill only the focal policy in a
new scoped scenario, preserving the opposite policy/model/seed and economy.
When a template has global economy, clone it independently into two side entries
and change only the focal interval. A non-null global policy or an already
configured focal policy is ambiguous and must be refused before launch.

The source template SHA binds the opponent configuration. Add scope/opponent
identity to new-mode pair keys and registrations, so a reference collected with
both policies changing cannot be reused as fixed-opponent evidence. Keep legacy
pair identity unchanged. A fixed policy may react differently after candidate
actions change observations; do not require identical opponent trajectories.

## Qualification

Pure host, config, evidence and executor tests first, followed by fresh source
freeze and a separately registered allowance of at most six native episodes.
Compare an uninstrumented focal baseline, its scoped Teacher/identity behavior,
and a changed focal policy on two exposed contexts. Hold the opponent's consumed
configuration fixed. Check real candidate decisions and evidence conversion,
not just model presence in JSON. No old allowance is reopened, no extended
campaign or model promotion is included. Learning headroom remains a measured
gate; successful plumbing does not establish policy improvement.

## Native qualification status and prospective condition amendment

Runtime, converter and scoped executor implementation and independent source review pass. Fresh verification covers 109 Rust checks, 106 Python checks and workspace/all-target compilation; Core source is byte-identical to the preceding 1,322-test freeze. Frozen build is ACH `0e0f856a66503b3c` / MiniBAR `30ce3010c5e17d46`.

The first native window closed after one baseline episode at9000ticks with one rejected mex request. Both sides chose the same public node; the opponent placed its frame at3192 before the focal rejection at3241. The artifact lacks the exact rejection enum and actor snapshot, so it does not establish what the focal team knew. Five unused slots were retired; no optimizer/captures ran. Evidence: `runs/ach-side-learning-20261103/qualification-v2-failure-analysis.json`.

Root prospectively amends this slice from six to a cumulative **seven** native calls: one already spent plus at most six NEW V3 calls. V3 enables existing `observed_expansion_sites:true` on both sides, using only actor-legal vacancy/contact knowledge. This is a new experiment condition, not a retry or demonstrated source fix. All three arms remain matched on each of two exposed contexts; no old artifacts/allowances change. The source build stays frozen and the independent reviewer checks the amendment before launch. See `runs/ach-side-learning-20261103/qualification-v3-amendment.json`. No training-readiness or policy-improvement claim yet.

## Delivered runtime and evidence boundary

The final six-arm comparison passes using two preserved exact controls and four new V5 episodes. All six reach 9000 ticks with zero native rejections; both Teacher arms retain physical parity and both Sampled episodes convert. Seven task-wide native calls are now spent, including the retained earlier failed legacy-expansion case; every window is closed. The converter-only omitted-empty-trace fix retains mandatory focal policy and nonempty evidence gates. There are only six actor samples per sampled episode, and no decision offers two nondefer investment classes. No optimizer, model promotion or extended campaign ran. [Full report, replays, receipts and remaining gates](ACH-Side-Scoped-Opening-Learning-2026-11-03.md).
