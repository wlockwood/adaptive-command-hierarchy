# ACH-908: native raw actor archive

Owner: Codex helper. Status: ACTIVE. Main `ach-train` only; never alter frozen/running campaigns or MiniBAR.

An external Windows monitor missed intermediate actors during ACH-898 because status-file replacement failed. Add an explicit optional `actor_archive_interval`, default zero and omitted. The trainer saves iteration zero, each declared interval after an update, and the final actor, using immutable model/metadata pairs with source/input identity and policy hashes. These are raw actors, never qualified models. Default optimizer, sampler, selection, native work and serialized artifacts remain unchanged.

Use existing atomic-write conventions, validate resume/collisions/corruption, and fail visibly on lost archive writes. Prove exact default parity, exact raw actor/hash versus checkpoint, final nonmultiple capture and split-resume sequence. Coordinate shared build caches with root. Return ownership and focused checks for full verification; no release build or Git. Report: [ACH-908-report.md](ACH-908-report.md).
