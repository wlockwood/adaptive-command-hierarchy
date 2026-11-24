"""Locate the source checkout when experiment bundles live in external storage."""
import json
import os
from pathlib import Path
import sys


def code_root(script):
    here = Path(script).resolve().parent
    source = None
    for parent in (here, *here.parents):
        for name in ('.ach-storage.json', 'storage.json'):
            config = parent / name
            if config.is_file():
                value = json.loads(config.read_text(encoding='utf-8-sig'))
                root = Path(value['code_root'])
                if type(value.get('schema')) is not int or value['schema'] != 1 or not root.is_absolute():
                    raise ValueError('invalid ACH storage configuration: ' + str(config))
                source = root.resolve()
                break
        if source is not None:
            break
        if (parent / 'Cargo.toml').is_file() and (parent / 'tools').is_dir():
            source = parent
            break
    if source is None and os.environ.get('ACH_CODE_ROOT'):
        root = Path(os.environ['ACH_CODE_ROOT'])
        if root.is_absolute(): source = root.resolve()
    if source is None:
        raise ValueError('cannot locate ACH source; configure storage.json or ACH_CODE_ROOT')
    sys.path.insert(0, str(source / 'tools'))
    from ach_data_paths import code_root as configured_code_root
    return configured_code_root(source)
