# Reserve-delivery preflight fixtures

These are portable inputs for pure catalog/map/actor preflight tests. They do
not contain native outcomes, training history or qualification ledgers.

The current scenario uses the maintained opening wind catalog. The legacy
scenario keeps its nominal-only catalog so missing metadata remains a refusal.
Both use the same public flat-map input. Their paths are relative to the
repository root; the test resolves them before preparation.

The inputs were extracted from the November 3 reserve-delivery smoke inputs
without changing their catalog or map bytes. Only the scenario paths were
made portable. The current test constructs an explicitly stationary, +X-facing
actor snapshot, including the own motion facts required by the delivery guard.
It separately verifies that missing motion facts refuse admission.

Passing these tests does not qualify a native delivery policy or consume a
registered native-run budget.
