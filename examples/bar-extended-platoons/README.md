# Extended platoon curriculum (ACH-1022)

Frozen inputs prepared before any new episode. No model competence or feasibility is claimed by this archive.

| Partition | Scenarios | Seeds | Cells | Purpose |
|---|---:|---|---:|---|
| `train` (T3) | 8 Raid | 307, 311 | 16 | Training fitness |
| `development` (D3) | 4 Raid, 1 Defend, 1 Withdraw | 313, 317 | 12 | Search fitness, selection and physical-goal guards |
| `evaluation` (E3) | 6 Raid, 1 Defend, 1 Withdraw | 401, 409 | 16 | Untouched final assessment |

The 28 optimization cells stay below the 48-cell pilot budget. E3 must never enter preflight, training, model selection, feasibility probes, or debugging. Execute E3 once only after final selection and separate authorization. Its family combinations and physical layouts differ from T3/D3 and previous frozen input identities. Numeric seeds 401/409 were used by historical R2; new physical identities are the separation here, so full seed independence from R2 is not claimed.

Every roster uses the byte-preserved real catalog. The flat 3072 by 1536 map, sensors, missions, deadlines, physical goals and execution options come from the preserved source archive. Raid targets and Defend assets retain their actual named mission bindings. Scouts obtain target knowledge through ordinary sight, with no contact injection or inflated sensor range. Target position differs from the mission-region center.

The new inputs vary rocket majorities, slow guard/artillery support, wide and tight spawn layouts, head-on and side approaches, actual opposing strength, currently visible contacts, and hidden forward/flanking contacts. Actual mobile combat HP ratios span 0.792 to 2.049; two exposed cases have nominal arrival spreads above 25 seconds. These are input measurements, excluding scouts and factories from combat strength. Contact memory is produced by native LOS transitions; static design cannot promise that a replay will contain a remembered contact.

[split-manifest.json](split-manifest.json) records every scenario, seed, source hash, real-unit role/stat reference, identity hash, initial LOS classification, arrival spread, strength ratio and minimum spawn spacing. All failures must remain in subsequent reports. Do not drop cases, change seeds, edit physical goals or replace a failed preflight case after observing results.

To reproduce inputs into a new directory from the repository root:

```powershell
python tools/prepare-extended-platoon-curriculum.py --out "$env:TEMP/ach-extended-reproduction"
python -m unittest discover -s tools -p test_prepare_extended_platoon_curriculum.py -v
```

The generator refuses an existing output directory and rejects changed source bytes. It requires only the generator and `examples/bar-diverse-platoon-sources`; it never reads ignored run directories, historical assessments, policies or outcomes. Tests verify that isolated layout and exact regeneration. Native feasibility and training belong to the experiment, not this input-generation step.
