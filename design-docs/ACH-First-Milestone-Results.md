# ACH first milestone results

Status: runnable POC qualified on 2026-10-19 within the limits below. The source repository contains three crates, 13 synthetic scenarios and evidence tooling. No learned policies or BAR installation are claimed.

Codex implemented the core, adapter, runner and tooling. Claude supplied contract/bridge audits and implemented production cancellation/failure handling under ACH-108. Codex helpers implemented build provenance and episode/referee corrections. An independent reviewer inspected every product/test file and reported findings in [ACH-109](../agent-board/completed/2026-10.md#ach-109); this was a single review pass, not an independent certification of later fixes. See the [agent board](../agent-board/index.md) for task history.

## Implemented shape

| Plan task | Working implementation |
| --- | --- |
| ACH-101 | Typed missions, revisions, acknowledgments, terminal reasons, legal observations and production/command contracts |
| ACH-102 | Source-backed MiniBAR command probes; bounded movement with automatic fire and no backend patch |
| ACH-103 | Persistent ownership and epochs, standing budgets, cumulative spending, cancellation and sparse command scheduler |
| ACH-104 | Five persistent formation executors, stable slots, dwell, interruption/recovery, state round-trip and execution-quality reports |
| ACH-105 | Six rule-based controllers; damaged-platoon objection followed by preservation withdrawal or explicitly authorized delay; small capability negotiation |
| ACH-106 | Public MiniBAR Strategy host, filtered own/contact conversion, real factory production, rally transit and ownership handoff |
| ACH-107 | Scenario CLI, finite native-tick episodes, separate actor/referee outcomes, initial-state action replay and provenance artifacts |

The first receiver binds Operations controller 2 to platoon 10. Multiple homogeneous squads have persistent membership; this does not implement a general multiple-platoon planner. The core has no MiniBAR dependency. Only the bridge imports MiniBAR's public library.

## Review corrections

Authority/revision validation rejects forged parents, unknown targets and unsupported hard constraints while retaining the accepted predecessor. Expected-owner checks prevent stale squads or supply jobs from borrowing a transferred unit's new token. Deadline reports precede expiry; occupation continuity and arrival deadlines are explicit. Terminal missions use a standing fallback and withdraw their production request before supply planning.

Actor evidence never treats a missing contact as a dead enemy. RAID uses the same typed regional attrition objective on both sides of the evidence boundary, but the actor can remain uncertain while the referee confirms success. Referee casualties follow destroyed identities, so reinforcement cannot erase a loss. Final legal observations and feedback are recorded at the exact horizon without another engine action; unissued follow-ups are deferred explicitly.

Production distinguishes reservation, dispatch, acceptance, construction, release, transit and handoff. Cancellation preserves expenditure and releases only unused authorization. Unknown dispatch outcomes retain reservations until evidence settles them. Final construction spend is reported even when combat destroys the factory that tick. A late arrival is distinct from on-time delivery.

The two remaining findings in the historical independent report were subsequently fixed: production identities now use a non-reused counter and per-request revision high-water, and same-batch cancel acknowledgment plus release records the orphan and clears quarantine. Claude supplied their failing/passing regressions and a live-resource factory-loss test. Codex also reproduced/fixed conflicting content under a repeated request revision. The final workspace checks below ran after those changes; no second independent review approval is implied.

Manifests distinguish embedded build-time source identity, executable identity and the later worktree. Portable fingerprints are labeled FNV-1a-64; the release verification receipt also records executable SHA-256.

## Verification

| Check | Final result |
| --- | --- |
| Workspace tests, locked/offline | 104 passed: 72 core, 28 MiniBAR, 4 runner; zero failures |
| Cargo formatting | Pass |
| Strict workspace/all-target Clippy | Pass, warnings denied |
| `git diff --check` | Pass |
| Release smoke | 13 scenarios x seeds 7/19 = 26 runs; six controller tiers in every run; zero engine rejections |
| Required positive cases | HOLD and WITHDRAW succeed; reinforcement arrives with acknowledged ownership on time, both seeds |
| Provenance consistency | Same executable throughout; embedded ACH/MiniBAR source fingerprints match each run's worktree identity |

The [portable qualification receipt](qualification/2026-10-19-smoke.json) is retained in the source tree. Full local episode artifacts are in `runs/qualification-20261019-final/` (ignored build evidence). Release executable SHA-256: `0677080B6477B1812B99C8F6905A65A8D1BFDC996ED979C7AB3842161209D0CC`. Embedded source fingerprints: ACH `c23e9bb1c2bed843`, MiniBAR `26807b9f522ecbdc` using the labeled FNV path/content algorithm.

Across the sweep: 6,062 native ticks, 10,728 proposals, 9,824 suppressed equivalents and 904 actual engine actions. Side 0 meets its objective in 22 of 26 cases; overtaking and unknown-radar RAID do not. Eight side/outcome records disagree between actor completion and referee success, retained as evidence rather than repaired with hidden information. These are implementation checks, not competitive win rates.

Aggregate incidental timings: formation selection 0.855 ms over 1,068 selections; formation execution 0.796 ms over 5,324 executions; observation conversion 19.590 ms; total controller work 14.415 ms; world stepping 46.294 ms. Counters overlap by design (selection/execution are included in controller work) and are not a performance benchmark.

Commands used:

```powershell
cargo test --workspace --locked --offline --target-dir target/qualification
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline --target-dir target/qualification -- -D warnings
$env:CARGO_TARGET_DIR = 'target/qualification'
pwsh -NoProfile -File tools/validate-ach.ps1 -Profile Smoke -OutputRoot runs/qualification-20261019-final
```

Choose a new output directory when repeating the sweep. Preliminary development sweeps are not qualification evidence. One earlier harness run failed on PowerShell property enumeration; that check was corrected. A shared debug build hit a Windows executable lock during concurrent agent tests; final qualification used the isolated target above.

## Qualified limits and next work

All included units/maps are illustrative synthetic data. The 32-unit destination guard passed the native-position HOLD regression for the synthetic speed/turning profile on flat terrain. Imported maps or catalogs require whole-map authority until terrain-constrained routes and other mover profiles are qualified. This is a tested fixture envelope, not a proof for arbitrary geometry. Regional death accounting uses the last pre-step position because MiniBAR's destruction event omits it.

The milestone uses rules and one production job at a time. It supports the primary movement circle and no-pursuit contract; protected-unit, nested-region and mission-level resource constraints are rejected rather than silently ignored. Production resource authorization is enforced separately by the ledger. General reflex leases, learned policies, complete runtime checkpoint restoration, teams, special abilities, economy/tech planning, full BAR loading and Recoil validation remain future work. These are narrower implementations of some interfaces sketched in the approved plan; the executable evidence covers the declared POC support, not every future contract variant.

MiniBAR can accept cancellation after a factory has completed a unit without preventing its release. ACH records the orphan/quarantine state and never claims delivery for a withdrawn request. An unanswered production outcome may keep a reservation held through episode end. Progress expenditure uses the known product cost times project progress, checked against actual engine expenditure in the qualified factory fixture.

Git writes were restricted during implementation, so qualification ran on the shared checkout before the user requested a milestone commit. No merge, push, MiniBAR source modification or BAR installation was performed.
