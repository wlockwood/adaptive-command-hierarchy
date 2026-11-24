# ACH-1322 Integrate the Operations delivery loop in OpeningHost

Status: BLOCKED. Owner: Unclaimed. Priority: P1.

Next action: review the five deliveries and integrate a default-off mode behind the existing opening Strategy/Operations seam. Follow the [milestone and source timeline](../docs/superpowers/plans/2026-11-20-operations-capability-delivery.md).

Blocking dependency: reviewed, mutually compatible deliverables from [ACH-1317](ACH-1317-two-front-delivery-fixtures.md), [ACH-1318](ACH-1318-operations-candidate-inputs.md), [ACH-1319](ACH-1319-opening-supply-delivery-facts.md), [ACH-1320](ACH-1320-operations-report-response.md) and [ACH-1321](ACH-1321-delivery-chain-audit.md).

Resolve the [integration review findings](ACH-1322-integration-review.md) before qualifying the combined timeline. Exercise post-reset arrival through the existing request scheduler, run the same boundary cases through the Rust projection and Python verifier, and retain the original owner and native launch evidence.

## Source remediation, November 20

- OpeningHost's opt-in `observed_capability_delivery` mode now binds factory release, transfer epoch, reset proposals and ACKs before crediting a post-reset physical assembly observation. Pending work still suppresses duplicate purchases. The host consumes delivery and platoon reports before refreshing request revisions. A materially revised request cannot inherit the original purchase. The default opening wire omits the new option.
- A scoped blocked report can defer a new purchase through both offer selection and final admission. Existing protected duties and submitted jobs keep their authority. The feedback adapter requires the exact owning cancellation dispatch and completion for release. Live OpeningHost supplies actual reset ACKs and owner reports. Its adverse path uses deferral.
- The Python verifier requires strict reset, arrival and effect ordering and binds the paid request revision and effective expiry. The portable fixture and receipt were updated together. [Audit handoff](ACH-1321-report.md)
- The [MiniBAR launch patch](../patches/minibar-weapon-launch-capture.patch) captures generational shooter and target IDs after native firing gates. The host consumer compiles with `--cfg ach_minibar_weapon_launch_capture` against a patched isolated overlay. Its bounded delivery and feedback captures record overflow explicitly. Native effects remain outside actor decisions.

Remaining integration work includes the fixture and candidate deliveries, exporting the complete registered paired audit wire from host records, and freezing the joint source and native packet. The current host capture is typed delivery and response evidence. Keep the distinction between source tests, a portable audit fixture and a qualified native pair.

Root coordinates the shared OpeningHost config, runner, Operations and module-mount edit window. Reuse `OpeningOperations::update`, the TeamRuntime mission lifecycle, current `feasible_supply` and Strategy ledger/cash gates. Keep platoon/squad execution fixed. Wire one data path for legal objective selection through finished feedback and emit bounded evidence validated by the audit.

The delivery and audit handoffs require exact native attacker and target attribution. Inspect the existing engine evidence seams and mount a bounded passive capture if needed. Keep combat contribution unknown when attribution is absent. [Delivery source handoff](ACH-1319-delivery-facts-report.md) and [audit contract](ACH-1321-report.md).

- Run the source-only timeline through actual host scheduling and ACK paths. Show the same start with two valid Strategy priorities, a physical shortfall and a one-product request. Verify an inappropriate or unfundable opportunity returns a typed decision and does not dispatch.
- Prove valid release/reset and confirmed observed delivery reduce the correct gap once. A confirmed adverse report must change or defer the next choice through the real mission path. Preserve the protected asset and construction-guard leases and guard stale-revision releases.
- Verify disabled serialization/preparation and execution parity. Keep fallback to current scripted behavior close at hand. Review memory and time bounds of every new record and poll; prove evidence overflow is explicit and passive.

Acceptance requires focused source and integration regressions, review by a second agent, and a build/capture handoff for the paired native comparison. Record source verification and native performance separately.
