# Mixed-speed approach probes

These authored development scenarios compare arrival timing and fire support. They use the BAR-backed catalog and native map from `bar-platoon-curriculum`, with active defense of the named enemy factory. Claude authored them for ACH-809; they are inspected development data, not held-out evaluation or evidence of BAR strength.

- `focus-light`: a small mixed-speed force against a lighter defense.
- `focus-medium`: slow support behind fast, short-range attackers.
- `focus-art`: artillery support and a longer-range defender.
- `focus-rush-heavy`: heavier support behind fast attackers.
- `focus-reverse-start`: support starts ahead of the fast attackers.

The default is Coordinated execution. After building `ach-runner`, compare the experimental approach on the same input and seed:

```powershell
cargo run --release -p ach-runner -- --scenario examples/approach-probes/focus-medium.json --seed 7 --out runs/approach-control
cargo run --release -p ach-runner -- --scenario examples/approach-probes/focus-medium.json --seed 7 --combat-execution synchronized --out runs/approach-synchronized
```

Each output includes an offline `replay.html`. Check mission outcome, casualties and individual engagement timing together; more firing overlap alone is insufficient. Output directories must be new. Synchronized execution is experimental and does not change default behavior or promote a model. The frozen PPO campaign continues to use its copied executable and inputs.
