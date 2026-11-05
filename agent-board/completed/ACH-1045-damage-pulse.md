# ACH-1045: observed health-loss pulse

Status: implemented and verified in the rebuilt replay inspector, including legally visible enemy contacts. No backend, native simulation or training changes were made by this owner.

Changed five viewer assets: `model.js`, `model.test.js`, `app.js`, `index.html`, and `style.css`. These files were clean before this scoped work; unrelated shared changes were preserved.

A red 14 px outer ring marks observed health loss. The gold 10 px native-launch ring remains distinct when both occur. Both use the same six simulation-tick clock and seek/pause lifecycle. The legend says "Observed HP loss"; its tooltip distinguishes unit HP from continuous identified LOS health-fraction observations. Selected units show net HP loss and the bracketing sample ticks. Selected contacts show percentage-point health-fraction loss and those ticks. Neither claims an attributed native hit.

Unit histories are separate for referee data and each actor's own units. Comparable samples require continuous presence in consecutive recorded frames, valid numeric HP/max HP, unchanged definition/max HP, and active state. Initial appearance, healing, missing HP, disappearance, changed definition/max HP, and rediscovery do not create a pulse. Reset markers prevent a still-recent pulse from reappearing after an observation gap. IDs remain strings.

Enemy contacts have a separate per-actor `contactDamage` history. Only continuous LOS observations with unchanged disclosed identity and finite health fractions in 0..1 are comparable. Radar, ghost, memory, sonar, missing fraction, missing identity, identity changes, and disappearance reset comparison. The implementation never borrows referee HP or the opponent's own-unit history. Contact selection reports fraction loss, not guessed absolute HP or attacker identity.

Sparse recordings bracket net decrease between samples and pulse only at the later recorded endpoint. Seeking cannot display a future decrease. Combined healing and damage between samples can hide or reduce net loss. A unit disappearing on death receives no invented final HP sample. Known max-health changes conservatively suppress unit comparison. Contacts disclose no absolute max health, so their fraction change is not verified absolute damage.

## Verification

Six new meaningful tests cover sparse timing and reverse seeks, simultaneous launch/damage evidence, invalid/gapped/max-health/definition/inactive resets, independent actor/referee evidence, short-gap rediscovery, continuous identified LOS fraction loss, and fog/missing/changed-identity contact resets. `node --test crates/ach-runner/viewer/model.test.js` passes 36/36. The initial unit-feature tests failed before implementation; the two contact tests also failed before that extension. Model/app syntax checks and scoped `git diff --check` pass. [Test receipt](../../runs/ach-1045/model-tests.log), [frozen asset SHA256s](../../runs/ach-1045/frozen-assets.json).

Root rebuilt the release runner and regenerated [the final replay HTML](../../runs/ach-1045/withdraw-damage-v2.html) from the existing ACH-1043 supported fallback B withdrawal recording. This review verified that the HTML embeds the exact current `model.js`, `app.js`, and `style.css` contents. Runner SHA256: `e688da8af4137e847ab9ad3eae00dc324adb64cf3dc7a94456f52decd32a3af2`. HTML SHA256: `209920db14d7dc5c3c221e55eed9dad1a4fb250f9fb7919d81072afe325fa73e`.

Installed headless Chrome used direct local CDP and ordinary Play at 8x through tick 1350. [Final browser receipt](../../runs/ach-1045/browser-receipt.json) records zero captured JavaScript/log errors. The browser was launched hidden; its CDP socket closed and owned process was terminated and awaited (SIGTERM, exit code null).

Actual browser evidence:

- [Referee tick 255](../../runs/ach-1045/screenshots/current-t255.png): unit `4294967310` has gold and red rings at the same center, with radii 10 and 14 px. Canvas stroke receipts confirm both colors and radii. The launch occurs at 255; its recent observed HP loss is 14.39 between ticks 249 and 250.
- [Actor side 1 at tick 255](../../runs/ach-1045/screenshots/actor-side1-t255.png): that same unit has its own legal HP-loss pulse. The side 0 view excludes it from own-unit damage evidence; contact evidence remains a separate history.
- [Enemy LOS contact at tick 891](../../runs/ach-1045/screenshots/contact-side0-t891.png): side 0 sees enemy Warrior `4294967306` with a red ring. Its legally disclosed fraction falls from 1.0 at 890 to 0.95121294 at 891, a 4.88 percentage-point decrease. Selected detail correctly reports fraction loss and the interval, without absolute HP or attribution. The screenshot was visually inspected.
- Browser timing checks confirm no pulse before the first recorded drop at 175, a pulse at 175, and expiry seven ticks after an isolated drop. Sparse-frame and backward-seek cases are additionally covered by the model tests.

The referee and actor screenshots were actually inspected. An earlier harness attempt failed because of regex escaping in injected diagnostics, preserved in `browser-harness-first-error.json`; this was a harness error, corrected without changing product assets. Earlier pre-contact-extension browser receipts are retained under explicit historical filenames. The final browser receipt and final HTML above cover the complete implementation.

No old frozen runner HTML is used as proof of these assets. There is no new backend damage-event contract, native simulation call, E3 access, Cargo cache, training, or commit from this owner.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / BROWSER VERIFIED. Owner: GPT-6.1 Sol Medium /root/defend_withdraw_review + root.

[Red damage pulse](ACH-1045-damage-pulse.md); own/referee HP and continuous legal LOS contact fractions, no fog leak. 36 tests, real red/gold coexistence, three replays played to end without errors.
