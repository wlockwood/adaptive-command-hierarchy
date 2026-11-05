# Formation arrival and braking

The five-unit case passes the full physical formation test. The thirteen-unit case still fails: twelve reach their stations, while one Flash remains stopped about 250 units from its station. Both episodes run all 1,800 ticks with zero native order rejections. The new four-call window is closed after two calls; its two unused slots are retired.

The new replay diagnostics identify the failure precisely. At tick 318, the Flash is still moving at 101 world units per second when recovery detects an overlap with an owned HLT's actual snapped footprint. Its Cancel is issued at 318 and accepted at 319. During braking, it crosses into another native routing cell. Recovery treats that pre-move cell change as permanent failure, although it has issued no recovery Move.

The native motor actually reaches zero at tick 343, and the actor's conservative interval certifies zero at 344. The stopped unit is still about 0.585 units inside the HLT's occupied rectangle. Recovery keeps canceling it for the rest of the mission. An accepted Cancel cannot stand in for a stopped motor.

The next source change separates braking from recovery movement. It must retain the original detected position, footprints, displacement cap and mission deadline; observe the real initial Cancel and certified stop; then seal the recovery control cell and target. Subsequent movement retains the finite attempt, motion proof and per-frame guards. Candidate selection also needs to account for the Flash's actual turn-in-place behavior in the narrow remaining space.

The five-unit result includes 221 ticks of armed pressure, 24 enemy launches and 1,363.48 HP of friendly damage. This qualifies that supported deployment case, rather than a competitive tactical advantage. [Window disposition and raw evidence](../runs/ach-refuge-formation-20261103/native-v3/root-disposition-v5.json).
