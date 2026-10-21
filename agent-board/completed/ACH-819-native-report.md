# ACH-819 native combined qualification

**Final coordinator qualification:** root corrected the exact epsilon boundary with a failing-then-passing regression and rebuilt the full scoped native suite: **528 library plus 2 binary tests pass**, formatting passes. Final patch SHA256 is `d7afdee94c4b8acbe7b17af55a8ca700b4e3b981c788f3025ff33c2c7e9dd2e6`. The four relevant reconstructed source files still match the actual sibling byte for byte; bootstrap verifies all four applied patches. Final logs are `runs/ach-819/native-qualification/{boundary-red,boundary-green,native-final}.log`; final source hashes and combined qualification are in [the machine receipt](../../design-docs/qualification/2026-10-20-blocked-velocity.json). The independent helper's earlier snapshot follows unchanged, with its earlier identities explicitly preserved.

**Interim snapshot:** the tests and hashes below qualify blocked-velocity patch `521876ebbd8a04969fd329ac9f8f83de52ee894a2d06f288e7bcea812ae00996` before root's pending exact-epsilon boundary correction (`< 1e-4` to the Recoil-compatible `<=` comparison). Root owns that correction, regenerated patch/source hashes, and final native requalification. The isolated source and target remain accessible for that work. These results are not final qualification of the forthcoming corrected patch.

Independent qualification of baseline MiniBAR `8994234ef8ec954c729a3d4fb72664337949964b` plus all four current ACH patches. The sibling checkout was read only. No product sources, patches, or commits were changed.

## Reconstruction and source identity

Reconstructed 66 pinned files under `runs/ach-819/native-qualification/native/`: Cargo files, source, required viewer/example compile assets, and the small pinned baseline-brain fixture used by existing library tests. The scratch manifest adds an empty `[workspace]` for isolation. No sibling target, Git metadata, or large asset tree was copied.

Patch application order and SHA256:

| Patch | SHA256 |
| --- | --- |
| `minibar-route-start.patch` | `26f2426d185dcb53d22048ffda59f4b7b92cf2bbbccdd189470592715aacc1ca` |
| `minibar-splash-surface.patch` | `a9e72f1a1909bc027e0ac25ec9a55f8056b830efb7b54b5b317587f4f8c01ca5` |
| `minibar-witnessed-destruction.patch` | `eeeb52bcb8e58833fd45c8462d6a60ef9ac79c836dbc3dbb3f5849d28c2dda4d` |
| `minibar-blocked-velocity.patch` | `521876ebbd8a04969fd329ac9f8f83de52ee894a2d06f288e7bcea812ae00996` |

Every patch passes forward `git apply --check`, actual application, and individual reverse `--check`. An actual reverse round-trip (velocity, witnessed, splash, routing) restores the pinned baseline; forward reapplication restores the qualified final sources. Git writes checkout CRLF, so reverse-to-committed-baseline comparison normalizes line endings. Final reconstructed-versus-sibling comparisons are raw byte equality, without normalization. Patch hashes were rechecked after the round-trip.

After root confirmed the velocity patch was applied, all four relevant source files matched the actual sibling byte for byte. They were checked again after the round-trip:

| Source | SHA256, identical in reconstructed and actual sibling files |
| --- | --- |
| `src/engine.rs` | `c5e67e2c3c00a1ee41925b137b22d9697d6ba00f1baccdcb91cea5ee770c5aa7` |
| `src/model.rs` | `3ca1bcef919bef10cb3aa1557bd34fab87fc96dc96b7165ab85211007a3db37f` |
| `src/spatial.rs` | `0aa729ea414b013c0e8657096263520ec766fef3182a91032ae1eb13bc5618cc` |
| `src/world.rs` | `c10034905206e0923599ac910c6899ca3800f09a35fa640930b282c8e6a3bbb3` |

## Verification

Full requested native scope:

```powershell
cargo test --manifest-path runs/ach-819/native-qualification/native/Cargo.toml --target-dir runs/ach-819/native-qualification/target --offline --lib --bins --quiet
```

Result: **527 library tests and 2 binary tests passed**, zero failed/ignored. The command excludes integration tests, doc tests, and CLI/campaign experiments.

Focused motion qualification reran exactly the 13 tests added by the blocked-velocity patch, selected by their full `engine::lead_tests::...` names through the Rust test harness `--exact` arguments: **13 passed, 0 failed, 514 filtered out**. These are a subset of the 527 library tests, not additional distinct test cases. Coverage includes blocked/free/slow movement; acceleration and braking; sliding and stationary/destination behavior; first step, teleport and reset; deterministic state hash; artillery against an occupant-blocked target through both steppers; published contact velocity; and aircraft held at a map boundary.

Formatting:

```powershell
cargo fmt --manifest-path runs/ach-819/native-qualification/native/Cargo.toml --check
```

Result: exit 0. No formatting edits were made.

Evidence artifacts retained under `runs/ach-819/native-qualification/`:

- `inputs-and-source-hashes.json`: baseline, patch hashes, per-file native/sibling hashes and raw byte equality results.
- `verification-results.json`: exact full/focused counts, commands, exit statuses, and round-trip result.
- `focused-motion-command.json` and `focused-motion.txt`: exact focused invocation and complete test output.
- `patch-roundtrip.txt`: actual reverse/reapply and restored-source checks.

The isolated target occupies 1,724,450,910 bytes (about 1.61 GiB) and remains at `runs/ach-819/native-qualification/target`. No pre-existing artifacts were deleted.

This is combined native qualification only. It makes no new ACH campaign, effectiveness, or real BAR gameplay claim.
