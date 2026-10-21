# ACH-821: bounded PPO after corrected native prediction

Status: DONE. See [report](ACH-821-report.md) and [completion receipt](../../design-docs/qualification/2026-10-20-witnessed-velocity-training.json). All 256 iterations completed; the selected weights are unchanged. No model promotion or assessment/transfer evaluation.

Run: `runs/witnessed-velocity-ppo-2026-10-20`, source `018d3b4`, native `12c6356` plus all four portable patches. Frozen runner/trainer, initial policy, inputs and configuration hashes are in `launch.json`. Fresh PPO optimizer and random stream, initial policy selected best640, seed 29, hidden width 8, four workers, 256 iterations. Both bots use Coordinated execution and Witnessed evidence. Six training families use seeds 7/19; three development families use seeds 31/43. Requested objectives, arrival radii, unit data and masks stay unchanged. This is a new campaign, never a resume of the old source identity.

Compare the development-selected checkpoint with its actual initial weights. If unchanged, retain the existing ACH-819 current-source controls; identical weights do not justify repeated native evaluation. If changed, compare both models on the same 18 predeclared training/development encounters, preserving the opponent, goals, inputs and survival gates. Report selection iteration, initial/best/final scores, native episode/tick counts, health/rejections and remaining failures. Development is used for selection, so any gain remains development evidence.

Claude's independent ACH-820 diagnosis should establish a credible control before more policy or feature changes. Forced withdrawal masks and execution/physics failures cannot be solved by additional actor updates alone.
