# ACH-1317 two-front Operations delivery fixtures

Each family contains one opening scenario, a matching map, and two arm
descriptors that bind the same scenario hash. The fixed opponent uses scripted
Operations with a two-Peewee, Warrior, and Flea production program. Both arms
retain the family-specific positions, build order, release gates, opening stocks,
and 9,000-tick horizon.

| Split | Family | Prospective objective |
| --- | --- | --- |
| Development | East extractor | Reinforce the forward extractor on the east approach while a scout identifies the opposing factory. |
| Development | North factory | Reinforce the factory on the north approach under the economy-first assignment. |
| Development | Radar screen | Observe real opposing activity and the enemy factory on radar while the combat screen stays outside side-0 sight. |
| Development | Late recon | Gate own scout production to tick 8,200. The catalog estimate puts legal sight at 8,559 and the earliest useful contribution end at 9,487. |
| Transfer | Southern screen | Prioritize the rear extractor on a southerly, offset factory approach. |
| Transfer | Western crossing | Prioritize the factory with a diagonal west approach under the economy-first assignment. |

The four positive scenarios provide one ordinary reserve unit. The prospective
model selects an additional Peewee for Defend and a Warrior for Raid after the
parent poll. Under the listed timing bounds, the defensive reinforcement has
520–816 ticks of reset and travel margin before the projected pressure onset.
The follow-on Raid has 2,148–2,264 ticks remaining after its projected parent poll.
The prospectus records catalog prices, investment headroom, sensor margins and
each case's assumptions, including dispatch, pressure duration, formation travel
and income. Although the enemy scout can identify a target, the actual opposing
dispatch and pressure duration depend on the live match.

The east-extractor timeline is an authored actor-side input. The opening
decision chooses Defend and defers an actionable Raid. A later parent decision
cites a mission report after the reinforcement arrives and contributes. Its
last snapshot retains the factory as a remembered contact and includes an
unidentified radar return. The timeline makes no claim about live policy output.

Development and transfer have separate input directories and independently
authored start pairs, maps, and seeds. They share the same sourced unit catalog,
copied into each split so each scenario resolves its inputs locally. This pack
was authored without running an episode or making outcome-guided adjustments.

The baseline arm is the unmodified scenario. Treatment descriptors retain the
prospective overlay placeholder required by the validator. Native registration
needs a frozen side-0 `operations_policy_per_side` model, an explicit
`observed_capability_delivery` setting, and reviewed capture and build
identities. This pack does not register or run that comparison.

## Validation

From the repository root, run

```powershell
python -I tools/validate_operations_delivery_fixtures.py
```

To regenerate into a clean scratch directory, run the following. The generator
reads the repository's catalog and exposed opening fixtures. Changes in those
inputs can intentionally change the regenerated files.

```powershell
python -I examples/bar-operations-delivery/build_fixtures.py --output <scratch-directory>
python -I tools/validate_operations_delivery_fixtures.py --root <scratch-directory>
```
