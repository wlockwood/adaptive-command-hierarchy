# ACH-885: focused surround transit and compact CLI review

Status: DONE. Independent source review, 2026-10-21. No material correctness findings in the snapshot below.

Scope: read ACH-878's contract and ACH-874's diagnosis; inspected combat_positioning.rs, runtime.rs, artifacts.rs, main.rs, public-core surround_transit_separation.rs and metrics_cli.rs, plus the relevant existing travel_separation legality/prediction implementation. Read the tail of runs/ach-878/green-final.log as supplied evidence. No builds, test execution, Git commands, implementation edits or board-index edits were performed for ACH-885.

The opt-in path is confined to a normal Raid surround with a focus and no superior/terminal condition. Only engaged, unheld transit units outside their firing envelope and farther than spacing from their station can be steered; other units reserve their positions. Allocation, ownership and epochs remain unchanged. Candidate legality is searched in nominal mode and the final issued extended chord receives authority/map/constraint/standoff validation. Default configuration serialization skips the new flag, while nondefault configuration fingerprints include it and both evidence modes expose its resolved value and motion contract. The compact CLI runs the native metrics path after the same scenario and CLI overrides as full evidence, uses shared executor/configuration identity functions, and refuses existing output paths.

The tests inspected cover the recorded crossing, bounded kinematic progress, moving/mirrored focus, inert motion, superior-force/in-envelope controls, legal detour sweeps, ordinary no-focus equality, serialization and unsupported historical execution; inline tests also cover held, unengaged, terminal and non-Raid controls. Compact tests compare summary, final hash, configuration/fingerprint and direct metrics results. These are source-level coverage observations, not independently rerun results. Native collision/turning/casualty and timing qualification remains the root's gate; bounded steering prediction is approximate.

Snapshot SHA-256 (final inspected content; no source change was observed during the review):

| File | SHA-256 |
| --- | --- |
| crates/ach-core/src/combat_positioning.rs | 00A1B7E8A1DE1C8EEA9CF706228F1DC66D01F9B6E5B7082FF4ECCB1A5264FAF0 |
| crates/ach-core/src/runtime.rs | 14BE331C96D9B62F27819196631BC05880E2A1838FE7A0123EA3E0D023B400B3 |
| crates/ach-runner/src/artifacts.rs | 0DF1AC7F6709002208416DF5343C0B53BDFBB591938DBD019346DB463B9454D6 |
| crates/ach-runner/src/main.rs | 5A0C9ABE02E6BCDB88A6018E9B7CAB83BF0F6B057422C72865ED483DC65C65E3 |
| crates/ach-core/tests/surround_transit_separation.rs | AA22AE611042762606A32E7208625BBA366C1E6146C6EC0FCDADC479653A0EDF |
| crates/ach-runner/tests/metrics_cli.rs | 17A5FBD78D879912FD49E9ED42692DB3BF6DCA94AFBBC768E3670AD912C89EAF |
