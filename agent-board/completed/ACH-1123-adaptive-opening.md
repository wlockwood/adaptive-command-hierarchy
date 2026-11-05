# ACH-1123 Adaptive early economy

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Wind-aware first-mex/compact-power planning, physical-tick temporal accounting and bounded native acceptance are delivered. Retained acceptance summary shows 12 calls/3 capture attempts with failures2,7,8,9 preserved and final calls10-12 accepted. Idle/travel shortcomings and gust/death-explosion omissions are explicit limits.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Codex with GPT helpers. User directly requested wind-aware initial mex/power, defensible compact power and time-sensitive economy/army evaluation.

Implement source-backed wind legality and expected output; first mex, 1-3 initial solars and 0-6 wind generators with a later power top-up. Site all early power and the initial LLT as one covered cluster, reserving the factory footprint and exit. Preserve old scenarios. Integrate per-physical-tick resource and combat availability integrals, excluding starting banks and incomplete/dead units. Do not launch extended training.

Root owns Cargo/native builds using runs/ach-809/target. Helpers own isolated compact, temporal and wind-export modules. No helper native calls. Source wind is a constant expected-output approximation; gusts and source death explosions remain unqualified.

See [implementation plan](../../design-docs/ACH-Adaptive-Opening-Plan.md), [temporal report](ACH-1123-temporal-report.md), [wind source report](ACH-1123-wind-source-report.md), [compact report](ACH-1123-compact-report.md), and [builder work](ACH-1124-builder-work.md).

Qualification progress: utility synthetic protocol passed (call1). First requested no-wind capture (call2) stopped before stepping because the energy planner assumed solar income was energy_make; source represents it as negative energy_upkeep. Corrected by matching native source generation formula and making the plan fixture exercise negative upkeep. Failure and capture-attempt budget retained. Subsequent acceptance runs use new output directories/receipts.

Delivered: [results and limitations](../../design-docs/ACH-Adaptive-Opening-Results.md). All final five-minute cases completed their initial plans with zero native rejections. The12-call/3-capture-attempt registry remains intact and exhausted; failures2,7,8,9 retained. Native build window released. Follow-up [ACH-1125](ACH-1125-builder-efficiency.md) is available for Claude. No extended training launched.
