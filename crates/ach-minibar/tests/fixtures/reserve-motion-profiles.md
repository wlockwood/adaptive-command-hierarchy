The adjacent JSON copies the movement fields from six unmodified source
definitions consumed by the ACH-1103 four-family qualification: armpw, corak,
legrail, armwar, armrock and corstorm. Source catalog SHA256:
`96a539b38a47afbccb318093345ac6d2e8b5b11d7c389672993971f6cbdf977b`.
The source is the retained frozen-inputs-v5 catalog from BAR
138018b6b2005cac07b4389d750c9d1f0273c0a4.

Only movement fields are extracted; absent optional collision-center/ellipse
fields remain absent. The test builds unarmed single-unit CombatStepper
fixtures to isolate the actual native drive kernel. No strategic World is
created. Source speed, acceleration, braking, turn, radius and height are not
tuned. An explicitly separate reverse-enabled mechanism variant tests reverse
branch interval bounds; it does not claim any source unit can reverse.

The captured ARM first-Move reproducer accounts for the preceding native reset
tick: drive update 13 is recorded native tick 14. The radial goal uses the
actual source body radius times four. It preserves the original guardian cap.
This is movement-model evidence, not qualification of contested delivery or
combat benefit.
