# ACH platoon curriculum

These are synthetic native-simulation fixtures for comparing complete platoon plans. The catalog values are illustrative and do not represent BAR units. Scenario files refer to the shared frozen catalog as `../inputs/catalog.json`, relative to each scenario's directory. Each scenario uses whole-map authority and 15-tick execution cadence. Side 0 uses the coordinated platoon policy; side 1 keeps the legacy controller as a reproducible opponent.

The campaign contains six training families (two each for raid, defense, and withdrawal), three development families (one per mission), and six assessment families (two per mission). Six separately authored transfer families (two per mission) are reserved for a later independent check; `campaign.json` does not include them. Families vary approach geometry and composition rather than only seed. Each learner starts with at least four combat units. All missions are contested, and named raid targets are disclosed at the initial legal observation. Withdrawal is tested against a pursuing raid.

The transfer encounters change approach direction and force composition: raids approach from the northwest and southeast, defense protects factories in the northeast and southwest, and withdrawals move along southbound and northeast rallies. They were evaluated after selecting the v2 policy and exposed boundary and difficult ambush failures. They are now evaluated regressions, not sealed test data. Their structure is not proof that each withdrawal can meet the 75% survival gate.

The shared catalog defines line infantry, raiders, skirmishers, guards, artillery, and a stationary factory asset. Selected combat weapons use modest native angular spread. Flanking is disabled for every definition so damage variation comes from declared weapon spread rather than hidden fixture defaults.

Withdrawal success needs separate survival reporting. The existing referee latches historical rally arrival; a policy can therefore complete withdrawal and later lose the force. Campaign assessment should pair referee mission success with at least 75% of the initial combat force surviving, and report rally arrival time, arrival share, losses, and plan persistence separately. Named raid destruction, protected factory health, and early approach distance are mission-effect measures beyond the casualty count.

Run the fixture contract check with:

```powershell
cargo test -p ach-minibar --test platoon_curriculum --locked
```

The contract test validates schema loading, roster size, family-path separation, transfer exclusion from training/development, shared catalog bytes, whole-map authority, opposing mission pairing, target binding, and initial legal disclosure. It does not run native outcomes or inspect held-out performance.

`campaign.json` and `campaign-seed2.json` declare two independent optimization seeds over the same train/development partitions. Both assessment and transfer remain outside optimizer and development checkpoint selection even though their outcomes are now known. A new source bundle requires a new campaign. The corrected MiniBAR routing dependency and capped named-RAID damage shaping are recorded separately from earlier runs. See the repository README for runnable training, resume and replay commands.
