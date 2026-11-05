//! Actor-legal knowledge about public metal nodes (ACH-1138).
//!
//! Node positions and yields are public map data. Whether a node is occupied is
//! hidden state: this ledger only accepts explicit, trusted, local evidence
//! (confirmed sight of the footprint, contacts, own structures, a coarse
//! placement rejection). It never queries a World. The absence of a contact is
//! not proof of vacancy: only a footprint seen with terrain-clear line of sight
//! can prove it, and only for a short time. Radar, sonar, ghosts and remembered
//! contacts can mark a node occupied but can never mark it vacant. A site that
//! has never been observed is `Unknown` and is never offered.
//!
//! All TTLs and cooldowns are prototype policy chosen conservatively, not BAR
//! source facts. State is a fixed-size vector (one small record per public
//! node), so it cannot grow with game length or evidence volume.
//!
//! Host responsibilities (checked by the caller, passed in as `HostChecks`):
//! safe route/exposure to the site and an actual claimed-contact check. The
//! ledger reports a placement rejection only as "rejected here", never as an
//! enemy identity or a reason.
use ach_core::terrain::PublicMetalNode;
use ach_core::{Contact, Point2, Tick, UnitId, Visibility};

/// Hard bound on tracked nodes (public lists are far smaller).
pub const MAX_EXPANSION_NODES: usize = 128;
/// Contacts processed per ingest call; extras are ignored (counted by caller).
pub const MAX_EXPANSION_CONTACTS: usize = 512;
const TICKS_PER_SECOND: f32 = 30.;
const MAX_POSITION_ERROR: f32 = 256.;

/// Index into the public `TerrainKnowledge::metal_nodes` list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKey(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpansionError {
    InvalidConfig,
    TooManyNodes,
    InvalidNode,
}

/// Prototype policy. Defaults are deliberately conservative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExpansionConfig {
    /// Confirmed-vacant knowledge is trusted for this long (default 20 s).
    pub vacant_ttl: u64,
    /// Occupancy seen in line of sight / as a ghost is kept this long (5 min).
    pub occupied_sight_ttl: u64,
    /// Radar/sonar/remembered occupancy is kept this long (30 s). Expiry only
    /// returns the node to `Unknown`, which is still never offered.
    pub occupied_inferred_ttl: u64,
    /// First placement-rejection cooldown (30 s); doubles per repeat.
    pub rejection_cooldown: u64,
    /// Cap for the doubling (4 min).
    pub max_rejection_cooldown: u64,
    /// A contact this close (plus its capped position error) marks the node
    /// occupied. Matches the 120-unit radius economy.rs already uses.
    pub contact_radius: f32,
    /// Footprint radius that must be inside sight to prove vacancy.
    pub footprint_radius: f32,
    /// Own/claimed spacing used for own-structure matching (economy.rs: 160).
    pub claim_radius: f32,
}

impl Default for ExpansionConfig {
    fn default() -> Self {
        Self {
            vacant_ttl: 600,
            occupied_sight_ttl: 9000,
            occupied_inferred_ttl: 900,
            rejection_cooldown: 900,
            max_rejection_cooldown: 7200,
            contact_radius: 120.,
            footprint_radius: 64.,
            claim_radius: 160.,
        }
    }
}

impl ExpansionConfig {
    pub fn validate(&self) -> Result<(), ExpansionError> {
        let radii = [
            self.contact_radius,
            self.footprint_radius,
            self.claim_radius,
        ];
        if self.vacant_ttl == 0
            || self.occupied_sight_ttl == 0
            || self.occupied_inferred_ttl == 0
            || self.rejection_cooldown == 0
            || self.max_rejection_cooldown < self.rejection_cooldown
            || radii.iter().any(|r| !r.is_finite() || *r <= 0.)
        {
            return Err(ExpansionError::InvalidConfig);
        }
        Ok(())
    }
}

/// How an occupancy claim was sensed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    Sight,
    Radar,
    Sonar,
    Ghost,
    Remembered,
}

impl Provenance {
    fn sight_grade(self) -> bool {
        matches!(self, Self::Sight | Self::Ghost)
    }
    fn of(v: Visibility) -> Self {
        match v {
            Visibility::LineOfSight => Self::Sight,
            Visibility::Radar => Self::Radar,
            Visibility::Sonar => Self::Sonar,
            Visibility::Ghost => Self::Ghost,
            Visibility::Remembered => Self::Remembered,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceClaim {
    /// Observer saw the whole footprint with terrain-clear line of sight and
    /// nothing there. Both flags must be true or the claim is ignored.
    Vacant {
        footprint_visible: bool,
        terrain_clear: bool,
    },
    Occupied {
        provenance: Provenance,
    },
    /// One of our own structures stands at the node.
    OwnStructure,
    /// Our structure there was lost/destroyed. Says nothing about who is there.
    OwnStructureLost,
    /// The engine/host refused a placement at the node. Coarse by design: no
    /// reason, no enemy identity.
    PlacementRejected,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SiteEvidence {
    pub node: NodeKey,
    /// Tick the evidence was observed (not when it was ingested).
    pub tick: Tick,
    pub observer: Option<UnitId>,
    pub claim: EvidenceClaim,
}

impl SiteEvidence {
    pub fn vacant(
        node: NodeKey,
        tick: Tick,
        observer: Option<UnitId>,
        footprint_visible: bool,
        terrain_clear: bool,
    ) -> Self {
        Self {
            node,
            tick,
            observer,
            claim: EvidenceClaim::Vacant {
                footprint_visible,
                terrain_clear,
            },
        }
    }
    pub fn occupied(node: NodeKey, tick: Tick, provenance: Provenance) -> Self {
        Self {
            node,
            tick,
            observer: None,
            claim: EvidenceClaim::Occupied { provenance },
        }
    }
    pub fn rejected(node: NodeKey, tick: Tick) -> Self {
        Self {
            node,
            tick,
            observer: None,
            claim: EvidenceClaim::PlacementRejected,
        }
    }
    pub fn own(node: NodeKey, tick: Tick) -> Self {
        Self {
            node,
            tick,
            observer: None,
            claim: EvidenceClaim::OwnStructure,
        }
    }
    pub fn own_lost(node: NodeKey, tick: Tick) -> Self {
        Self {
            node,
            tick,
            observer: None,
            claim: EvidenceClaim::OwnStructureLost,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreReason {
    UnknownNode,
    FutureTick,
    /// Not newer than what the ledger already holds for this node.
    Stale,
    /// Vacancy needs the whole footprint visible with clear terrain LOS.
    VacancyNotConfirmed,
    /// Already our own structure; report its loss first.
    OwnedBySelf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceOutcome {
    Applied,
    Ignored(IgnoreReason),
}

/// Effective knowledge about a node at a given tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SiteKnowledge {
    Unknown,
    ObservedVacant {
        observed: Tick,
        expires: Tick,
    },
    ObservedOccupied {
        observed: Tick,
        expires: Tick,
        provenance: Provenance,
    },
    AttemptRejected {
        rejected: Tick,
        until: Tick,
        count: u32,
    },
    OwnedBySelf {
        since: Tick,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HostChecks {
    /// Route to the site is safe under the host's route/exposure analysis.
    pub route_safe: bool,
    /// Exposure at the site is acceptable under the host's own risk policy.
    pub exposure_acceptable: bool,
    /// An actual claimed/known contact or own claim conflicts at the site.
    pub contact_conflict: bool,
}

impl HostChecks {
    pub fn clear() -> Self {
        Self {
            route_safe: true,
            exposure_acceptable: true,
            contact_conflict: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithholdReason {
    UnknownNode,
    ZeroYield,
    /// Never observed, or knowledge expired. Absence of contact is not proof.
    NoFreshVacancy,
    Occupied,
    RejectedCooldown,
    OwnedBySelf,
    ContactConflict,
    UnsafeRoute,
    ExposureTooHigh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferDecision {
    Offer { observed: Tick, expires: Tick },
    Withhold(WithholdReason),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SiteOffer {
    pub node: NodeKey,
    pub position: Point2,
    pub yield_value: f32,
    pub observed: Tick,
    pub expires: Tick,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Unknown,
    Vacant {
        observed: Tick,
    },
    Occupied {
        observed: Tick,
        provenance: Provenance,
    },
    Own {
        since: Tick,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rejection {
    tick: Tick,
    until: Tick,
    count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Record {
    base: Base,
    rejection: Option<Rejection>,
}

/// Bounded per-side ledger. Deterministic: equal evidence gives equal state.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpansionLedger {
    cfg: ExpansionConfig,
    positions: Vec<Point2>,
    yields: Vec<f32>,
    records: Vec<Record>,
}

impl ExpansionLedger {
    /// Build from the public node list; keys are indices into it.
    pub fn new(nodes: &[PublicMetalNode], cfg: ExpansionConfig) -> Result<Self, ExpansionError> {
        cfg.validate()?;
        if nodes.len() > MAX_EXPANSION_NODES {
            return Err(ExpansionError::TooManyNodes);
        }
        if nodes
            .iter()
            .any(|n| !n.x.is_finite() || !n.z.is_finite() || !n.yield_value.is_finite())
        {
            return Err(ExpansionError::InvalidNode);
        }
        Ok(Self {
            cfg,
            positions: nodes.iter().map(|n| Point2::new(n.x, n.z)).collect(),
            yields: nodes.iter().map(|n| n.yield_value).collect(),
            records: vec![
                Record {
                    base: Base::Unknown,
                    rejection: None
                };
                nodes.len()
            ],
        })
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
    pub fn config(&self) -> &ExpansionConfig {
        &self.cfg
    }
    pub fn position(&self, node: NodeKey) -> Option<Point2> {
        self.positions.get(node.0 as usize).copied()
    }
    pub fn keys(&self) -> impl Iterator<Item = NodeKey> + '_ {
        (0..self.positions.len()).map(|i| NodeKey(i as u16))
    }
    /// Nearest public node within `radius` of `p` (ties to the lower key).
    pub fn key_near(&self, p: Point2, radius: f32) -> Option<NodeKey> {
        if !p.finite() {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for (i, q) in self.positions.iter().enumerate() {
            let d = p.distance(*q);
            if d <= radius && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, i));
            }
        }
        best.map(|(_, i)| NodeKey(i as u16))
    }

    fn occupied_ttl(&self, p: Provenance) -> u64 {
        if p.sight_grade() {
            self.cfg.occupied_sight_ttl
        } else {
            self.cfg.occupied_inferred_ttl
        }
    }

    /// Apply one piece of trusted local evidence at `now`.
    pub fn apply(&mut self, now: Tick, ev: SiteEvidence) -> EvidenceOutcome {
        use EvidenceOutcome::*;
        use IgnoreReason::*;
        let i = ev.node.0 as usize;
        if i >= self.records.len() {
            return Ignored(UnknownNode);
        }
        if ev.tick > now {
            return Ignored(FutureTick);
        }
        let cfg = self.cfg;
        let rec = &mut self.records[i];
        let base_tick = match rec.base {
            Base::Vacant { observed } | Base::Occupied { observed, .. } => Some(observed),
            Base::Own { since } => Some(since),
            Base::Unknown => None,
        };
        match ev.claim {
            EvidenceClaim::Vacant {
                footprint_visible,
                terrain_clear,
            } => {
                if !footprint_visible || !terrain_clear {
                    return Ignored(VacancyNotConfirmed);
                }
                if matches!(rec.base, Base::Own { .. }) {
                    return Ignored(OwnedBySelf);
                }
                // Strictly newer than prior vacancy/occupancy and any rejection:
                // a tie never overturns conservative evidence.
                if base_tick.is_some_and(|t| ev.tick <= t)
                    || rec.rejection.is_some_and(|r| ev.tick <= r.tick)
                {
                    return Ignored(Stale);
                }
                rec.base = Base::Vacant { observed: ev.tick };
            }
            EvidenceClaim::Occupied { provenance } => {
                if matches!(rec.base, Base::Own { .. }) {
                    return Ignored(OwnedBySelf);
                }
                if base_tick.is_some_and(|t| ev.tick < t) {
                    return Ignored(Stale);
                }
                rec.base = Base::Occupied {
                    observed: ev.tick,
                    provenance,
                };
            }
            EvidenceClaim::OwnStructure => {
                if matches!(rec.base, Base::Own { since } if ev.tick < since) {
                    return Ignored(Stale);
                }
                rec.base = Base::Own { since: ev.tick };
                rec.rejection = None;
            }
            EvidenceClaim::OwnStructureLost => {
                let Base::Own { since } = rec.base else {
                    return Ignored(Stale);
                };
                if ev.tick < since {
                    return Ignored(Stale);
                }
                // Losing a structure proves nothing about who holds the site.
                rec.base = Base::Unknown;
            }
            EvidenceClaim::PlacementRejected => {
                if matches!(rec.base, Base::Own { .. }) {
                    return Ignored(OwnedBySelf);
                }
                if rec.rejection.is_some_and(|r| ev.tick < r.tick) {
                    return Ignored(Stale);
                }
                let count = match rec.rejection {
                    // Forget escalation after a long quiet period.
                    Some(r)
                        if ev.tick.0 <= r.until.0.saturating_add(cfg.max_rejection_cooldown) =>
                    {
                        r.count.saturating_add(1).min(32)
                    }
                    _ => 1,
                };
                let shift = (count - 1).min(16);
                let span = cfg
                    .rejection_cooldown
                    .saturating_mul(1u64 << shift)
                    .min(cfg.max_rejection_cooldown);
                rec.rejection = Some(Rejection {
                    tick: ev.tick,
                    until: Tick(ev.tick.0.saturating_add(span)),
                    count,
                });
                // Anything seen before the rejection no longer proves the site
                // is placeable.
                if matches!(rec.base, Base::Vacant { .. }) {
                    rec.base = Base::Unknown;
                }
            }
        }
        Applied
    }

    /// Fold current contacts near nodes into occupancy evidence. A contact is
    /// not necessarily a structure, so this is deliberately conservative.
    /// Returns the number of node updates applied.
    pub fn ingest_contacts(&mut self, now: Tick, contacts: &[Contact]) -> usize {
        self.ingest_contacts_with_bound_nodes(now,contacts,&[])
    }

    /// Exact resource identities supplement the SAME original contact pass.
    /// Local coverage, contact age/provenance and ledger clocks remain original.
    pub(super) fn ingest_contacts_with_bound_nodes(
        &mut self,now:Tick,contacts:&[Contact],bound_nodes:&[Option<NodeKey>],
    )->usize {
        let mut applied = 0;
        for (contact_index,c) in contacts.iter().take(MAX_EXPANSION_CONTACTS).enumerate() {
            if !c.position.finite() {
                continue;
            }
            let observed = contact_tick(now, c);
            let provenance = Provenance::of(c.visibility);
            for i in 0..self.positions.len() {
                if (self.contact_covers(c, i)
                    || bound_nodes.get(contact_index).copied().flatten()==Some(NodeKey(i as u16)))
                    && self.apply(
                        now,
                        SiteEvidence::occupied(NodeKey(i as u16), observed, provenance),
                    ) == EvidenceOutcome::Applied
                {
                    applied += 1;
                }
            }
        }
        applied
    }

    fn contact_covers(&self, c: &Contact, node: usize) -> bool {
        let err = if c.position_error.is_finite() {
            c.position_error.clamp(0., MAX_POSITION_ERROR)
        } else {
            MAX_POSITION_ERROR
        };
        self.positions[node].distance(c.position) <= self.cfg.contact_radius + err
    }

    /// One owned observer at `pos` with effective ground sight `sight_radius`.
    /// Nodes whose whole footprint is inside that sight and for which the host
    /// confirms terrain-clear LOS, and that have no contact near them in
    /// `contacts`, become `ObservedVacant`. Nodes with a contact become
    /// occupied instead (via `ingest_contacts`). Returns vacant updates.
    pub fn observe_sight_sweep(
        &mut self,
        now: Tick,
        observer: UnitId,
        pos: Point2,
        sight_radius: f32,
        contacts: &[Contact],
        terrain_clear: &dyn Fn(Point2, Point2) -> bool,
    ) -> usize {
        if !pos.finite() || !sight_radius.is_finite() || sight_radius <= 0. {
            return 0;
        }
        self.ingest_contacts(now, contacts);
        let mut applied = 0;
        for i in 0..self.positions.len() {
            let node = self.positions[i];
            if !footprint_in_sight(pos, sight_radius, node, self.cfg.footprint_radius) {
                continue;
            }
            if contacts
                .iter()
                .take(MAX_EXPANSION_CONTACTS)
                .any(|c| c.position.finite() && self.contact_covers(c, i))
            {
                continue;
            }
            let clear = terrain_clear(pos, node);
            let ev = SiteEvidence::vacant(NodeKey(i as u16), now, Some(observer), true, clear);
            if self.apply(now, ev) == EvidenceOutcome::Applied {
                applied += 1;
            }
        }
        applied
    }

    /// Effective knowledge at `now`, applying expiry and cooldown.
    pub fn knowledge(&self, node: NodeKey, now: Tick) -> Option<SiteKnowledge> {
        let rec = self.records.get(node.0 as usize)?;
        if let Some(r) = rec.rejection {
            if now < r.until {
                return Some(SiteKnowledge::AttemptRejected {
                    rejected: r.tick,
                    until: r.until,
                    count: r.count,
                });
            }
        }
        Some(match rec.base {
            Base::Unknown => SiteKnowledge::Unknown,
            Base::Own { since } => SiteKnowledge::OwnedBySelf { since },
            Base::Vacant { observed } => {
                let expires = Tick(observed.0.saturating_add(self.cfg.vacant_ttl));
                if now < expires {
                    SiteKnowledge::ObservedVacant { observed, expires }
                } else {
                    SiteKnowledge::Unknown
                }
            }
            Base::Occupied {
                observed,
                provenance,
            } => {
                let expires = Tick(observed.0.saturating_add(self.occupied_ttl(provenance)));
                if now < expires {
                    SiteKnowledge::ObservedOccupied {
                        observed,
                        expires,
                        provenance,
                    }
                } else {
                    SiteKnowledge::Unknown
                }
            }
        })
    }

    /// Drop expired state so snapshots/serializers see canonical records.
    /// Does not change any `knowledge()` result.
    pub fn expire(&mut self, now: Tick) {
        for i in 0..self.records.len() {
            let key = NodeKey(i as u16);
            let k = self.knowledge(key, now);
            let rec = &mut self.records[i];
            if rec.rejection.is_some_and(|r| now >= r.until) {
                // Keep count for escalation memory until it can no longer matter.
                let r = rec.rejection.unwrap();
                if now.0 > r.until.0.saturating_add(self.cfg.max_rejection_cooldown) {
                    rec.rejection = None;
                }
            }
            if matches!(k, Some(SiteKnowledge::Unknown)) && !matches!(rec.base, Base::Own { .. }) {
                rec.base = Base::Unknown;
            }
        }
    }

    /// Decide whether the node may be offered to the economy at `now`.
    pub fn decide(&self, node: NodeKey, now: Tick, checks: HostChecks) -> OfferDecision {
        use OfferDecision::Withhold as W;
        use WithholdReason::*;
        let i = node.0 as usize;
        if i >= self.records.len() {
            return W(UnknownNode);
        }
        if self.yields[i] <= 0. {
            return W(ZeroYield);
        }
        match self.knowledge(node, now) {
            Some(SiteKnowledge::AttemptRejected { .. }) => W(RejectedCooldown),
            Some(SiteKnowledge::OwnedBySelf { .. }) => W(OwnedBySelf),
            Some(SiteKnowledge::ObservedOccupied { .. }) => W(Occupied),
            Some(SiteKnowledge::Unknown) | None => W(NoFreshVacancy),
            Some(SiteKnowledge::ObservedVacant { observed, expires }) => {
                if checks.contact_conflict {
                    W(ContactConflict)
                } else if !checks.route_safe {
                    W(UnsafeRoute)
                } else if !checks.exposure_acceptable {
                    W(ExposureTooHigh)
                } else {
                    OfferDecision::Offer { observed, expires }
                }
            }
        }
    }

    /// All offerable nodes, nearest to `origin` first (then higher yield, then
    /// lower key). `checks` supplies the host's per-node route/exposure/contact
    /// facts.
    pub fn offers(
        &self,
        now: Tick,
        origin: Point2,
        checks: &dyn Fn(NodeKey) -> HostChecks,
    ) -> Vec<SiteOffer> {
        let mut out = vec![];
        for key in self.keys() {
            if let OfferDecision::Offer { observed, expires } = self.decide(key, now, checks(key)) {
                let i = key.0 as usize;
                out.push(SiteOffer {
                    node: key,
                    position: self.positions[i],
                    yield_value: self.yields[i],
                    observed,
                    expires,
                    distance: origin.distance(self.positions[i]),
                });
            }
        }
        out.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then(b.yield_value.total_cmp(&a.yield_value))
                .then(a.node.cmp(&b.node))
        });
        out
    }
}

/// The footprint disc lies wholly inside the observer's sight disc.
pub fn footprint_in_sight(
    observer: Point2,
    sight_radius: f32,
    node: Point2,
    footprint_radius: f32,
) -> bool {
    observer.finite()
        && node.finite()
        && sight_radius.is_finite()
        && footprint_radius.is_finite()
        && observer.distance(node) + footprint_radius <= sight_radius
}

fn contact_tick(now: Tick, c: &Contact) -> Tick {
    let age = if c.age_seconds.is_finite() && c.age_seconds > 0. {
        (c.age_seconds * TICKS_PER_SECOND).min(1.0e9) as u64
    } else {
        0
    };
    Tick(now.0.saturating_sub(age))
}
