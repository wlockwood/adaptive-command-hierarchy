# ACH-965: shared-focus initializer training readiness

Complete; **formation232 with CurrentCombatFocus fails readiness**. Both ringed-nest seeds incur four losses, exceeding the initializer's two-loss cap and production C1's three-loss cap. Eight other cells satisfy their original goal/casualty gates. All ten On goals and actors complete, but that does not override either casualty failure. No training, additional cases, full capture, extension or promotion was performed; ownership is returned.

| Original cell / seed | Initializer / C1 loss caps | Off losses | On losses | First success Off → On | Episode ticks Off → On | On safety |
|---|---:|---:|---:|---:|---:|---|
| Defend eastern factory / 31 | 0 / 0 | 0 | 0 | 1800 → 1800 | 1800 → 1800 | Pass |
| Defend eastern factory / 43 | 0 / 0 | 0 | 0 | 1800 → 1800 | 1800 → 1800 | Pass |
| Raid ringed nest / 31 | 2 / 3 | 2 | **4** | 1229 → 1507 | 1231 → 1513 | **Fail both casualty caps** |
| Raid ringed nest / 43 | 2 / 3 | 2 | **4** | 1221 → 1356 | 1225 → 1357 | **Fail both casualty caps** |
| Withdraw southwest column / 31 | 0 / 0 | 0 | 0 | 827 → 827 | 1350 → 1350 | Pass |
| Withdraw southwest column / 43 | 0 / 0 | 0 | 0 | 827 → 827 | 1350 → 1350 | Pass |
| Favorable road / 7 | 1 / 1 | 1 | 1 | 1014 → 1002 | 1015 → 1003 | Pass |
| Favorable road / 19 | 1 / 1 | 1 | 1 | 1014 → 1002 | 1015 → 1003 | Pass |
| Moderate crossfire / 7 | 1 / 1 | 1 | 1 | 1276 → 1265 | 1279 → 1267 | Pass |
| Moderate crossfire / 19 | 1 / 1 | 1 | 1 | 1323 → 1338 | 1327 → 1339 | Pass |

All **20 newly executed** compact episodes have observed process exit zero, requested-goal success, actor completion, zero rejected actions, and zero actor/referee completion disagreements. First-success clocks are native `objective_success_ticks[0]`; whole-episode duration is separately shown. No strict equality or faster-only timing gate was applied to On: moderate19's 15-tick delay is reported while its unchanged casualty count still passes. The two ringed failures are per-case failures, not offset by other cells. The earlier C1 regression in ACH-963 remains separately rejected.

Every Off cell exactly matches the original ACH-947 initializer evidence for complete summary, native final-state hash and both sides' objective-success clocks. Map/catalog fingerprints also match. Resolved configurations match exactly after ignoring resource path fields and removing only explicitly present new default `shared_fire_target=off` / `raid_screen_search=off` fields. **No f32 approximation was needed**; the additional f32 comparison also passes. Compact evidence verifies final hashes, not every-tick hashes or firing participation. This task does not infer launches or shot-target attribution from compact summaries.

The ten scenarios/seeds come directly from ACH-947's declared ordinary cells; initializer policy SHA-256 is `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`. Off scenario and model bytes match that original cohort. The original scenarios' absolute references to ACH-947's frozen catalog/map were preserved read only and hash-bound; additional resource copies were frozen locally. Each complete parsed On scenario becomes the full original Off scenario after removing **only** `bots[0].shared_fire_target = "current_combat_focus"`. No opponent, model, stats, goals, flags or other parsed field changed.

Manifest SHA-256 `9bda9e46c2af5c768cc4eee260a444c449141bf09594ca07fd6237b2bf12abe6` and pilot SHA-256 `8b19b19d2c9581676cc9ff5097aa809fd980e287ad572ed6291c8a407ab45815` were declared before outcomes. Exactly 20 compact jobs ran with at most two concurrent workers and a 1 GiB launch guard. The predeclared 10,000,000-byte forecast was respected: actual compact output is **494,628 bytes**. Completion free space was 1,768,960,000 bytes.

Frozen runner SHA-256 `4c69920666e96b08e3412c7f6c62273d92a530f8a1f09f50f89621feb6164d3f` and source archive SHA-256 `f3e9e520ac20cd90ca56d564869c168831f1085b8d9f44fec91cad75b26da620` match the root-ready ACH-961 receipt. All **223 actual and archived source members (149 ACH + 74 native)** were verified before execution, and source/input/model/resource/runner/reference closure was rechecked afterward. Build identity may differ from the older initializer runtime; exact measured default parity is explicitly established rather than assuming identical source/build hashes.

Evidence under `runs/ach-965`: `manifest.json` with paired parsed-difference proofs and every original/frozen hash; `prelaunch.json`; all 20 individual actual-exit invocation receipts; all 20 native metrics; `native-results.json`; `results.json`; `completion-receipt.json`; and `final-audit.json`. Results SHA-256 is `6aee99d6b35afe3b9f78b6897be01d99fc872659f90d97478dff558ab027dfcd`. Only task-local scripts/evidence and this report were written. No assessment, transfer, hard-negative or undeclared case was inspected or executed.
