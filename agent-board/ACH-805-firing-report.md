# ACH-805 native firing evidence

I replayed `runs/movement-final-raid` through an isolated copy of ACH and MiniBAR, adding a read-only accessor for each native combatant's selected target, mount shot counter, turret aim, health, and position. The copy used MiniBAR revision `12c6356013df8399c8c18c62e982b2d2e6486f43`; no firing or movement physics were changed. The harness compared the reconstructed world hash to `referee.json` after every tick and matched all 2,160 hashes.

Native shot counters confirm the blue force did fire, but the firing was concentrated on the raid target. Counts are exact for units present through the episode; the pawn removed at tick 285 has 0 shots in all 284 captured states before removal.

| Blue unit | Shots | First shot tick | Selected target at firing |
| --- | ---: | ---: | --- |
| Armflash `4294967296` | 95 | 639 | Lab `4294967307` for all shots |
| Pawn `4294967297` | 0 | — | Removed at tick 285; no shot recorded before removal |
| Rocketeer `4294967298` | 5 | 343 | Red combat contacts |
| Centurion `4294967299` | 19 | 421 | Red combat contacts |
| Pawn `4294967300` | 81 | 684 | Lab `4294967307` for all shots |
| Artillery `4294967301` | 5 | 242 | Four combat-contact selections and one lab selection |

The lab has 1.018 HP after tick 952 and is absent from native state at tick 953, so its exact loss tick is 953. The replay inspector samples every two ticks, which shows its disappearance at 954. The native state also supports the observed turret-yaw and target-selection timeline; the selected target is the engine's current firing target, while a shot counter records a launched shot.

This instrumentation does not expose projectile-to-impact attribution, so these records prove which units fired and which target they selected at launch, not per-unit damage credited on impact. The pawn's captured 0-shot count is limited to states before its removal; the harness does not retain an entity snapshot after removal.

Reproduction command from `runs/engagement-diagnostic/ach`:

```powershell
cargo run --release -p ach-minibar --bin native_firing -- 'D:\code\BAR\adaptive-command-hierarchy\runs\movement-final-raid' > 'D:\code\BAR\adaptive-command-hierarchy\runs\engagement-diagnostic\firing-state.jsonl'
```
