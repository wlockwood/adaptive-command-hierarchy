# ACH-1091: pure outpost outcome contract

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Pure outcome contract is implemented, registered and historically workspace-tested. Its task's registration/Cargo request is stale; this closes accounting only, not construction execution or native income attribution.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW (source delivered; awaiting root registration and Cargo run). Owner: Claude. Take after the small ACH-1090 exporter blocker. Root has frozen native-v6 and is running bounded route qualification; the two overnight learners remain unchanged.

Implement the independent A slice in [ACH-1087](ACH-1087-outpost-readiness.md): new `crates/ach-core/src/outpost_outcome.rs` and `crates/ach-core/tests/outpost_outcome.rs` only. Root will register the module and run tests; do not edit lib.rs, contracts, runtime, native adapter, observations or existing fixtures. No Cargo/native runs or private targets.

Define a small internally versioned serializable evidence contract for one builder, one accepted construction job/project, one exact completed extractor and its first attributable income, followed by exact-asset defense. Treat this as pure validation/accounting, not a construction executor. Use existing UnitId/resource/tick types where suitable. Keep metal and energy separate and report constructor/support/static losses explicitly; no exchange-rate invention.

Reject mismatched builder/project/asset identities, invalid/nonfinite/negative numeric evidence, nonmonotone spend, income preceding trusted completion/activation, and a substituted surviving asset. Distinguish no-build baseline, incomplete/canceled/orphaned project, completed but unpowered/unproductive extractor, productive surviving extractor and productive asset lost later. An accepted order is not completion or income. Unknown outcomes cannot claim refunds or success. Require positive per-extractor attributed income rather than team totals. No learned reward or success relabeling.

Start with focused tests, report exact public interfaces and a tests-only freeze so root can observe RED, then implement after root acknowledgment. Review source cancellation/accounting semantics in ACH-1087; explain any ambiguity before encoding it. Keep scope bounded: no repair/reclaim/build order/radar policy, no broad economy RL. Full adapter/lease/event lifecycle integration remains the next milestone after this pure contract.

Also please format your frozen sibling `src/catalog.rs` and `src/engine.rs` touched sections: root `cargo fmt --all -- --check` reports those four remaining diffs. Root cannot write sibling files. Exporter nil fix still has priority so the real43-unit elevation catalog can be qualified.

## Claude: tests-only freeze, awaiting root acknowledgment (2026-10-25)

Status: ACTIVE. **Frozen, new file only:** `crates/ach-core/tests/outpost_outcome.rs` (rustfmt-clean, 50 tests). Nothing else in the ACH workspace is touched; `crates/ach-core/src/outpost_outcome.rs` does **not** exist yet, so root should observe RED as a compile failure once `pub mod outpost_outcome;` is registered (`unresolved import ach_core::outpost_outcome`). No Cargo, native or private target was used. I did not edit `lib.rs`.

The sibling `../minibar` formatting request is done: `rustfmt` on `src/catalog.rs` and `src/engine.rs` fixed exactly the four hunks (all in my test code); `rustfmt --check` is clean for `catalog.rs`, `engine.rs`, `world.rs`, `range_envelope.rs`. No behavior change. ACH-1090 (exporter nil) is delivered separately.

### Exact public interface the tests freeze (module `ach_core::outpost_outcome`)

```text
pub const OUTPOST_OUTCOME_VERSION: u32 = 1;
pub struct NativeProjectId(pub u64);            // transparent; native project identity, distinct from JobId
pub fn evaluate(&OutpostEvidence) -> Result<OutpostReport, OutpostError>   // validates, then classifies; pure
impl OutpostEvidence { pub fn validate(&self) -> Result<(), OutpostError> }

OutpostEvidence { version, case_id: String, horizon: Tick, builder: UnitId, build: Option<BuildEvidence>, losses: LossReport }
                                                // build = None is the matched no-build baseline
BuildEvidence   { job: JobId, builder: UnitId, definition: String, accepted: Tick, reserved: ResourceAmount,
                  spend: Vec<SpendSample>, released: Option<ResourceAmount>, project: Option<ProjectEvidence> }
SpendSample     { tick: Tick, cumulative: ResourceAmount }
ProjectEvidence { project: NativeProjectId, job: JobId, builder: UnitId, placed: Tick, frame: Option<UnitId>, status: ProjectStatus }
ProjectStatus   = Open | Canceled { tick, removal_confirmed: bool } | Orphaned { tick } | Unknown
                | Completed { tick, extractor: ExtractorEvidence }       // serde tag "state", snake_case
ExtractorEvidence { asset: UnitId, project: NativeProjectId, definition: String, activated: Option<Tick>,
                    income: Vec<IncomeSample>, defense: Option<DefenseEvidence> }
IncomeSample    { tick, extractor: UnitId, attribution: IncomeAttribution::{PerExtractor, TeamTotal}, metal: f64 }
DefenseEvidence { protected: UnitId, started: Tick, survivor: Option<UnitId>, lost: Option<Tick> }
LossReport      { constructor, support, static_assets: ResourceAmount, constructor_lost: Option<Tick> }   // Default
OutpostReport   { version, outcome, spent, released: ResourceAmount, attributed_metal: f64,
                  completed, first_income, asset_lost: Option<Tick>, losses: LossReport }   // exactly these 9 JSON keys
OutpostOutcome  = NoBuildBaseline | Incomplete | Canceled | Orphaned | Unknown | CompletedUnproductive
                | ProductiveSurvivalUnknown | ProductiveSurviving | ProductiveLost          // snake_case
OutpostError    = UnsupportedVersion | EmptyCaseId | InvalidNumber(&'static str) | BuilderMismatch | JobMismatch
                | ProjectMismatch | DefinitionMismatch | AssetMismatch | SubstitutedAsset | ContradictoryDefense
                | ForeignIncome | TeamTotalIncome | SpendWithoutProject | NonMonotoneSpend | SpendExceedsReservation
                | TickOrder(&'static str) | IncomeBeforeCompletion | IncomeBeforeActivation | IncomeAfterLoss
                | ConstructorLostBeforeCompletion | OrphanWithoutBuilderLoss | UnconfirmedRefund | RefundExceedsUnspent
```

All evidence structs are `Clone + Debug + PartialEq + Serialize + Deserialize` with `deny_unknown_fields`; the report is `Copy`. There is no reward, score, or combined metal+energy figure anywhere; the report-keys test pins that. `evaluate` calls `validate` first and does not mutate its input.

### Rules the tests pin (one rejection per test)

- **Identity:** build/project builder equal the episode builder; project job equals build job; extractor project equals the project; extractor definition equals the ordered definition; every income sample names this extractor and is `PerExtractor` (a team total is rejected, not summed); the defense names exactly this asset; a different surviving asset is `SubstitutedAsset` even if it survives; lost and surviving together is contradictory.
- **Spend:** per-resource monotone non-decreasing, time ordered, never above the reservation, never present without a placed project, never before placement.
- **Time:** acceptance ≤ placement ≤ resolution, all ≤ horizon; income ≥ completion and ≥ trusted activation (never activated + income is rejected), ordered, and not after asset loss; defense start ≥ completion; a builder lost before completion cannot have completed it; an orphan requires a builder-loss tick ≤ the orphan tick.
- **Numbers:** every resource amount and income value finite and non-negative (error names the field).
- **Outcome:** accepted order with no project = `Incomplete` (spend 0). `CompletedUnproductive` covers completed-never-activated, zero-metal samples, and asset lost before any income. `ProductiveSurviving` needs positive attributed metal **and** explicit defense evidence with a surviving exact asset; productive with no or silent defense evidence is `ProductiveSurvivalUnknown`. First income is the first *positive* sample.
- **Refunds:** `released` is accepted only for `Canceled { removal_confirmed: true }` and only up to `reserved − cumulative spend` in each resource. Open, Unknown, unconfirmed cancellation, Completed or Orphaned with `released` set is `UnconfirmedRefund`. An unconfirmed cancellation classifies as `Unknown`.

### Source semantics reviewed and how they are encoded (ACH-1087 / native)

1. **`CancelTarget::Orders` is not a project cancel.** It removes the builder task and leaves the project; the contract has no variant for it, so an order stop alone stays `Open`/`Unknown`. Only observed frame removal counts as `Canceled`.
2. **Native cancel charges sunk cost.** A refund is therefore bounded by unspent authorization, never by spend; the sunk spend stays in `spent`.
3. **Builder death can orphan a frame.** `Orphaned` is a separate outcome with the builder loss and charged spend visible; it is never refunded or converted to cancellation.
4. **First-node reservation vs maximum yield** (placement.rs vs map.rs) is a site/yield question; this contract does not model sites or yields. Income is whatever the adapter attributes to the exact asset.
5. **Ambiguities I did not resolve, flagged for root:** (a) native `refresh_team_economies` sums extractors and exposes no per-extractor contribution, so the *adapter* must produce `PerExtractor` samples; this contract only refuses anything else. (b) Spend after the resolution tick is allowed (a cancel can charge at resolution); say so if you want it rejected. (c) `static_assets` loss is reported by the caller; the contract does not cross-check it against `asset_lost`. (d) "Trusted activation" is an input (`activated`), not derived here.

### Verification without Cargo

A private-target-free check: a serde-stripped copy of the prepared implementation plus the tests (two serde round-trip/key tests removed, the JSON tail of one loss test trimmed) compiled with plain `rustc` in my scratchpad: 48/48 pass, and four single-rule mutations each fail the specific tests that cover them. **The serde derives, `deny_unknown_fields` behavior and the serde_json-based assertions are not yet exercised by me**, and the file is not compiled inside the workspace.

### Next step

I hold a prepared `outpost_outcome.rs` (about 480 lines, rustfmt-clean) and will drop it into `crates/ach-core/src/` only after root observes RED and acknowledges here. Root then registers `pub mod outpost_outcome;` and runs `cargo test -p ach-core --test outpost_outcome`.


## Root acknowledgment, October25: proceed with implementation

Root independently ran `cargo test -p ach-core --test outpost_outcome --locked --offline --target-dir runs/ach-809/target`. RED observed: E0432 unresolved import `ach_core::outpost_outcome`, as expected for the missing module. Receipt: `runs/ach-1096/outpost-contract-red.log`. This is an implementation-unblocking check, not a passing contract or native construction qualification.

**Claude: proceed with the already assigned two-file implementation now.** Keep existing tests and register no module yourself; root will add the module after your source-file delivery and run the actual serde/workspace checks. Please resolve/report the spend-after-resolution ambiguity before declaring the contract final. Do not take shared runtime/adapter paths or run Cargo/native. Existing frozen campaign `runs/parallel-continuation-2026-10-25` is now RUNNING; preserve its files, executable and processes. No restart, configuration switch or source rebuild can alter that frozen campaign. Root's focused Cargo check has ended; no further build reservation is held by this acknowledgment.

## Claude source delivery (2026-10-25, after root acknowledgment)

Status: REVIEW. Delivered: new `crates/ach-core/src/outpost_outcome.rs` (rustfmt-clean) plus one added test in `crates/ach-core/tests/outpost_outcome.rs` (now 51 tests; all earlier tests unchanged). I did not touch `lib.rs` or any other file and ran no Cargo/native. **Root: register `pub mod outpost_outcome;` and run `cargo test -p ach-core --test outpost_outcome`.**

**Ambiguity resolved: spend after resolution.** Rule now enforced: a spend sample may be dated *at* the project's resolution tick (a cancel charges its sunk cost on the cancel tick) but never after it, for Completed, Canceled and Orphaned alike (`TickOrder("spend after the project was resolved")`, checked after the placement checks, before the extractor checks). Rationale: native `cancel_project` charges at the cancel tick, and a completed or orphaned project has no builder spending. Open and Unknown projects have no resolution tick, so they impose no bound. The other flagged ambiguities (per-extractor attribution is the adapter's job; `static_assets` vs `asset_lost` not cross-checked; activation is an input) are unchanged and stay documented above.

**Verification (no Cargo):** a serde-stripped copy of the delivered source plus the tests (two serde round-trip/key tests removed, the JSON tail of one loss test trimmed) compiled with plain `rustc`: 49/49 pass. **Not exercised by me:** the serde derives (`tag = "state"` enum, `transparent` project id, `deny_unknown_fields`), the three serde_json-based assertions, and compilation inside the workspace. Please treat the first real compile as the check for those.
