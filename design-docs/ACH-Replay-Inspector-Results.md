# ACH replay and hierarchy inspector results

Qualified on 2026-10-19. New episodes now produce an offline `replay.html` and `replay.json` alongside the original five evidence files. Existing recordings can be reconstructed from their logged engine actions without rerunning controllers. Every native world hash is checked before export.

Your existing demo has already been exported. Open it in PowerShell:

```powershell
Start-Process .\runs\ach-demo\replay.html
```

Play, step or scrub the episode; select a unit on the map or in the hierarchy to inspect ownership, command acknowledgments and formation evidence. Jump across the reinforcement `handoff` event to see Quartermaster transfer the new unit to its squad. Side views show legally disclosed contacts; Referee shows authoritative state and final mission outcomes. Actor failure reasons remain separate from referee outcomes.

For another existing recording, choose an unused output filename:

```powershell
cargo run -p ach-runner --locked -- --inspect runs/ach-demo --out runs/ach-demo/another-view.html
```

The five original demo files were compared by SHA-256 before and after export and remained unchanged. The viewer needs only a browser: no server, network connection or frontend install.

## Verification

| Check | Result |
| --- | --- |
| Locked/offline workspace tests | 116 passed; zero failures |
| Explicit Rust-to-JavaScript identifier integration | 1 passed; Node-dependent test run separately |
| JavaScript presentation model | 10 passed |
| Formatting and strict all-target Clippy | Pass |
| Offline Chromium UI | 7 checks passed; desktop and mobile screenshots inspected |
| Release scenarios | 26 passed: 13 scenarios, seeds 7 and 19; zero engine rejections |
| Replay artifacts | All release cases have seven artifacts, verified tick coverage and bounded display frames |
| Provenance | Embedded source identities match recorded worktree identities in all 26 cases |

The [portable qualification receipt](qualification/2026-10-19-inspector.json) records the executable hash, source identities, browser version and checks. Full local artifacts are in `runs/inspector-qualification-final-20261019/`; screenshots and the browser receipt are in `runs/inspector-browser-qualified/`. These generated directories are ignored by Git. The qualified release executable is `target/inspector-verification/release/ach-runner.exe`.

The [one-pass independent review](../agent-board/completed/ACH-205-inspector-review.md) found one Important issue: numeric identifier references above JavaScript's safe integer limit could lose their association with commands or squads. Identifier references now cross the export boundary as strings. A regression uses actual Rust decision records, JSON parsing and the presentation model to verify accepted/rejected acknowledgments and squad ownership joins. The coordinator verified this correction; no second independent review is implied.

## Presentation limits

The map shows schematic positions and mission regions. White arrows indicate body direction; gold lines indicate modeled primary weapon direction. It does not render terrain or projectiles, infer firing or target locks, or restore a controller at an arbitrary checkpoint. A selected destination is labeled as the last issued destination rather than proof of an active engine order.

Long episodes retain at most 2,001 display frames while still observing and verifying every native tick. At a sampled time, map state comes from the preceding retained frame and decision panels use the requested tick; both times are disclosed. World hash checks verify reconstructed simulation states against the recording, not the authenticity of free-form decision text or summary claims. The exported developer file contains both actor and referee perspectives; view filters are not access controls.

This milestone adds visibility to the existing rule-based POC. Controller behavior, training, competitive baselines and full BAR hosting remain outside this change. MiniBAR was used as a read-only dependency.
