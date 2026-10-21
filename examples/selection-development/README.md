# Formation selection development suite

Compare seven policies with the same starting configurations, seeds and opponent:

```powershell
cargo run --release -p ach-runner --locked -- --compare-formations examples/selection-development --out runs/my-selection-development
```

Use a new output directory. Add `--learner-side 1` to evaluate the other side; `--seed 31` or `--seed 43` selects another matched seed. Default seeds are 7 and 19. `tactical` is an unpromoted rule-based candidate alongside the legacy `heuristic` and five fixed formation controls. No policy learns during this command.

| Family | Deliberate difference |
| --- | --- |
| `range-advantage` | Defender range 220 versus attacker range 140 |
| `range-disadvantage` | Defender range 85 versus attacker range 220 |
| `mixed-ranges` | Defender ranges 85, 140 and 220 versus three range-140 attackers |
| `outnumbered` | One range-140 defender versus three attackers |
| `numerical-advantage` | Three range-140 defenders versus one attacker |
| `offset-cover` | Two units per side with an offset native movement/fire blocker |
| `stochastic-duel` | One raider per side with native angular weapon spread |
| `contact-transition` | Opposing raids begin outside sight; side 0 outranges side 1 after detection |

The first six families pair protection and destruction of the same named factory at the same deadline. The last two use opposing attrition raids; those mission outcomes are not match wins. Catalog and map files live under `inputs/`, outside the top-level scenario scan.

All values are illustrative synthetic data, not BAR unit statistics. The external catalog controls its own sensors. Whole-map authority is explicit because the current adapter has not qualified restricted routing for custom catalogs/maps. Execution updates occur every 15 ticks to avoid frequent replacement of moving-target routes; physics, formation presets and dwell rules are unchanged.

The cover exists as a runtime feature and intercepts shots. MiniBAR's captured-feature proxy has one HP, so this is temporary destructible cover, not a permanent wall. The stochastic duel uses `accuracy` and `moving_accuracy` of 0.12 radians; these are angular spread, not hit probabilities. Tests compare seeds 7, 19, 31 and 43 with a matched zero-spread control and verify exact same-seed replay. Seed variation alone does not establish generalization.

The inspector's Referee perspective draws captured neutral map features (including their native destruction) for recordings made after ACH-925; actor perspectives never show them, and older recordings report them as not recorded. Native occupancy, combat and replay hashes include their effects. See `examples/cover-destruction` for a small recording. Use the [results and qualification](../../design-docs/ACH-S1-Headroom-Results.md) to assess this candidate; it is not promoted over the default.

These eight files are development families. They do not replace held-out family qualification, BAR mechanics validation, larger terrain problems, sibling support or late-game replay snapshots. See the [implementation plan](../../design-docs/ACH-S1-Headroom-Plan.md).
