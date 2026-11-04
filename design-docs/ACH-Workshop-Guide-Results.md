# Workshop guide and first-use UI results

Delivered November 3, 2026 for the requested usage documentation, visual tour and improvements discovered through that work.

The main [workshop guide](../examples/bar-defense-templates/WORKSHOP.md) follows one runnable practice example: open the workshop, place three Beamers, validate the layout, name it, apply the small-test settings, inspect results and replay, and save a matching assessment. Five numbered screenshots show the actual browser with recorded demonstration evidence. The [outpost guide](../examples/bar-defense-templates/OUTPOST-ASSESSMENT.md) explains interpretation and comparisons; the [reference](../examples/bar-defense-templates/WORKSHOP-REFERENCE.md) holds setup, storage and troubleshooting. The same Markdown is served at `/guide`, `/guide/outpost` and `/guide/reference`.

## Improvements driven by the walkthrough

- **Guide** opens a separate tab, preserving the working layout. **Take a tour** highlights real controls with Next, Back, Close and Escape, without editing or running a battle.
- **Quick first test** applies a 50% ceiling, 60 simulated seconds and Registered approach only. It retains the current mode and layout; the user still chooses **Test defense**.
- Duration is shown in seconds, with the existing tick-based settings preserved. The plan shows levels, approaches, paired trials and maximum battle count before running.
- Construction cost says **work** rather than ambiguous **W**. Resource value explicitly uses metal-equivalent **M + E/60**, separately from work.
- Draft, immutable saved example and edited-copy states are visible. The guide sets names and notes before testing because metadata edits also invalidate bound evidence.
- Attacker scenarios say **Against your defense** and **Without defenses**, identify their approach and percentage, and offer **Play this raid**. Optional preference analysis is collapsed so comparison is easier to reach.
- Qualification, unknowns, mission breaks and selected production objectives have separate explanations. The worked screenshot explains overlapping points from different approaches and objective-confirmation losses versus later attrition.

## Review and validation

Artifact-only newcomer reviews covered the old guide, the rewritten workflow, and the finished guide with all five images. Their concrete ambiguities were checked against source and resolved. An independent read-only code review found no issues in the fixed renderer/routes, tour, settings, workload or save-state changes.

- All **68 workshop Python tests** pass, including five renderer tests and the fixed HTTP-guide route test.
- JavaScript helper assertions and syntax checks pass. Server `--check-only` reports four cases, fourteen units and six verified input files.
- Real Chromium acceptance verifies the documented placement and **Check layout**, tour navigation/focus/Escape, settings/preset/workload, separate Guide tab, recorded replay/comparison, immutable saving/export and stale evidence. Desktop and mobile checks use isolated QA data.
- All three rendered guide pages, internal anchors/links and five PNG routes resolve. Screenshots are real DOM captures with numbered callouts and a recorded-demonstration banner; they do not promise the first example's outcome or recommend a layout.

The tests exercise services with fake runners where needed. Browser acceptance explicitly blocks `/api/evaluate` and asserts zero evaluation requests. **No new native battles, training or policy promotion were performed.** Recorded native outcomes were copied into isolated QA storage for documentation. No Rust, frozen campaign, source-bundle or evaluator changes were part of this task.

Root validation receipts: `runs/workshop-guide-link-check.json`, `runs/workshop-guide-preflight.json` and `runs/workshop-guide-service-update.json`. Scoped reports: `runs/workshop-guide-ui-report.md` and `runs/workshop-guide-docs-report.md`. User-service update details and preservation checks are recorded in the service receipt.
