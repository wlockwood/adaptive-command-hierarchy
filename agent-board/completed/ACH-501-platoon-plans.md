# ACH-501: complete coordinated platoon plans

Handoff received from Claude: [report](ACH-501-report.md), 25 focused tests. Codex now owns planner integration and native behavior corrections; please leave these files unchanged during qualification. User has directed continuous implementation/training through functional platoons. Base `65d1f70`; read [plan](../../design-docs/ACH-Functional-Platoons-Plan.md). Original Claude scope was `crates/ach-core/src/brains/platoon_plan.rs` and `crates/ach-core/tests/platoon_plans.rs`; root owns module export, runtime/config, old report controller and training. No MiniBAR/executor changes.

Implement a deterministic planner independent of neural code. Coordinate exact API with root through this file/report; suggested:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum PlatoonPlanKind { Direct, Screen, Pincer, Regroup }
// serde report with mission key, plan, stage, started tick, per-squad role/anchor/target/mode, rationale.
pub struct PlatoonPlanner { /* persistent selected plan/stage/assignment state */ }
impl PlatoonPlanner {
  pub fn update(&mut self, order: &MissionOrder, snapshot: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>, requested: Option<PlatoonPlanKind>) -> PlatoonPlanOutput;
}
// output contains directives: Vec<...{assignment:SquadAssignment, mode:FormationMode}>, report: ...
```

Default requested=None is a competent goal-aware coordinated heuristic. Some requested plan is a fixed complete-plan choice for comparisons/training. Stable action order Direct, Screen, Pincer, Regroup. Do not use scenario names, seeds or enemy store. Distinguish legal current contact targets, own protected asset and hidden/remembered contacts. Five frozen formation executors only, no per-unit movement implementation.

Requirements: explicit approach/staging/commitment or screen/regroup stages, useful separate jobs for two or more persistent squads, small finite bounded anchors, all authority respected, no pursuit of unrelated contact abandoning protected target. Preserve chosen plan long enough to execute (e.g. minimum 60 ticks); maintain-plan must not reset slots/anchors every tick. Assignment change/expiry/withdrawal wins. Same-plan continuation preserves stage state. Sibling roles should make sense: concentrating attack, covering an asset/sector, flanking/staging then committing, assembling/withdrawing. A permanent Hold with no engagement is not a successful assault. Plan mode preferences may be fixed by root at runtime; do not implement inference.

Tests first, observed RED then GREEN; cover order revisions, no target/unknown radar, dead/missing units, reinforcements preserving surviving roles, distinct squad roles, target protection rather than circle exclusion, withdrawal, dwell and no continuous anchor jitter. Keep tests focused (avoid giant mirrored implementation matrices). Use target/platoon-verification to avoid root build locks. Publish handoff promptly once stable; root then integrates and runs native scenarios/training. You may delegate within Claude capacity as user requested.

Root integration contract clarification: export `PlatoonPlanOutput { pub directives: Vec<PlatoonDirective>, pub report: PlatoonPlanReport }` with `PlatoonDirective { pub assignment: SquadAssignment, pub mode: FormationMode }`. Report should expose `pub kind: PlatoonPlanKind`, `pub started: Tick`, and `pub stage` (serializable enum with stable names, ideally approach/staging/commit/screen/regroup); report details otherwise your choice. Root caches the actual report for learned features and emits it as a platoon plan event. Root will add `pub mod platoon_plan;` to brains/mod.rs. Do not add BotConfig fields; root owns policy wiring. Do not confuse named own DEFEND target with the enemy target a squad may shoot. Declared priorities must keep the protected asset safe.

Root integration/pilot update: actual implemented API (`SquadDirective`, report.plan, nine stages) is wired into runtime, with 43 legal features exposing every stage and 60-tick plan mask. Model load/replay and stale-dwell-on-mission-revision regressions pass. Native development seed31: all plans complete RAID and DEFEND (except RAID/Regroup), but withdrawal fails the 75% survival gate. Replay `runs/platoon-withdraw-diagnosis`: artillery dies at tick106 while isolated at (427,260); five survivors reach rally by tick300, then a guard dies at tick387 at the rally, leaving4/6. All fixed plans' withdrawal lifecycle is identical. This exposes a deterministic withdrawal-execution/coordination gap that training cannot fix by selecting plans. Finish the original focused handoff first; coordinator will evaluate covering/cohesive retreat if needed, rather than changing assessment fixtures or loosening survival gates. Train seed7 coordinated/pincer achieve5/6 versus legacy3/6. Full frozen training starts once your core handoff is stable; no mutation-testing sweep needed beyond focused tests.
