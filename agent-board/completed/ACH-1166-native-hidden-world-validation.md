# ACH-1166 Native hidden-world first-command validation

Status: DONE. Owner: Codex. Reviewed and delivered October 30, 2026. Parent: [ACH-1104](ACH-1104-five-minute-opening.md).

Continue the approved opening milestone and current request for progress with one prospective paired validation. The earlier pure host tests do not exercise World -> filtered observation -> actor_snapshot. This task closes that narrow first-command boundary with two actual Worlds: identical public map/catalog and owned commander starts, but a distant planned public metal site empty in A and occupied by an enemy extractor plus a nearby enemy combat unit in B. Native filtered observations and legal actor snapshots must be identical before the first construction attempt, and the actual opening host must emit an identical nonempty command sequence toward that site. Assert hidden occupancy really differs. No commands are applied to a World, so no claim about placement feedback, continuing adaptive offers, path completion or tactical benefit.

Prospective contract runs/ach-1166/qualification.json: at most2 registered World constructions, no captures, tick-zero observation with declared maximum horizon1, no retries/refunds. Register separately immediately before each World construction; failed setup/assertions remain spent. The ignored test requires an explicit manifest environment variable and is never run by default Cargo suites. Freeze the test executable/config/source receipts before invocation. No old budget, source, run, model or campaign is altered. This is finite qualification, not training or promotion. Root owns new paired_native_world_tests.rs and a tiny cfg(test) mount in expansion_runner.rs; Claude1104's pure test file remains unchanged.

## Delivered: narrow native boundary passes

See [validation report](ACH-1166-report.md).2/2World constructions consumed; native filtered observations, legal snapshots and actual first command equal despite real hidden occupancy differences.0native steps/commands applied. The finite contract is exhausted; do not rerun it. No general adaptive-phase, placement, combat or learning qualification is inferred. Ready for completed-folder sweep.
