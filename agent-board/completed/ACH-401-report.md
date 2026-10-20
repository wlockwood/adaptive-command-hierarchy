# ACH-401 report: fixed formation selector controls

Claude, 2026-10-19. Ready for review. Uncommitted, MiniBAR untouched, and no other file was edited. The work is in the shared checkout, and the existing inspector and objective changes were preserved.

## Files

| File | Change |
| --- | --- |
| [runtime.rs](../../crates/ach-core/src/runtime.rs) | New `SelectorPolicy`; `BotConfig.selector`; the runtime copies it into each squad controller before `update` |
| [squad.rs](../../crates/ach-core/src/brains/squad.rs) | New `SquadController.selector`; the old decision chain moved verbatim into `scripted_mode`; new `requested_mode` applies the control |
| [selectors.rs](../../crates/ach-core/tests/selectors.rs) | New: 16 tests |

## API

- `SelectorPolicy` (public, re-exported through `lib.rs`): `Heuristic` (default), `Charge`, `Hold`, `Orbit`, `Encircle`, `Kite`. Derives Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize; strings are `heuristic`, `charge`, `hold`, `orbit`, `encircle`, `kite`.
- `SelectorPolicy::is_heuristic(&self) -> bool`, used for serde omission.
- `SelectorPolicy::fixed_mode(self) -> Option<FormationMode>` (extra, for the runner): the mode a control pins, `None` for the heuristic.
- `BotConfig.selector: SelectorPolicy`, default `Heuristic`, `#[serde(skip_serializing_if = "SelectorPolicy::is_heuristic")]`.
- `SquadController.selector: SelectorPolicy`, default `Heuristic`.

Invalid values are rejected at deserialization (`fast`, `Charge`, `KITE`, empty string, numbers, null, arrays). `HierarchyBot::new` needed no extra validation because every value of the enum is valid.

## Decision rule

The heuristic path is the previous code moved unchanged, so the default is exactly as before. `requested_mode` then applies, in order:

1. **Scripted lifecycle always wins:** a WITHDRAW assignment or expired authority (`tick >= expires`) yields Hold, whatever the control. The WITHDRAW executor still walks to the rally point. The terminal `fallback()` is untouched and also holds.
2. Otherwise `heuristic` uses the old rule. `charge` and `hold` pin their mode with or without a contact. `orbit`, `encircle` and `kite` pin theirs only when a **current** contact exists (line of sight, radar or sonar; remembered and ghost contacts do not count).
3. With no current contact, `orbit`/`encircle`/`kite` leave the scripted behavior in place: Charge for a RAID (approach the region) and Hold otherwise. The report then says the mode actually requested, not the mode the control would like.

Not masked: a fixed `orbit` during DEFEND orbits, a fixed `kite` during RAID kites, and a fixed `hold` during RAID holds. Dwell, slots, phase and selection cadence are the existing executor's, so a requested mode that dwell blocks is reported as requested but not accepted.

## Tests (16, in `selectors.rs`)

| Area | What is checked |
| --- | --- |
| Serialization | Default and explicit `heuristic` serialize with exactly the legacy key set and no `selector` key; a legacy config round-trips byte for byte; each control round-trips under its snake_case name; seven malformed values are refused |
| Heuristic unchanged | HOLD/DEFEND hold, RAID charges, DELAY kites, range advantage over an identified contact kites, nothing in sight holds (RAID charges) |
| Fixed controls, real execution | Each of the five controls × HOLD/DEFEND/RAID/DELAY with a contact: requested, accepted and executing equal the named mode, two intents with finite destinations and the contact as target; the five modes produce at least four distinct geometries |
| No contact | `charge` and `hold` stay fixed, `charge` approaches the region without a target and stays inside it; `orbit`/`encircle`/`kite` fall back to the scripted mode and report it truthfully, for all four mission kinds |
| Redaction | Remembered and ghost contacts (even with an identity) never make a fixed control act or supply a target; fixed controls give the same answer for an unknown, short-range and long-range identified enemy while the heuristic changes with the profile |
| Lifecycle | WITHDRAW (intents go to the rally point), expiry and terminal fallback override all five controls |
| Dwell and cadence | A lost contact moves the request to Hold at the next selection but the orbit stays accepted until its dwell ends at tick 30; selection runs on its own clock (3 selections over ticks 0–30, execution on every update); slots and mode state persist; an assignment change selects at once |
| Runtime | In a running `HierarchyBot` the configured control reaches the squad for all five modes, the heuristic default is unchanged, and WITHDRAW is not overridden |
| Isolation | Four bots with different controls, stepped round-robin with the order reversed on odd ticks for 60 ticks, produce traces equal to isolated runs, and their first requests differ (Charge, Kite, Hold, Encircle) |

Red first: with only the type, config field and wiring in place, 10 of the 16 failed for behavioral reasons (the squad ignored the selector) and 6 passed (serialization, heuristic, lifecycle). The implementation made all 16 pass. One failure along the way was a miscount in my own test (five updates, not six); I fixed the test, not the code.

I also broke the implementation on a scratch copy seven ways, and each was caught by at least one test: lifecycle no longer overriding a control; remembered contacts counted as current; every DEFEND masked to Hold; every RAID masked to Charge; orbit/encircle/kite claiming their mode without a contact; the default serialized into legacy configs; the runtime not copying the selector. The sources were restored and re-verified identical.

## Commands and results

All run with `--target-dir target/selector-verification`.

| Command | Result |
| --- | --- |
| `cargo test -p ach-core --test selectors` | 16 passed |
| `cargo test -p ach-core` | every suite passes: authority 3, budget 2, contracts 6, formations 7, hierarchy 10, observation 3, production_planner 37, protection 9, scheduler 4, selectors 16 |
| `cargo clippy -p ach-core --all-targets -- -D warnings` | clean |
| `cargo check --workspace --all-targets` | compiles (other crates are unaffected by the new defaulted field) |
| `rustfmt --edition 2024 --check` on `squad.rs`, `runtime.rs`, `selectors.rs` | clean |

I did not run the MiniBAR or runner test suites, which Codex integrates and qualifies.

## Limits and notes for integration

- "Has a contact" means any current contact, not specifically the assigned target. That matches how the heuristic already decides.
- Contact presence for `orbit`/`encircle`/`kite` is evaluated only at selection ticks (every 15 ticks by default). Between selections the retained request holds even if the contact disappears; this is tested and is the existing selection-clock behavior.
- `SquadReport.executing` is still the accepted mode, not a measured one. That is existing behavior, unchanged here.
- Fixed `hold` during a RAID never closes distance, by the spec's instruction not to mask RAID to CHARGE. A baseline comparison will show that as a mission outcome, not a bug.
- A DELAY mission still requires the Sacrifice doctrine in `HierarchyBot::new`; that validation is not part of this task.
- The runner flag (`--selector NAME`) and comparison code are Codex's. `SelectorPolicy::fixed_mode` is available if the runner needs the mapping.
- The `legacy_keys()` list in `selectors.rs` pins the current legacy key set of `BotConfig`. If a future field is deliberately added to `BotConfig`, that test needs the new key.
