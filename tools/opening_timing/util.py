"""Small strict helpers: refusals, canonical JSON, pins, atomic files, tree sizes, f32."""
import hashlib
import json
import math
import os
import stat
import struct
from pathlib import Path


class Refused(ValueError):
    """Fail-closed validation error. Never retried automatically."""


def need(condition, message):
    if not condition:
        raise Refused(message)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False)


def digest(value):
    return hashlib.sha256(canonical(value).encode()).hexdigest()


def _no_constant(name):
    raise Refused('nonfinite JSON constant ' + name)


def _no_duplicates(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, 'duplicate JSON key ' + key)
        result[key] = value
    return result


def parse_json(data):
    try:
        return json.loads(data, parse_constant=_no_constant, object_pairs_hook=_no_duplicates)
    except (ValueError, UnicodeDecodeError) as error:
        if isinstance(error, Refused):
            raise
        raise Refused('malformed JSON: ' + str(error)[:200]) from error


def read_json(path, max_bytes=None):
    path = Path(path)
    if max_bytes is not None:
        need(path.stat().st_size <= max_bytes, 'JSON file exceeds byte bound: ' + path.name)
    return parse_json(path.read_bytes())


def is_reparse(info):
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, 'st_file_attributes', 0) & getattr(stat, 'FILE_ATTRIBUTE_REPARSE_POINT', 0))


def sha256_file(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b''):
            value.update(chunk)
    return value.hexdigest()


def pin(path):
    path = Path(path)
    need(not is_reparse(path.lstat()), 'symlink/reparse point refused: ' + path.name)
    path = path.resolve(strict=True)
    need(path.is_file(), 'regular file required: ' + path.name)
    return dict(path=str(path), sha256=sha256_file(path))


def verify(ref):
    need(isinstance(ref, dict) and set(ref) == {'path', 'sha256'}, 'malformed pin')
    need(pin(ref['path']) == ref, 'pin drift: ' + Path(ref['path']).name)


def write_new(path, value):
    """Exclusive durable JSON creation; refuses to replace anything."""
    with Path(path).open('x', encoding='utf-8', newline='\n') as handle:
        handle.write(canonical(value) + '\n')
        handle.flush()
        os.fsync(handle.fileno())


def publish(path, value):
    """Atomic replace via the reviewed tools helper (temp file, fsync, bounded retry)."""
    from overnight_fixed_training import persist
    persist(path, value)


def tree_bytes(path):
    """Bytes of a regular-file tree; symlinks/reparse points and special files refuse."""
    path = Path(path)
    for attempt in range(3):
        try:
            try:
                info = path.lstat()
            except FileNotFoundError:
                return 0
            need(not is_reparse(info), 'managed output symlink/reparse point refused')
            if stat.S_ISREG(info.st_mode):
                return info.st_size
            total = 0
            pending = [path]
            while pending:
                with os.scandir(pending.pop()) as entries:
                    for entry in entries:
                        info = entry.stat(follow_symlinks=False)
                        need(not is_reparse(info), 'managed output symlink/reparse point refused')
                        if stat.S_ISDIR(info.st_mode):
                            pending.append(Path(entry.path))
                        elif stat.S_ISREG(info.st_mode):
                            total += info.st_size
                        else:
                            raise Refused('managed output contains a nonregular entry')
            return total
        except FileNotFoundError:
            continue  # an atomic stage rename raced the scan; rescan the stable owned root
    raise Refused('managed output tree unstable after three scans')


def contained(root, path):
    root = Path(root).resolve()
    path = Path(path).resolve()
    return path == root or root in path.parents


def finite(value):
    return type(value) in (int, float) and math.isfinite(value)


def f32(value):
    need(finite(value), 'nonfinite or non-numeric f32 input')
    try:
        return struct.unpack('<f', struct.pack('<f', value))[0]
    except (OverflowError, struct.error) as error:
        raise Refused('value exceeds finite f32 range') from error


def f32_bits(values):
    return b''.join(struct.pack('<f', f32(v)) for v in values)


def fnv1a64_file(path):
    """The learner/converter FNV-1a-64 fingerprint of exact file bytes (non-cryptographic)."""
    h = 0xcbf29ce484222325
    prime = 0x100000001b3
    mask = (1 << 64) - 1
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b''):
            for byte in chunk:
                h = ((h ^ byte) * prime) & mask
    return 'fnv1a64:%016x' % h


def exact_keys(value, keys, where):
    need(isinstance(value, dict), where + ' must be an object')
    keys = set(keys)
    missing = keys - set(value)
    extra = set(value) - keys
    need(not missing, where + ' missing explicit fields: ' + ','.join(sorted(missing)))
    need(not extra, where + ' has unknown fields: ' + ','.join(sorted(extra)))
    return value


def uint(value, where, low=0, high=2 ** 53 - 1):
    need(type(value) is int and low <= value <= high, where + ' must be an integer in [%d, %d]' % (low, high))
    return value
