# Source-backed extractor test fixtures

These maintained assets support ordinary unit tests, not opening qualification.
The catalog, map, wind and opening configuration retain the exact source-backed
values used by the original extractor regression. The three relative paths in
opening.json resolve to siblings here; its bytes are unchanged. Tests may adjust
an in-memory declared home, enable the opt-in repair, clear plans for a small
lifecycle fixture or setup-spawn units as explicitly described in the test.
No production catalog values, source geometry or paid-opening evidence are
substituted. Hypothetical vacancy/bounded-scan premises remain labeled as such.

The original source set was the frozen V19 commander-start no-wind family;
opening.json is the original allocation-Off config. Provenance identities:

- catalog.json: SHA256 33ed008aa5b48b62106cab13b842968c9a86eb682f282192679452ecb22d522f
- map.json: SHA256 978155752154e1dd7a4c662ff25f11bb3a455f212353a33ebd23885552c8b490

Exact original wind/config identities and copy verification are recorded in the
additive repair V2 source review package. These tests need only this maintained
fixture directory and ordinary CARGO_MANIFEST_DIR; historical run directories
and private analysis-root variables are not runtime or compile dependencies.
