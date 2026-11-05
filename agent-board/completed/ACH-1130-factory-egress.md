# ACH-1130 Land-factory aprons and short base egress

Status: COMPLETE / IMPLEMENTED / BOUNDED QUALIFICATION. Owner: Codex + GPT helper. User explicitly requires bot/vehicle factory fronts clear and a short route outside the local base, with measured computational cost. Extends approved construction placement safeguards. Read [plan](../../design-docs/ACH-Factory-Egress-Plan.md).

Root owns security.rs, placement.rs, compact.rs and shared runner integration plus Cargo/native window. Helper owns only new factory_egress.rs and tests/factory_egress.rs; no World/native calls or sibling edits. Claude1129 may continue in a new risk-policy module; coordinate before editing these shared files. Prior native contracts remain frozen/exhausted. No training launch.

## Delivery

[Results](../../design-docs/ACH-Factory-Egress-Results.md) record architecture, measured source252-actor costs, all retained budgets/binaries, 53 focused pure checks, native bot opening qualification and vehicle-specific pure tests. Source/Cargo/native reservations are released. No training or commit. Ongoing risk-policy work remains1129.
