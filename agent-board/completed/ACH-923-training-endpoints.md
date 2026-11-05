# ACH-923 final training audit

ACH910 completed its bounded4096 iterations and all three automatic qualification milestones. No useful faster-safe learned replacement qualified. This is a read-only audit: no native runs, builds, source/config/observer changes, checkpoint writes, promotions or expansion of the rejected ACH919 work.

## Final ACH910 training artifacts

| Verified item | Final value |
|---|---:|
| Completed iterations |4096|
| Counted work episodes |41010|
| Counted native ticks |62752781|
| Independent-development selected iteration |1026|
| Best development score |1020.8621530383197|
| Training history rows |4096, exactly iterations1..4096|
| Native actor archive interval/count |32 /129|
| Native archive iterations |0,32,…,4096 inclusive|
| Reference startup work included in totals |4episodes /4636ticks|

Checkpoint, final report and final history row agree on completed iterations, episodes, ticks and selected iteration. Episode accounting is50+10×4096=41010, retaining the four explicit reference episodes rather than hiding them in throughput. The reference table matches checkpoint/report and its row SHA is `c1b0d9e6a94c0e58bf0812107321f4422c61d08939e76fc6d33720acb47faf21`.

The best-policy file, checkpoint best actor and report best model have identical schema/names/topology and all388 runtime f32 parameter bits. The report's JSON-value writer expands some decimal literals, so parsed f64 JSON equality is not the appropriate runtime-model test. The common little-endian f32 parameter-buffer SHA is `0c4e69a0c17fc2ee55526dfc2b16050050e3de9ab77520471f86b4be92a54392`; this is a parameter audit hash, not the native model fingerprint. The1026 history row records incumbent change and the same development score; it is the history's maximum development score. Six incumbent changes occurred; no later update replaced1026.

All129 model/metadata pairs were read and verified: exact iteration sequence, metadata policy SHA, input fingerprint, build identity and bundled inputs match the final checkpoint. There are258 archive files and no extra files. Every model has388 finite parameters. Archive0 matches the frozen initializer, and4096 matches the final current actor. Reasons are one `initial` plus128 `interval`;4096 is both an interval boundary and the final state, so a duplicate final file is neither required nor claimed.

Input fingerprint is `bc8d009c7b115d8c7dae927ca625b27f6634fe88bfb0b69ff85883ed222bf9cf`. The trainer, frozen input/source/native-parity closure and every immutable model/metadata referenced by the three cohort receipts were rehashed successfully. Each assessed raw iteration is no greater than its captured milestone's actual iteration.

## Final native qualification

| Requested milestone | Actual checkpoint | Selected iteration | New native cells | Exact reused cells | Candidate ranking |
|---|---:|---:|---:|---:|---|
|512|519|39|86|10|Empty|
|2048|2068|1026|68|22|Empty|
|4096|4096|1026|56|52|Empty|

The final milestone assessed108 cells; across all three milestones there are294 assessments,210 new native episodes and84 exact reuses. The final selected actor's ordinary10 and report-only hard4 cells reuse its2048 evidence because the frozen model identity is unchanged. Reused rows retain original metrics paths and byte hashes; no new native episode was required for unchanged selection.

Selected1026 retains10/10 ordinary goals and has six-Raid first-success sum6924 versus its v3 initializer7077 and C1 Off8404. Its casualty total equals the initializer's eight, but it adds one casualty at favorable19 and one at moderate7, offset by saved casualties in development. Both per-cell budgets therefore reject it. First-success is not episode-end time.

| Final selected Raid cell | Selected clock/losses | v3 initializer clock/losses | C1 Off clock/losses |
|---|---:|---:|---:|
| Favorable7 |1018/1|1014/1|1348/1|
| Favorable19 |1013/2|1014/1|990/1|
| Moderate7 |1268/2|1276/1|1525/1|
| Moderate19 |1419/1|1323/1|1534/1|
| Ringed31 |1105/1|1229/2|1499/3|
| Ringed43 |1101/1|1221/2|1508/3|

Both Defend cells remain1800/0 and both Withdraw cells827/0. All four selected report-only hard controls fail their requested goals; they are not selection input. No unqualified speed gain or casualty cancellation is accepted.

The final16 direct-native raw cohort has eleven positive-guard rejections, four development rejections and only the unchanged initial actor passing safety. Its Raid sum remains7077, with no gain. Raw2720/3008/3552 lose development goals; raw3264 retains10/10 but adds ringed casualties versus its initializer. The actual final raw4096 wins only3/4 positive guard goals and is stopped before development evaluation. Unobserved development results are not inferred. No raw/model is promoted or ranked eligible.

## Process and log evidence

Windows `OpenProcess` inspection now reports trainer PID85576 and observer PID9712 unavailable. `Get-Process -Id85576` likewise finds no process. Their launch receipts' `259/running` values are historical launch observations, not final exit codes. No retained parent launch handle or recorded final child exit status is available; **actual final trainer/observer exit codes are unknown**, not assumed zero. The one-iteration startup smoke separately has an actually observed exit0.

Artifact completion is independently established by the coherent4096 checkpoint/report/history/native archive, stdout through `gradient4096/4096`, and observer status `complete` with all512/2048/4096 milestones, no errors and empty candidate rankings. Trainer, smoke and observer stderr files are all zero bytes. This distinguishes a completed artifact contract from an unobserved OS exit status.

## Exact final provenance

Frozen trainer SHA256 `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`; source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`; qualification runner `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`; initial model `a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`. Root's merged native parity SHA remains `ff1739919f04b514bbb6392ed4d25d9992199a4fbfea98b9d24b21914bb26565`.

| Artifact | SHA256 |
|---|---|
| `runs/ach-910/training/checkpoint.json` |`27a03b299157e5f64ac4549052ce520aa738c3c5db71316d6d3d07debd3568f0`|
| `runs/ach-910/training/report.json` |`dcd20c3bdec0e94aacba34480d11ddcba7ce69f382de366195e7096fefb7ad1b`|
| `runs/ach-910/training/training.jsonl` |`4abc7d91a53dcbf418e86159b905e4458b103e4a84eae39bd04a5f66e33261e1`|
| `runs/ach-910/training/best-policy.json` |`3babc9dc4fe2ddee111ce06c24737797e9aa7d695f1e957e3ec390ade19ccff9`|
| `runs/ach-910/training/actor-archive/iteration-004096.json` |`340c2439d5c349da81a13c317c352c55a2f985a2b65c7a8203a2f635ea2bb5f6`|
| `runs/ach-910/source-receipt.json` |`c3b9d15ffa6e6941f1387d683e9f9ae7b770a1a65a22f7c0d0867828f0260e0a`|
| `runs/ach-910/qualification/preparation-receipt.json` |`73b02519be2a36b076b62fa9d7d8a1ee9c84b34ecc61425bfba67a2d1b748afe`|
| `runs/ach-910/qualification/milestones/4096/cohort.json` |`e1f5f7e325d99ece9395ce72399800830c3683176d59626406e32ba421a3b847`|
| `runs/ach-910/qualification/milestones/4096/result.json` |`0834b19de57b7a015ababd3f99b1cae3d15e9f900f9259397f15fc664358faa6`|

The milestone selected-policy snapshot's byte SHA is `b592e64a28220a9b3f8a8b74e6b227f6f13ee426f9cce98c5db9062d2644eab9`, different from the root best-policy file's indentation; the runtime model is the same, as verified above. Source receipts and frozen training artifacts remain untouched.

## Older matched pair: now completed

ACH904 and ACH907 reached their final endpoints during this audit. At17:28 UTC direct PID/image checks still observed both trainers active; subsequent coherent final artifacts and completed8192 qualification, not elapsed time, establish the final state below. Both PIDs are now unavailable, so their actual final process exit codes are likewise unknown. No training or observer remains claimed running based on stale launch259 values.

| ACH904 arm | Final iterations | Episodes | Native ticks | Selected iteration | Best development score |
|---|---:|---:|---:|---:|---:|
| GAE |8192|81966|117910551|13|1020.8410866602534|
| Initial reference |8192|81970|118656666|538|1020.8460231681898|

Each final checkpoint/report/history agrees on iterations, selected actor, episodes and ticks. All8192 history rows are present. Best-policy/checkpoint/report schemas and runtime f32 parameters agree. Each trainer's stderr is empty. Each arm has256 externally preserved raw archive/model receipt pairs, with model and launch SHAs checked and final8192 current-actor equality established. GAE bucket172 and reference bucket171 are absent; the audit does not invent snapshots or infer a cause for a missed polling bucket. Unlike ACH910's complete native archive, these external archives have reduced coverage, which the cohort receipts disclose.

Final ACH9078192 uses a frozen16-raw cohort per arm. All raw iterations are within the captured8192 bounds. GAE selected13 still wins10/10 ordinary goals but fails moderate19 casualty safety, with8586 Raid ticks versus6991. Its16 evaluated raw actors have fifteen positive-guard failures and only the initial actor passing safety, at6991ticks. Reference selected538 remains safety-passing10/10, with7309ticks,318ticks slower than its own initializer; it also meets C1 Off casualty budgets but cannot claim improvement over its starting actor. Because selected reference safety passes, its frozen raw fallback is not executed under the original rule. There is no eligible ranking or promoted model.

The final older-pair evaluation has98 assessments,48 new native cells and50 exact reuses. All selected ordinary20 and hard8 cells reuse prior exact evidence; selected hard controls still fail, report-only. ACH907 status is complete for512/2048/8192 with no errors. Final cohort-bound original hashes were rechecked successfully.

| Older endpoint artifact | SHA256 |
|---|---|
| GAE final checkpoint |`c806d4052c57d052f6dde41e45011f1d848c139ac01a6161bb3503c5aefbc093`|
| GAE final report |`cdfa3afff66936077cbf682bcff39e11277f691d3a52b18eb5fc7de8ae903882`|
| GAE selected policy |`95750d940a1a55c0e4fe0d0800e2c14451b466e4e5126166e7fb572ff6f3880d`|
| Reference final checkpoint |`225a9fb2ee9df9d05a7665e86f8ddc7615ab0cd183177b5fc9c18ae15bd9df23`|
| Reference final report |`3d33c606932ab37b1ced4c232a30586820688d8386a765138260652ca8c2b3b4`|
| Reference selected policy |`b8b596a8028629895f69053ad5ec116fce9f9903195c69ee909297a4a3dcd242`|
| ACH9078192 cohort |`7442d92517b9f8f57144084f2d0d2b764208c38d5a12f973f75948741d5c4e86`|
| ACH9078192 result |`717c44b85cec0c798ecd55ffe25fda84ff80102bbb2a0a6913b728788d5a3e48`|

The older source is still frozen trainer `c0ae37d22af13ea4b6959283d72cc9ab13638af1cbd70553898302e8773d685e`, archive `c1d2a4ab040547e9171c55db9fb3142dfacee828788fa34486865abbc2e49231`, source-receipt SHA `2f9630ad71cbc813489cfcd521f236e5659cf97e80cab7ac35524ec6b7618e07`, and qualification runner `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`. These older Off endpoints are separate from v3 training, not a causal v3 baseline comparison.

Ownership returned. The result is bounded negative evidence for faster-safe learning on this configuration, not a transfer assessment or a reason to widen objectives, change frozen runs, or expand rejected native movement experiments.
