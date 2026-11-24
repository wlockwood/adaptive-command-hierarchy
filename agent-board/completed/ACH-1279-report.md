# ACH-1279 report: reproducible profile preparation

Worker: Claude board_1279. Status of delivery: ready for root REVIEW and wiring.
This is source work for future packages. Source tests are not training health,
tactical qualification or permission to start a campaign.

## Files written (new files only)

- `tools/prepare_resilient_profile.py` (sha256 `bb4aeb680160596cae11f159063f198c885713cd0dec180e25c82a3378fa9ea6`)
- `tools/test_prepare_resilient_profile.py` (sha256 `e561e81fce54ff398f956afecbf30d1482b79503eb96e5eef43f7aef787cceac`)
- `agent-board/ACH-1279-cli-hook.patch` (sha256 `b389b56895455b0f0c5e7e17c0e2697af573125993abb2b4d98f7065c46d9d80`)
- this report

`tools/resilient_training.py` was NOT edited. The patch is a unified diff made
against a temporary copy of the file whose sha256 is
`fbee0ec48eaf250e806799e7cca434181d50fc6f7942712050446a16a9596c8e`
(the checkout's file at delivery time; re-hash before applying).

## Preparing a package and launching it are two actions

Preparation (writes a NEW folder, executes nothing, starts nothing):

```powershell
python -B tools/prepare_resilient_profile.py --out E:/ach/profiles/NAME `
  --trainer <build>/bin/ach-train.exe --catalog catalog.json --pools pools.json `
  --actor actor.json --calibration calibration.json --output-parent E:/ach/runs `
  --slots 2 --reserves 4 --workers 32 --iterations 1550 --output-gib 5.5 `
  --hours 10 --hours 72 [--source-root <relocated frozen-source>] [--plan]
```

`--plan` validates everything and writes nothing. With the patch applied the
same tool is `python -B tools/resilient_training.py prepare-profile ...`.
`slots`, `reserves`, `workers`, `iterations` and `output_gib` must be declared
explicitly (no host-dependent defaults); `--hours` is the duration(s) the
declared work supply has to cover. The trainer's `build-receipt.json` is
found at `<trainer>/../../build-receipt.json` unless `--build-receipt` is given.

Launching is a later explicit operator action using the existing launcher on
the new `profile.json` (`launch --profile ... --hours H --check-only`, then the
same without `--check-only`). The report's `launch_is_separate` field lists
these commands; the preparer never runs them.

## What a package contains (same layout and schema as the v5 profile)

`profile.json` (keys `inputs, pins, entry, output_parent, calibration, options,
recipe`; schema unchanged), `frozen/scripts/` (full local helper closure plus
data files), `frozen-source/` (every source row of the build receipt),
`inputs/{catalog,pools,actor,calibration}.json`,
`inputs/build/bin/ach-train.exe`, `inputs/build/build-receipt.json` (paths
rewritten, `copied_from_build_receipt_sha256` recorded), and
`preparation-report.json`. The report lists every file with original path,
copied path, sha256 and size (rewritten receipt flagged), the closure, build
identity, per-duration capacity numbers, the existing checker's verdict, and
warnings (e.g. low free disk, which is a warning because the launcher rechecks
space at launch). The report and `profile.json` are not pinned by each other;
`.preparing` exists only while a package is incomplete, and `profile.json` is
written last, so a killed preparation cannot be launched.

## Refusals (all before any file is created unless noted)

- Existing destination (directory, empty directory or file), missing parent,
  destination inside the tools tree or containing an input.
- Helper closure: transitive imports (including imports inside functions) and
  literal `.py`/`.json` references that exist under `tools/` are frozen. A
  missing seed script, an import that is neither local, standard library nor
  explicitly allowed (`--allow-import`), or a local package import is refused.
- Build: receipt must declare exactly `ach-train.exe` with the supplied
  trainer's hash; each source must be a `frozen-source` path with a safe
  relative remainder, exist (moved sources refused unless `--source-root`
  points at the relocated tree) and match its receipt hash.
- Calibration: all measurement fields (including `max_update_seconds` and
  `fixed_bytes_per_lane`, optional in the launcher) and provenance fields
  (`campaign`, `contract_sha256`, `measured_utc`) must be present, finite and
  positive; `trainer_sha256` must equal the supplied trainer's hash; integer
  `train`, `development`, `workers` must equal the panel sizes and
  `workers // slots` of the profile. There is deliberately no option that
  accepts or derives a timing value.
- Workers not divisible by slots; unknown option names; non-integer/non-finite
  options; output capacity not in (0, 1024] GiB; anything the launcher's
  `settings()` or `capacity_problems()` rejects, for EVERY requested duration
  (work supply, output cap, final window, attempt/stall allowances).
- During/after copying (package removed on refusal): copied bytes differ from the
  planned hash, source changed during or after copying, copy differs from the
  source, unexpected extra files in the package, or the existing
  `profile_report` check reports any non-disk problem for the new profile.

## Validation

All commands ran from `D:\code\BAR\adaptive-command-hierarchy\tools`.

```
python -B -m unittest test_prepare_resilient_profile
Ran 24 tests in 4.386s   OK
```

Tests use only temp directories and synthetic fixtures (fake text "trainer",
fake tools tree, synthetic receipt/calibration), call the real
`resilient_training.profile_report` read-only on the generated profile for 10 h
and 72 h (with `shutil.disk_usage` patched to ample free space), and cover:
missing imports, missing seed helper, local package, allow-list; moved/tampered/
unsafe receipt sources and `--source-root`; mutation before and after copying
and a corrupted copy; existing destination; worker/panel/trainer mismatches and
non-divisible workers; every calibration field missing/zero/negative/bool/NaN;
insufficient work supply (single and multi-duration) and output cap, non-finite
and out-of-range capacity; plan mode writing nothing; reproducibility (equal
copied-file hashes across two preparations) with a legacy profile tree and all
inputs byte-identical (hash maps) afterwards; independence from originals after
preparation; subprocess/`os.system` patched to fail plus an AST check that the
module imports no process or dynamic-import machinery; CLI exit codes.
A read-only test also asserts the real helper closure contains the launcher's
own `script_files()`.

Mutation check (harness kept in the scratchpad, in-memory weakened copies of the
module run against the same test module): removing the copy-hash check, source
re-hash, destination re-hash, unresolved-import refusal, calibration matching,
capacity refusal, existing-destination refusal, receipt hash check or rollback
each makes at least one test fail (9/9 killed; the capacity case first survived
because a second layer caught it, so those tests now assert refusal happens
before `execute`).

Patch checks (temp copies only):

- `git apply --check ACH-1279-cli-hook.patch` on a copy of the current file: OK.
- ACH-1278's `ACH-1278-launcher-hook.patch` applies on the current file, applies
  after mine, and mine applies after it; the combined result parses. Hunks are
  at different places (1278: `launch_profile`; mine: the `launch` subparser
  block and the top of `main()`), so they apply together in either order.
- With the patch, `resilient_training.py --help` lists `prepare-profile`; its
  `--help` and a refusal (nonexistent output parent, exit 1, nothing created)
  worked from a scratch copy. Applying the patch also makes
  `prepare_resilient_profile.py` part of every future frozen helper closure
  (verified on a scratch copy of the tools files); it imports only the standard
  library plus `resilient_training` lazily.

## Not run

No Cargo, native or World run, no trainer or optimizer, no launch or `--check-only`
of any real profile, no preparation against real E: inputs, no real campaign,
PID or existing `runs/`/E: profile read or touched, no repo-wide test discovery,
no 1277 or 1278 test modules, no staging/commit/push. ACH-1277's current work on
`resilient_training*.py` was not examined beyond the file's present bytes.

## Limits and unverified assumptions

- Calibration truth cannot be verified; the preparer checks completeness,
  finiteness, provenance presence, trainer-hash and recipe match only.
- The helper closure is static: imports, and string literals naming existing
  files under `tools/`. Dynamically constructed names are not found; an
  over-inclusive literal match only adds files. `tools/fixtures` is currently a
  link to E:; its file is copied by value and hashed.
- `--allow-import` modules are not frozen. Reading is not locked: a concurrent
  writer can still change a source between the hash and copy, which is detected
  and refused rather than prevented.
- Free disk below the launcher's cap-plus-10-GiB requirement is a warning at
  preparation time (the launcher enforces it at launch).
- The `entry`/path identity relies on resolved absolute paths; a package moved
  afterwards is stale by the launcher's existing rule and must be re-prepared.
- The preparer imports `resilient_training` for `parser`, `settings`,
  `profile_arguments`, `capacity_problems` and `profile_report`; if ACH-1277
  renames or changes them, the preparer must follow. Nothing here was tested
  against ACH-1277 edits made after this delivery.
- Python 3.10+ (`sys.stdlib_module_names`); tested on 3.10.11, Windows.
