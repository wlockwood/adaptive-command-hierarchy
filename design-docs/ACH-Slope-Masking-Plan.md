# Slope-based movement masks

User correction: altitude must not make a flat plateau impassable. Local slope limits differ by movement class; access to a flat top depends on a traversable approach. This fixes the authored shelf masks and the enemy-access preference while preserving all frozen runs.

Root cause: procedural terrain marks every shelf cell blocked to ordinary classes, and the older terrain fixture helper uses unit-level max_slope rather than the actual shared MoveDef. The tactical protection bonus tests only destination passability. Thus flat elevated interiors are mislabeled and route difficulty is absent.

Plan:

1. Pin source movement-class limits using BAR movedefs and its setMaxSlope processing plus Recoil DegreesToMaxSlope. Declared effective tank 27 / ordinary bot 54 / all-terrain 90 degrees reflect the Lua compensation before engine conversion. Unit max_slope does not override this class geometry. Record both source hashes and the approximation boundary.
2. Derive movement cell bits from physical height gradients. Flat tops stay locally passable at any altitude; steep approaches block classes according to their limit. Water/static obstacles and circular-body clearance remain separate constraints. Reuse one portable helper in procedural and fixed diagnostic generators; introduce generator version v3-slope. Preserve all existing JSON recordings and frozen generators.
3. For current identified enemies, a locally passable station may still be protected by an unreachable approach. Add bounded public-map route proof, valid exact enemy origin and actual enemy body; NoRoute can prove exclusion, while unknown classes, uncertain origins, invalid origin and SearchLimit cannot. Test an open ramp and a sealed plateau separately.
4. Freeze the new helper and source profile fixture with future campaigns. Test portable preparation and resume hash checks. The prior prepared overnight campaign remains unchanged; if still idle, prepare a separately named replacement using corrected masks.
5. Verify semantic regressions first, then focused Python/Rust checks, fresh native class routes and a browser replay showing flat interiors and slope edges. Check defaults on old frozen controls, no training launch and no model promotion. Binary slopes are an approximation; native slope speed penalties and exact Recoil terrain resampling remain separate work.

Ownership: root integrates generators, campaign freezing, native probes and docs; helpers own source profile module and tactical route proof. Reuse runs/ach-809/target. No Cargo or native work by helpers.
