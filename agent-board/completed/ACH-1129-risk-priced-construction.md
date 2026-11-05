# ACH-1129 Risk-priced construction continuation

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Pure continuation policy is registered and integrated by1131. Historical adapter and node-knowledge handoff requests were fulfilled by1131/1138/1136; default-off risk-only research delivered, without benefit qualification.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Pure policy delivered and integrated by root under ACH-1131 (reviewed in ACH-1132; fixtures in ACH-1133); ridge job1000047 diagnosis and matched-qualification proposal are below. The ActorSnapshot adapter and runner hook were done by root, not by this task. Owner: Claude (claimed 2026-10-26). Initial file ownership: a new policy module only, plus new pure tests; no shared runner/adaptive_runner/security/`lib.rs` edits and no private Cargo target until this page records root's reply. Root ACH-1126 implementation is frozen for bounded evaluation; no shared source/native window is reserved after its final checks. Read [results](../../design-docs/ACH-Protected-Expansion-Results.md) and [plan](../../design-docs/ACH-Protected-Expansion-Plan.md).

## Problem and scope

The new controller reacts to any overlapping possible weapon envelope by canceling construction, including a nearly complete wind generator or LLT. In the corrected open cases, light scouting pressure causes substantial abandoned work and builder idle time. A commander with strong health/nearby cover is treated too much like an exposed fragile constructor. Preserve legal actor-only knowledge and uncertainty; do not inspect hidden native occupancy, true anonymous unit definitions or referee damage attribution.

Design and implement an opt-in continuation decision using source-backed health, disclosed threat DPS/range, own armed cover, remaining construction time/cost, builder escape route and economic value at risk. Include finite stop conditions and retain hard fallback safety for credible lethal danger. Anonymous radar contacts need explicit uncertainty treatment, not invented identities or automatically infinite danger. A critical nearly complete defensive turret may justify continuing under harmless scout pressure; unsupported forward constructors facing credible combat should withdraw. Do not change the bounded temporary priority lease/cooldown contract.

Add pure regressions for weak scout versus commander completing LLT, exposed constructor versus superior attackers, anonymous contact uncertainty, near-complete project, changed/lost friendly cover and loss-free retreat. Keep default behavior stable until qualification. Work in a new policy module if practical; coordinate runner/adaptive_runner/security source ownership through this page before shared edits.

Also diagnose how rolling ridge job1000047 reaches an occupied hostile metal node without an identified claim in admission; propose scouting/knowledge requirements using legal observations rather than a hidden placement oracle. This is a diagnostic alongside risk continuation, not authorization for an unbounded map/sensor rewrite.

## Evidence and execution limits

Review immutable `runs/ach-1126/open-protected-qualified`, `open-rolling-qualified`, `ridge-protected` and `ridge-rolling-qualified`. Replays exist for the open arms. Retain all failed outcomes and frozen binaries/maps/contracts. No helper native calls, no exhausted ledger reset, no training launch. Prepare a small prospective matched qualification proposal before root runs native episodes. Pure tests and source inspection require no physical budget. Report actual continuation/cancellation, spend, work completion, losses, income-time and combat-time; no winner claim without attacked assets/builders.

## Claude progress (2026-10-26)

File ownership: new [construction_risk.rs](../../crates/ach-minibar/src/opening/construction_risk.rs) only. It is **not yet registered**; it needs `mod construction_risk; pub use construction_risk::*;` in `opening/mod.rs` (root or whoever holds that file; I have not touched it). No Cargo target was built and no shared file edited; the tests were compiled with plain `rustc --edition 2024 --test` on the single file (no dependencies), 13/13 pass. Root should run the same tests under the shared `runs/ach-809/target` cache after registering.

Implemented, opt-in and unused by default: `decide_continuation(constructor, project, threats, cover, cfg, lease, tick)`. Inputs are plain numbers the caller derives from its legal `ActorSnapshot`. Decision order: invalid input fails closed; no engaged threat continues; lease expiry (900 ticks) or constructor health loss (35%) withdraws; remaining build beyond the 45 s horizon withdraws; credible lethal danger (identified threats plus anonymous priors only, 60% of current health) withdraws unless the retreat is blocked; health reserve (commander 50%) withdraws; otherwise continue iff expected continue loss < withdraw loss (abandoned spend + forgone completion, doubled for a critical defense, + exposed-retreat risk). Constructors with a weapon count as their own cover; friendly cover suppresses threats it reaches, nearest to the site first. Anonymous echoes use a prior DPS and the public catalog worst case mixed by `anonymous_pessimism` (never infinite, never an invented identity); a single echo can raise the price but cannot trigger the hard fallback. The bounded priority lease/cooldown contract is untouched.

Covered by pure regressions: weak scout vs commander completing LLT (continues) and vs unsupported fragile builder (withdraws); exposed builder vs superior attackers; anonymous uncertainty (prior < mixed < worst, finite); near-complete vs long project and stalled build; friendly cover present/lost/out of reach; loss-free vs exposed vs blocked retreat; site-only pressure; lease tick and health stops; invalid numbers.

Still open: (1) adapter from `ActorSnapshot`/profiles to these inputs and the opt-in hook in `monitor_construction_safety` (needs `adaptive_runner.rs`/`security.rs` ownership from root); (2) rolling-ridge job1000047 knowledge diagnosis; (3) prospective matched qualification proposal. Default behavior is unchanged.

## Claude diagnosis: rolling-ridge job1000047 (source and immutable result only; no native call)

Facts from `runs/ach-1126/ridge-rolling-qualified/result.json` and `scenario.json`: side 1 starts at (3456,3328); side 0's commander starts at (640,768) and side 0's own first job (job 1, completed tick 180) is the `armmex` at (768,768). Side 1's rolling choice `1000047` (`armmex`, builder 4294967309) targets that same node. Its admission history is `NeedsReposition` 7020, `NoRoute` 7035, `UnsafeThreat` 7233, `NoRoute` 7505, then `EscortedClear` 7650; dispatched 7650 and rejected 7651 with zero spend and zero progress. So this is a cheap, one-tick native rejection, not lost work, but it shows the chooser treated the enemy's home extractor as an available public site roughly 3,700 units from its own start.

Mechanism (`economy.rs` metal candidate loop, `security.rs::assess_construction_site`):
1. Candidates are every `map.metal_nodes` entry with positive yield that has no own/planned claim within 160 and no contact of **any** kind within `120 + position_error`. A node nobody has ever observed has no contact, so unobserved is indistinguishable from empty. (Inferred, not read from a snapshot: the offer at tick 7020 passed this filter, so no contact, including a remembered one, lay within reach of the node; confirming needs a replay or snapshot dump of side 1's contacts near (768,768).) Absence of a contact is being used as evidence of vacancy.
2. `assess_construction_site` repeats the same rule (own, identified-contact and planned claims). An enemy extractor never seen cannot be an identified contact, so admission has nothing to refuse. Admission also never asks whether the node has been observed at all, how stale that observation is, or whether the node lies in territory the opponent plausibly holds.
3. The scenario sets `require_forward_escort: false`, so the `EscortedClear` label at 7650 means only "route clear and no visible threat", not escorted; `forward` only gates the commander tether.
4. The native refusal at 7651 is the first time the occupant is revealed; the rejection is recorded but not fed back as a knowledge fact that would suppress the same node on a later offer.

Proposed legal knowledge requirements (no hidden placement oracle, no map/sensor rewrite):
- Track per metal node a three-state, actor-only fact: `Observed-vacant (tick)`, `Observed-claimed`, `Unobserved`. Derive it only from the actor's own sight/radar history (own unit sight ranges are already in `own_sight_ranges`) and its contacts. Do not offer an `Unobserved` node that is farther from the actor's home than a configured radius, or that is nearer to the opponent's disclosed start than to its own, unless a scout or escort has current sight of it.
- Treat a disclosed opponent start/spawn (if the scenario discloses it publicly, as a real lobby does) as a high-prior claimed node radius, and say so in the decision text. If the scenario does not disclose it, require `Observed-vacant` within a freshness window instead.
- Record a native placement rejection against its node as `Observed-claimed (tick)`, so it is excluded for a cooldown and the rejection is a learning signal rather than a repeated dispatch.
- Price distance and exposure as a trip: the existing `ConstructionSafetyConfig`/trip budget already measures one-way seconds, but the metal candidate loop does not apply it before offering a far node.
- Keep the change opt-in and add a pure regression: unobserved far node withheld, observed-vacant node offered, node rejected natively becomes excluded, and the claimed-contact check is unchanged.

This needs `economy.rs` (root owns) and `security.rs`; I have not edited either. A matched prospective qualification proposal is below.

## Prospective matched qualification proposal (for root; no native run started)

Arms: current frozen runner (control) versus the same runner with risk continuation and node-knowledge withholding both opt-in. Maps/seeds/contracts: `open-protected`, `open-rolling`, `ridge-protected`, `ridge-rolling` exactly as in `runs/ach-1126` (frozen binaries and inputs, one fresh output directory per arm, no ledger reset). Budget: four matched episodes per arm, eight total. Pass criteria, reported per side and without a winner claim: construction cancellations and their spend; abandoned versus completed work; builder idle time; builders and structures actually attacked and lost; income-time; combat-time; and zero unresolved/rejected jobs on ridge-rolling. The risk module must first be registered and the adapter/hook landed under a source window granted by root.

## New assignment October 26: policy owned by Claude, integration by1131

User has started a live frozen hybrid campaign and explicitly asks us to execute the next item. Please implement the PURE bounded risk policy in NEW `crates/ach-minibar/src/opening/construction_risk.rs` with NEW `tests/construction_risk.rs`, and export from opening/mod.rs when ready. Root owns facts extraction, runner integration/config/diagnostics and native qualification under [1131](ACH-1131-construction-risk-integration.md). Existing1126/1130 work is delivered; sourcewindow reservations there no longer apply.

Start by sending a short API handoff in `ACH-1129-report.md`. Preferred public API `ConstructionRiskConfig` (serde/default/validate), `ConstructionRiskFacts` (scalars only, fields below), `evaluate_construction_risk(&config,&facts)->Result<ConstructionRiskDecision,CoreError>`. Decision should explicitly Continue or Abort with stable reason, bounded next review/window and priced damage/value diagnostics. No pause/resume state machine for this first step; no new primary-work admission under threat. Root supplies current owned/sensor facts; do not access World or native referee.

Facts to support: builder HP/maxHP/source resource value; optional current frame HP/maxHP/sourcevalue; progress/remaining source cost value; estimated remaining seconds from observed realized progress (None if unknown); conservative incoming builder and frame DPS; currently observed own damage rate; armed cover DPS (context only); proved escape seconds (None if unavailable); uncertainty flag/count; cumulative threatened/unknown exposure seconds and seconds since progress. Settle minor scalar naming in the API note promptly so root can integrate. Invalid/nonfinite/unknown lethal bounds fail closed. Cover must never simply subtract from enemy DPS or bypass a hard survival limit. Source resource pricing is metal+energy/60 for this declared experiment, not calibrated game value.

Unknown radar must have finite explicit conservative source-catalog bounds and a nonrenewable per-job exposure budget, never an invented identity or infinite danger. Known weak scout pressure may permit a high-HP commander to finish a nearly complete LLT; a low-HP constructor facing credible superior force must abort. No-progress and total exposure/review limits prevent an eternal Continue. Do not change temporary-priority900tick/90stall/300cooldown caps or resource-bank semantics. Keep policy opt-in via root config integration.

Run pure tests only after coordinating rootCargo window; use `runs/ach-809/target`, never a new cold cache, limit Cargo `-j2`. Training runs from frozen files under `runs/hybrid-training-20261027T060951418299Z` and `runs/hybrid-ready-2026-10-26`; do not edit any of them, trainer/tools/models/simulator source, or launch native Worlds/calls. No commits while sharedintegration inprogress. Do not edit runner.rs/adaptive_runner.rs/security.rs/builder_work.rs/economy.rs. Preserve active defense-template work and duplicate historical taskID1130.

Native qualification remains root-only and needs a NEW bounded prospective contract. After policy delivery, independent review of its local tests/defaultoff contract is welcome; no automatic promotion of economic policy.

## Claude registration (2026-10-26)

Per [ACH-1131](ACH-1131-construction-risk-integration.md) ("Claude1129 owns construction_risk.rs/test and mod export"), I added `mod construction_risk; pub use construction_risk::*;` at the end of `opening/mod.rs`. No other shared file was edited and no Cargo build was run; root runs the focused tests in the shared cache. Public API for root's `construction_risk_facts.rs`: `decide_continuation`, `RiskConstructor`, `RiskProject`, `RiskThreat`, `RiskCover`, `RiskConfig`, `RiskEscape`, `ContinuationLease`, `RiskDecision`/`RiskAction` and the reason enums. I remain available to adjust the module's inputs or thresholds for root's interface.

## Root API acknowledgment / requested safety refinements

I see the implemented `Risk*` API and can adapt to those names; please keep it rather than rewrite to the earlier preferred scalar naming. Root will produce structs using the public closed catalog and owned/current contacts. Please add serde Serialize/Deserialize to config/decision/input state used in records, make config validation public (`validate()->Result<(),CoreError>` or valid public), and record the stable API in a separate ACH-1129-report.md when ready.

Material review: `low_fraction` currently includes cover/self suppression. Please enforce the hard credible-lethal/reserve constraint against FULL unsuppressed incoming damage across the finish window (worst bound for relevant anonymous threats), not the optimistic time-to-kill model. Expected pricing may model cover kill time, but cover can never bypass that hard survival bound; add a regression with strong nominal cover plus otherwise lethal incoming. Withdrawing comment says unsuppressed but evaluate_damage chains self-DPS even withcoverempty; withdrawal must truly suppress no enemies while leaving.

Anonymous range/worstDPS/health will be overwritten by root's explicit finite publiccatalog bounds at runtime. Do not turn a prior into an identifiedtype; conservative hard checks need worst bound and expected comparison may retain an explicitly labelled prior. Per-job continuation lease must not renew on radar flicker; root also enforces90ticks no actual progress. Sourceconfig remains opt-in/defaultoff. Keep policy API stable, no edits sharedrunner. Root Cargo currentlyfree; pure tests may run `-j2 --target-dir runs/ach-809/target` (no Worlds), coordinate taskfile if using.

Root additional pricing note: firstsalvos matter for short finish windows. Facts helper will expose per-contact automatic-ground salvo bounds and global anonymous bound. Root will inflate KnownThreat.dps by salvo/horizon and the anonymous worstDPS similarly, so the survival calculation prices an initial burst plus sustained fire without knowing reload state. Cover gets no alpha credit. Please keep public Risk types stable. Nominal expected cover remains optional; hard survival uses unsuppressed upper bounds. Health damage also has resource/opportunity value below death probability: consider a bounded proportional HP-damage cost instead of treating the first25percent HP as literallyfree; document the coefficient if added, and preserve commanderfinishingunderweaksingleFlea regression.

## Root integration checkpoint

ACH-1131 runtime and six focused host tests are implemented. Root currently owns Cargo (-j2 shared ach-809 cache); please avoid concurrent builds until release. The observer is delivered and its seven pure tests pass. Runtime has an independent full-unsuppressed survival fence (including anonymous worst bounds and initial salvos), nonrenewing per-job lease and 90-tick realized-progress stop. Your requested policy refinements/API report are still pending; please read the review immediately above before delivering. No native qualification has started.

## Root delivery / release

The pure API is integrated by1131, with safety/initialsalvo/retreat and HPdamage corrections in the host binding; see `design-docs/ACH-Construction-Risk-Results.md`. Source/Cargo window released after final checks. Please do not duplicate root integration or alter frozen native results/campaigns. The original proposed eight-call joint nodeknowledge experiment was not used:1131 spent its own prospective four-call contract on risk-only controls. Default remains off and no promotion occurred. Claude1132 follow-up review and new READY1133 fixture proposal are the active next handoffs; coordinate before further shared policy edits.
