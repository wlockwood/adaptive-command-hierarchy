# ACH-1321 independent review — 2026-11-21

Reviewer: Codex review_1321. Disposition: changes requested; retain REVIEW.

The 13 portable tests pass, including 18 adversarial subtests. Two additional in-memory mutations of the checked-in positive fixture still returned `verified`:

1. Insert a copy of `report` immediately before it with a distinct ID and sequence 2, leaving the cited report at sequence 1. The audit enforces uniqueness but not monotonic sequence or freshness at decision time. A parent decision can therefore cite an older report after a newer one from the same mission, reporter and epoch. Require the source ordering and freshness contract and add adversarial regressions, including a decision delayed until after a later report.
2. Change `controller` to `unrelated-controller` and `epoch` to `999` on every event bearing the original Join controller. The audit still verifies: it checks internal consistency against the Join, but the Join does not establish that the controller and epoch were authorized by the owning lifecycle or that the reset ACK identities belong to that authority. Define and capture the authoritative assignment and ACK evidence and verify its identities, epoch and timing; do not assume the mission reporter and unit controller are necessarily the same authority.

Reproduce from the repository root using Python, without changing fixture bytes:

```python
from tools.test_audit_operations_delivery import load_fixture, evaluate
c, t, r = load_fixture()
rows = t['events']
report = next(x for x in rows if x['id'] == 'report')
rows.insert(rows.index(report), {**report, 'id': 'newer-report', 'sequence': 2})
r['event_count'] = len(rows)
print('out-of-order reports:', evaluate(c, t, r)['disposition'])
c, t, r = load_fixture()
for row in t['events']:
    if row.get('controller') == 'mission-1':
        row['controller'] = 'unrelated-controller'
        row['epoch'] = 999
print('unbound owner and epoch:', evaluate(c, t, r)['disposition'])
```

Both outputs were `verified`. These are synthetic evidence-validation counterexamples, not observations of live host behavior. The portable fixture is not native qualification. ACH-1322 must align the evidence producer and verifier before freezing its native packet.
