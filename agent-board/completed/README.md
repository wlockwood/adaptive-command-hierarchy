# Completed board history

Completed tasks are stored in high-compression, solid LZMA2 7z archives:

- [October 2026](2026-10.md).
- [November 2026](2026-11.md), including the original completed index.
- [Completed task index](completed-index.md).

The monthly inventories list original filenames and hashes. The machine-readable
`archive-catalog.json` records each original path, archival month, date evidence,
size, SHA-256 and archive identity. Month assignment follows documented task or
completion dates, with support files kept with their task; it does not use file
modification times. Archived task bytes are unchanged, including historical
limitations and negative results.

The November 12 sweep packed 541 October files and 192 November files. Current
counts are maintained in the monthly inventories.

Run these commands from the repository root. 7-Zip must be installed; the tool
also accepts `--seven-zip PATH` before its subcommand.

```powershell
python tools/board_archives.py verify
python tools/board_archives.py restore --file ACH-1052-report.md
python tools/board_archives.py restore --month 2026-10
```

Restore recreates the original `agent-board/completed/` paths. It refuses to
overwrite a changed local file. This also lets historical frozen scripts verify
their original file paths and hashes; their provenance records were not edited.
The original pre-compaction index is preserved as `historical-index.md` inside
the November archive.

For later sweeps, first review completion and create a dated archive plan with
this schema (use actual file sizes and full SHA-256 hashes):

```json
{
  "schema": "ach-agent-board-monthly-archive-plan-v1",
  "entries": [{
    "path": "agent-board/completed/ACH-123-example.md",
    "name": "ACH-123-example.md",
    "month": "2026-11",
    "size": 1234,
    "sha256": "FULL_SHA256_HASH",
    "task_id": "ACH-123",
    "date_basis": "Dated completion disposition in the task page"
  }]
}
```

Then:

```powershell
python tools/board_archives.py pack --plan PATH-TO-REVIEWED-PLAN.json
python tools/board_archives.py verify
python tools/board_archives.py compact
```

Pack verifies every original file and extracted archive member before publishing
the catalog. Existing archives remain available until the new generation is
published. Compact removes only unchanged archived loose files, and superseded
archive generations whose complete payloads remain in the verified current
archive. Open and blocked tasks remain in the live board.

Compaction requires Windows file-sharing locks. It locks the current archives,
then verifies and deletes each loose file through the same protected handle.
Concurrent editors or busy files stop cleanup safely; close them and retry.
On other platforms, originals are retained and compaction reports that safe
deletion is unavailable. Packing, verification and restore remain available.
