# ACH-821 witnessed-velocity PPO warm-start report

Status: bounded run complete; selected policy unchanged and remains unpromoted.

The frozen run `runs/witnessed-velocity-ppo-2026-10-20` completed all 256 PPO iterations with seed 29, four workers, hidden size 8, and the best640 initial policy. It used the same six frozen training families with seeds 7 and 19 and the same three frozen development families with seeds 31 and 43. Both bots were pinned to coordinated combat execution and witnessed destruction evidence. The run metadata says assessment and transfer were not used.

Training recorded 4,662 completed episodes and 7,639,120 native ticks. The JSONL has 256 iteration records; the final stdout line is iteration 256/256. `stderr.log` is empty and no error/failure/panic text appears in stdout or stderr. The launched PID has exited. Completion is established from the final report, iteration record and stopped PID; root subsequently updated process metadata to `complete`.

The iteration-0 warm-start development score and best development score were both **686.2485714285716**; selection stayed at iteration **0**. The first post-update development score at iteration 1 was 352.7836321843012. The final iteration-256 development score was **345.8419047619048** across 6 episodes and 10,260 ticks, with a 1/3 success rate. Thus later PPO updates did not improve the development incumbent.

The selected `training/best-policy.json` is byte-identical to `frozen/initial-policy.json`: both SHA256 hashes are `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`. Model structure and parameter tensors also match. Since the selection is exactly the initial best640 model, no duplicate 18-encounter evaluation was run. Reuse the ACH-819 final matched controls at `runs/ach-819/candidate-final.json` and `runs/ach-819/paired-final.json` for this unchanged model.

The run remains **unpromoted**. The source commit was `018d3b4c4388c27c954e0913dcb14d85cd9afe32`, with native base `12c6356013df8399c8c18c62e982b2d2e6486f43` and the frozen routing, splash, witnessed-destruction, and final blocked-velocity patch identities recorded in `launch.json`. No model or product file was changed for this follow-up.

Root verified every frozen file against its launch hash and saved a [completion receipt](../../design-docs/qualification/2026-10-20-witnessed-velocity-training.json). The 4,662 episodes comprise 4,608 iteration episodes plus 54 initial/control episodes. The next step is ACH-820's retained-goal execution/headroom diagnosis; the bounded run gives no basis for extending PPO blindly.
