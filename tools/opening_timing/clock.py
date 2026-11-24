"""Offset-bearing cutoffs and the reviewed awake clock, reused prospectively.

Wall cutoffs are absolute epoch seconds (system sleep correctly spends them).
Per-attempt allowances use the awake clock from overnight_fixed_training, which
excludes suspension and refuses to fall back to a sleep-inclusive clock.
"""
import datetime
import time

from .util import need

MAX_WINDOW_SECONDS = 7 * 24 * 60 * 60  # same bound as overnight_fixed_training.preparation_settings


def parse_cutoff(name, text):
    need(isinstance(text, str), 'explicit offset-bearing ' + name + ' required')
    try:
        parsed = datetime.datetime.fromisoformat(text)
    except ValueError as error:
        raise ValueError('malformed ' + name) from error
    need(parsed.tzinfo is not None and parsed.utcoffset() is not None, name + ' requires timezone offset')
    return parsed.timestamp()


def check_window(train_cutoff, final_cutoff, now):
    train = parse_cutoff('train_cutoff', train_cutoff)
    final = parse_cutoff('final_cutoff', final_cutoff)
    need(now < train < final <= now + MAX_WINDOW_SECONDS, 'cutoffs must be ordered, future and within seven days')
    return train, final


def awake_clock():
    from overnight_fixed_training import make_awake_clock
    return make_awake_clock()


def iso_after(seconds, now=None):
    """Convenience for fake runs and tests only: an offset-bearing cutoff `seconds` from now."""
    now = time.time() if now is None else now
    return datetime.datetime.fromtimestamp(now + seconds, datetime.timezone.utc).isoformat()
