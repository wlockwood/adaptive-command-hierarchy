# ACH-1060 implementation: scale-aware platoon features v3

Implementation scope: `crates/ach-core/src/platoon_policy.rs` and `crates/ach-core/tests/platoon_features_v3.rs`. Parent owns DensePolicy capacity and CLI integration. No Cargo/native/cache actions or commits performed by this agent.

Schema: `ach-platoon-features-v3`, 76 inputs. The 43 v1 and 21 v2 inputs remain in their original order and use their original code paths and numerical semantics. Twelve appended values:

| Index | Input | Definition |
| --- | --- | --- |
| 64 | own_combat_count_scale | n/(n+16), unique live combat members |
| 65 | current_contacts_scale | n/(n+16), current LOS/radar/sonar contacts |
| 66 | live_squads_scale | n/(n+8), member squads containing a live own unit |
| 67 | own_combat_value_scale | L(sum known own member values) |
| 68 | identified_enemy_combat_value_scale | L(sum known current enemy combat values) |
| 69 | identified_enemy_combat_value_share | known enemy value/(known enemy + known own value), or zero for empty denominator |
| 70 | own_combat_cost_known_fraction | valid known own member costs / live combat members; zero for empty roster |
| 71 | current_enemy_cost_known_fraction | valid known current combat costs / potential current combat contacts; zero for empty set |
| 72 | combat_value_share_known | one iff own roster is nonempty and every own and potential enemy combatant has valid known cost; otherwise zero |
| 73 | own_resource_metal_scale | L(current actor metal stockpile) |
| 74 | own_resource_energy_scale | L(current actor energy stockpile/60) |
| 75 | unknown_current_contacts_scale | n/(n+16), potential combat contacts lacking valid known cost |

`L(v) = ln(1+max(v,0))/(ln(1+max(v,0))+ln(10001))`. It is bounded, has half-height at 10,000 metal-equivalent and has no hard cap. Each unit's full nominal replacement value is `metal + energy/60`, with declared `VALUE_ENERGY_PER_METAL = 60`; health does not discount replacement value. Count transforms are bounded rational functions, deliberately avoiding the v1 hard saturation at 16 and continuing to distinguish 1, 8, 16, 64, 128, 300, 512 and 1024.

Legality: Only actor snapshot members, live own observations, current contacts, profile lookup by own definition or current disclosed contact identity, and own resources are used. No profile-wide aggregation, referee state, initial enemy state, hidden position, authored scenario label, or remembered contact value is read. Identified Factory/Builder/Structure contacts are excluded using their public physical profile role; unidentified contacts remain potential combatants with explicit unknown count and incomplete-value mask. Thus a low known-enemy share must be interpreted with its mask and completeness fraction; it is not a claim that unknown contacts have zero strength. A missing own profile/cost also lowers its own completeness fraction and clears the share-known mask. Full nominal cost is a declared proxy, not validated combat strength.

`new_model_v3(hidden)` creates a zero model. `upgrade_model_v3` accepts v1/v2/v3, copies existing input biases/weights and hidden output rows unchanged, and appends zero weights. Existing v1/v2 checkpoint validation stays strict. Calling `upgrade_model_v2` on v3 returns UnsupportedSchema rather than silently downgrading. `model_features` dispatches by checkpoint schema.

Tests authored before production changes: exact old numerical prefix and logits for v1/v2, hidden=0 and hidden=8; idempotent v3 upgrade; explicit v2 downgrade refusal; monotonic finite counts through 1024; known/unknown contact cost, missing own profile, remembered contact exclusion and unused catalog invariance; old JSON round trip; v3 name order and bad shape rejection. Parent is sole Cargo runner and records validation results. No claim of completed runtime training or gameplay validation here.
