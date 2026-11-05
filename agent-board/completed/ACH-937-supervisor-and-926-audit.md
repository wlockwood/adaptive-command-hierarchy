# ACH-937 future supervisor repair and ACH926 endpoint audit

ACH926 has coherent completed4096 training/qualification artifacts, but its actual final OS exit code is **unknown**. The failed original supervisor, logs, launch/process receipts and training outputs remain unchanged. No rerun, native evaluation, Cargo build, training/config/source edit, or retroactive exit0 claim occurred.

The original `supervise_exit.py` successfully returned from wait and GetExitCodeProcess, then called QueryFullProcessImageName at line34 before writing the receipt. That lookup raised WinError31. Its finally block closed the handle, losing the in-memory numeric code; `final-process.json` does not exist. The274-byte supervisor stderr traceback is evidence of this failure, not evidence of a particular trainer exit code. Trainer and observer stderr are separately empty. Historical launch `259/running` observations do not establish final status.

Original supervisor script SHA256 is `445da070586e1d1c817a43393ff9116cef3626b477e4a34efcee3fd0d8d735d2`; failed stderr SHA is `63a00a9fb003ca5488f3c2a2e730b62bde03c450109b06025880c9bde6b745b4`. `runs/ach-937/926-audit.json` binds these and the unchanged original launch/process/final-artifact hashes.

The future-only `runs/ach-937/launch_v2.py` starts a hidden helper which creates and waits on its own Popen child. It never attaches to an old PID. The executable path and SHA are checked before launch; the actual image is queried while the child is alive using that owned handle and recorded in `start-process.json`. A child that exits before identity inspection is reported with that limitation, while its owned return code is still observed. Immediately after Popen.wait returns, `final-process.json` commits the observed numeric exit code and preserved start identity. Optional post-exit image lookup happens afterward and writes only separate diagnostics. A later lookup or diagnostic-write error cannot replace or erase the committed exit receipt.

PermissionError retries protect atomic receipt replacement. Prelaunch/wait failures record unknown exit honestly; if the exit was observed but its primary receipt write failed, the fallback retains that actual numeric code and the commit-error status. A persistent filesystem failure is printed to stderr, not recast as success. The launcher refuses an existing job directory and keeps child logs separate from helper logs. This utility is ready for an independently authorized future pilot; it was not applied to926 or any other completed run.

The original ignored prototypes remain preserved under `runs/ach-937`; the reproducible repository implementation is now [tools/supervise-training.py](../../tools/supervise-training.py). Future usage is:

```text
python tools/supervise-training.py launch --job JOB.json --out NEW_JOB_DIRECTORY
```

The job object contains `command` (argv list with an absolute executable first), `cwd`, `expected_image` and `expected_image_sha256`. The helper writes `prelaunch.json`, `start-process.json`, `final-process.json`, optional separate post-exit diagnostics and child logs inside that new directory. The launcher process receipt is not the child completion receipt. Input executable path/SHA validation uses explicit exceptions, so Python optimization cannot disable those checks. `worker` is the hidden helper's internal mode; ordinary callers use `launch`.

The focused repository test is [tools/test_supervise_training.py](../../tools/test_supervise_training.py), using isolated temporary directories and only short Python children. Run:

```text
python -I -m unittest discover -s tools -p test_supervise_training.py
```

Result: **4 tests passed** on Windows. The0/7 test asserts the exact exit receipt already exists inside the deliberately failing post-exit callback and stays byte-identical afterward; it checks live image identity and hidden child launch. The bad-hash test proves no Popen is called and the exit remains null. The hidden-helper integration test observes helper exit0 while its owned child exit7 is persisted, verifies empty helper stderr, and rejects reuse of the output directory. The stale-directory regression proves existing prelaunch bytes remain unchanged, no Popen is called and no new final receipt appears. The worker rejects any prior prelaunch/start/final receipt or child stdout/stderr marker before writing, while normal launch-created job/supervisor logs remain permitted. The initial test-first run failed because the repository tool did not yet exist; the stale-directory regression also failed before the marker guard and passes after it. CLI help also passed. No trainer/native/Cargo execution occurred.

Repository utility SHA256: `c33c8072bcbb93cde9e933b25b3d0ee7cc811a30d2dd955d27a1987cdfa6700c`; focused test SHA256: `962cb2d995609c0b8598d8c3549ef410cc1b49c5afa0a6c84f5e6260dea6277e`. These new nonignored tools paths are ready for root's evidence commit; this helper did not stage or commit. The ACH934 workspace and all old926 scripts/outputs remain unchanged.

Meaningful smoke evidence in `runs/ach-937/final-smoke/smoke-proof.json`:

| Short child | Observed code | Image verified alive | Exit receipt present before forced post-exit lookup failure |
|---|---:|---|---|
| Python exit0 |0|Yes|Yes|
| Python exit7 |7|Yes|Yes|

Both injected post-exit query errors are retained only in separate diagnostic files. A bad prelaunch executable hash additionally proves no child is spawned and a null/unknown exit is recorded. `launcher-smoke-proof.json` verifies the actual hidden-helper launcher: the helper owns a child returning7, persists7, and the retained test handle observes helper exit0. These are short Python utility smokes, not trainer/native episodes. Python compilation also passed. Earlier smoke receipts were preserved; the final smoke used new directories.

## Coherent926 completion and gates

Read-only checks verified4096 checkpoint/report/history iterations,41006 episodes,57792035 native ticks, selected iteration136 and development score1020.8541934423602. All4096 consecutive history rows and selected runtime f32 model content agree. GAE baseline is omitted/default, no reference table exists, and work count is46+10×4096. All129 native archive pairs0..4096 step32 passed policy SHA, fingerprint/build/bundle metadata checks; initial and final policies match their respective initializer/current checkpoint actors.

| Requested milestone | Actual capture | Selected best | New native cells | Exact reused cells | Eligible candidates |
|---|---:|---:|---:|---:|---|
|512|537|136|74|10|None|
|2048|2073|136|54|36|None|
|4096|4096|136|32|58|None|

Across milestones264 assessments comprise160 new native episodes and104 exact reuses; this audit added zero. All cohort-bound original policy/metadata files, per-cell metrics hashes and frozen source/resource closure passed. Raw iterations remain within their captured milestone bounds. The old `reference-selected` identifier is an immutable template label: arm/config/checkpoint/history prove this is GAE, not a reference-baseline policy.

Selected136 retains10/10 ordinary goals but has7545 six-Raid first-success ticks versus v3 initializer7077,468 slower. Favorable7 has1070ticks/two losses versus1014/one; favorable19 has1035/two versus1014/one; moderate19 has1478/two versus1323/one. Each adds one casualty against both its initializer and C1 Off budget. Thus it fails safety and its own-initializer speed gate despite a better aggregate clock than C1 Off. All four hard selected controls fail goals, report-only.

Every16-actor raw cohort yields only the unchanged initial actor as safety-passing, with7077ticks. At512 fifteen raws fail positive guards; at2048 and4096 fourteen fail guards and one reaches development but fails there. The final ranked eligible list is empty. Passing unexecuted later cells is not inferred for guard-rejected actors.

Final checkpoint SHA is `005770484d9f47bbdda6adb5851c8f482df828fbeeea2f1399e454c2c4f862f7`, report `0e467414cc415865598229d5b0b2026e3ca76dee84d1091cc919e2b4561caabc`, selected policy `77cd02be2a5d03dbb8160f041279c4fa1c052500da891b476eac8503151f21c4`, and4096 qualification result `ff889e613f266d8781a735aaa283344f1e13fc3dac44acc0fd335d03a7b68bb6`. These are artifact-completion proofs, not OS exit evidence. Frozen trainer remains `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`, source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`.

With root's explicit authorization the ACH926 board report now labels its old live observations historical and adds final stats/unknown-exit caveat. No original run output/script/receipt was overwritten. Source934 remains separately owned; no new current-physics pilot or native replay was launched. Ownership returned.
