# ACH-945: correct the current hold assertion

ACH-944 found that the original precontact hold test inspected tick-zero commands while asserting tick60 state. The implementation had the intended pacer/positioner plumbing, but that command assertion did not establish its claimed current-frame behavior.

Root corrects only the private test: give the own unit a bounded displacement between snapshots, inspect the tick60 output, and require its emitted correction to the retained hold position with unchanged mission/owner. This passes along with all six Screen pacing tests and strict release Clippy for core/runner. Runtime, option semantics, pacer implementation/constants and every other frozen source byte are unchanged. Original ACH-941 source archive, runner and ACH-942 evidence remain immutable; the corrected test gets a separately frozen146-file source/archive/runner identity for future work.

The earlier164 focused tests and failed analytic mission remain historical evidence, not a claim that the incorrect assertion was adequate. This correction does not turn the four-casualty analytic result into a qualified policy.
