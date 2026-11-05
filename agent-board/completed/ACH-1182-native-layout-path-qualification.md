# ACH-1182 Native opening-layout path qualification tool

Status: DONE. Root reviewed delivery on November 2, 2026; historical notes follow.

The next commander-opening learning gate needs genuine AR-05 native reachability evidence for every metal node, rather than a fabricated qualification receipt. The approved layout contract is `runs/ach-1136/opening-layouts/manifest.json`; its existing bytes remain immutable. Root will later run a new bounded contract and qualify only what native evidence proves.

Design and implement the smallest native diagnostic, preferably a NEW `ach-opening-paths` binary and a narrowly scoped native helper in ach-minibar. Post exact files before edits; do not edit the main opening runner, runtime, terrain route-policy helpers, hybrid tools or MiniBAR sibling. An additive crate-private accessor to already prepared map/catalog is allowed if required. Root owns Cargo/native execution. No real World, native query subprocess, preview, training or qualification receipt now; pure source/fixture tests only.

Input: exact existing OpeningConfig with resolved map/catalog, and an explicit new qualification contract/output path for actual native use. Output: native map/catalog identities and per-side commander/builder routes from the actual start and factory-release geometry to EVERY public metal node, with the correct source movement class, collision radius/clearance, reachability status, path length and bounded waypoints. Use the SAME native GridRouter/CompiledMap/OccupancyGrid and source definitions the World uses; do not reimplement Python slope masks or make all-terrain assumptions from height. Handle being inside one's own factory body correctly and validate the factory pad-to-exterior prefix, not only an exterior route. If exact World parity cannot be proved through public APIs, expose the limitation rather than labeling AR-05 passed.

Only native invocation may spend an append-only, preregistered finite qualification call. Fail closed for missing/exhausted/drifted contract, ambiguous paths, unknown movement profiles, unavailable factory product geometry or unsupported map. No overwrite or implicit old ACH-1104/1136 budget. Return raw evidence; a root review combines it with AR-04/06 full-run checks before a layout-qualification receipt. Include negative slope/obstacle/blocked-prefix fixtures, commander's and armck's actual movement profiles and no-query/no-World default behavior. Build source only through the posted shared lock/target after root releases the window.


## Accepted implementation scope and API

Root accepted the static-query design. Exact production files: NEW `crates/ach-minibar/src/opening/paths.rs`, NEW `crates/ach-runner/src/bin/ach-opening-paths.rs`, additive module/export in `opening/mod.rs`; no other production file. Source tests use only parser/contract/profile/geometry functions. Router-negative fixtures are separately ignored and require a future explicit native contract.

CLI: `ach-opening-paths --scenario FILE --qualification NEW_CONTRACT --out NEW_DIR`. No arguments/help perform no preparation, query or World work. Registration must precede `prepare_opening`, which itself may inspect native egress routes. The contract pins scenario/map/catalog/executable hashes and output path, a future deadline and finite invocation/query/search/waypoint limits; the adjacent append-only registrar rejects exhausted/drifted contracts. Returned raw evidence has no AR-05 pass flag or layout-qualification receipt.

Helper consumes a registered non-clone call token with the immutable PreparedOpening. It records native source movement classes and radii (armcom commanderbot/14, armck bot2/13.5 in the current closed catalog), commander and builder probes from each actual commander start and builder probes from each prepared factory's source pad/goal/exterior geometry to every public metal node. Native GridRouter, CompiledMap and OccupancyGrid are reused. Own factory body is ignored only for the explicitly checked release prefix, then included in ordinary routing. Static map blockers and actual source factory geometry are retained; live mobiles, temporal construction occupancy and private World release rules remain explicit limitations, so static reachability cannot alone qualify AR-05 or AR-06.

Root authorized the two focused release `-j2`, CARGO_INCREMENTAL=0 pure filters under the normal shared lock. The parser positive test first failed against its intentional stub; contract filter build is pending. No real route query or World call has been made. Root requested a temporary hold on `opening/mod.rs` and `paths.rs` while freezing a separate calibration binary; that hold is active until root release.


## Source delivery for root review

Implemented only the posted new helper/new binary and two-line module export. [Delivery report](ACH-1182-native-layout-path-report.md) includes API/contract schema, source-profile and factory-prefix model, exact limitations, tests and next build/native command. Final source-only checks: 7/7 helper tests and 2/2 parser tests pass after assertion REDs, including bare-path rebasing and retained-input drift regressions. Shared Cargo lock released. No World, native router/preview subprocess or qualification receipt was created. The three negative native fixtures remain explicitly ignored and unrun until root registers their own contract. Root owns production binary build/freeze and any actual path call.


## Active reviewed build/freeze and native reservation

Root accepted the revised bounded static diagnostic after independent review and authorizes NEW maximum nine raw diagnostic calls only: three negative fixture cases and six non-heldout shortlist orientation queries; zero captures/World episodes/pilot. Global prospective budget and all frozen bindings must precede preparation/router work. Native deadline no later than 2026-11-02 10:20:00 UTC (02:20 PST); output ceiling 32 MiB. Prior ledgers remain untouched.

Build/freeze source reservation now covers paths.rs/new bin/opening mod plus both Cargo manifests and the delivered stable protected_sites.rs, terrain_navigation.rs and main ach-opening.rs for identity capture; no editing other owners' files. Use normal shared lock, `runs/ach-809/target`, release -j2 and CARGO_INCREMENTAL=0. Build default ach-opening WITHOUT diagnostic feature separately, then feature-enabled ach-opening-paths; compile-only exact ignored-fixture unit test target for frozen test executable. Source hashes must match before/after. No new source overlap with Claude1181; parent reports delivered/stable follow-up.

## Reviewed follow-up and prospective second family

The original nine-call static budget is exhausted: six layout processes exit0,324 explicit searches,210 actual-radius verified static rows and114 clearance unknowns. All three negative attempts remain charged failed/unknown after the missing-content_hash setup failure. See the refreshed delivery report and runs/ach-1182/static-clearance-forensics.md; no layout receipt or World was produced.

Root accepted current paths.rs SHA2569ba13b92fd5e0c29d8065a4c937811899cbea3845a75dab177d6cce65d0dd95c after reviewing the frozen-to-current diff and18 focused pure passing tests. The cfg(test) fixture schema fix has independent RED/GREEN evidence. Follow-up keeps bounded native candidate paths on unknowns, identifies the first failed clearance segment/cell/occupant provenance, and adds an explicit contract-selected inflated search radius heuristic. Actual source collision radius remains unchanged in the sole positive capsule check; inflated-search failure stays unknown. Exactly one search is planned per origin/node, without fallback/retry. Default actual_radius remains compatible.

NEW root-authorized maximum9 family: three fixed negative fixtures plus the same six frozen non-heldout inputs using inflated_grid_half_diagonal. No Worlds/captures/optimizer, one owned child, maximum7 process launches,48MiB total within runs/ach-1182/static-v2 including NEW frozen payload/build logs/receipts; original frozen evidence outside that subtree is excluded. Free-disk floor10GiB, elapsed maximum20min and hard cutoff2026-11-02T10:15:00Z. New manifest/ledger and exact executable hashes must be frozen and sent to root before launch. Existing ledgers/binaries/contracts remain immutable.

## Final raw static handoff

Reviewed follow-up NEW9 completed9/9 charged,7/7processes exit0: all3 negative cases passed and324/324 shortlist rows actual-radius verified. Separate root-authorized NEW2 heldout geometry-only contract completed2/2 exit0 with84/84 verified rows, no World/fitness/tuning. Total20 attempts across immutable original9+NEW9+NEW2; original3 negative failures/unknowns and114 unknown rows remain disclosed and unchanged. All408 latest static paths and1,526 segments independently pass retained-JSON geometry audit with no new native queries.

[Full eight-layout handoff](../../runs/ach-1182/path-validity-handoff.md) and [machine-readable raw rows/sources/hashes](../../runs/ach-1182/path-validity-handoff.json), SHA256d3ed3e2b1c3b3c5d21c528bdc33b84d1ce6c991150c5fd58512d30c093fb90bc, contain exact source/config/map/catalog/wind/contract/executable/prepared-plan/result hashes. New diagnosticdfb1c548cc5f35ab88fc54634ecf80ec7b54bad268f149bad4e6030e1a593083; NEW9manifest6e03486bcf36904647e15b15564ca30a2f43457b64d76aefbc3234663d71f841; NEW2manifestb13107cc3c9532dee99100f151d7887450ab1de4d7525e6d7d96ec72dacf824a. No active subprocess or Cargo reservation remains. Root owns actual-World AR04/06 and any eventual layout qualification receipt; static evidence never creates that receipt.


## Root reviewed disposition

Scoped delivery accepted. All408 raw static routes and3negative fixtures qualified in separate prospective contracts; earlier failed/unknown attempts retained. Static/live distinctions and heldout geometry-only limits remain. See the combined overnight review and parent1179 for remaining real-pilot/accounting gates. No default/model promotion.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
