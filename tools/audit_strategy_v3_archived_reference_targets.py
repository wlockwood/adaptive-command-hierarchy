"""Resolve archived manifest references against scanned live and archive inputs."""
import collections
import hashlib
import json
import ntpath
from pathlib import Path
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def norm(path):
    path = str(path).replace('/', '\\')
    if path.startswith('\\\\?\\'):
        path = path[4:]
    return ntpath.normpath(path).casefold()


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'historic-7z-references-v1.json'
    report = json.loads(source.read_bytes())
    audit = out / 'historic-7z-reference-pass-v1.json'
    if sha(audit) != report['archive_receipt_sha256']:
        raise ValueError('archive reference pass changed')
    receipt = json.loads(audit.read_bytes())
    if receipt['limited'] or receipt['overlaps']:
        raise ValueError('archive pass was limited or contains an overlap')
    by_archive, global_members, by_digest = {}, collections.defaultdict(list), collections.defaultdict(list)
    for archive in sorted(name for name in receipt['pins'] if name.lower().endswith('.7z')):
        index = Path(archive).with_suffix('.manifest.json')
        if receipt['pins'].get(str(index)) != sha(index):
            raise ValueError('archive member index changed')
        rows = json.loads(index.read_bytes())
        members = {norm(row['path']): row['sha256'] for row in rows}
        by_archive[archive] = members
        for name, digest in members.items():
            global_members[name].append((archive, digest))
            by_digest[digest].append((archive, name))
    resolved, unresolved, pins = {}, {}, {}
    prefix = norm('D:/code/BAR/adaptive-command-hierarchy/runs') + '\\'
    examples = norm('D:/code/BAR/adaptive-command-hierarchy/examples') + '\\'
    for document, refs in report['references'].items():
        archive, member = document.split('!', 1)
        if '!' in member:
            raise ValueError('nested member requires independent resolution')
        base = ntpath.dirname(norm(member)); indexed = by_archive[archive]
        for row in refs:
            ref = norm(row['reference']); targets = []
            if ntpath.isabs(ref):
                if ref.startswith(prefix):
                    relative = ref[len(prefix):]
                    targets.extend('archive:' + name + '!' + relative + '#' + digest
                                   for name, digest in global_members.get(relative, ()))
                    live = Path('E:/ach/runs') / Path(relative)
                elif ref.startswith(examples):
                    live = Path('D:/code/BAR/adaptive-command-hierarchy/examples') / Path(ref[len(examples):])
                else:
                    live = Path(row['reference'].removeprefix('\\\\?\\'))
                if live.is_file():
                    pins[str(live)] = sha(live); targets.append('live:' + str(live))
            else:
                choices = [ntpath.normpath(ntpath.join(base, ref)),
                           ntpath.normpath(ntpath.join(base, 'inputs', ref)),
                           ntpath.normpath(ntpath.join(base, 'inputs', 'maps', ref)),
                           ntpath.normpath(ntpath.join(base, 'maps', ref))]
                for candidate in choices:
                    if candidate in indexed:
                        targets.append('archive:' + archive + '!' + candidate + '#' + indexed[candidate])
            record = dict(row, targets=targets)
            (resolved if targets else unresolved).setdefault(document, []).append(record)
    # Some archived reports resolve relative names against a different frozen
    # source root. Their own hash maps can establish the exact member instead.
    for document in list(unresolved):
        archive_name, member = document.split('!', 1)
        data = subprocess.check_output([str(Path('C:/Program Files/7-Zip/7z.exe')),
                                        'x', '-so', archive_name, member])
        if hashlib.sha256(data).hexdigest() != by_archive[archive_name][norm(member)]:
            raise ValueError('extracted archived metadata differs from pinned index')
        metadata = json.loads(data.decode('utf-8-sig'))
        hash_maps = [value for value in metadata.values() if isinstance(value, dict)
                     and any(isinstance(v, str) and len(v) == 64 for v in value.values())]
        remaining = []
        for row in unresolved[document]:
            ref = norm(row['reference']); matches = []
            for mapping in hash_maps:
                for key, digest in mapping.items():
                    if (isinstance(key, str) and isinstance(digest, str)
                            and (norm(key) == ref or norm(key).endswith('\\' + ref))):
                        matches.extend('archive:' + a + '!' + n + '#' + digest
                                       for a, n in by_digest.get(digest, ()))
            if ref.startswith('examples\\'):
                live = Path('D:/code/BAR/adaptive-command-hierarchy') / Path(ref)
                if live.is_file():
                    pins[str(live)] = sha(live); matches.append('live:' + str(live))
            if matches:
                resolved.setdefault(document, []).append(dict(row, targets=matches))
            else:
                remaining.append(row)
        if remaining:
            unresolved[document] = remaining
        else:
            del unresolved[document]
    output = {'source_sha256': sha(source), 'archive_audit_sha256': sha(audit),
              'resolved': resolved, 'unresolved': unresolved, 'live_pins': pins,
              'inventory_complete': False,
              'limitation': 'Known targets only; unresolved references and prior audit exceptions remain open.'}
    with (out / 'historic-7z-reference-targets-v3.json').open('x', encoding='utf-8') as stream:
        json.dump(output, stream, indent=2)
    print('Resolved', sum(map(len, resolved.values())), 'archived references;',
          sum(map(len, unresolved.values())), 'remain open.', flush=True)


if __name__ == '__main__':
    main()
