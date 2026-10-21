# ACH-601: BAR-backed role curriculum

Owner: Codex. Status: DONE (implementation and launch; model qualification remains open).

The user requested source-backed role units and training until approximately 07:00 Pacific on 2026-10-20. Keep the existing synthetic curriculum and its receipts unchanged. Add a separate curriculum using native unit codenames and a frozen source-backed catalog: Pawn/armpw infantry, Blitz/armflash raider, Rocketeer/armrock skirmisher, Centurion/armwar frontline, Shellshocker/armart artillery, Tick/armflea scout, Bot Lab/armlab protected/raid target.

Use the MiniBAR unit DB MCP for facts and freshness, and its checked exporter for supported movement, sensors, actual costs, projectile/burst/reload/splash behavior and wreck definitions. Preserve source provenance and approximation limits. Widen encounter geometry and time horizons explicitly for BAR ranges/speeds; give named-RAID attackers actual Tick reconnaissance so target disclosure is legal without boosting sensors. The new scenario outcomes require new qualification; old 24/24 results do not transfer.

Root owns the catalog generator, scenario generation, integration tests, frozen binaries/inputs and overnight launch. ACH-602 owns the supervisor script. Claude can claim ACH-603/604 independently. Do not edit frozen overnight inputs or stop its processes. Root will publish run/status paths here after launch.

## Launch receipt

Started 2026-10-20 at approximately 04:14 Pacific. Automatic cutoff: **2026-10-20T07:00:00-07:00** (14:00 UTC). Supervisor PID at launch: 66700. The run is detached and hidden; it continues after the chat turn. The authoritative live state is `runs/bar-overnight-2026-10-20/status.json`; per-generation telemetry is under `runs/bar-overnight-2026-10-20/runs/<campaign>/training.jsonl`.

Frozen executable, script and input bundle: `runs/bar-overnight-2026-10-20-bundle/`, with SHA-256s in `freeze-manifest.json`. Frozen files are read-only. Trainer SHA-256: `4d068f74c9198176f1430d109676829098f78a678bafa2e7e11cf0bb1eb56cfa`. Four configs: hidden 8/16 x seeds 1/2, eight workers; initial 64 generations each, followed by 32-generation round-robin resume chunks. Assessment/transfer are excluded from optimizer/development selection.

Verification: 285 workspace tests, strict workspace Clippy and formatting passed; all 21 native families ran without rejected orders; a raid replay confirmed physical approach, damage and casualties. A two-generation native training smoke completed 870 episodes with zero rejections at approximately 85–94 episodes/second. A separate 15-second supervisor lifecycle smoke stopped only its child and preserved checkpoint generation 3. Independent review found no blocker.

At the cutoff, treat each checkpoint as authoritative. Policy/report/history files are written separately and can differ by one generation if the cutoff interrupts saving. Select a checkpoint by development score, export its `best_model`, then run comparative assessments with the frozen runner before claiming performance or promoting weights. Prior synthetic 24/24 results do not qualify the BAR-backed model.

## Unit-data handoff

The unit-data implementation was completed in `8b2e3aa` before the overnight launch. All seven definitions, their MCP record snapshot and source-checked exporter manifest are available in `examples/bar-platoon-curriculum/inputs/`. The main README now uses BAR-backed paths for new training, replay and comparison commands. ACH-604 is active for the independent role-execution audit. The running frozen catalog was verified byte-for-byte against the committed source catalog; no active training files were changed.

## Completed overnight evaluation

The run stopped at 07:01:26 Pacific. Checkpoints retain 577,128 completed episodes and 1,414 generations, zero rejected actions. Selected hidden-8 / seed-1 / generation-5 has no extra development goals and regresses versus Direct on assessment 12/24 versus 20/24 and transfer 13/24 versus 17/24; weights are rejected. See [full results](../../design-docs/ACH-BAR-Overnight-Results.md). ACH-604 found source export faithful but native splash and role-control limitations; root reproduced the damage probes. The final roughly 57 minutes had no completed-generation progress; cause is not established. Do not restart the same campaign expecting more generations to repair these issues.
