# ACH external storage audit

Date: November 12, 2026. Original inventory below, followed by the approved
implementation scope. Destination: `E:\ach`, initially an empty NTFS directory.
The user approved all non-code data, including versioned models, examples and
test datasets. Main source code, Git and authored project documentation stay D:.

## Inventory

The scan did not follow directory reparse points into other workspaces.

| Source | Files | Logical size | Estimated allocated size | Reparse points |
| --- | ---: | ---: | ---: | ---: |
| `runs` | 997,695 | 153.908 GiB | 151.312 GiB | 10 |
| `target` | 62,867 | 90.903 GiB | 91.053 GiB | 2 |

Allocated estimates use native compressed/sparse sizes and 4-KiB allocation
rounding for ordinary files. Metadata overhead, hard-link duplication and
concurrent writes mean this is not an exact destination allocation forecast.
An earlier naive scan followed junctions into MiniBAR and overcounted data;
its totals are not migration totals.

E: has approximately 237 GiB free. Copying the current allocation unchanged
would not fit, even before reserving training capacity and the 10 GiB free-disk
floor. Destination NTFS compression needs a measured preflight. Network-transfer
compression is not filesystem compression. Source bytes must remain available
until copied bytes and destination headroom have been verified.

There are 24 versioned reference model files and four ignored generated model
files (35,389 bytes). There are 800 tracked example files and 63 tracked
experiment-definition files. The approved boundary moves reference models,
examples, test fixtures and experiment/qualification bundles to E:, including
their accompanying helper scripts and READMEs. Main code, authored documentation,
patches, Git metadata and source-editing control state stay in the checkout.

## Recommended organization

| Directory under `E:\ach` | Purpose |
| --- | --- |
| `runs` | Complete training, simulation, verification and research bundles |
| `profiles` | Prepared launch profiles and their frozen dependencies |
| `models` | Versioned reference models and generated/exported policies |
| `inputs` | Examples, fixtures, experiments, qualification and viewer data |
| `builds` | Verified frozen binaries, source snapshots and build receipts |
| `history` | Explicitly archived campaigns and their indexes |
| `cache` | Cargo/Python/test caches, separated by workspace or build |
| `migration` | Inventories, path maps, copy/hash receipts and rollback state |

Existing run bundles should move intact, preserving all internal relative
relationships and file contents. Do not split their checkpoints, frozen sources,
binaries, inputs, ledgers or receipts across these categories. The cleaner
categories apply to new work and already-independent assets.

The root Cargo target contains historical diagnostics as well as rebuildable
objects. Moving it does not authorize deleting that data. Existing junctions
into MiniBAR must remain links; do not migrate the other workspace through them.

## Path and cutover constraints

Native checkpoint fingerprints include canonical input paths. A junction from
the old D: path to E: does not retain canonical D: identity. Python entry-point
comparisons and retention's reparse protection also make a links-only strategy
insufficient. Rewriting all old JSON paths would change frozen bytes and pins.

The recommended approach uses native E: paths for new work, selected compatibility
links for historical readers and source links, and newly prepared E: launch
profiles. Preserve historical metadata unchanged. Do not silently resume or
requalify closed historical contracts after relocation. Any requested exact
continuation needs a separate explicit identity/portability assessment.

A migration should inventory first, copy with links/sparse/compression handling,
verify contents and metadata, check for changed or locked source files, and only
then cut over and reclaim verified source copies. It needs durable progress and
rollback receipts for interruption during a million-file transfer. Native
processes/builds must not be terminated to force cutover. Cargo was observed
running during inventory, although the two root target locks were free.

Before completion, validate documentation access, default output locations,
Cargo's target path, retention behavior and freshly pinned training profiles on
E:. A read-only training preflight must report capacity for the destination
volume. No training episodes are authorized merely by this storage migration.

## Implementation and local compatibility

`tools/ach_data_migration.py` records inventories, per-entry SHA-256 hashes,
NTFS named-stream hashes and cutover phases in SQLite/JSON receipts under
`E:\ach\migration`. Copying preserves external junctions without traversing
them; only verified originals are retired. The copy stage stops at a 16 GiB
destination free-space floor. Source changes, active known workflow locks or
destination corruption stop cutover and preserve remaining originals.

Directory junctions preserve the checkout's Git view of versioned datasets.
Isolated data files in mixed code directories use file symlinks: Git may show
local type changes for `crates/ach-core/tests/energy-quotes.json` and
`tools/pressure_normalizer/model-v1.json`. Their index entries and stored blobs
remain unchanged. Do not stage those local compatibility links.

The local `.ach-storage.json` and `E:\ach\storage.json` use schema 1 with
absolute `code_root` and `data_root`. `.cargo/config.toml` selects the E: Cargo
target. These machine-specific checkout files are ignored; no global settings
change. Source-side tools retain an unconfigured checkout fallback for other
machines. New native E: training profiles are
`E:/ach/profiles/resilient-training-ready-20261112-v5/profile.json` for overnight
work and `E:/ach/profiles/resilient-training-72h-ready-20261112-v1/profile.json`
for three days. Both use the proven trainer and matching calibration. The
three-day package declares a larger work supply and 40 GiB output allowance
within the same hard duration, using the additional E: headroom.

## Completed relocation

All twenty mappings are complete. The sealed receipt is
`E:/ach/migration/20261112-relocation-summary.json`; per-entry hashes, stream
hashes and retirement flags remain in the three journal inventories alongside it.

| Measure | Verified result |
| --- | ---: |
| Files relocated | 1,061,849 |
| Logical bytes relocated | 262,934,534,463 (244.877 GiB) |
| Source backups remaining | 0 |
| Free space on D: at closure | 252.3 GiB |
| Free space on E: at closure | 139.0 GiB |

NTFS compression reduced destination allocation while retaining original file
contents. Historical runs, contracts, accounting and checkpoint bytes were not
rewritten. Native E: profiles were prepared separately. All original paths
resolve through their checked compatibility links; code, Git, authored project
docs and editor/source settings remain on D:.

Final checks passed: 38 storage tests (22 migration, six read-ahead and ten path),
32 resilient-controller tests, the relocated archive's 733 member checks,
78 pressure tests and 51 guard-boundary tests. Cargo metadata selects the E:
target. Both profiles have successful preparation/preflight evidence; storage
migration started no training episodes.
