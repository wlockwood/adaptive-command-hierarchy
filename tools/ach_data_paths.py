"""Resolve source and writable ACH data roots, including frozen helpers.

Local configuration uses schema 1 with absolute ``code_root``/``data_root``.
An explicit repo limits discovery to that location and its ancestors; it never
falls through to the installed checkout. Environment overrides take precedence.
No function creates directories or changes historical metadata.
"""
from __future__ import annotations

import json
import os
from pathlib import Path


def _absolute(value, label):
    if not isinstance(value, str) or not value.strip() or not Path(value).is_absolute():
        raise ValueError('ACH storage '+label+' must be an absolute path')
    return Path(value).resolve()


def _anchor(repo):
    if repo is not None:
        return Path(repo).resolve()
    return Path(__file__).resolve().parent


def _configuration(repo):
    anchor = _anchor(repo)
    for parent in (anchor, *anchor.parents):
        for name in ('.ach-storage.json', 'storage.json'):
            path = parent/name
            if not path.is_file():
                continue
            try:
                config = json.loads(path.read_text(encoding='utf-8-sig'))
                if not isinstance(config, dict) or type(config.get('schema')) is not int or config['schema'] != 1:
                    raise ValueError('unsupported schema')
                return {key: _absolute(config.get(key), key) for key in ('code_root', 'data_root')}
            except (OSError, ValueError) as error:
                raise ValueError('invalid ACH storage configuration '+str(path)+': '+str(error)) from error
    # An explicit code override can also select its checkout configuration, but
    # must not break isolation when callers supplied a temporary repo.
    if repo is None and os.environ.get('ACH_CODE_ROOT'):
        return _configuration(_absolute(os.environ['ACH_CODE_ROOT'], 'ACH_CODE_ROOT'))
    return None


def code_root(repo=None):
    """Main source checkout; configured frozen helpers return their original checkout."""
    if 'ACH_CODE_ROOT' in os.environ:
        return _absolute(os.environ['ACH_CODE_ROOT'], 'ACH_CODE_ROOT')
    config = _configuration(repo)
    if config:
        return config['code_root']
    return Path(repo).resolve() if repo is not None else Path(__file__).resolve().parents[1]


def configured_data_root(repo=None):
    """Return None when external storage was not configured."""
    if 'ACH_DATA_ROOT' in os.environ:
        return _absolute(os.environ['ACH_DATA_ROOT'], 'ACH_DATA_ROOT')
    config = _configuration(repo)
    return config['data_root'] if config else None


def data_root(repo=None):
    return configured_data_root(repo) or code_root(repo)


def runs_root(repo=None):
    return data_root(repo)/'runs'


def profiles_root(repo=None):
    root = configured_data_root(repo)
    return root/'profiles' if root else code_root(repo)/'runs'


def builds_root(repo=None):
    root = configured_data_root(repo)
    return root/'builds' if root else code_root(repo)/'runs'


def cargo_target_root(repo=None):
    root = configured_data_root(repo)
    return root/'cache/cargo/ach/target' if root else code_root(repo)/'target'


def dataset_root(name, repo=None):
    """Named data groups; reject path fragments that could escape storage."""
    if name not in ('examples', 'fixtures', 'experiments', 'qualification', 'models'):
        raise ValueError('unknown ACH dataset group: '+str(name))
    root = configured_data_root(repo)
    if root:
        return root/name if name == 'models' else root/'inputs'/name
    return code_root(repo)/name
