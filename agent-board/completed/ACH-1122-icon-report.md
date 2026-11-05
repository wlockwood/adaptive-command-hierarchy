# ACH-1122: source BAR strategic icon export

Status: REVIEW / exporter, tests and full embedded bundle frozen. Helper owns only new `tools/export-replay-icons.py`, `tools/test_export_replay_icons.py`, `crates/ach-runner/viewer/bar-icons.json` and this report. Root owns viewport, app/Rust integration, replay filtering and browser validation. No helper native episodes, Cargo, source-art edits or existing recording writes.

## Frozen artifact and API

`bar-icons.json` is **5,184,428 bytes**, SHA256 `88a9fd473a0b2275510a42e70c4f9be6a7e81bf7582bf70760e6d34ad94336ae`. Exporter SHA256 `7b3d042a4c5a233a60973fa5e3f718a51208c9e5a8f47ba8c950879cbf4f0c9a`; test SHA256 `044b895f1a04b69437754df5d45642d1433ed73e1a62ec62ad0bb8382dc1f089`.

Schema: `{schema_version:1,provenance,units,icons}`. Each unit row has `icon_type`, `asset`, `source_asset`, `size`, `radius_adjust`, `draw_order`, `source_unit`, `status`, and optional `derived_from`. `asset` names a deduplicated key in icons; `source_asset` preserves the exact original icon-relative filename even if identical bytes share another canonical key. Each icon has original PNG data_url, SHA256, byte count, dimensions, source_paths, white_alpha and has_transparency.

Source inventory: **2,029 unit mappings**, **1,959 resolved PNG mappings**, **70 explicit asset:null mappings**, **672 referenced source PNG paths**, **670 deduplicated embedded PNG byte sequences**, **3,285,851 source PNG bytes**, and **979 hashed source files**. Source HEAD, read from filesystem metadata, is `df5240b19a739b36184cd9e402d21d0d074dabed`. Full source-file hashes bind actual working-tree inputs; provenance explicitly does not claim a pristine source tree.

Examples: armflea -> bot_t1_flea.png; corak -> bot_t1_raid_0.7.png; leggob -> bot_t1_skirmish.png; armcomlvl9 -> armcom icon; legcomlvl9 and legdecomlvl9 -> explicit inherited legcomlvl4 icon; armflea_scav -> supplied inverted/bot_t1_flea.png. No role-based replacement symbols are invented.

## Source rules and limitations

The exporter lexes data without executing Lua. It parses literal tables, safe numeric expressions, finite numeric/key-list generators, source include aliases and static copied templates. Irrelevant Spring/mod-option expressions remain opaque. A dynamic/non-string icon override is refused. Included EvoCom variants retain explicit parent icon overrides, and source cosmetic/lootbox/boss generators are resolved. There are no unparsed unit generators in the frozen source snapshot.

`alldefs_post.lua` defaults absent/false icontype to unit name; explicit strings are honored. The exporter validates the default rule and requires the icontypes postprocessing tail to match audited token semantics. That tail computes drawOrder from raw unit definitions and generates each `_scav` icon using the actual inverted PNG. The suffix loop copies size/drawOrder, **not radiusadjust**. Source zero size remains zero: Lua treats zero as truthy, including in `params.size or 1`. `raptor_antinuke` intentionally has size 0; renderers must not replace it with `size || 1`.

Thirteen icon-named namespace fallbacks are listed explicitly in provenance because their authored icontypes exist without a parsed current UnitDef: chip, cor_hat_hornet, cor_hat_ptaq, leghastatus, leghastatusalt, legjim, legoptio, legpontus, legsco, legstingray, legtriarius, legtriariusalt and legvelite. They retain the authored default-name PNG mapping and unspecified draw order rather than claiming a parsed runtime unit. Conditional scav variants are included as an icon lookup namespace; inclusion is not evidence that a game enabled them.

Missing authored icon types remain asset:null, including debug/cosmetic/satellite and some early decoy variants. The source default icon has size/radiusadjust/drawOrder but **no bitmap**; the exporter does not guess the engine's built-in fallback art. A known bitmap that is missing, malformed, outside icons/ or traverses outside the source tree is an error. Undeclared mod-option/tweak changes to effective icontype are outside this fixed source export.

## Original art and attribution

All data URLs encode untouched source PNG bytes. PNG signature/chunks/CRCs and bounded decompressed pixels are validated; RGBA, gray-alpha, indexed and Adam7 source forms are supported. Decoding is analysis only: no resizing, recoloring, cropping, recompression or PNG edits occur. The full source `license_icons.txt` notice and its SHA256 are embedded, and LICENSE.md is separately hashed. The notice names IceXuick/Floris/PtaQ and says “all rights reserved (CC BY NC ND)”; the exporter assigns no new license or version.

All **670** embedded images have transparency and nonwhite visible pixels; none is a pure white-alpha glyph. Thus a simple source-in silhouette tint would discard dark detail. Root's original-RGB multiply plus destination-in approach is a separate renderer choice; this exporter preserves the originals. Attribution/provenance must remain available when root prunes the replay payload to referenced definitions/assets.

## Validation and regeneration

```powershell
python -B -m unittest discover -s tools -p test_export_replay_icons.py
python -B tools/export-replay-icons.py --check
```

First tests observed expected missing-exporter RED. Final **8/8 synthetic tests pass**: default/override/scav behavior and radius semantics; deduplicated exact bytes and source hashes; source immutability/reproducibility; traversal/missing/bad PNG/CRC refusal; unknown postprocessing/dynamic overrides refused; included generator inheritance; zero size/bitmap-free engine default/Adam7; two-stage keyed boss generation; CLI prohibition on writing into the BAR source tree. Real source `--check` also passed byte-for-byte against the frozen bundle. Read-only trailing-whitespace checks pass.

Regeneration without --check writes only the requested external output (default is this repository's bar-icons.json). The CLI refuses output inside the read-only BAR source tree. No timestamp or absolute source checkout path enters the bundle. The exporter launches no Git process; source commit is explicit or read directly from HEAD/ref metadata. One unintended helper `git --version` check printed the installed binary version only; it did not access a repository or change files.

Root reported successful shared Rust compilation and two selected-asset tests during integration. Those are root receipts, not proof of visible viewport behavior. Remaining root gates: final build against this exact frozen hash, refresh presentation into new directories, inspect mixed Armada/Cortex/Legion icons and unknown contacts, verify source detail/team tint at zoom levels, and preserve legal actor knowledge when revealing unit identities. Helper made no viewport/app changes or UI qualification claim.
