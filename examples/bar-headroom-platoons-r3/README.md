# Headroom reserved set R3 (ACH-1024)

Six authored scenarios (five Raids, one Defend), seeds 701 and 709, replacing the spent R2 set of the [headroom curriculum](../bar-headroom-platoons/README.md). Same map, real catalog units, inherited missions and learner options. Executed once in the [aggregate-cap study](../../design-docs/ACH-Aggregate-Loss-Cap-Results-2026-10-23.md) and now spent: do not train or select on it.

```powershell
python -m unittest discover -s tools -p test_prepare_headroom_r3.py
python tools/prepare-headroom-r3.py --out runs/headroom-r3-regenerated
```

The frozen manifest's status string says ACH-1019: that was this study's working label before the board number ACH-1024 was assigned. The manifest bytes are frozen and were not edited.
