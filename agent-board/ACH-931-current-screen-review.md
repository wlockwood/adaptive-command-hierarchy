# ACH-931 CurrentScreen frozen-source review

Status: source review complete; no blocker found. This was a read-only review. No main-worktree edits, builds, or native episodes were performed.

## Frozen provenance

The candidate is frozen at source archive SHA-256 `d83dcd19b2f65a94f27bfc9d2902c1ecf98ae8f129caba8166b467b0426500cc`, based on the exact 141-file ACH-912 archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`. The candidate patch hash is `59abf0b2cb52e91f0ecc29a04b8d646c0abea447ec0454bb39c79204df5f3fa4`. I independently rehashed all seven modified source/test/tool files against `candidate-source.json`; all match. The source receipt identifies 144 archived files and confirms no rejected ACH-913/919 code.

## Behavioral review

`Contact::current()` is defined from the snapshot visibility enum as exactly LOS, Radar, or Sonar. The new branch uses `!s.contacts.iter().any(Contact::current)` directly. It does not consult identity, age/error, contact range, mission region, guessed role, or threat range. The actual frozen fixture confirms tick 60 has two current LOS contacts (`armpw`, `armlab`), while tick 155 has three remembered contacts and one ghost with zero current contacts. The mask preserves Screen at tick 60 and removes it at tick 155 after dwell has elapsed.

The option-aware mask first calls the existing public `action_mask`, then narrows only Raid orders without `ProtectUntil` when Screen is legal and the mask has more than one action. Thus Withdraw, expiry/deadline, lost-asset overrides, and one-hot dwell masks remain intact and nonempty. Non-Raid and protected-asset cases are unaffected. Current LOS/Radar/Sonar contacts always preserve Screen, including unknown identity and current factory contacts outside the mission region. This intentionally remains a conservative availability rule: it does not remove Screen for a current contact judged harmless.

Runtime calls this same mask only in the `Learned` policy branch before deriving teacher, greedy, or sampled actions and before recording `PolicyDecision`. The teacher falls back to a legal action if its preferred action is masked; sampled probabilities assign zero mass to masked Screen; trace and PPO consume the same decision record. Fixed policies, including fixed Screen, bypass learned inference and remain action-identical with the option enabled.

## Defaults and identity

`RaidPlanMask::All` is the serde default and is skipped during serialization. Tests verify omitted and explicit `all` configs serialize identically, and runner fingerprints, executor IDs, and bundle identity stay unchanged. `current_screen` round-trips as an explicit config field and changes the configuration fingerprint while leaving executor and bundle identity unchanged. Runner manifests disclose the selected mask and scope; fixed-policy uses are disclosed as inert. Training preparation accepts `current_screen`, overrides only the learner side, preserves the opponent side, and records the override in its receipt.

One metadata detail is intentional and worth retaining in release notes: the runner's `effective_configuration` normalizes `raid_plan_mask` to `all` for every bot, including the default, while the configuration fingerprint continues to use serialization bytes with default `all` omitted. The default fingerprint remains compatible, but the visible schema-1 configuration object gains this additive field.

## Verification evidence

Recorded checks show the original actual-state test failed at tick 155 before the implementation and passed afterward. The frozen ACH-929 logs show 11/11 `raid_plan_mask` tests, including exhaustive All/public-mask parity, greedy/sample/teacher contact-loss and return behavior, probability masking, fixed-policy parity, lifecycle/dwell/protection cases, and config serialization. Runner identity tests passed 4/4; preparer tests passed 14/14; runner and core strict Clippy checks passed. Root also reports its focused core and v3 transit suites passed.

These checks establish mask behavior and identity wiring. Native qualification is still required to establish whether the option improves the C1 ringed case without harming the retained objective or casualty limits.
