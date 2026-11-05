# ACH-1050: public terrain and resources in replay

Status: integrated and qualified by root. Rust tests, native terrain captures and actual browser playback pass; see the final browser addendum below and [ACH-1053](ACH-1053-terrain-integration.md). Earlier pending statements document the original handoff.

Owned changes are `crates/ach-minibar/src/replay.rs`, `crates/ach-runner/src/inspector.rs`, the five replay viewer assets, `crates/ach-minibar/tests/replay_terrain.rs`, this report and `runs/ach-1050/**`. Existing damage-pulse and other shared work is preserved.

## Capture contract

`ReplayCapture.battlefield` is optional with serde default `None`, so old serialized captures remain readable. New captures record immutable public map data once, independently from referee-only neutral features:

- Map name, content hash, width, depth and water level.
- Exact native `QuantizedGrid`: columns, rows, origin, sample steps, offset, scale and row-major u16 samples. X changes fastest; X points right and Z down. A decoded height is offset plus sample times scale.
- One named passability grid per actual movement class, with native cell dimensions and extents. Each boolean is obtained from the native layer's `is_passable` query at that cell's center. These are areas starting at (0,0), unlike height vertices.
- Exact native metal nodes: x, y, z and `yield_value`. Yield is labeled as the recorded value, without an invented per-second unit or extractor radius. Continuous metal density is not converted into fake nodes; an explicit flag exposes that omission when such a field exists.

Static blocker entities, wrecks, unit occupancy and hidden units are not part of this public field. Dynamic neutral feature history remains independently referee-only. Public immutable terrain is available unchanged in both actor perspectives and the referee perspective; this does not disclose neutral entity health or occupancy.

Exact captures have a ceiling of 4,194,304 combined height samples and passability cells. A larger map produces an explicit capture error explaining that it was not downsampled. No class masks are merged and narrow chokes are not silently erased. This ceiling bounds one static map payload independently of replay duration; it does not bound the existing frame/decision data.

## Presentation

The tactical map adds height shading, six approximate contour levels, a named movement-mask selector and cyan metal-node diamonds with recorded yield labels. Each layer can be toggled. Red movement-mask cells mean blocked for the selected class; unshaded cells mean that class's immutable terrain mask permits the cell. Dynamic occupancy can still block it. No slope limit, line of fire, firing eligibility or general high-ground bonus is inferred from shading.

Static map decoding occurs once in `prepare`. Rendered height, contour and selected-mask layers use one cached canvas, regenerated only when display size or layer selection changes, not each replay tick or perspective switch. Every native mask cell is drawn; there is no pre-render mask downsampling. Screen resolution can still make subpixel features hard to see.

Shading uses the native interval's midpoint height. Contours linearly interpolate native grid edges; saddle pairing and cell interiors are schematic approximations, not new terrain mechanics. Height range, sample geometry, selected class, resource meaning and limitations appear in the status text. The old "no terrain layer" footer is replaced. Missing legacy terrain disables the controls and says it was not recorded; malformed grids fail closed instead of inventing terrain.

## Validation and remaining work

Three new meaningful Node tests cover asymmetric height/cell orientation, bilinear sample lookup, distinct class masks and unknown classes, metal values, identical public terrain across perspectives without feature/unit leaks, legacy absence, and invalid grids/dimensions/duplicates. They failed before implementation; all 39 model tests now pass, including existing damage-pulse cases. Model/app syntax and scoped diff checks pass. [Node receipt](../../runs/ach-1050/model-tests.log), [frozen SHA256s](../../runs/ach-1050/frozen-assets.json).

The new Rust test constructs an asymmetric native map, captures a short episode, and checks the replay against actual world.map quantized heights, metadata, each class's native passability, and metal nodes. It also checks independent public serialization and old capture deserialization. Scoped rustfmt completed; this owner did not compile or execute the Rust test because root owns Cargo and native execution.

Terrain fixture author and core terrain-knowledge author were given the exact row-major geometry and native resource schema. Replay deliberately retains native quantization and map identity rather than borrowing hidden world entities or serializing per-frame actor snapshots as public terrain.

Pending: root build and Rust tests, native terrain captures, `--inspect` regeneration with the frozen viewer, then actual Chrome playback and screenshots of height/contours, two differing class masks, metal nodes, actor/referee parity, legacy replay compatibility and continued damage pulses. Those results will be appended here; source inspection is not browser proof or tactical qualification.

Root validation update: the first native replay test stopped during fixture validation because default bot regions were too narrow for an external map. The test now grants both bots whole-map authority centered at (1536,768), radius 1800, retaining the six-tick episode. This is a test-fixture correction, not a runtime change. Root will rerun Cargo; this owner has not claimed a Rust test pass. A workspace source search found no other `ReplayCapture` literal initializers beyond its capture constructor.

## Final browser and native-map addendum (current)

The pending browser verification above is now complete against root's final release captures:

- [Mex outpost Defend](../../runs/ach-1053/revision2/native/mex-outpost-defend-a-full/replay.html): ordinary Play reached tick 4200.
- [High-ground Raid](../../runs/ach-1053/revision2/native/high-ground-raid-a-full/replay.html): ordinary Play reached tick 4500. This is a failed raid, not a qualified terrain policy.

The browsers ran sequentially in separate owned processes. Both final receipts record zero captured JavaScript/log errors, closed CDP sockets and terminated/awaited Chrome processes (SIGTERM, exit code null). No native calls, Cargo commands or source changes were added for this review. Mex was browser-played a second time to include the exact requested three class selections; this added no simulation call.

[Mex browser receipt](../../runs/ach-1050/mex-browser-receipt.json), [Raid receipt](../../runs/ach-1050/ridge-browser-receipt.json), [public-view checks](../../runs/ach-1050/final-browser-checks.json), [release/HTML provenance](../../runs/ach-1050/final-browser-provenance.json). The frozen runner SHA256 matches root's `abcba652497ed28d3ec845e49855d1a6e74c3ab958cb9c2498ea62b692af5785`. Both HTML files embed the exact current model, app and CSS assets; no old viewer was substituted.

### Terrain, masks and resources actually observed

The screenshots were visually inspected. The hill is correctly oriented: low ground is west/left, the raised plateau is east/right, and its north/south edges appear at the correct Z positions. Increasing Z goes down the map. Native probes confirm height 0 near (1984,1536), about 152 at (3520,1536), and about 160 near (4288,896), (4288,1536) and (4288,2176), with height 0 again at (4288,0). The drawn shading and contour bands agree with those asymmetric positions. This validates presentation orientation, not an inferred combat bonus.

Both captures contain 97 by 49 height samples, 64-unit steps, and 96 by 48 movement-mask cells. [Source audit](../../runs/ach-1050/audit.py) compares the public payload to the captured source map: every passability boolean and metal node matches exactly; decoded quantized heights differ from authored heights by at most 0.001221, within half a quantization step. [Mex audit](../../runs/ach-1050/mex-outpost-defend-a-full-audit.json), [Raid audit](../../runs/ach-1050/high-ground-raid-a-full-audit.json).

The selector shows real class differences rather than a combined obstacle layer. In these two maps, **BOT and tank2 happen to be identical**; bot3 differs from each in 36 cells. For example, cell center (2656,672) is blocked for BOT/tank2 and permitted for bot3. Compare [BOT](../../runs/ach-1050/screenshots/ridge-mask-1.png), [bot3](../../runs/ach-1050/screenshots/ridge-mask-3.png) and [tank2](../../runs/ach-1050/screenshots/ridge-mask-5.png). The same selections were captured for Mex: [BOT](../../runs/ach-1050/screenshots/mex-mask-1.png), [bot3](../../runs/ach-1050/screenshots/mex-mask-3.png), [tank2](../../runs/ach-1050/screenshots/mex-mask-5.png). These maps share the hill geometry; Mex adds the resource outpost.

Mex displays three cyan resource diamonds at X 4300 and Z 928, 1536 and 2144, each labeled with the actual native `yield_value` 2000. That number is a recorded node value, not a claim of 2000 metal per second. Native episode outcomes separately report approximately 840 metal generated over 4200 ticks. The source values, node positions and labels match; resource income is not guessed from the glyphs.

Public map metadata, height geometry, class names and resource nodes are identical in the browser's side 0, side 1 and referee views. Actor `features` remain null in both perspectives, with the neutral-feature control disabled. [Mex actor terrain](../../runs/ach-1050/screenshots/mex-side0-terrain.png), [Raid actor terrain](../../runs/ach-1050/screenshots/ridge-side0-terrain.png). Hidden units and dynamic neutral features are not made public by the terrain layer. Referee-only wrecks appear only in the corresponding referee view.

Red health-loss and gold launch pulses remain visible over terrain, including the engaged group in [Raid at tick 900](../../runs/ach-1050/screenshots/ridge-t900.png). Height shading, contours and mask controls render without replacing those existing combat overlays.

### Tactical observations, separate from rendering correctness

**Mex defense:** [tick 900](../../runs/ach-1050/screenshots/mex-t900.png) shows a dense mobile group around the central outpost, while the three extractors span the raised ground. The native outcome succeeds, keeps the protected extractor at full health and retains 18 of 20 combat units. Its two losses are one Rocketeer and one artillery unit. Actual own launch totals are Warrior 26, Rocketeer 6, artillery 6 and static HLT 9; armpw and Flash launch zero. The force therefore engages, but surviving fast units do not demonstrate useful armed participation. Human review should assess distributed coverage of the outpost rather than treating resource generation alone as good defense.

The native summary records 840.000084 metal generated, 690.000084 overflow and zero metal spent. This demonstrates native income and protection in this episode, not effective economic spending or production. The 840 nominal figure is preserved without presenting float accumulation noise as extra yield.

**High-ground raid:** [tick 900](../../runs/ach-1050/screenshots/ridge-t900.png) shows the assault narrowing into contact on the plateau; [final tick 4500](../../runs/ach-1050/screenshots/ridge-t4500.png) shows the aftermath with only a Warrior and an artillery unit surviving. Eighteen of 20 attackers are lost and the objective receives zero recorded damage. Support is firing: artillery launches 58 shots and Rocketeers 37, while Warriors launch 76, Flash 132 and armpw 45. High launch counts are not evidence of useful objective fire. This is a severe tactical failure despite correct terrain rendering and substantial engagement. It should remain a failure example in the handoff.

The screenshots suggest a costly concentrated approach, but do not isolate whether routing, target selection, native obstruction, terrain constraints, unit roles or another factor caused the outcome. No blanket high-ground advantage or firing guarantee is inferred from the colors. Public terrain being visible does not prove the controller used it well. Both replays remain single-seed authored fixtures, not game-engine parity or broad tactical qualification.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / BROWSER VERIFIED. Owner: GPT-6.1 Sol Medium /root/defend_withdraw_review + root.

[Terrain in replays](ACH-1050-terrain-replay.md); native quantized heights, named masks, metal nodes and backward compatibility. Both terrain replays played to end, zero errors; actor/referee boundaries and masks visually checked.
