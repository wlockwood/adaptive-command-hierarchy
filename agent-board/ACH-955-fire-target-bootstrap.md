# ACH-955: eighth native bootstrap layer

Complete; ownership returned for review. The actual `../minibar` checkout was read only throughout the helper task. Root subsequently applied the qualified layer with `runs/ach-955/apply-live.ps1`, after verifying both original source hashes and saving their bytes under `live-before`. Bootstrap exited0 and verified all eight layers. Existing sibling changes were preserved. The installation does not select a firing policy.

`tools/bootstrap-minibar.ps1` now recognizes `ApplyFireTargetPatch` after telemetry, requires the portable patch, peels and reconstructs all eight layers during preflight, and names the new layer in its completion output. The existing all-layer authorization pass still finishes before any existing sibling source write. README changes are confined to the initial setup command and its two explanatory paragraphs. `patches/minibar-fire-target.patch` is an exact byte copy of ACH-949's qualified portable patch, SHA-256 `b02955c2af732c218fc364f821fdd90041916826609d5b250d5c24fe8065f08d`.

The real-Git scratch harness is `runs/ach-955/bootstrap_fixture.py`. It cloned the sibling with `--shared --no-checkout`, checked out only affected paths present at qualified revision `12c6356013df8399c8c18c62e982b2d2e6486f43` plus Cargo.toml, then copied the actual sibling's old seven-layer affected files. Files introduced after that revision were copied rather than checked out; the exact path lists are in `red.json`. The copied bootstrap ran under the fixture's `ach/tools`, beside its own scratch `minibar`. No build or native episode was needed.

| Check | Observed result |
|---|---|
| Before implementation | Original seven-layer script returned zero despite the absent eighth layer; fixture source stayed unchanged. This established the missing guard. |
| Missing new flag | Updated script rejected with `ApplyFireTargetPatch`; all 11 affected/Cargo file hashes stayed byte exact. |
| Explicit new flag | Exit zero; exactly `src/strategy.rs` and `src/world.rs` changed. |
| All eight already applied | No-flag verification exited zero; all file hashes stayed unchanged. |
| Unknown affected-file edit | Rejected as unknown source changes; unknown edited bytes and every other checked file stayed unchanged. |
| Unrelated local edit | Preserved byte exactly while the eighth layer applied successfully. |
| PowerShell parsing | Zero parser errors. |
| Portable patch whitespace | Real-Git forward `apply --check --whitespace=error-all` passed on the old-seven fixture. |
| Scoped diff whitespace | `git diff --check` passed for the owned setup files. |
| Actual sibling preservation | All 11 checked file hashes and qualified HEAD matched the pre-test receipt. |

The applied strategy raw hash is exactly ACH-949's `1247e5af32a39aa3b7de8bd8a56f57da1dff4187004502bac198cc322599bf95`. Applied world raw hash is `178434eb48f3ebd6c02ff3748fc2643d9fd0524094f968564f23de882cdc5e22`: Git preserved the real sibling's CRLF convention, whereas ACH-949's isolated world source uses LF. Its LF-normalized hash is exactly ACH-949's `9583f352a4748cab5e2fb74cbb01f0981f76d689f412cc7fc28934a3229b8e75`. Both files' normalized bytes were compared directly against the frozen ACH-949 sources. No extra normalization was added to bootstrap.

Evidence: `runs/ach-955/red.json`, `green.json`, `real-sibling-before.json`, individual command logs and `validation.json`. Bootstrap SHA-256 changed from `30f2a67d2678156d5e202c3b4be7755ac3c914fbded58bcef72b6b515ebca50c` to `8995af56dded31c8615c93cccbf171068bdab47861db14e6125ea136f290490b`. README after SHA-256 is `dc0182aed151ff95a74bf92f230498068b463ae9ff940029580083f913d47e29`. Tracked setup diff: bootstrap 8 additions/5 removals; README three changed lines. The new portable patch and this report are additional owned files; no Git staging, source/core, frozen ACH-949, or actual sibling edits were performed.
