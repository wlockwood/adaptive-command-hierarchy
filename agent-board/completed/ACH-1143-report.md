# ACH-1143 report: opening integration review

Reviewer: Claude (fresh, no prior review context). Pure source reading: no Cargo, no native, no edits, no training, no commits. Nothing was executed, so every finding below is source-derived, not observed at runtime. Review window about 07:40-07:55 UTC Oct 29 (00:40-00:55 PDT).

Paths are under `crates/ach-minibar/` unless noted. Line numbers refer to the CURRENT hashes in the last table.

## Verdict

No safety defect found in the final source. The load-bearing guarantees hold: absence of contact never produces vacancy; rejection and own-loss never create enemy identity; fresh vacancy needs a single owned active ground sensor covering the whole 64-radius plot lattice with terrain-clear sight; the host independently re-checks contacts at offer and at admission; default-off paths are unchanged apart from one harmless ordering point (D2). Two real defects present in the first source snapshot I read were fixed by root while I was reviewing (F1, F2). Four residual defects are functional or low severity (D1 to D4); none threatens the commander or authorizes a build on unseen ground.

## Fixed meanwhile (seen in the earlier snapshot, absent in the current one)

My first read was `expansion_runner.rs` sha256 `32cc2db9...` and `expansion_visibility.rs` sha256 `fc533cdf...` (before root's rustfmt at 00:46 PDT plus fixes). Both defects below were in that snapshot.

- F1 (was High, latent): border node aborted the whole run. `observe_expansion_sites` passed `ledger.config().footprint_radius` (64) to `footprint_ground_los_witness`, which returns `Err(InvalidInput)` whenever `center +/- half_extent` leaves the map (expansion_visibility.rs:29-39). The caller used `?`, and an `Err` from `append_economic_work` is fatal for the run (runner returns `Err(...)` at the controller error path). Trigger: any public metal node within 64 of an edge, e.g. node `(20, 20)`, with the feature on. The configured maps are not affected (nearest node is 768 from an edge), so it was latent. Now fixed: explicit pre-check and `continue` at expansion_runner.rs:95-104, with test `border_node_with_unobservable_full_plot_does_not_abort_other_work` (expansion_runner.rs:334). Same defect class that ACH-1142 fixed for escort sites in `protected_sites.rs`.
- F2 (was Medium-Low): own-loss versus fresh contact ordering. Old order was ingest contacts, then reconcile own state. While a node is `Base::Own`, `apply(Occupied)` returns `Ignored(OwnedBySelf)` (expansion_knowledge.rs:433-435), so an enemy unit or structure visible on the very tick our extractor disappears was dropped. Then `own_lost` set the node `Unknown` and the same-tick footprint sweep marked it `ObservedVacant` at the same tick, with the enemy standing on it (mitigated only by the direct contact guard, `expansion_offer_allowed`, and by the next tick's contact ingest). Now fixed: own reconciliation first (expansion_runner.rs:53-76), then `ingest_contacts` (:79), then the sweep (:80-117). Test: `own_extractor_loss_does_not_erase_a_current_enemy_occupation` (:294). The tie rule (vacancy must be strictly newer than same-tick occupancy, expansion_knowledge.rs:425) then correctly keeps it occupied. Verified by reading only.

## Residual defects

### D1 (Medium-Low, functional): 8-nearest truncation happens before the observed-site filter
`economy.rs:503-509` sorts a builder's eligible mex positions by distance and keeps `take(8)`. The ledger filter is applied only afterwards in `adaptive_runner.rs:557`. With the feature on, an observed-vacant node ranked 9th or later by distance for that builder is never offered, even when all 8 nearer ones are `Unknown`/occupied/cooling down.
Example: builder at base; 12 unclaimed public nodes; 8 nearest are out of every own unit's sight; node 9 is in a forward scout's sight and fresh-vacant. Result: no `armmex` offer for that builder, indefinitely. The configured maps have 13 nodes (6 or 7 eligible after the start), so the shipped fixtures do not reach it; a real map with more than 8 eligible nodes does. Safety is unaffected; it only withholds good sites.
Boundary in the code: filtering is a host callback after `rank_economic_construction`, which has no access to the ledger.

### D2 (Low): side check runs before the default-off early return
`expansion_runner.rs:43-48`: a snapshot whose `side != self.side` returns `Err` even when `observed_expansion_sites` is false (ledger `None`), whereas before this change `append_economic_work` accepted any snapshot. Current callers pass the host's own side (runner builds the snapshot per side), and `append_economic_work` unit tests use side 0 for a side 0 host, so nothing breaks today. Example that would break: a test host built for side 1 but fed `ActorSnapshot::empty(0, ..)`. Move the check below the `let Some(ledger)` return if strict default-off equivalence is wanted. Not triggered.

### D3 (Low-Medium): a vacancy lapse can park the economy for up to 1650 ticks
`adaptive_runner.rs:650` (`admit_construction`) returns `Ok(false)` whenever the fresh vacancy is no longer `ObservedVacant` (TTL 600 ticks, expansion_knowledge.rs:67). While that unsubmitted mex offer exists, `append_economic_work` returns early (`adaptive_runner.rs:466-472`) so no power or defense offer is made, until the offer expires at `max_one_way_seconds*30+300` = 1650 ticks with defaults (`adaptive_runner.rs:421-459`), which also records a `lost_sites` cooldown for the position.
Trigger (source reasoning): offer made at tick T when node N is in sight; the cash gate cannot afford the extractor for more than 600 ticks (offers are generated exactly when metal income is low) and every unit that saw N has moved on. From T+600 admission fails every tick until T+1650. The comment at `adaptive_runner.rs:418-420` says a blocked expansion must not starve later work; the existing egress blocker has the same behavior, the new gate adds another way into it. Not run to confirm.

### D4 (Low): any rejected command is treated as a "placement rejection"
`expansion_runner.rs:118-137` turns every `S::Rejected` armmex job into `SiteEvidence::rejected`. The bridge marks a job `Rejected` for any non-accepted command (`bridge.rs:318-326`) and for any receipt without a project id (`bridge.rs:160-162`), not only `PlacementRejected` (`commands.rs:11`). Example: the order is rejected as `TargetNotObserved` or `InvalidTarget` (no placement was ever attempted) and node N gets a 900-tick cooldown, then 1800, 3600, capped at 7200 on repeats. This is the conservative direction (a good node is delayed, never wrongly offered); it can still starve a scarce node on a small map. Not a safety defect.

## Observations (not defects)

- O1 (cooldown expiry): a vacancy observed during a cooldown is retained and is the offer basis the instant the cooldown ends (`expansion_knowledge.rs:425-430, 581-591`). In `placement_rejection_cools_down_once_even_with_repeated_sight` (expansion_runner.rs:264-292), sweeps at 180...900 mean the node is re-offered at tick 990 on the tick-900 sighting, although a placement was rejected on the same sight evidence. This matches the stated rule that sight does not clear a cooldown, but means the cooldown is a pure delay, not new information. Escalation (doubling to 7200) is the only real feedback.
- O2 (provenance downgrade): a later weaker occupancy replaces a stronger one (`expansion_knowledge.rs:436-441`): sight-grade occupancy (9000-tick TTL) overwritten by a radar blip (900-tick TTL). Offer behavior is unchanged because `Unknown` is also withheld and re-vacancy needs fresh sight; it only shortens the diagnostic "occupied" label.
- O3 (one more default-off cost): when enabled, `labels` emit one `EconomicDecisionRecord` per label change per node (`expansion_runner.rs:138-159`), including 13 "unknown" records at tick 0. Records have `job: None`; the one consumer that scans by job (`adaptive_runner.rs:429-432`) filters on `Some(job)` so it is unaffected. Default-off: no records.
- O4 (dense node maps): `owned` uses 160 for any metal extractor (`expansion_runner.rs:57-65`), which is consistent with economy.rs:431-434 but on a map with nodes closer than 160 apart one extractor marks neighbors `OwnedBySelf`; the configured maps' minimum spacing is 286.2, so unexercised. `ExpansionLedger::new` rejects maps with more than 128 public nodes (`expansion_knowledge.rs:333`), which makes `OpeningHost::new` fail loudly when the feature is on.
- O5 (cosmetic): `#[allow(dead_code)]` and its comment on `with_commander` (`risk_runner.rs:120`) are stale; `runner.rs:690` now wires it.
- O6 (strictness): vacancy needs one unit whose sight covers a 128x128 plot lattice (17x17 samples) entirely; stricter than the extractor footprint (its half-extent is far under 64), which narrows offers to nodes within about `sight - 91` of one unit. Conservative; only explains why few nodes qualify.

## Items checked and found sound

- Observed-node authority: offer requires `ObservedVacant` (fresh) at the offer tick for the node nearest the snapped position (`key_near` 32), and `Unknown`/stale/occupied/cooling/own are all withheld (`expansion_knowledge.rs:631-658`, `expansion_runner.rs:163-177`). Scripted bootstrap mexes (not in `economic_steps`) are deliberately outside the gate (`adaptive_runner.rs:648-650`).
- TTL/cooldown/own-loss ordering (current code): own loss, then contacts, then sweep, then same-call rejection (so a rejection beats a sweep from the same tick and wipes any prior vacancy, `expansion_knowledge.rs:485-489`), then labels. Rejection dedupe by `JobId` prevents one rejected job from doubling its own cooldown on repeated sight. Vacant vs rejection/occupancy uses strictly-newer; same-tick occupancy wins.
- Fresh contact conflict preservation: layered. Ledger occupancy (contact radius 120 + error clamped to 256), economy candidate exclusion (`economy.rs:435-437`, unclamped), and the admission-time direct check (`expansion_runner.rs:173-177`) all use all of `s.contacts` including ghosts/remembered, so a stale-looking Ghost within 120+error still blocks an offer even if the ledger believes the node vacant.
- Border/sensor/terrain: submerged sample returns `None` for all observers (`expansion_visibility.rs:74-76`); inactive/zero/unknown sight excluded; radar never contributes; the closure copies native ground-sensor sampling; ridge test present (`tests/expansion_visibility.rs`). `own_sight_ranges` is populated from the legal owned observation (`observation.rs:80-83`).
- Legal-input equivalence: only `ActorSnapshot` contacts/units/sight, immutable compiled map terrain and catalog are read; the ledger has a paired-hidden-world test (`tests/expansion_knowledge.rs`). Ledger node list is the same `map.metal_nodes` the economy ranks.
- Commander reserve: `with_commander(&config.starts[side].definition)` at `runner.rs:690` binds every host; `latch_commander` runs at the first `sample_construction_risk` (tick 0 when `economic.is_some()`, `adaptive_runner.rs:802-811`), picks the lowest own id, is permanent, and falls back to definition match before latching. `reserve_for` is used at all three sites: `construction_risk_priority_safe` (risk_runner.rs:347), the pure decision constructor (:482) and the hard fence (:526-535); fence and priority check share 0.65, ordinary 0.5; `key_unit` can only add protection. Tests pin binding only tightens and a band exists where 0.5 and 0.65 disagree (`risk_runner.rs:1241-1351`). With `risk_priced_continuation` false the observer is `None`, the reserve is never read, and behavior is the previous one.
- Default-off compatibility: `observed_expansion_sites` and `risk_priced_continuation` default false (`economy.rs:263-264`); with ledger `None`, `expansion_offer_allowed` is `true` and `observe_expansion_sites` returns before any state change (apart from D2).

## Test gaps (no existing test covers)

TTL lapse between offer and admission (D3); eight-plus eligible nodes with a far observed one (D1); non-placement `Rejected` (D4); a Ghost contact with `age_seconds > 0` on a node that is also in sight; nodes closer than 160 apart; side mismatch with the feature off (D2).

## Reviewed files and SHA-256 (final, current at about 07:51 UTC)

| File | SHA-256 |
| --- | --- |
| crates/ach-minibar/src/opening/expansion_runner.rs | be6b2ee66671a6fbaaf36619ec5fcd7f8ff02804473fe04afd169e39483dfa47 |
| crates/ach-minibar/src/opening/expansion_visibility.rs | bb95de613b4554fbabf056b06ca29bf68ae4a7bd1a8e50ca1b0d1d2f662fbbf1 |
| crates/ach-minibar/src/opening/expansion_knowledge.rs | 5d460bf9536cce8f2781cb664d3dda026ff76bab5c87a80dc222f5c7b202c414 |
| crates/ach-minibar/src/opening/risk_runner.rs | 454aa0c9e69010f1a6490bac8d707cd6ded2c7ca5efd0fcb7ed1b9c20fff9a26 |
| crates/ach-minibar/src/opening/adaptive_runner.rs | 2c72890ac21cf8c78646a8bbf6361f79e17f42d9c7a5b4d0668e6a4868da6ce5 |
| crates/ach-minibar/src/opening/economy.rs | 3e08d20a26d2f4e535584981303dc0153af9b4f7faab149415c26d609f9ef3fd |
| crates/ach-minibar/src/opening/runner.rs | 7be32d0752ce46a577520a81c0648d9af1871e8df7fc70a72d4c78c5571e4c4e |
| crates/ach-minibar/src/opening/mod.rs | 2519a9d4cfd8a3cc66fedcece8d7579f78c9f96c2869a816c9589756412dc37c |
| crates/ach-minibar/tests/expansion_knowledge.rs | dd5ee385ad418b8205a18887453369a05fe86c00e1148b3b611f9efe5799987b |
| crates/ach-minibar/tests/expansion_visibility.rs | c1d279fe0602b066b818b67be15e68c6c58ce58f9b07c4e637c1f612dbbafe87 |
| crates/ach-minibar/tests/opening_expansion.rs | af1b5d0735a2f9dfc78ea1e5a562c4e05daa03a5cd1b0fa753b9e51e851553d1 |
| crates/ach-minibar/tests/expansion_escort_lifecycle.rs (skimmed, ACH-1142 scope) | e1ed2f74c5b71696bdc24283463af3a254a5a0e736d31ca6e4d0ee038dde3823 |
| design-docs/ACH-Contested-Opening-Plan.md | ffb082fa5c548cd41ec33940a7054503a555a5d1f299c59e022c817ef45ae810 |

Earlier-snapshot hashes (superseded by the table): expansion_runner.rs 32cc2db9faeba22cfc8f5021d4139fd8b4af7c5d329dc88300fb1fb7c30cd6f3; expansion_visibility.rs fc533cdfde1598a816d2f0607f42e333017d0b0ecb772d62502e5f229d2eed54; adaptive_runner.rs 3702a257d56d92045339b7ed4aadbbfb925452aee21332364f2cbf7840be6442; runner.rs f2fd0a4b2bfc546e200136076479f079192e49f66cd7aafabf48dd9472afc728; tests/expansion_visibility.rs 28c1a9c8dd4b08a479a04d59d47aef836f4a503a4fc56531af1a5ad06ab5f904; tests/expansion_escort_lifecycle.rs db71c87cacfa6e7eda24e1e2f81e5f43f4847fd5c6d4e11a3ed3a780985d5806. `expansion_knowledge.rs`, `risk_runner.rs`, `economy.rs`, `mod.rs`, `tests/expansion_knowledge.rs`, `tests/opening_expansion.rs` did not change during the review. Differences between the two snapshots in `adaptive_runner.rs`/`runner.rs` were line-level (two and four extra lines, consistent with rustfmt); I did not find other semantic edits there but did not diff them.

Not read in full: the remaining ~1000 lines of `runner.rs` outside the construction/economic paths, `security.rs`, `operations.rs`, `protected_sites.rs`. Root owns final tests and physical evidence.

Root disposition October29: D1 fixed by filtering eligible public-node indices before take8 (economic_observed_nodes4tests). D2 feature-off path returns before side validation. D3 stale unsubmitted mex offer retires promptly rather than occupying the single pending slot until1650ticks. D4 bridge records only exact owned placement rejection, and command redaction distinguishes preflight/other construction rejection. Feedback5tests and existing bridge2 pass. Final8th native smoke contains these fixes; selection pairs retain their earlier frozen revisions and are not relabeled.
