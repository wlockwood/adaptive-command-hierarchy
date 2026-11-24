"""ACH-1279: freeze a NEW launchable resilient-training profile from named inputs.

Preparation and launch are separate actions. This tool only COPIES and HASHES
files, validates them against the existing read-only launcher checker, and
writes a brand-new package folder. It never executes a trainer or any helper,
never starts or touches a campaign, never reads or writes an existing profile,
and never measures or estimates timings: the calibration must be a completed,
matching measurement that is supplied as a file.

    python -B tools/prepare_resilient_profile.py --out E:/ach/profiles/NEW \\
        --trainer .../build/bin/ach-train.exe --catalog catalog.json \\
        --pools pools.json --actor actor.json --calibration calibration.json \\
        --output-parent E:/ach/runs --slots 2 --reserves 4 --workers 32 \\
        --iterations 1550 --output-gib 5.5 --hours 10 [--hours 72] [--plan]

Launching is a later, explicit step (``resilient_training.py launch --profile
OUT/profile.json --hours H``); the printed report lists the commands but does
not run them.
"""
from __future__ import annotations

import argparse
import ast
import contextlib
import copy
import datetime as dt
import hashlib
import io
import json
import math
import os
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import frozen_build_receipt
FORMAT = 'ach-resilient-profile-preparation-v1'
MARKER = '.preparing'
REPORT = 'preparation-report.json'
RECEIPT_ARTIFACT = 'ach-train.exe'
FROZEN_SOURCE = 'frozen-source'
BLOCK = 1 << 20
OPTION_INTS = ('slots', 'reserves', 'workers', 'iterations', 'chunk', 'recoveries', 'scheduler_recoveries',
               'final_retries', 'train_cases', 'development_cases', 'final_cases')
OPTION_FLOATS = ('output_gib', 'final_minutes', 'stall_seconds', 'attempt_seconds', 'lease_seconds')
OPTION_STRINGS = ('panel_recipe',)
PANEL_RECIPES = ('procedural', 'contested_balanced')
REQUIRED_OPTIONS = ('slots', 'reserves', 'workers', 'iterations', 'output_gib')
MEASUREMENTS = ('seconds_per_update', 'bytes_per_update', 'startup_seconds', 'final_case_seconds',
                'max_no_progress_seconds', 'max_update_seconds', 'fixed_bytes_per_lane')
PROVENANCE = ('campaign', 'contract_sha256', 'measured_utc')
DISK_PROBLEM = 'insufficient free disk'


class Refusal(ValueError):
    """Preparation refused; nothing usable was produced."""


def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()


def describe(path):
    """Streaming (sha256, size) of one file."""
    digest, size = hashlib.sha256(), 0
    with open(path, 'rb') as stream:
        for block in iter(lambda: stream.read(BLOCK), b''):
            digest.update(block)
            size += len(block)
    return digest.hexdigest(), size


def raw_json(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False)+'\n').encode()


def _copy_file(source, destination):
    """Copy to a NEW file and return the sha256 of the bytes actually read."""
    digest = hashlib.sha256()
    Path(destination).parent.mkdir(parents=True, exist_ok=True)
    with open(source, 'rb') as reader, open(destination, 'xb') as writer:
        for block in iter(lambda: reader.read(BLOCK), b''):
            digest.update(block)
            writer.write(block)
        writer.flush()
        os.fsync(writer.fileno())
    return digest.hexdigest()


def load_launcher():
    """The existing launcher module, imported only for its read-only checkers."""
    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    import resilient_training
    return resilient_training


# --- local helper dependency closure -----------------------------------------------------------

def stdlib_names():
    names = getattr(sys, 'stdlib_module_names', None)
    if names is None:
        raise Refusal('Python 3.10+ is required to tell standard-library imports from missing helpers')
    return set(names)|{'__future__'}


def read_seed_scripts(tools):
    path = tools/'resilient_training.py'
    if not path.is_file():
        raise Refusal('launcher source is missing: '+str(path))
    for node in ast.parse(path.read_text(encoding='utf-8-sig')).body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == 'SCRIPTS' for t in node.targets):
            try:
                names = ast.literal_eval(node.value)
            except ValueError as error:
                raise Refusal('launcher SCRIPTS is not a literal tuple') from error
            if not names or not all(isinstance(n, str) for n in names):
                raise Refusal('launcher SCRIPTS is empty or malformed')
            return list(names)
    raise Refusal('launcher declares no SCRIPTS seed list')


def inside(path, base):
    try:
        path.resolve().relative_to(base.resolve())
        return True
    except ValueError:
        return False


def scan_script(path, tools, stdlib, allowed):
    """Return (script names, data names, unresolved imports) for one helper source."""
    scripts, data, unresolved = set(), set(), []
    tree = ast.parse(path.read_text(encoding='utf-8-sig'), filename=str(path))
    for node in ast.walk(tree):
        modules = []
        if isinstance(node, ast.Import):
            modules = [part.name for part in node.names]
        elif isinstance(node, ast.ImportFrom):
            modules = [node.module] if node.module else [part.name for part in node.names]
        for module in modules:
            top = module.split('.')[0]
            if (tools/(top+'.py')).is_file():
                scripts.add(top+'.py')
            elif (tools/top).is_dir():
                unresolved.append(f'{path.name}: local package import {module!r} is not supported')
            elif top not in stdlib and top not in allowed:
                unresolved.append(f'{path.name}: unresolved import {module!r}')
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            text = node.value
            if len(text) < 240 and '\n' not in text and text.endswith(('.py', '.json')):
                candidate = tools/text
                # Lexical containment: tools/fixtures may be a compatibility link to the data root.
                lexical = Path(os.path.normpath(candidate))
                try:
                    relative = lexical.relative_to(Path(os.path.normpath(tools))).as_posix()
                    present = candidate.is_file()
                except (OSError, ValueError):
                    present = False
                if present:
                    (scripts if relative.endswith('.py') else data).add(relative)
    return scripts, data, unresolved


def closure(tools, allowed=()):
    """Transitive local Python imports plus literal ``.py``/``.json`` references under ``tools``."""
    tools, stdlib = Path(tools).resolve(), stdlib_names()
    seeds = read_seed_scripts(tools)
    pending, found, data, unresolved = list(seeds), set(), set(), []
    while pending:
        name = pending.pop()
        if name in found:
            continue
        path = tools/name
        if not path.is_file():
            raise Refusal('helper source is missing: '+name)
        found.add(name)
        more, files, bad = scan_script(path, tools, stdlib, set(allowed))
        pending.extend(more-found)
        data|=files
        unresolved+=bad
    if unresolved:
        raise Refusal('incomplete helper dependency closure: '+'; '.join(sorted(set(unresolved))))
    if 'resilient_training.py' not in found:
        raise Refusal('launcher entry resilient_training.py is not part of the closure')
    return dict(seeds=seeds, scripts=sorted(found), data=sorted(data))


# --- validation --------------------------------------------------------------------------------

def is_number(value):
    return type(value) in (int, float) and math.isfinite(value)


def normalise_options(options):
    """Validate declared options; returns a JSON-able dict for ``profile['options']``."""
    options = dict(options)
    unknown = sorted(set(options)-set(OPTION_INTS)-set(OPTION_FLOATS)-set(OPTION_STRINGS))
    if unknown:
        raise Refusal('unsupported profile option(s): '+', '.join(unknown))
    missing = [name for name in REQUIRED_OPTIONS if name not in options]
    if missing:
        raise Refusal('declare explicitly: '+', '.join(missing))
    for name, value in options.items():
        if name in OPTION_INTS and type(value) is not int:
            raise Refusal('option '+name+' must be an integer')
        if name in OPTION_FLOATS and not is_number(value):
            raise Refusal('option '+name+' must be a finite number')
        if name == 'panel_recipe' and (not isinstance(value, str) or value not in PANEL_RECIPES):
            raise Refusal('option panel_recipe must be one of '+', '.join(PANEL_RECIPES))
    if options['workers'] % options['slots']:
        raise Refusal('worker allocation is ambiguous: workers must divide evenly across slots')
    return options


def validate_calibration(measurement, trainer_sha, controls_recipe):
    """Refuse incomplete or non-matching calibrations; never produce numbers."""
    if not isinstance(measurement, dict):
        raise Refusal('calibration must be a JSON object')
    absent = [k for k in ('trainer_sha256', 'train', 'development', 'workers')+MEASUREMENTS if k not in measurement]
    if absent:
        raise Refusal('incomplete calibration, missing: '+', '.join(absent))
    for key in PROVENANCE:
        if not isinstance(measurement.get(key), str) or not measurement[key].strip():
            raise Refusal('calibration lacks provenance of a completed measurement: '+key)
    if len(measurement['contract_sha256']) != 64 or set(measurement['contract_sha256']) - set('0123456789abcdef'):
        raise Refusal('calibration contract_sha256 is not a sha256 digest')
    for key in MEASUREMENTS:
        if not is_number(measurement[key]) or measurement[key] <= 0:
            raise Refusal('calibration has invalid measurement: '+key)
    if measurement['trainer_sha256'] != trainer_sha:
        raise Refusal('calibration was measured on a different trainer than the supplied one')
    for key in ('train', 'development', 'workers'):
        value = controls_recipe[key]
        if type(measurement[key]) is not int or measurement[key] != value:
            raise Refusal(f'worker/panel mismatch: calibration {key}={measurement[key]!r}, '
                          f'profile declares {value!r}')
    cal_recipe = measurement.get('panel_recipe') or 'procedural'
    prof_recipe = controls_recipe.get('panel_recipe') or 'procedural'
    if not isinstance(cal_recipe, str) or cal_recipe != prof_recipe:
        raise Refusal(f'worker/panel mismatch: calibration panel_recipe={cal_recipe!r}, '
                      f'profile declares {prof_recipe!r}')


def capacity_rows(launcher, profile, trainer_sha, hours_list, now=None):
    """Per requested duration: authoritative launcher problems plus informational supply numbers."""
    rows = []
    for hours in hours_list:
        sink = io.StringIO()
        try:
            with contextlib.redirect_stderr(sink):
                arguments = launcher.parser().parse_args(
                    launcher.profile_arguments(profile, hours, 'unused-read-only-output'))
        except SystemExit as error:
            raise Refusal('launcher rejects the declared options: '+sink.getvalue().strip()[-300:]) from error
        controls = launcher.settings(arguments, now=now)
        count = controls['slots']+controls['reserves']
        cap = int(arguments.output_gib*2**30)
        recipe = dict(trainer_sha256=trainer_sha, train=controls['train_cases'],
                      development=controls['development_cases'], workers=controls['workers_per_lane'])
        if controls['panel_recipe'] != 'procedural':
            recipe['panel_recipe'] = controls['panel_recipe']
        duration = hours*3600-controls['final_minutes']*60
        problems = launcher.capacity_problems(recipe, profile['calibration'],
            iterations=controls['iterations'], lanes=count, slots=controls['slots'], duration=duration,
            cap=cap, final_cases=controls['final_cases'], final_seconds=controls['final_minutes']*60,
            final_retries=controls['final_retries'], attempt_seconds=controls['attempt_seconds'],
            stall_seconds=controls['stall_seconds'], chunk=controls['chunk'])
        m = profile['calibration']
        work = count*(m['startup_seconds']+controls['iterations']*m['seconds_per_update'])/controls['slots']
        output = count*(m.get('fixed_bytes_per_lane', 0)
                        +controls['iterations']*max(128*1024, m['bytes_per_update']*2))
        rows.append(dict(hours=hours, training_window_seconds=duration, projected_work_seconds=work,
            required_work_seconds=duration*1.25, max_hours_supported=(work/1.25+controls['final_minutes']*60)/3600,
            projected_output_bytes=output, cap_bytes=cap, lanes=count, workers_per_lane=controls['workers_per_lane'],
            problems=problems, note='numbers are informational; the launcher check is authoritative'))
        if problems:
            raise Refusal(f'profile cannot be launched for {hours} h: '+'; '.join(problems))
    return rows


# --- plan --------------------------------------------------------------------------------------

def item(role, source, dest, sha, size, original=None, content=None):
    return dict(role=role, source=source, dest=dest, sha256=sha, bytes=size,
                original=str(original if original is not None else source), content=content)


def read_input(path, label):
    path = Path(path)
    try:
        path = path.resolve(strict=True)
    except OSError as error:
        raise Refusal(label+' is missing: '+str(path)) from error
    if not path.is_file():
        raise Refusal(label+' is not a file: '+str(path))
    return path


def read_json_input(path, label):
    data = read_input(path, label).read_bytes()
    try:
        value = json.loads(data.decode('utf-8-sig'))
    except ValueError as error:
        raise Refusal(label+' is not valid JSON') from error
    return data, value


def plan_build(trainer, receipt_path, source_root, out):
    data, raw_receipt = read_json_input(receipt_path, 'build receipt')
    trainer_sha, trainer_size = describe(trainer)
    try:
        receipt, _ = frozen_build_receipt.normalize_receipt(
            raw_receipt,
            receipt_path,
            trainer_sha,
            source_root=source_root,
            strict_artifacts=True,
        )
    except ValueError as error:
        raise Refusal(str(error)) from error
    if not isinstance(receipt.get('build_identity'), dict) or not receipt['build_identity']:
        raise Refusal('build receipt has no build identity')
    rows = receipt.get('sources')
    if not isinstance(rows, list) or not rows:
        raise Refusal('build receipt lists no sources')
    items, seen, new_rows = [], set(), []
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get('path'), str) or not isinstance(row.get('sha256'), str):
            raise Refusal('build receipt source row is malformed')
        parts = Path(row['path']).parts
        if FROZEN_SOURCE not in parts:
            raise Refusal('build source is not a frozen copy: '+row['path'])
        relative = parts[parts.index(FROZEN_SOURCE)+1:]
        if not relative or any(p in ('..', '.') or Path(p).is_absolute() or ':' in p for p in relative):
            raise Refusal('build source path is not a safe relative path: '+row['path'])
        if relative in seen:
            raise Refusal('build receipt repeats a source: '+row['path'])
        seen.add(relative)
        source = (source_root.joinpath(*relative) if source_root else Path(row['path']))
        if not source.is_file():
            raise Refusal('build source is missing (moved or deleted?): '+str(source)
                          +('' if source_root else '; supply --source-root if the frozen-source tree was relocated'))
        sha, size = describe(source)
        if sha != row['sha256']:
            raise Refusal('build source differs from its receipt: '+str(source))
        destination = out/FROZEN_SOURCE/Path(*relative)
        items.append(item('build-source', source.resolve(), destination, sha, size, original=row['path']))
        new_rows.append(dict(row, path=str(destination)))
    trainer_dest = out/'inputs/build/bin'/RECEIPT_ARTIFACT
    items.append(item('trainer', trainer, trainer_dest, trainer_sha, trainer_size))
    new = copy.deepcopy(receipt)
    new['sources'] = new_rows
    new['artifacts'][RECEIPT_ARTIFACT]['path'] = str(trainer_dest)
    new['copied_from_build_receipt_sha256'] = sha_bytes(data)
    content = raw_json(new)
    items.append(item('build-receipt', None, out/'inputs/build/build-receipt.json', sha_bytes(content),
                      len(content), original=receipt_path, content=content))
    return items, dict(receipt=str(receipt_path), receipt_sha256=sha_bytes(data), source_count=len(rows),
                       source_root=str(source_root) if source_root else None,
                       build_identity=receipt['build_identity'], trainer_sha256=trainer_sha)


def build_plan(*, out, trainer, catalog, pools, actor, calibration, output_parent, options, hours,
               build_receipt=None, source_root=None, tools_dir=None, allowed_imports=()):
    tools = Path(tools_dir).resolve() if tools_dir else HERE
    out = Path(out).absolute()
    if os.path.lexists(out):
        raise Refusal('prepare requires a NEW output directory: '+str(out))
    if not out.parent.is_dir():
        raise Refusal('output parent directory does not exist: '+str(out.parent))
    out = out.parent.resolve()/out.name
    if inside(out, tools):
        raise Refusal('output must not be inside the tools directory')
    options = normalise_options(options)
    hours_list = [hours] if is_number(hours) else list(hours)
    if not hours_list or not all(is_number(h) for h in hours_list):
        raise Refusal('declare the requested duration(s) in hours')
    parent = Path(output_parent)
    if not parent.is_absolute():
        raise Refusal('output parent must be an absolute path')
    if inside(parent, out):
        raise Refusal('campaign output parent must not be inside the profile package')
    trainer = read_input(trainer, 'trainer')
    if trainer.name != RECEIPT_ARTIFACT:
        raise Refusal('trainer must be named '+RECEIPT_ARTIFACT)
    receipt_path = frozen_build_receipt.locate_receipt(trainer, build_receipt)
    if source_root is not None:
        source_root = Path(source_root).resolve()
    items, build = plan_build(trainer, receipt_path, source_root, out)
    inputs = {}
    parsed = {}
    for name, path in (('catalog', catalog), ('pools', pools), ('actor', actor), ('calibration', calibration)):
        data, value = read_json_input(path, name)
        parsed[name] = value
        dest = out/'inputs'/(name+'.json')
        inputs[name] = str(dest)
        items.append(item(name, read_input(path, name), dest, sha_bytes(data), len(data)))
    actor = parsed['actor']
    if not isinstance(actor, dict) or not isinstance(actor.get('parameters'), list) or not actor['parameters'] \
            or not all(is_number(x) for x in actor['parameters']):
        raise Refusal('initial actor has no finite parameter list')
    if not isinstance(parsed['catalog'], (dict, list)) or not isinstance(parsed['pools'], (dict, list)):
        raise Refusal('catalog and pools must be JSON documents')
    measurement = parsed['calibration']
    # Calibration must match the PROFILE's recipe; parse it through the launcher so defaults agree.
    launcher = load_launcher()
    probe = dict(inputs=dict(inputs, trainer=str(out/'inputs/build/bin'/RECEIPT_ARTIFACT)), options=options)
    sink = io.StringIO()
    try:
        with contextlib.redirect_stderr(sink):
            arguments = launcher.parser().parse_args(launcher.profile_arguments(probe, hours_list[0], 'unused'))
    except SystemExit as error:
        raise Refusal('launcher rejects the declared options: '+sink.getvalue().strip()[-300:]) from error
    recipe = dict(train=arguments.train_cases, development=arguments.development_cases,
                  workers=arguments.workers//arguments.slots)
    if arguments.panel_recipe != 'procedural':
        recipe['panel_recipe'] = arguments.panel_recipe
    validate_calibration(measurement, build['trainer_sha256'], recipe)
    closed = closure(tools, allowed_imports)
    for name in closed['scripts']+closed['data']:
        sha, size = describe(tools/name)
        items.append(item('script' if name.endswith('.py') else 'data', (tools/name).resolve(),
                          out/'frozen/scripts'/Path(name), sha, size))
    entry = out/'frozen/scripts/resilient_training.py'
    profile_recipe = {key: measurement[key] for key in ('trainer_sha256', 'train', 'development', 'workers')}
    if arguments.panel_recipe != 'procedural':
        profile_recipe['panel_recipe'] = arguments.panel_recipe
    profile = dict(inputs=dict(inputs, trainer=str(out/'inputs/build/bin'/RECEIPT_ARTIFACT)),
        pins={str(i['dest']): i['sha256'] for i in items}, entry=str(entry), output_parent=str(parent),
        calibration=measurement, options=options, recipe=profile_recipe)
    capacity = capacity_rows(launcher, profile, build['trainer_sha256'], hours_list)
    for row in items:
        if row['source'] is not None and inside(row['source'], out):
            raise Refusal('an input lies inside the new package: '+str(row['source']))
    return dict(out=out, items=items, profile=profile, closure=closed, build=build, capacity=capacity,
                hours=hours_list, tools=tools, launcher=launcher, calibration_recipe=recipe)


# --- execution ---------------------------------------------------------------------------------

def write_new(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, 'xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def free_space_warning(parent, cap):
    probe = Path(parent)
    while not probe.exists() and probe != probe.parent:
        probe = probe.parent
    free = shutil.disk_usage(probe).free
    needed = cap+10*2**30
    return free, ([f'output volume has {free} bytes free; a launch needs {needed} (cap plus 10 GiB floor)']
                  if free < needed else [])


def make_report(plan, profile_sha, launcher_checks, warnings, free):
    out, tool = plan['out'], Path(__file__).resolve()
    launcher_source = plan['tools']/'resilient_training.py'
    return dict(format=FORMAT, prepared_utc=dt.datetime.now(dt.timezone.utc).isoformat(),
        profile=str(out/'profile.json'), profile_sha256=profile_sha,
        executed=dict(trainer=False, helper_scripts=False, native_work=False, calibration=False),
        tool=dict(path=str(tool), sha256=describe(tool)[0]),
        launcher_source=dict(path=str(launcher_source), sha256=describe(launcher_source)[0]),
        python=sys.version.split()[0], options=plan['profile']['options'], hours=plan['hours'],
        output_parent=plan['profile']['output_parent'], output_volume_free_bytes=free,
        calibration=dict(recipe=plan['calibration_recipe'],
            provenance={k: plan['profile']['calibration'][k] for k in PROVENANCE}),
        build=plan['build'], closure=plan['closure'], capacity=plan['capacity'],
        launcher_checks=launcher_checks, warnings=warnings,
        files=[dict(role=i['role'], original=i['original'], copied=str(i['dest']), sha256=i['sha256'],
                    bytes=i['bytes'], rewritten=i['content'] is not None) for i in
               sorted(plan['items'], key=lambda i: str(i['dest']))],
        launch_is_separate=['python -B tools/resilient_training.py launch --profile '
                            +str(out/'profile.json')+f' --hours {h} --check-only' for h in plan['hours']]
                           +['python -B tools/resilient_training.py launch --profile '
                             +str(out/'profile.json')+f' --hours {h}   # explicit operator action' for h in plan['hours']])


def execute(plan, now=None):
    out, launcher = plan['out'], plan['launcher']
    out.mkdir()
    try:
        write_new(out/MARKER, b'incomplete preparation; no profile.json exists until it finishes\n')
        for row in plan['items']:
            if row['content'] is not None:
                write_new(row['dest'], row['content'])
                copied = sha_bytes(row['content'])
            else:
                copied = _copy_file(row['source'], row['dest'])
            if copied != row['sha256']:
                raise Refusal('source changed while copying: '+str(row['source']))
        for row in plan['items']:
            if describe(row['dest'])[0] != row['sha256']:
                raise Refusal('copied file differs from its source: '+str(row['dest']))
            if row['source'] is not None and describe(row['source'])[0] != row['sha256']:
                raise Refusal('source changed during preparation: '+str(row['source']))
        expected = {Path(r['dest']) for r in plan['items']}|{out/MARKER}
        extras = sorted(str(p) for p in out.rglob('*') if p.is_file() and p not in expected)
        if extras:
            raise Refusal('unexpected files in the new package: '+', '.join(extras))
        write_new(out/'profile.json', raw_json(plan['profile']))
        checks, warnings, free = [], [], None
        for hours in plan['hours']:
            result = launcher.profile_report(out/'profile.json', hours, now=now)
            hard = [p for p in result['problems'] if not p.startswith(DISK_PROBLEM)]
            if hard:
                raise Refusal(f'existing launcher check refuses the new profile for {hours} h: '+'; '.join(hard))
            warnings += [f'{hours} h: {p}' for p in result['problems']]
            checks.append(dict(hours=hours, ready=result['ready'], problems=result['problems']))
        free, more = free_space_warning(plan['profile']['output_parent'], plan['capacity'][0]['cap_bytes'])
        profile_sha = describe(out/'profile.json')[0]
        report = make_report(plan, profile_sha, checks, warnings+more, free)
        write_new(out/REPORT, raw_json(report))
        (out/MARKER).unlink()
        return report
    except BaseException:
        shutil.rmtree(out, ignore_errors=True)
        raise


def prepare_profile(*, plan_only=False, now=None, **arguments):
    """Prepare a NEW package (or only plan it). Returns the report dict."""
    plan = build_plan(**arguments)
    if plan_only:
        return dict(format=FORMAT, planned_only=True, profile=str(plan['out']/'profile.json'),
            options=plan['profile']['options'], hours=plan['hours'], closure=plan['closure'],
            build=plan['build'], capacity=plan['capacity'],
            files=[dict(role=i['role'], original=i['original'], copied=str(i['dest']), sha256=i['sha256'],
                        bytes=i['bytes']) for i in sorted(plan['items'], key=lambda i: str(i['dest']))])
    return execute(plan, now=now)


# --- command line ------------------------------------------------------------------------------

def parser():
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cli.add_argument('--out', type=Path, required=True, help='NEW profile folder; must not exist')
    for name in ('trainer', 'catalog', 'pools', 'actor', 'calibration'):
        cli.add_argument('--'+name, type=Path, required=True)
    cli.add_argument('--build-receipt', type=Path, help='default: <trainer>/../../build-receipt.json or receipt.json')
    cli.add_argument('--source-root', type=Path,
                     help='relocated frozen-source tree; hashes must still match the build receipt')
    cli.add_argument('--output-parent', type=Path, required=True, help='absolute folder future campaigns write to')
    cli.add_argument('--hours', type=float, action='append', required=True,
                     help='requested duration(s) the declared work supply must cover; repeatable')
    cli.add_argument('--tools-dir', type=Path, help=argparse.SUPPRESS)
    cli.add_argument('--allow-import', action='append', default=[], metavar='MODULE',
                     help='third-party module a helper may import (it is not frozen)')
    cli.add_argument('--plan', action='store_true', help='validate and report; write nothing')
    for name in OPTION_INTS:
        cli.add_argument('--'+name.replace('_', '-'), type=int, dest=name)
    for name in OPTION_FLOATS:
        cli.add_argument('--'+name.replace('_', '-'), type=float, dest=name)
    cli.add_argument('--panel-recipe', choices=PANEL_RECIPES, dest='panel_recipe')
    return cli


def main(argv=None):
    args = parser().parse_args(argv)
    options = {name: getattr(args, name) for name in OPTION_INTS+OPTION_FLOATS+OPTION_STRINGS if getattr(args, name) is not None}
    try:
        report = prepare_profile(plan_only=args.plan, out=args.out, trainer=args.trainer, catalog=args.catalog,
            pools=args.pools, actor=args.actor, calibration=args.calibration, output_parent=args.output_parent,
            options=options, hours=args.hours, build_receipt=args.build_receipt, source_root=args.source_root,
            tools_dir=args.tools_dir, allowed_imports=args.allow_import)
    except (Refusal, ValueError, OSError, KeyError) as error:
        print('profile preparation refused: '+str(error), file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
