# Operations capability delivery implementation plan

**Goal.** In a contested MiniBAR opening, have Operations discover a useful objective, ask for a capability it lacks, receive a unit produced for that request, and use the mission report to make its next decision. Demonstrate the same chain on fresh terrain and threat layouts.

**Architecture.** Use the existing scripted Strategy, `OpeningOperations`, TeamRuntime and OpeningHost Quartermaster. Add an opt-in Operations mode that ranks lawful opportunities and applies continuity rules through the existing mission and ownership interfaces. Use ordinary ground combat as the first requested capability and Defend plus Raid as the two concurrent objectives.

**Spec.** [Original architecture, M5–M6 and definition of success](../../../design-docs/Hierarchical-Brains-v2.md#9-recommended-build-and-training-sequence) · [Training sequence](../../../design-docs/AI-Training-Workflow-v2.md#11-integration-and-campaign-order) · [Earlier integration design](../../../design-docs/ACH-Strategic-Supply-Integration-Plan.md)

## Starting point

- The supplied-force pilot demonstrated actual reserve admission, Join and useful fire under current pressure. Both arms failed the concurrent raid. Reuse its arrival and pressure evidence checks. The opening host has its own producer release and reset path, so prove delivery through that path on the new cases. [ACH-1103 native witness](../../../agent-board/completed/ACH-1103-operations-pilot-followup.md#root-review-november-18)
- The scripted Strategy already supplies priorities and spending ceilings. OpeningHost observes real production, spending, activation and release. `feasible_supply` already turns mission-key-bound shortfalls into feasible product offers. [Strategic opening results](../../../design-docs/ACH-Strategic-Opening-Results.md) · [Supply integration](../../../design-docs/ACH-Strategic-Supply-Integration-Plan.md)
- The standalone ranking and continuity services are ready to consume actor-legal candidates and lifecycle facts. The earlier architecture review gives a suitable source-only two-front timeline to adapt. [Ranking](../../../agent-board/completed/ACH-1290-operations-objective-ranking.md) · [Continuity](../../../agent-board/completed/ACH-1291-operations-plan-continuity.md) · [Two-front design](../../../agent-board/completed/ACH-1289-report.md#7-recommended-milestone-s1-two-front-supplied-arbitration)

## Behavior to implement

| Step | Existing authority | Evidence required |
| --- | --- | --- |
| Notice and rank | Operations uses current own assets and disclosed contacts, public terrain, Strategy priorities and known ready force. Recon or defer preserves uncertainty. | The selected Defend or Raid is traceable to actor-visible facts. A second legal opportunity competes for the same limited force or build power. |
| Ask and authorize | Bind a ground-combat shortfall to the live mission revision and deadline. Strategy retains priority and spending authority. Quartermaster uses the current producer, allowance, ledger and streaming checks. | A request for a real force gap reaches a legal factory. A refusal records why and arrives in time for Operations to act before expiry. |
| Produce and employ | Keep queueing, activation, release, enrollment, reset, destination membership and physical arrival distinct. Use the same complete product identity through all stages. | The product reaches the requested mission under the current owner and epoch. A mission-relevant native launch or attributed damage proves contribution after handoff, with current opposing pressure in the capture. |
| Observe and respond | Feed the delivered unit, subordinate report, and current blockers into the next Operations poll. Apply a legal continue, defer, or revision through the owning mission lifecycle. | Cite the exact report and active mission revision that drove the next decision. An explicit, evidenced continuation is sufficient when changing plans would harm the objective. A verified blocked case must actually change or defer the plan. |

Use the existing `MissionKey`, `DemandBinding`, production/job IDs and ownership tokens. Carry missing route, delivery and target facts explicitly. A disappearing contact can justify recon, waiting or a legal report of unavailable evidence. Confirmed asset destruction and verified infeasibility have different semantics. Keep protected assets, construction guards, original deadlines, scoped cancellation ACKs and the ownership reset gate authoritative. Pending or diverted products can suppress duplicate jobs while the ready-force gap remains open.

### Qualification

1. **Source timeline.** Reuse the prior two-front legal-snapshot design. Cover a reachable candidate, pressure with an affordable shortfall, an unaffordable or expired request, and a later changed or uncertain target. Test late reports, duplicate release/ACK, two missions competing for one unit and hidden-world equivalence. Exercise both the public interfaces and the actual host scheduling path.
2. **Native development.** Use the same opponent, starting state, source prices, map and seed in each pair. Keep the current scripted opening with feasible supply as the comparison baseline. Vary the Operations mode only. Run two development pairs and two negative-control pairs first. Controls cover a research-quality radar-only threat with no identity and a real but unaffordable or late delivery. Require lawful continuation or deferral, preserved protected duties and zero rejected commands, duplicate spends or stale authority. Positive cases must show two simultaneously useful objectives and one complete delivery and response chain.
3. **Native transfer.** Freeze two additional positive families before observing development outcomes. Vary access geometry, threat approach and the relative value of the two objectives. Each must have a feasible paid opportunity and usable deadline on source preflight. Open the transfer pairs after the full development and control gate passes. Require the same joined chain and report across both. Retain result deltas for objective outcomes, first useful contribution time, losses, actual spend and mission churn. Report limits of any claim about better tactics.

Propose a fresh envelope of at most **12 native episodes**, one episode per arm per family, each at most 9,000 ticks. Register exact cases, frozen build and policy identities, capture limits and checks before collection. Choose compact typed evidence where it exposes the chain. Plan at most four full captures for positive candidate runs when the evidence requires it. Check from source that all arms can emit the required joins within the bound before registration. Preserve failed and unstarted dispositions without retries or transfer substitutions.

## Work packages

Five tasks can start in parallel. Tests use checked-in fixtures and reusable modules. Each task page defines sole write scope. Root owns shared source entry points, Cargo coordination and native registration.

| Task | Delivery | Dependency |
| --- | --- | --- |
| [ACH-1317](../../../agent-board/ACH-1317-two-front-delivery-fixtures.md) | Author legal timelines and finite native case families with feasible cost, route and deadline evidence. | Ready |
| [ACH-1318](../../../agent-board/ACH-1318-operations-candidate-inputs.md) | Map actor-legal inputs and stable objective IDs into the existing ranker. | Ready |
| [ACH-1319](../../../agent-board/ACH-1319-opening-supply-delivery-facts.md) | Join purchased products to observed mission assignment and actionable delivery facts. | Ready |
| [ACH-1320](../../../agent-board/ACH-1320-operations-report-response.md) | Map scoped mission/supply reports to stable continuity decisions. | Ready |
| [ACH-1321](../../../agent-board/ACH-1321-delivery-chain-audit.md) | Build an offline verifier for the causal chain and matched controls. | Ready |
| [ACH-1322](../../../agent-board/ACH-1322-operations-delivery-integration.md) | Integrate the opt-in mode in OpeningHost and verify the scripted end-to-end source timeline. | Reviewed ACH-1317–1321 |
| [ACH-1323](../../../agent-board/ACH-1323-operations-delivery-qualification.md) | Freeze and qualify the native paired development and transfer cases. | Reviewed ACH-1322 and fresh registered allowance |

The milestone ends with playable matched evidence and a reusable integration regression. Use that evidence to decide whether a learned Operations policy has a worthwhile decision to improve.
