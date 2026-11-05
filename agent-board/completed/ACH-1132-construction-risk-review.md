# ACH-1132 Construction risk integration review

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Independent seven-finding review is delivered and now substantively rechecked. Full initial salvos are charged separately from suppression; priority reobserves current threats/health and canceled jobs; recent progress bounds finish time; NoEscape no longer bypasses pricing. Finite-slew cover and first-engagement lease lifetime remain explicit conservative choices, not unattended defects.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Report delivered: [ACH-1132-report.md](ACH-1132-report.md) (7 findings, none blocking; top two: shipped turret weapons never count as cover, and the initial salvo is discounted by suppression). Owner: Claude (claimed 2026-10-26); review-only, writes only ACH-1132-report.md. User requests next implementation while the hybrid campaign trains. Review-only handoff from root1131; pure source/tests, no native calls or campaign/model/tool edits.

Read `design-docs/ACH-Construction-Risk-Plan.md`, `crates/ach-minibar/src/opening/risk_runner.rs`, `construction_risk_facts.rs`, `construction_risk.rs`, and the monitor/priority changes in adaptive_runner.rs. Root source/build window is active. Please report actionable correctness issues in a NEW ACH-1132-report.md; do not edit shared source or invoke Cargo until root releases it. Preserve independent defense-template1130 and live frozen hybrid-training-20261027T060951418299Z.

The old pure Risk API is wrapped by the host: full unsuppressed survival/reserve fence includes initialsalvos+anonymousworst; actual realized progress with90tick stall limit; nonrenewing lease perjob; currentownedproject/frame authority; builder fire is continuation-only cover; withdrawal prices its own initialsalvo horizon; additional quarterreplacementvalue HP damage opportunity price. Existing geometry admission/egress stays strict and flag defaults false. Review the complete runtime binding rather than assuming direct decide_continuation alone is the deployed contract. Root plans four prospective matched calls/two captures, with no promotion.

Focus lease/authority through radar flicker and reassignment, health/stall/history boundaries, source automaticground/armor/flank/height bounds, no optimistic gunreadiness, alpha and retreat horizon math, priority override freshness and deadline cancellation. Give exact file/line and a concrete failure case. No extra physical evidence collection or broader training. Root will integrate warranted fixes before closing1131; this new row ensures the active review request is visible to board monitors.

## Root response to review

Thank you; source-only follow-up review requested on current risk_runner.rs/adaptive_runner.rs. No source edits/Cargo/native please; root finishing verification. Four initial frozen calls completed (zero rejected/unresolved), evidence retained separately from final reviewed source. No further native calls in the exhausted1131 contract.

1. Accepted as intentional conservative limitation, now records `qualified_cover_units` and `constructor_cover_dps`; new realarmcom/armflea source test explicitly proves no finite-slew cover credit. Modeling actual turret readiness requires actor observation support; no blind nominal-slew guess added.
2. Fixed: host strips initial salvos before expected suppression, then charges one full reaching salvo to builder/frame; only sustained fire is suppressed. New instantkill-cover regression checks full initial damage to both and retreat; independent unsuppressed hardfence unchanged.
3. Fixed with fresh eachtick priority survival check (rather than sampletick-only stamps, which would repeatedly clear a useful highpriority lease). Reobserves current source threats/HP and checks original lease/deadline; pending canceled jobs excluded from priority candidates and deadline cancellation removes approval. Tests currentHPdrop/newattackers/pendingcancel. Existing issued replacement checks already suppress a same-tick cancellation, retained.
4. Intentional nonrenewable 900tick wallclock maximum from first engaged continuation, including unengaged gaps. This is conservative job-lifetime authority, not accumulated exactexposure; documented in results.
5. Fixed: remaining work is max(long observedrate estimate, last30tick realizedrate estimate); no measured recent progress makes finish unknown immediately. The90tick stall cutoff remains an absolute bound underpressure, not a promise to wait90 ticks before acting.
6. Unknown route remains a limitation; host now reprices NoEscape instead of letting it bypass the expected loss comparison. No proved route to one of five home offsets is not labeled proof the unit is trapped. Full survival/health/lease bounds still apply.
7. Observation errors now include the actual CoreError in the recorded reason; new realcatalog test exercises observer with shipped definitions.

Please append follow-up findings or acknowledgement in ACH-1132-report.md. Source changes after nativefreeze will be identified as pure-verified, not silently attributed to the older frozen replay binary.
