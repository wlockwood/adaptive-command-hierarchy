# ACH-503 platoon curriculum fixtures

Added 15 scenario files under `examples/platoon-curriculum/`: six training families, three development families, and six held-out assessment families. Each split has two raid, two defense, or two withdrawal scenarios as specified by its allocation (training: two each; development: one each; assessment: two each). Scenario names and split membership are listed in `crates/ach-minibar/tests/platoon_curriculum.rs`.

All fixtures use the shared `inputs/catalog.json` synthetic catalog with line infantry, raiders, skirmishers, guards, artillery, and stationary factory assets. Each scenario stores `../inputs/catalog.json`, resolved relative to that scenario file's parent. The contract test follows the same rule and checks the resolved file bytes. Bot 0 explicitly selects `coordinated`; bot 1 retains `legacy`. The fixtures use 15-tick execution cadence, whole-map authority, at least four learner combat units, and contested opponent missions. Named factory targets have 760 HP and are disclosed at tick zero. Withdrawals have 390–480 tick deadlines and face active raid forces.

The focused test loads all 15 files and checks composition, partition paths, shared catalog contents, policy selection, authority, opposing mission types, named target binding, and legal initial target observation. It deliberately does not run native outcomes, especially on assessment cases. The relative-source assertion first failed on `inputs/catalog.json`; all 15 fixtures now use the correct parent-relative path and the test resolves sources exactly as scenario loading does.

Campaign interpretation: require at least 75% of the initial combat roster to survive alongside withdrawal mission success. The current referee latches historical rally reach, so success alone does not establish a successful extraction. Track early approach distance, target destruction and protected asset health, rally arrival share/time, losses, and plan/mode persistence in addition to mission success.

Validation: `cargo test -p ach-minibar --test platoon_curriculum --locked` passed (2 tests, 15 scenarios loaded; no native episode outcomes were run).
