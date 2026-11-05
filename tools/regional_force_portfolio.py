"""ACH-1228 bounded, pure allocation prototype; NOT a runtime controller.

Inputs are synthetic actor/legal-adapter facts. Outputs are commitments to propose,
never transfers, commands, successful defense, calibrated risk or a force purchase.
Metal/energy are separate replacement-value exposure caps, not combat strength.
"""
from dataclasses import dataclass, replace
from itertools import combinations
from math import dist, isfinite


@dataclass(frozen=True)
class Asset:
    unit: int
    original_mission: tuple[int, int]
    position: tuple[float, float]
    approach_radius: float
    sector: str
    state: str  # alive/lost/unknown; explicit legal fact, not absence inference
    observed_at: int
    expires: int  # independent original per-asset obligation expiry


@dataclass(frozen=True)
class Contact:
    unit: int
    position: tuple[float, float]
    source: str
    identified: bool
    observed_at: int
    expires: int


@dataclass(frozen=True)
class Objective:
    id: str
    revision: int
    kind: str
    assets: tuple[int, ...]
    priority: int
    min_groups: int
    metal_limit: float
    energy_limit: float
    expires: int
    construction_guard: bool = False
    target: Contact | None = None
    active: bool = True


@dataclass(frozen=True)
class ForceGroup:
    id: str
    members: tuple[tuple[int, int, int], ...]  # exact unit, owner, epoch
    metal: float
    energy: float
    position: tuple[float, float]
    speed: float  # world units per tick; native units/second require explicit adapter conversion
    ground_range: float
    damaging: bool
    ready: bool
    front_capacity: int
    phase: str  # reserve/assigned/reset_pending/delivery_pending
    assignment: str | None = None
    participating: bool = False  # distinct supplied observation, never inferred


@dataclass(frozen=True)
class Witness:
    group: str
    target: int
    station: tuple[float, float]
    path_length: float
    path_clear: bool | None
    fire_legal: bool | None
    observed_at: int
    expires: int
    members: tuple[tuple[int, int, int], ...]  # captured exact full group bindings
    max_response_ticks: int = 30


@dataclass(frozen=True)
class Retirement:
    objective: str
    revision: int
    parent: int
    assets: tuple[int, ...]
    issued: int
    expires: int
    reason: str


@dataclass(frozen=True)
class Portfolio:
    schema_version: int
    parent: int
    revision: int
    issued: int
    expires: int
    metal_limit: float
    energy_limit: float
    assets: tuple[Asset, ...]
    objectives: tuple[Objective, ...]
    retirements: tuple[Retirement, ...] = ()


@dataclass(frozen=True)
class ObjectiveResult:
    state: str
    reason: str
    groups: tuple[str, ...]
    committed_metal: float
    committed_energy: float
    physical_scope: str = "modeled_candidate; exposure_and_outcome_unknown"


@dataclass(frozen=True)
class Plan:
    objectives: dict[str, ObjectiveResult]
    commitments: dict[str, str]
    asset_truth: dict[int, str]
    idle_reserve: tuple[str, ...]
    pending: tuple[str, ...]
    actual_participants: tuple[str, ...]
    total_committed_metal: float
    total_committed_energy: float


def _finite(values):
    return all(isfinite(x) and x >= 0 for x in values)


def _point(point):
    return len(point) == 2 and all(isfinite(x) for x in point)


def _validate(p, groups, now):
    if (p.schema_version != 1 or p.parent <= 0 or p.revision <= 0
            or not p.issued <= now < p.expires
            or not _finite([p.metal_limit, p.energy_limit])
            or len(p.assets) > 32 or len(p.objectives) > 32 or len(groups) > 16):
        raise ValueError("invalid/expired or out-of-prototype-bound portfolio")
    assets = {a.unit: a for a in p.assets}
    objectives = {o.id: o for o in p.objectives}
    if len(assets) != len(p.assets) or len(objectives) != len(p.objectives):
        raise ValueError("duplicate obligation identity")
    receipts = {r.objective: r for r in p.retirements}
    if len(receipts) != len(p.retirements) or len(receipts) > 32:
        raise ValueError("duplicate or unbounded retirement history")
    for a in p.assets:
        if (a.unit <= 0 or len(a.original_mission) != 2
                or min(a.original_mission) <= 0 or not _point(a.position)
                or not _finite([a.approach_radius]) or not a.sector
                or not 0 <= a.observed_at <= now or a.expires <= 0
                or a.state not in {"alive", "lost", "unknown"}):
            raise ValueError("invalid per-asset fact")
    for o in p.objectives:
        if (not o.id or o.revision <= 0 or o.kind not in {"defend", "raid"}
                or not 1 <= o.min_groups <= 16 or not 0 <= o.priority <= 255
                or not _finite([o.metal_limit, o.energy_limit])
                or len(set(o.assets)) != len(o.assets) or not set(o.assets) <= assets.keys()
                or (o.kind == "defend" and not o.assets)
                or (o.kind == "raid" and (o.assets or o.target is None))):
            raise ValueError("invalid objective")
        receipt = receipts.get(o.id)
        if not o.active and (receipt is None or receipt.parent != p.parent
                             or receipt.revision + 1 != o.revision
                             or receipt.assets != o.assets
                             or not receipt.issued <= now
                             or not receipt.issued < receipt.expires <= p.expires
                             or not receipt.reason):
            raise ValueError("inactive obligation lacks exact retirement receipt")
        if o.active and receipt is not None:
            raise ValueError("retired objective cannot silently reactivate")
    if not receipts.keys() <= objectives.keys():
        raise ValueError("orphaned retirement history")
    members, ids = set(), set()
    for g in groups:
        if (not g.id or g.id in ids or not 1 <= len(g.members) <= 128
                or not _finite([g.metal, g.energy, g.speed, g.ground_range])
                or not _point(g.position) or not 1 <= g.front_capacity <= 16
                or g.phase not in {"reserve", "assigned", "reset_pending", "delivery_pending"}
                or (g.phase == "reserve" and g.assignment is not None)
                or (g.phase != "reserve" and g.assignment not in objectives)):
            raise ValueError("invalid force group")
        ids.add(g.id)
        for member in g.members:
            if len(member) != 3 or min(member) <= 0 or member[0] in members:
                raise ValueError("duplicate or invalid unit/token")
            members.add(member[0])


def retire(p, approval, now, *, guard_handoff_acked=False):
    """Record explicit canceled protection. Never changes a force token/assignment."""
    _validate(p, [], now)
    o = next((o for o in p.objectives if o.id == approval.objective), None)
    if (o is None or not o.active or approval.parent != p.parent
            or approval.revision != o.revision or approval.assets != o.assets
            or not approval.issued <= now < approval.expires <= p.expires
            or not approval.reason or (o.construction_guard and not guard_handoff_acked)):
        raise ValueError("retirement needs exact current parent approval/guard handoff")
    return replace(p, revision=p.revision + 1,
                   objectives=tuple(replace(x, revision=x.revision + 1, active=False)
                                    if x.id == o.id else x for x in p.objectives),
                   retirements=p.retirements + (approval,))


def _covers(g, a, facts, now):
    rows = [w for w in facts if w.group == g.id and w.target == a.unit]
    if len(rows) != 1:
        return False
    w = rows[0]
    return (g.phase in {"reserve", "assigned"} and g.ready and g.damaging
            and g.speed > 0 and g.ground_range > 0 and _point(w.station)
            and _finite([w.path_length, w.max_response_ticks])
            and w.observed_at == now < w.expires and w.path_clear is True
            and w.members == g.members
            and w.fire_legal is True
            and w.path_length + 1e-6 >= dist(g.position, w.station)
            and w.path_length / g.speed <= w.max_response_ticks
            and dist(w.station, a.position) + a.approach_radius <= g.ground_range)


def _physical_candidate(groups, assets, facts, now):
    # Bipartite matching prevents two concurrent fronts spending one group's
    # response capacity twice, even when its nominal disk overlaps both.
    sectors = sorted({a.sector for a in assets})
    slots = [(g, n) for g in groups for n in range(g.front_capacity)]
    held = {}

    def assign(sector, visited):
        for i, (g, _) in enumerate(slots):
            if i in visited or not all(_covers(g, a, facts, now)
                                       for a in assets if a.sector == sector):
                continue
            visited.add(i)
            if i not in held or assign(held[i], visited):
                held[i] = sector
                return True
        return False

    return bool(sectors) and all(assign(sector, set()) for sector in sectors)


def evaluate(p, groups, facts, now):
    """Plan bounded indivisible commitments while preserving all existing leases.

    New groups need external reset/delivery ACKs. Priority never steals a lease.
    Per-asset truth has no aggregate-success shortcut. Coverage witnesses are
    current legal-model assertions, NOT evidence of actual interception/survival.
    """
    groups, facts = tuple(groups), tuple(facts)
    _validate(p, groups, now)
    if len(facts) > 512:
        raise ValueError("witness bound exceeded")
    assets = {a.unit: a for a in p.assets}
    asset_truth = {a.unit: (a.state if a.state == "lost" or a.observed_at == now else "unknown")
                   for a in p.assets}
    commitments = {g.id: g.assignment for g in groups if g.assignment is not None}
    result, defense_unresolved = {}, False
    guards_active = any(o.active and o.construction_guard and now < o.expires
                        for o in p.objectives)
    ordered = sorted(p.objectives,
                     key=lambda o: (o.kind == "raid", not o.construction_guard, -o.priority, o.id))
    for o in ordered:
        existing = [g for g in groups if g.assignment == o.id]
        chosen = existing
        state, reason = "deferred", "insufficient_free_force"
        targets = [assets[a] for a in o.assets]
        if not o.active:
            state, reason = "retired_by_parent", "original_obligation_retained_in_history"
        elif now >= o.expires:
            state, reason = "expired", "explicit_stop_handoff_required"
        elif any(a.state == "lost" for a in targets):
            state, reason = "asset_loss", "exact_asset_loss_preserved"
        elif any(now >= a.expires for a in targets):
            reason = "asset_obligation_expired_unresolved"
        elif any(asset_truth[a.unit] == "unknown" for a in targets):
            reason = "asset_state_unknown"
        elif o.kind == "raid" and (o.target.source != "los" or not o.target.identified
                                    or not o.target.observed_at == now < o.target.expires
                                    or o.target.unit <= 0 or not _point(o.target.position)):
            reason = "target_unknown_or_stale"
        elif o.kind == "raid" and guards_active:
            reason = "construction_guard_active"
        elif o.kind == "raid" and defense_unresolved:
            reason = "defense_unresolved"
        else:
            if o.kind == "raid":
                targets = [Asset(o.target.unit, (1, 1), o.target.position, 0, "raid", "alive", now, o.expires)]
            free = sorted((g for g in groups if g.id not in commitments and g.phase == "reserve"),
                          key=lambda g: g.id)
            found = False
            enough_groups, within_budget = False, False
            for count in range(len(free) + 1):
                for extra in combinations(free, count):
                    candidate = existing + list(extra)
                    if sum(g.ready and g.damaging and g.phase in {"reserve", "assigned"}
                           for g in candidate) < o.min_groups:
                        continue
                    enough_groups = True
                    if (sum(g.metal for g in candidate) > o.metal_limit
                            or sum(g.energy for g in candidate) > o.energy_limit
                            or sum(g.metal for g in groups if g.id in commitments)
                            + sum(g.metal for g in extra) > p.metal_limit
                            or sum(g.energy for g in groups if g.id in commitments)
                            + sum(g.energy for g in extra) > p.energy_limit):
                        continue
                    within_budget = True
                    if _physical_candidate(candidate, targets, facts, now):
                        chosen, found = candidate, True
                        break
                if found:
                    break
            if found:
                for g in chosen:
                    commitments[g.id] = o.id
                state = ("proposed_reset_delivery" if any(g.assignment is None for g in chosen)
                         else "committed")
                reason = "modeled_coverage_and_budget; actual_effect_unknown"
            elif (sum(g.metal for g in existing) > o.metal_limit
                  or sum(g.energy for g in existing) > o.energy_limit):
                reason = "existing_commitment_over_cap"
            elif any(g.phase in {"reset_pending", "delivery_pending"} for g in existing):
                reason = "reset_or_delivery_pending"
            elif within_budget:
                reason = "physical_coverage_unproven"
            elif enough_groups:
                reason = "force_budget_exceeded"
        if o.kind == "defend" and o.active and state not in {"committed", "proposed_reset_delivery"}:
            defense_unresolved = True
        result[o.id] = ObjectiveResult(state, reason, tuple(g.id for g in chosen),
                                       sum(g.metal for g in chosen), sum(g.energy for g in chosen))
    return Plan(result, commitments, asset_truth,
                tuple(g.id for g in groups if g.phase == "reserve" and g.id not in commitments),
                tuple(g.id for g in groups if g.phase in {"reset_pending", "delivery_pending"}),
                tuple(g.id for g in groups if g.phase == "assigned" and g.participating),
                sum(g.metal for g in groups if g.id in commitments),
                sum(g.energy for g in groups if g.id in commitments))
