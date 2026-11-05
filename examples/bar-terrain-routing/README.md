# Fresh terrain routing constructions

Generate a new portable bundle from the existing qualified 43-unit BAR catalog:

```powershell
python tools/prepare-terrain-routing.py --out runs/terrain-routing-sample
python -m unittest discover -s tools -p test_prepare_terrain_routing.py
```

The default creates eight small cases: four train and four development. Each
partition covers a threatened choke with an exterior bypass, friendly static
factory obstruction, rough slope approach, and flat control. Every case contests
one named factory: side 0 raids it, side 1 defends it. A physical source-backed
forward radar discloses the target; global sight/radar grants are zero. Actual
contact identity and firing still require runtime sensor evidence.
The choke includes a second physical friendly radar within source sight distance
of the front defender on the same lowland side, so disclosure does not depend on
injecting enemy definitions or granting omniscient sensing.

Use an unused output directory. Existing examples, source catalogs, and prior
runs are never overwritten. This command constructs files only; it does not
launch training or claim that either bot can win the resulting battle.

```powershell
python tools/prepare-terrain-routing.py --out runs/terrain-routing-wide --seed 1082 --cases 16 --min-units 1 --max-units 256
python tools/prepare-terrain-routing.py --out runs/terrain-routing-safer --navigation safer
```

Size bounds support 1 through 512 mobile units **per side**. A deterministic
sequence samples logarithmic size bands, so the eight-case default is a bounded
constructor sample, not coverage of hundreds of units. Factions and combat
definitions come from `tools/fixtures/faction-pools-v1.json`. Equal sampled counts
do not imply equal resource value; the manifest records actual source values.
The rough approach deliberately selects Legion and includes its source TBOT3
all-terrain railgun unit. That intervention is explicitly a class-admission
diagnostic, never faction-general teaching evidence.

`--families threatened_choke own_structure` selects a subset. A `--config` JSON
object accepts `seed`, `cases`, `min_units`, `max_units`, `families`, and
`navigation`; explicit CLI arguments override it. For example:

```json
{"seed":1082,"cases":8,"min_units":1,"max_units":32,"navigation":"off"}
```

Train topology has one separator; development has two staggered separators with
the exterior bypass on the opposite side. Friendly obstructions likewise change
from one body to two staggered bodies. The partitions therefore differ in
topology ancestry rather than only random seed. Flat controls necessarily retain
trivial topology. Both partitions are exposed development data, not a held-out
generalization or E3 evaluation.

The bundle copies catalog, faction provenance, and movement profiles unchanged.
Slope masks use the pinned corner-gradient movement helper. Fixed factories and
radars are listed separately from mobile forces. Friendly obstruction factories
remain stationary and receive no construction assignment. Finite starting energy
and matching storage cover the conservative full-horizon captured weapon shot
allowance, with no economic income. Physical deployment is separated from cliff
cells and the named asset, with body-clear grid approach diagnostics in the tests.
These diagnostics do not establish native firing positions or runtime routes.

The manifest predeclares acceptance before any native run: compare the same case
with omitted/off navigation against side 0 `safer`, report the named goal result,
losses, completion time, accepted/rejected actions, candidate/waypoint/blocker
facts, geometry work and native wall time. The safer variant changes only the
side 0 configuration field. A raid requires destruction of the named asset;
intermediate arrival or both sides sitting still cannot be joint success. Retain
timeouts and regressions without assigning positive teaching labels. Native
contact identification, threat coverage, deadline feasibility, default hash
parity, and navigation benefit remain to be qualified by a separately declared
finite native matrix. Authored terrain and binary slope masks do not claim BAR
engine terrain, continuous movement speed, or elevation-dependent fire parity.
