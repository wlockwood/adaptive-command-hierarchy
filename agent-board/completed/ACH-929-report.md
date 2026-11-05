# ACH-929: current-contact Screen availability

Status: **isolated candidate ready for root freeze and first native comparison; source/cache ownership returned**. No release build or native episode was run. Main, qualified executor archives, fresh926 training inputs/executor, rejected913/919 candidates and MiniBAR source were untouched.

Implemented the authorized [CurrentScreen specification](ACH-929-current-screen.md) and [independent review](ACH-928-design-review.md) in `runs/ach-929/wt`. The new explicit value is **`RaidPlanMask::CurrentScreen` / `"current_screen"`**. It removes Screen only from an otherwise-free, unprotected learned Raid decision **when no `Contact::current()` exists**. Current means LOS, radar or sonar. Identity, profile, range, contact error, enemy role, distance and mission-region membership are not filtered or inferred.

## Scope preserved

The implementation reuses `action_mask_with_raid_plan_mask` and its unchanged base mask/guards. All returns the previous mask; NoScreen keeps its existing unconditional restriction within those guards. Withdraw, deadline/expiry, lost protected assets, ProtectUntil Raid goals, other missions and single-action minimum-dwell masks retain their existing behavior. Masks remain nonempty and never enable an action that the base mask disallowed. Returning contacts do not bypass current-plan dwell.

Runtime already consults this helper only for learned policies and uses that one mask for greedy, sampled, teacher, trace and PPO evidence. Those call paths were unchanged. Fixed/scripted Screen, Direct, Pincer, Regroup, Coordinated and Legacy configurations accept but ignore this setting, including states without current contacts.

This changes availability, **not a requested plan into a forced Direct**. The same weights can choose another legal plan, and any current unknown/factory contact deliberately preserves Screen. It does not prove Raid progress or resolve all Screen waits. No action names, features, weights, rewards, timers, geometry, stations, ownership, authority, native physics or v3 useful shooting yield changed.

## Exact source and patch

Root prepared base `f5aa4329fe314e375f0f8ba9025b6cb6317fc629` plus all141 exact qualified source bytes restored from912, archive SHA256 `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`. The copied baseline receipt identifies that older qualified source lineage; actual isolated Git base is recorded separately in the candidate receipt.

Seven owned candidate paths:

```text
crates/ach-core/src/runtime.rs
crates/ach-core/src/platoon_policy.rs
crates/ach-core/tests/raid_plan_mask.rs
crates/ach-core/tests/fixtures/ach905-current-screen.json
crates/ach-runner/src/artifacts.rs
tools/prepare-motion-experiment.py
tools/test_prepare_motion_experiment.py
```

All other141-baseline file hashes remain unchanged, including the entire qualified combat positioner/travel/forecast implementation. No rejected turn-check code is present.

`runs/ach-929/current-screen.patch` SHA256:

```text
59abf0b2cb52e91f0ecc29a04b8d646c0abea447ec0454bb39c79204df5f3fa4
```

`candidate-source.json` has all seven exact before/after hashes. `package.py` checks the frozen baseline and creates the patch against restored qualified source plus unchanged base tool files. Portable reconstruction passed explicit root `git apply --check --directory=...`, followed by scratch apply; all seven resulting normalized contents match the isolated candidate. New fixture mode is included in the patch. The initial check exposed the missing new-file mode header before delivery; it was corrected and the successful reconstruction is retained under `patch-check-v2`. No Git index was modified.

## RED/GREEN from actual states

Owned `tests/fixtures/ach905-current-screen.json` contains only the mask-relevant legal projection of exact qualified C1 ringed43 states: order, actor contacts, preceding accepted plan context and tick. It includes replay/decisions/manifest provenance hashes; no referee facts or ignored-run compile path are used. Fixture SHA256 `ed83f53e5b12d32cf1afb214da21fe23db6994fe7ccfe5e0a4544f348766edd5`.

- **Tick60:** preceding Direct dwell is free; contacts are current LOS identified Pawn and factory. CurrentScreen keeps `[true,true,true,true]`; NoScreen remains `[true,false,true,true]`.
- **Tick155:** Screen started60, so dwell is already free. Scout loss leaves only remembered combat contacts and ghost factory. Old predicate with the enum added returned `[true,true,true,true]` and the test failed (`red.log`). The new condition returns `[true,false,true,true]` (`green.log`).
- **Tick305:** remembered/ghost-only state also removes Screen, while All stays unchanged.

The meaningful runtime test starts with a Screen-preferring model and a current unknown radar contact, then loses and regains current visibility. Greedy, sampled and teacher rollouts all use the traced availability mask, keep both selected/teacher actions legal and put zero sampling probability on Screen when unavailable. Greedy initially selects Screen, leaves it during the free stale-contact state, and can select it again after current contacts return and dwell permits.

Controls separately cover every current sensor, unknown identity, current factory identity, contacts outside mission region, zero-age/error Ghost/Remembered states, lifecycle/deadline/protected-asset rules, returning contacts during another plan's dwell, All/NoScreen parity, serialization and fixed-policy decision/action byte identity. Fixed-policy controls include no-current-contact scenes, so they exercise the new restriction's condition rather than merely comparing masks with a live radar blip.

## Runner identity and preparation

The serialized option binds the existing configuration fingerprint; bundle/executor identity is unchanged. Runner disclosure is **`raid-current-screen-v1`**, per side, with actual conditional scope and active/inert status. All still omits the override entirely. The old NoScreen disclosure object is checked unchanged. The artifact disclosure was extracted to a pure helper for unit validation, avoiding a native episode before qualification.

Preparer supports `--raid-plan-mask current_screen`, changes only the configured learner side, records the effective value in the receipt and preserves opponent/resources. Omitted/All/NoScreen preparation retains existing behavior; CLI and direct preparation tests cover both learner sides and rejection before output for invalid values.

## Verification and remaining gate

Used shared809 debug target with dev/test debug symbols disabled, touched isolated Rust mtimes before reuse, and serialized Cargo invocations. Results:

- **76 core library tests passed**, unchanged qualified v3 implementation.
- **11 public Raid mask tests passed**, including the new real-state, sensor/scope and runtime loss/return controls.
- **11 public separated-transit tests passed**, preserving ordinary no-focus byte identity and useful shooting yields.
- **4 runner identity unit tests passed**, including existing execution combinations/v3 and new conditional disclosure/fingerprint.
- **14 preparer tests passed**, including learner-only CurrentScreen preparation and CLI checks.
- Strict core Clippy (`--lib --tests -- -D warnings`), strict runner-bin Clippy, rustfmt checks on owned Rust files and `git diff --check` passed.

Logs are in `runs/ach-929/{red,green,core-tests,mask-tests,identity-tests,preparer-tests,clippy,runner-clippy}.log`. No native improvement is claimed from mask tests.

Root's first native gate remains frozen qualified v3 C1/ringed43 **All versus CurrentScreen only**, with exact All native control and unchanged original goal/deadline/resource/casualty budgets. Require a quicker retained win without added loss, shorter actual no-fire waits and main-unit firing participation. Report all-friendly spacing and earliest legal contact/plan/action divergence. Reject before the ordinary ten-case/two-model extension if this first gate fails. No default or model promotion is implied.
