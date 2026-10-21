# ACH-981: source integration and release qualification

Claude's ACH-976 patch is integrated for real-scenario qualification. It changes only the trainer and its tests; default sampling remains1.0, greedy evaluation/inference/archives remain base weights, and no reward, mask, executor, engine, model or default is promoted. ACH-980 independently reviews the actual implementation and finds no concrete source blocker. Earlier ACH-977 reviewed the proposal's math.

Fresh merged verification passes632 workspace Rust tests plus the separate ignored inspector integration test, strict all-target workspace Clippy, formatting,30 viewer tests and JS syntax checks. The source was timestamp-refreshed before shared-cache reuse. Release build of both runner/trainer exits0; all225 raw source files (151ACH/74native) are unchanged afterward. Git applied the reviewed LF files as CRLF; normalized hashes exactly match Claude's patch while this archive binds the actual raw bytes.

Frozen release identity (`runs/ach-981/root-ready.json`): trainer `e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15`, runner `48bef74aefa27145e5f160ac8d59121f281cde3238a5275a3f7be3496e47a477`, source archive `4fc928ae013a7955dd8623e2859e98db21d89235c6b95c528541a586a7a82ae8`. Logs and the exact raw-source receipt are retained there.

This qualifies code and binaries, not learning improvement. ACH-978 must first reproduce the first64 real training rows and raw0/32/64 weights for both omitted-temperature controls; only then may its two0.25 jobs run. All ordinary safety/time gates and failed earlier outcomes remain unchanged. No long campaign is justified by these source checks alone.
