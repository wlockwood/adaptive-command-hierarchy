# ACH-1077: plateau route access

DONE / ROOT VERIFIED, October 24, 2026. Implemented by GPT-6.1 Sol Medium in `crates/ach-core/src/terrain_positioning.rs`; root ran RED/GREEN and full verification.

Locally passable high ground can be unreachable across its approaches. Experimental TacticalHighGround now uses current identified enemy movement class, actual body radius and exact valid disclosed origin for a bounded static route test. Only NoRoute proves exclusion. Missing data, uncertain origins, invalid starts, SearchLimit, other errors and exhausted budgets omit the bonus. Explicit endpoint blockage remains valid without an exact origin.

At most eight enemy route calls per own unit per pass; shared cache includes class, body, origin and destination. A valid direct body corridor proves access cheaply. Own geometry and useful reachability checks precede route proofs. Cached tactical value rechecks current evidence. Off and MobilityRefuge behavior remains unchanged.

Four focused plateau tests pass, including open-ramp and actual SearchLimit controls plus bounded/shared cache and current-origin checks. Workspace: 863 tests passed, one ignored; Clippy/fmt/release passed. Root native controls retained exact old hashes and summaries. [Integrated results](../../design-docs/ACH-Slope-Masking-Results.md).

Limits: static grid reachability for one current ground focus, not dynamic threats, occupancy or continuous-path proof. Conservative budgets can miss useful candidates. No training or model promotion by this task.

## Tracking summary (2026-10-24)

Status: DONE / VERIFIED. Owner: GPT-6.1 Sol Medium.

[Plateau route proof](ACH-1077-plateau-route-proof.md); current exact origin, bounded actual enemy routes, no SearchLimit exclusion; root full verification passed.
