# Run cleanup, 2026-10-21

Removed only regenerable Cargo debug/release profiles and disposable browser profiles inside this repository. All resolved deletion paths were checked under runs; no junction was followed or removed. Nonbuild reports inside mixed target directories were retained.

- Disk space reclaimed: 52.99 GiB, measured from volume free space.
- Remaining runs: 50.45 GiB of logical files, excluding junction targets.
- Free disk space after cleanup: 62.95 GiB.
- Deleted:42 build profiles and17 browser profiles; all59 removals verified.
- Preserved: run evidence, selected policies, checkpoints, current replays, frozen binaries/source archives, and the shared809 compilation cache. Twelve key artifacts were rehashed unchanged. Ten junctions, including references into sibling MiniBAR, remain untouched.

Detailed inventory, deletion plan, actual deletion receipts and post-checks are in runs/cleanup-2026-10-21. CIM process inventory was unavailable; agents explicitly released active build/browser work before deletion. No training was launched during cleanup.
