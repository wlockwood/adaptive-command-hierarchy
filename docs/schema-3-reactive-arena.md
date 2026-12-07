# Reactive opening arena (schema 3)

Schema 3 is an opt-in, 18,000-tick MiniBAR opening. It uses the existing multiwave Strategy, Operations, and Quartermaster machinery and configures side 1 as a reactive opponent. Schemas 1 and 2 do not enable this controller.

Set `schema_version` to `3` and `multiwave.reactive_opponent` to one of `eco_greed`, `early_raider`, `turret_turtle`, or `siege_counter`. Side 1 must have a feasible-supply macro configuration with `doctrine_actuation: true` and a valid Strategy v3 policy. The controller supplies a seeded preference; the existing policy masks, emergency rules, budgets, and native action checks still decide what can actually be issued. A requested doctrine may therefore be unavailable or overridden by safety conditions.

The side 1 `plans` array is the mandatory bootstrap. Keep it short enough to finish: a required job canceled or lost before completion prevents the reactive loop from starting. Schema 3 rejects side 1 multiwave continuations, so post-bootstrap economic offers and factory requests come from the runtime instead of an authored continuation script. The existing `bootstrap_ready` report and Strategy policy records show whether the gate opened and which doctrines were actually applied.

The controller reads the opponent's own stocks and current visible contacts, plus the configured seed. Remembered contacts and hidden world state do not enter its choice. It may choose energy stabilization when stocks are low or siege in response to a visible armed structure. An unidentified radar contact is not treated as a known enemy unit type.

In schema 3, a paid delivery may remain associated with a newer live revision of the same request. Feedback requires a fresh actor-visible delivery fact, matching request identity, an uncanceled current request, and the tighter deadline. The delivered product retains its original admitted binding for audit. Passive combat-capture history does not choose which delivery the actor sees. Legacy schemas retain their original feedback path.

Schema 3 is an experimental foundation. Smoke receipts must separately establish identity parity, repeatability, native action integrity, and the causal delivery audit for the exact binary and scenarios being evaluated; a passed preview or a unit test is not a native qualification.
