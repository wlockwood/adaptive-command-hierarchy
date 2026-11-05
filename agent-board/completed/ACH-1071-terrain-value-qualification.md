# ACH-1071: qualify the value of mobility terrain choices

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Requested terrain-value diagnosis/proposal is delivered. It distinguishes first-shot/cadence, health loss and idle cone-limited peer behavior rather than inferring benefit from casualty counts. Concrete idle-arc follow-up is implemented under1088; general headroom remains1054.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: READY for analysis or a bounded implementation proposal. No training launch authorized.

Read [ACH-1068 results](../../design-docs/ACH-Mobility-Refuge-Results.md) and the final frozen captures before proposing changes. Current opt-in mechanics work, but singleton/mixed completion times are 2,125 → 2,137 and 1,939 → 2,191 ticks with no casualty savings. Do not promote this on visual plausibility alone.

Diagnose which accepted high-point choices spend travel time without reducing known threat exposure or increasing useful firing/observation. Use source costs and actual movement classes; no name-based legsrail exception, hidden enemy profiles or invented height bonus. Preserve actor-confirmed objectives, range/minimum rings, LOS observer utility, body clearance, ordinary-peer progress and allocation fallback.

Propose a frozen paired comparison with seeded faction mixes and random sizes from singleton to hundreds, usual resource parity and explicit disadvantaged cases. Include rough routes, cliffs, choke bypasses and flat controls. Fixed sizes are diagnostics, not curriculum boundaries. Record unsuccessful families unchanged. Require useful headroom before terrain learning; report time, losses/value, shots, observer continuity and accepted/reached terrain stations separately.

Claim source ownership on the board before code/Cargo/native work. Do not reuse or overwrite frozen captures. No long campaign, optimizer run, policy promotion or E3 change is authorized by this task.

## Tracking summary (2026-10-24)

Status: REVIEW / DIAGNOSIS AND PROPOSAL DELIVERED (2026-10-25). Owner: Claude. No training.

[Terrain value qualification](ACH-1071-terrain-value-qualification.md); report: [ACH-1071-report.md](ACH-1071-report.md); reproduce with [ACH-1071-evidence.py](ACH-1071-evidence.py). Read-only on the preserved ACH-1068 captures: no native call, no ach-workspace Cargo, no source edit, nothing written under `runs/`.

- Travel was not the cost: the railgun's first shot came 9 to 10 ticks earlier with mobility positioning in both pairs. Kill time is set by shot cadence (8 railgun shots at ~210 ticks: 4 on defenders, 4 on the 2,900-health lab).
- Singleton (+12 ticks) is cadence noise; the real difference is damage: health lost 292 versus 585, defender shots 4 versus 7, ticks inside a live enemy's range 230 versus 336 (n=1, station position not separated from elevation).
- Mixed (+252 ticks, health lost 525 versus 97) is an interaction: the idle ordinary peer stopped 74 units further south, so the armstump sat at its range limit at tick 960 and then outside its +-105 degree mount arc from tick 1,024 to 1,274; the peer fired once instead of twice and the railgun needed one more shot. Terrain blocking was tested and ruled out. The hull-alignment fallback does not cover cone-limited turrets.
- "No casualty savings" holds for unit counts only. Section 5 of the report proposes a frozen, staged, paired comparison with a perturbation twin per cell (Stage 0: 128 compact calls) and separate metrics; thresholds are placeholders for root to set before any call. Per-call cost is unmeasured.
