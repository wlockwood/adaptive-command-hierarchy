# Preserve a legal target witness

Status: ACTIVE, Codex policy helper. Follow-up to [hard Raid diagnosis](ACH-1026-hard-raid-diagnosis.md), not a change to frozen scenario statistics or goals.

Measured defect: three surviving Rocketeers use the standard 0.82 times 475 = 389.5 range ring around a factory, beyond their actual sight of 380. After short-range observers die, long ghost intervals prevent sustained acquisition. Both initial and trained policies exhibit this; changing plan labels cannot make the current ring maintain a witness.

Implement default-off maintain_target_sight in BotConfig and CombatPositioner. During ordinary authorized Raid asset engagement, select and latch at most one eligible movable nonheld combat observer, retaining its owner/epoch authority. Tighten its existing firing annulus to known effective sight minus a 16-unit margin and contact uncertainty. Do not shrink physical safety distances, ignore spacing/terrain/parent jobs, change a superior-wall screen, or fabricate unknown sight. Rocketeer's existing minimum 356.25 and sight-limited maximum 364 leave a legal narrow annulus; artillery whose minimum exceeds its sight is not eligible.

Independent existing observers can make a new assignment unnecessary. Keep a designated observer stable once selected to avoid an oscillation between sight and weapon rings. If the named target becomes a low-error legally identified stationary unarmed factory ghost, allow a movement-only reacquisition probe; never fire, infer destruction, or complete a mission from missing/ghost contact evidence. Current armed threat focus remains higher priority. Report an infeasible witness rather than forcing an illegal station.

Tests must demonstrate default bytes/behavior unchanged, one-of-three rocket witness and peer separation, existing observer/no-data exclusions, latch stability, held/revoked/superior/lifecycle guards, legal stationary-ghost movement only, and actual runtime wiring. Root owns builds and native qualification. The execution intervention will be declared in derived scenario overlays; original T3/D3/E3 bytes and all earlier failures remain intact.

Qualification retained both failed prototypes. First prototype: 13 old casualty regressions, fresh 13/28 goals. Second: six old casualty regressions, fresh 10/28. Independent review found that treating a remembered factory as global combat focus changed flank state and disabled normal travel avoidance for unrelated units, even without an eligible witness; planned-observer suppression also assumed a station the ghost path never assigned. The third variant separates one observer's search geometry from ordinary current-contact focus, axis, flanks and non-witness travel. Requalify before enabling it in any training inputs.

Witness4 status: actual cached ordinary station/permission/request matching suppresses redundant ghost probes; a retained current authorized observer can keep its factory sight constraint while peers retain a different armed combat focus. Current-focus standoff and global/local superiority remain binding. Source reviews pass; 702 workspace tests, strict Clippy and formatting pass. Default native parity 80/80; enabled option passes all 40 historical goal/casualty caps (zero excess). Fresh S 11/28 remains incomplete, with some higher fresh losses. A separately bound four-arm 32-generation competence probe is running; all original external caps and E3 selection rules remain binding.

## G64 continuation result (2026-10-23)

The four matched continuations reached generation 64. This supersedes the earlier in-progress G32 status above. Each arm retained its 40-row reference and the same seed, population, sigma, optimizer/search controls, and train/development inputs; only the generation target changed from 32 to 64. Each checkpoint records 1,024 candidate evaluations and 41,000 completed episodes (40 reference episodes plus 1,024 × 40 candidate episodes). Across the four arms that is 160 reference episodes, 163,840 candidate episodes, and 164,000 completed episodes. The G32-to-G64 continuation contributed 2,048 candidate evaluations and 81,920 candidate episodes.

| Arm | G32 internal key (violations / excess losses / casualty cases) | G64 internal key | Internal incumbent generation G32 → G64 | Child exit |
|---|---:|---:|---:|---:|
| adaptive-127 | 7 / 18 / 9 | 6 / 19 / 10 | 14 → 48 | 0 |
| adaptive-131 | 5 / 14 / 8 | 5 / 9 / 8 | 18 → 45 | 0 |
| fixed_center-127 | 7 / 13 / 8 | 7 / 13 / 8 | 31 → 31 | 0 |
| fixed_center-131 | 8 / 8 / 7 | 7 / 20 / 11 | 22 → 42 | 0 |

All four child exits are confirmed by the owned `Popen.wait()` receipts, with matching executable image, empty pre-exit errors, and empty stderr. None of the G64 internal incumbents is feasible: all four progress records say `has_feasible_incumbent: false`, each has `search-policy.json`, and none has `safe-policy.json`. The adaptive-127 and fixed-center-131 keys have fewer violation cases but higher excess losses; adaptive-131 lowers excess losses while retaining five violation cases; fixed-center-127 is unchanged. These remain internal search diagnostics.

The internal cap scores are not the original external old40 safety scores. No G64 external old40 requalification was run, and no model is promoted or sent to E3. The archived G32 external summary already records old40 casualty regressions for all four prior candidates (9–17 cases); it is cited as prior risk evidence only, not recomputed or attributed to these G64 candidates.

Machine-readable per-arm receipts and exact episode accounting: `runs/ach-1019/witness-probe/result-summary-g064.json`.

## Tracking summary (2026-10-24)

Status: CLOSED / EXPERIMENT COMPLETE. Owner: Codex policy helper.

[Target sight support](ACH-1027-target-sight-support.md); default-off stable witness allocation; preserve old safety/authority/spacing.

The witness-on continuation ended at generation 64 with no feasible incumbent or promotion. The old ACTIVE label above is historical; preserve all recorded failures.
