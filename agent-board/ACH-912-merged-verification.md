# ACH-912: merged v3 and actor archive verification

Final source and fixture snapshot:141 files, archive SHA-256 `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`. Source bytes were rechecked after all builds. Production core/adapter/runner code matches the isolated v3 qualification; trainer code adds the reviewed native actor archive.

Full Rust workspace release tests: **562 passed**, one existing ignored test. Formatting, strict workspace/all-target release Clippy and workspace release builds pass. A test-only Vec-to-array Clippy cleanup and rustfmt followed the full suite; all11 affected public transit tests were rerun and pass. The23 viewer and14 preparer tests passed with their unchanged source earlier in this continuation.

Final frozen runner SHA-256 `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`; trainer `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`. Native build fingerprint remains `6425aad742f1fb46`. The merged runner reproduces the isolated qualified runner exactly on favorable formation232 separated7 and C1 ringed-nest Off43: outcomes, first-success clocks, final state, configuration fingerprint, resources, model, overrides and native build all match. Different ACH build identity correctly records the added training implementation.

Native behavior qualification remains [ACH-905](ACH-905-report.md), with its explicit case/timing/spacing limits. No generic flag or production model promotion is made. Fresh repaired-executor training is running under [ACH-910](ACH-910-report.md), after a successful native smoke with60 work episodes, four reference episodes and exact native archives0/1. Existing matched-duration runs and inputs remain unchanged.

Evidence: `runs/ach-912/source-receipt.json`, `workspace-tests.log`, `public-transit-final.log`, `clippy.log`, `fmt.log`, `release-build.log`, and `native-parity.json`. No MiniBAR source changes in this continuation.
