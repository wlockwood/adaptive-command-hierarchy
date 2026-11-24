"""Raw-evidence compaction, strictly after validation and inside the new campaign.

Only `<case>/result/` (the native writer's raw output) may ever be discarded, and
only after: the complete raw evidence was validated and accepted, the owned
writer's process tree is proved terminal, the case is neither a selected
diagnostic nor pinned, and its audit shows no unknown/failed coverage. Everything
else (scenario, qualification manifest and ledger, registration, precharge,
attempt records, audit summary, converter evidence, hashes, scores) is kept.
A compacted case is no longer replayable or re-auditable from raw bytes; this is
written into `compaction.json` and never relabeled as coverage.
"""
import os
from pathlib import Path

from .util import need, contained, sha256_file, write_new, tree_bytes, is_reparse

HOLD_WORDS = {'unknown', 'fail', 'failed', 'hold', 'unavailable_unknown', 'incomplete'}
NOT_REPLAYABLE = ('Raw result bytes were discarded after validated acceptance; this case can no longer be replayed '
                  'or re-audited from raw data. Retained: hashes, accepted episode/evidence, audit summary, receipts.')


def _scan_hold(value, path=''):
    """Find unknown/failed statuses anywhere under a hold key (never reinterpreted, only detected)."""
    found = []
    if isinstance(value, dict):
        for key, item in value.items():
            if key in ('status', 'verdict', 'state') and isinstance(item, str) and item.lower() in HOLD_WORDS:
                found.append(path + '/' + key + '=' + item)
            found.extend(_scan_hold(item, path + '/' + str(key)))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            found.extend(_scan_hold(item, path + '[%d]' % index))
    return found


def eligibility(contract, slot, audit, tree_terminal):
    """Return (eligible, reasons). Any reason keeps the raw bytes and is recorded verbatim."""
    ret, reasons = contract['retention'], []
    if not ret['compact']:
        reasons.append('compaction_disabled_by_contract')
    if slot['phase'] not in ret['compact_phases']:
        reasons.append('phase_not_compactable')
    if slot['slot'] in ret['diagnostic_slots']:
        reasons.append('selected_diagnostic_capture')
    if slot['id'] in ret['pinned_case_ids']:
        reasons.append('explicitly_pinned_case')
    if not tree_terminal:
        reasons.append('owned_writer_tree_not_proved_terminal')
    if audit.get('structural_valid') is not True:
        reasons.append('audit_not_structurally_valid')
    reasons += ['outcome_gate_false:' + k for k, v in sorted((audit.get('outcome_gates') or {}).items()) if v is not True]
    if audit.get('retention_holds'):
        reasons += ['audit_retention_hold:' + str(h)[:80] for h in audit['retention_holds']]
    for key in ret['hold_keys']:
        if key not in audit or audit[key] is None:
            reasons.append('hold_key_absent_unknown:' + key)
        else:
            reasons += ['hold_key:' + key + h for h in _scan_hold(audit[key])]
    return not reasons, reasons


def compact_case(root, case_dir):
    """Discard `<case>/result/`. Records an intent file first; an interruption leaves it for inspection."""
    root = Path(root).resolve()
    case = Path(case_dir).resolve()
    need(contained(root / 'cases', case) and case != root / 'cases', 'compaction must stay inside this campaign')
    raw = case / 'result'
    need(raw.is_dir() and not is_reparse(raw.lstat()), 'raw result directory missing or a link')
    files = []
    for path in sorted(raw.rglob('*')):
        need(not is_reparse(path.lstat()), 'link inside raw result refused')
        if path.is_file():
            files.append(dict(path=path.relative_to(raw).as_posix(), bytes=path.stat().st_size, sha256=sha256_file(path)))
    freed = sum(f['bytes'] for f in files)
    write_new(case / 'compaction-intent.json', dict(files=files, bytes=freed, raw_replayable_after=False))
    for entry in files:
        os.remove(raw / entry['path'])
    for directory in sorted((p for p in raw.rglob('*') if p.is_dir()), key=lambda p: len(p.parts), reverse=True):
        directory.rmdir()
    raw.rmdir()
    need(not raw.exists(), 'raw result still present after compaction')
    write_new(case / 'compaction.json', dict(files=files, bytes_discarded=freed, raw_replayable=False,
                                             statement=NOT_REPLAYABLE, remaining_bytes=tree_bytes(case)))
    return freed
