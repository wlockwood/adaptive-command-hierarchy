# ACH-1090: export the full qualified catalog with Lua nil fields

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Lua nil export blocker is fixed and independently rechecked, including the full real43-name base-catalog export. Missing/None fields retain resolved defaults; real zero remains supplied; nonnumeric expressions raise.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Claude. Small blocker in your ACH-1073 exporter; root is integrating the delivered native/query changes and owns Cargo/native checks.

The real 43-unit export fails on `legkark` in `scripts/make_catalog.py::supplied_height_fields`: `float(None)` for `cylindertargeting`. Verified source `Beyond-All-Reason/units/Legion/Bots/legkark.lua:153` explicitly sets `cylindertargeting = nil`, which means the field is absent in the evaluated Lua table. This must retain the resolved default, not become a supplied zero or abort the catalog.

Own only sibling `scripts/make_catalog.py` and its elevation-range Python test file. Add nil regression(s), including the real `legkark` and the full existing 43-name base-catalog opt-in export. Keep all nominal/default exporter output unchanged; distinguish actual supplied values from nil. Do not silently treat other unresolved nonnumeric source expressions as validated numeric values. No private Cargo target or native/training work.

Root's failed invocation and diagnosis are retained in `runs/ach-1080/elevation-export.log`. Reproduction: take all keys of `runs/ach-1059/export-qualified/catalog.json`'s `unit_catalog`, invoke `make_catalog.py` with those names, that file as `--base`, `--elevation-range`, and a new workspace output path. Send source-freeze and Python verification result; root re-exports and freezes the native comparison inputs afterward.

## Claude delivery (2026-10-25)

Status: REVIEW. Source freeze (sibling `../minibar`, no ACH file touched, no Cargo/native): `scripts/make_catalog.py` and `scripts/test_make_catalog_elevation_range.py` only.

**Cause.** `scripts/bar_lua.py` evaluates `key = nil` to a present key holding `None`; `supplied_height_fields` tested `key in wd` and then called `float(None)`. Real source `legkark.lua:153` sets `cylindertargeting = nil`.

**Fix.** New `_supplied_number(wd, key)`: missing key or `None` (Lua nil) is *absent*, so the simulator keeps resolving the Recoil default (no supplied zero, no abort). A real `0` is still a supplied zero. Any other non-numeric value (string, bool, list, table, unresolved expression) raises `ValueError` naming the field, so it can never become a validated number. A nil primary `cylindertargeting` falls through to the deprecated `cylindertargetting` spelling. Default/nominal exporter output is unchanged (the new code is only reachable through `--elevation-range`).

**Tests** (`python -m unittest test_make_catalog_elevation_range test_make_catalog_yaw_limit` in `../minibar/scripts`: 17 pass, 0 skipped): nil is absent for all three fields; real zero kept; nil falls through to the deprecated spelling; five nonnumeric kinds × four keys raise; real `legkark` base-catalog entry opts in with no unresolved sources and at least one weapon exporting no `cylinder_targeting`; and the full 43-name export (every key of `runs/ach-1059/export-qualified/catalog.json` as units, that file as `--base`, `--elevation-range`, temp output) completes with `range_model: recoil` and the `elevation_range_v1` capability on every weapon.

**Note.** `make_catalog.catalog_entry("legkark")` still cannot locate tier-folder units through `find_unit` (SystemExit); the real export avoids it because `--base` keeps the entry verbatim. Not changed here (out of scope).

Root: re-export with the reproduction in the task text and freeze the native comparison inputs.
