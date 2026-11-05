# ACH-1008: explicit experimental station recovery

Wrap handoff: the exact portable patch is now tracked at [design-docs/experiments/ACH-1008-station-recovery-option.patch](../../design-docs/experiments/ACH-1008-station-recovery-option.patch). Main remains995; native/default qualification1009 is pending. User requested wrap before integration or a larger training launch.

Isolated prototype ready for handoff; **not integrated**. Main stays qualified995. ACH-1005's default-integration timing failure remains a failure: initializer7077→7193 despite casualty parity; safe actor6819→6777 is useful only as separately qualified experimental behavior. This option does not weaken any gate.

`StationRecovery::{Disabled, Supported}` is configured by `BotConfig.station_recovery`. Disabled is the default and omitted from serialization. The captured original default JSON remains byte-exact; omitted JSON fields deserialize Disabled, while `{"station_recovery":"supported"}` explicitly opts in. No CLI flag, schema version, model, reward or native physics change.

Runtime configures the private CombatPositioner mode before processing. Disabled grants no extra recovery and retains995's waypoint radius checks. Supported retains1005's supported positive-annulus recovery and stronger boundary_margin waypoint checks. Thus the stronger waypoint guard belongs to the coherent experimental bundle; the old default margin limitation remains. All original preference/lattice/overlap searches are unchanged.

Changing mode clears station preferences so recovered points cannot leak into Disabled. Repeating the same mode, including the first default Disabled configuration, preserves stations. Flank ordinals remain assigned jobs rather than cached recovered points and are retained, avoiding unrelated reshuffles.

Final completed verification:

- Full ach-core tests pass (exact count in `runs/ach-1008/source-receipt.json`), zero failures. Tests cover captured345 unsupported/960 supported behavior in both modes, current mission authority, mode-change invalidation and same-mode preservation, original default JSON bytes, and actual runtime step forwarding mode to the actual positioner.
- Existing ach-minibar `platoon_boundaries` suite passes3 tests. Its pincer fixture now runs both Disabled and Supported with unchanged assertions.
- Strict ach-core all-targets Clippy passes; rustfmt check passes all four changed Rust files.
- Default JSON omission and Disabled process behavior were watched RED before their implementations. Initial runtime test used an unseen target and was corrected to a legal current target; final tests pass.
- The initial isolated boundary attempt failed NotFound because source995 excludes test examples; exact main scenario/catalog were copied before rerunning. Radius mutation then passed this native fixture: it is **not** a behavioral RED, and no extra guard coverage is claimed. Setup failure excerpt and the mutation PASS are preserved.

Portable995-relative patch: `runs/ach-1008/station-recovery-option.patch`. It includes underlying formation/caller recovery changes, runtime enum/config/wiring and the existing boundary test extension. Raw/LF before/after hashes, main995 equality at handoff, patch/log hashes and completed test count: `runs/ach-1008/source-receipt.json`. Isolated base is995 plus1004 source; unchanged CSS is supplied at its proper runner viewer path. MiniBAR source remains unchanged.

Commands used existing809 debug cache, two jobs, dev/test debug0 and incremental0:

```powershell
cargo test --manifest-path runs/ach-1008/work/ach/Cargo.toml -p ach-core --target-dir runs/ach-809/target -j 2
cargo test --manifest-path runs/ach-1008/work/ach/Cargo.toml -p ach-minibar --test platoon_boundaries --target-dir runs/ach-809/target -j 2
cargo clippy --manifest-path runs/ach-1008/work/ach/Cargo.toml -p ach-core --all-targets --target-dir runs/ach-809/target -j 2 -- -D warnings
```

809 is released; no active build remains. No release, native campaign, model/training launch or main integration occurred. Default native parity and explicit Supported safe-policy qualification1009, stress checks and full replay review remain pending. Prototype availability does not establish these outcomes.
