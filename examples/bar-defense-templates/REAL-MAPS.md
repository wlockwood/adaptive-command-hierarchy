# Supreme Isthmus and All That Glitters

These are the two user-selected real-map studies. Supreme Isthmus tests a diagonal land neck bounded by water. All That Glitters tests an elevated shelf with both an open plateau approach and an approach from the lower plain through a ramp. The [main experiment guide](README.md) explains costs, fitness, outputs and the build command.

| Input | Source archive | Selected metal | Geometry |
| --- | --- | --- | --- |
| Supreme Isthmus | `supreme_isthmus_v2.1.sd7` | Three real patches, approximately 4.305, 4.29846 and 4.305 metal/s | 4096-square crop at (4096,4096); southwest-to-northeast approach; diagonal defense lines |
| All That Glitters | `all_that_glitters_v3.0.sd7` | Two real patches, approximately 1.8368 metal/s each | 4096-square crop at (0,1536); elevated deposits around height 395–397, lower approach around 180–185 |

Both preserve the archive's full height/metal grid resolution and project weapon gravity/extractor radius to the map. Supreme uses gravity 100 and radius 90; Glitters uses gravity 80 and radius 50. Heights are game world units. Source-slope movement masks, omitted features and unexecuted map gadgets remain explicit approximations; this is not a native Recoil parity claim.

Mapinfo override scripts are accepted only with the checked-in exact-hash reviews and declared neutral/default options. Changed scripts, unreviewed overrides and options that enable unsupported transformations are refused. No arbitrary map Lua is executed. The source report retains the archive, SMF, mapinfo, override and map-options identities.

From the repository root, after building `ach-defense-template`, choose fresh directory names for every output below. The commands require the installed archives, 7-Zip and sibling BAR/Recoil sources described in the main guide.

## Supreme Isthmus

```powershell
python tools/defense_template_archive.py --archive "C:/Program Files/Beyond-All-Reason/data/maps/supreme_isthmus_v2.1.sd7" --out runs/my-isthmus-source --x 4096 --z 4096 --width 4096 --depth 4096 --catalog examples/bar-defense-templates/inputs/catalog.json --reviewed-overrides examples/bar-defense-templates/supreme-isthmus-overrides.json
python tools/prepare-supreme-isthmus-study.py --source-dir runs/my-isthmus-source --out runs/my-isthmus-cases
python tools/train-defense-templates.py --manifest runs/my-isthmus-cases/manifest.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-isthmus-study --sample-stride 90
```

The dedicated preparation command declares 12 diagonal recipes, including wall counts 4/8/12/24. Building footprints remain aligned to native cardinal facings; the line of centers rotates -45 degrees. Diagonal teeth use 16-unit clear gaps so their axis-aligned footprints do not overlap. Native placement still makes the final legality decision.

## All That Glitters

Prepare the source once, then create the two independent approach studies:

```powershell
python tools/defense_template_archive.py --archive "C:/Program Files/Beyond-All-Reason/data/maps/all_that_glitters_v3.0.sd7" --out runs/my-glitters-source --x 0 --z 1536 --width 4096 --depth 4096 --catalog examples/bar-defense-templates/inputs/catalog.json --reviewed-overrides examples/bar-defense-templates/all-that-glitters-overrides.json
python tools/prepare-defense-template-transfer.py --map runs/my-glitters-source/map.json --catalog runs/my-glitters-source/catalog.json --cases examples/bar-defense-templates/all-that-glitters-cases.json --out runs/my-glitters-open-cases --allow-archive-approximation
python tools/prepare-defense-template-transfer.py --map runs/my-glitters-source/map.json --catalog runs/my-glitters-source/catalog.json --cases examples/bar-defense-templates/all-that-glitters-lower-plain-cases.json --out runs/my-glitters-uphill-cases --allow-archive-approximation --template-base-rotation 180
python tools/train-defense-templates.py --manifest runs/my-glitters-open-cases/manifest.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-glitters-open-study --sample-stride 90
python tools/train-defense-templates.py --manifest runs/my-glitters-uphill-cases/manifest.json --executable runs/ach-809/target/release/ach-defense-template.exe --out runs/my-glitters-uphill-study --sample-stride 90
```

The plateau approach starts on the western shelf. The uphill approach starts on the eastern plain and uses the real southern ramp; its templates rotate 180 degrees and defenses face east. The protected deposits remain the same. Keep these approach results separate when interpreting terrain effects.

## Attacker qualification and limits

Each study attempts at most 24 evaluations: 12 templates across the two missions, one Pawn wave and one seed. These real-map cases use a five-minute simulated horizon so the declared raiders can approach and threaten dispersed extractors. They are newly exposed development studies; none is sealed evaluation or evidence for a production champion.

The real-map cases opt into a versioned attacker with body-clear public-terrain waypoints and short local move orders. Extractor raids visit the public deposit sites in sequence; only legal sightings and witnessed deaths determine whether a known extractor has been cleared. The policy keeps normal collision, turning, speed, sensing and weapon mechanics. Its steering is conservative and can reduce approach speed; these experiments do not represent a competitive BAR attacker. Legacy synthetic controls retain their original attacker.

Earlier All That Glitters controls exposed both a native routing/body-clearance mismatch and attackers stopping at a destroyed extractor's wreck. Those recordings remain in the research record. The adapter addresses them inside the new evaluator; it does not patch MiniBAR or change existing ACH behavior. Route errors, unresolved crossings and detected transit stalls still exclude a result from ranking. Transit diagnostics reset when a raid changes site or enters a firing phase; entering the denial region is already a breakthrough, even if that attacker later stops.

Inspect a result with `tools/inspect-defense-template.py` using its matching `.input.json` and `.result.json`. The inspector embeds its terrain and metal data, so the resulting HTML can be viewed without the installed map archive. Read [measured results and retained failures](../../design-docs/ACH-Defense-Templates-Results.md) before extending a run.
