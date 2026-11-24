//! Bounded passive copies of original actor-side producers. Never authority.
use super::*;

pub(super) const MAX_ROWS: usize = 256;
pub(super) const MAX_CONTACTS: usize = 16;
pub(super) const MAX_NODES: usize = 16;
pub(super) const MAX_TRIGGERS: usize = 8;
pub(super) const MAX_CANDIDATES: usize = 64;
pub(super) const MAX_ROW_BYTES: usize = 48 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroundLosWitness {
    pub tick: Tick,
    pub plot: Point2,
    pub half_extent: f32,
    pub observer: Option<UnitId>,
    pub observer_position: Option<Point2>,
    pub observer_range: Option<f32>,
}
impl GroundLosWitness {
    pub(in crate::opening) fn copy(
        s: &ActorSnapshot,
        plot: Point2,
        half_extent: f32,
        observer: Option<UnitId>,
    ) -> Self {
        Self {
            tick: s.tick,
            plot,
            half_extent,
            observer,
            observer_position: observer.and_then(|id| s.own(id).map(|u| u.position)),
            observer_range: observer.and_then(|id| s.own_sight_ranges.get(&id).copied()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeSiteWitness {
    pub node: u16,
    pub ledger_tick: Tick,
    pub knowledge: String,
    pub observed: Option<Tick>,
    pub expires: Option<Tick>,
    /// None means the original LOS producer has not been captured for this node.
    pub ground_los: Option<GroundLosWitness>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvestmentContactWitness {
    pub contact: Contact,
    pub source_status: String,
    pub source_range: Option<f32>,
    pub source_nominal_dps: Option<f32>,
}
impl InvestmentContactWitness {
    fn copy(s: &ActorSnapshot, contact: &Contact) -> Self {
        let mut contact = contact.clone();
        let too_long = contact.identity.as_ref().is_some_and(|n| n.len() > 128);
        if too_long {
            contact.identity = None;
        }
        let profile = contact
            .identity
            .as_ref()
            .and_then(|name| s.profiles.get(name));
        Self {
            source_status: if too_long {
                "identity_oversized"
            } else if profile.is_some() {
                "identified_source_profile"
            } else if contact.identity.is_some() {
                "source_profile_unknown"
            } else {
                "anonymous"
            }
            .into(),
            source_range: profile.map(|p| p.range),
            source_nominal_dps: profile.map(|p| p.combat.nominal_dps),
            contact,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LltTriggerWitness {
    pub builder: UnitId,
    pub asset: UnitId,
    pub asset_definition: Option<String>,
    pub asset_position: Point2,
    pub asset_health: f32,
    pub asset_max_health: f32,
    /// Actual first current contact satisfying the source trigger; may be unarmed.
    pub trigger: InvestmentContactWitness,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RankedSiteWitness {
    pub builder: UnitId,
    pub builder_position: Point2,
    pub definition: String,
    pub position: Point2,
    pub facing: BuildFacing,
    pub node: Option<usize>,
    pub pressure_asset: Option<UnitId>,
    /// Exact original ranker value disambiguates aliased sites reordered by return.
    pub expected_return: f64,
    pub offset_ground_los: Option<GroundLosWitness>,
}
#[derive(Clone, Debug, Default)]
pub(in crate::opening) struct PassSiteWitness {
    pub(super) candidates: Vec<RankedSiteWitness>,
    pub(super) triggers: Vec<LltTriggerWitness>,
    pub(super) candidates_omitted: u64,
    pub(super) triggers_omitted: u64,
}
impl PassSiteWitness {
    pub(in crate::opening) fn trigger(
        &mut self,
        s: &ActorSnapshot,
        builder: UnitId,
        asset: &OwnUnit,
        contact: &Contact,
    ) {
        if self.triggers.len() >= MAX_TRIGGERS {
            self.triggers_omitted = self.triggers_omitted.saturating_add(1);
            return;
        }
        self.triggers.push(LltTriggerWitness {
            builder,
            asset: asset.id,
            asset_definition: (asset.definition.len() <= 128).then(|| asset.definition.clone()),
            asset_position: asset.position,
            asset_health: asset.health,
            asset_max_health: asset.max_health,
            trigger: InvestmentContactWitness::copy(s, contact),
        });
    }
    pub(in crate::opening) fn candidate(&mut self, row: RankedSiteWitness) {
        if self.candidates.len() >= MAX_CANDIDATES {
            self.candidates_omitted = self.candidates_omitted.saturating_add(1);
        } else {
            self.candidates.push(row);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LegalSiteWitness {
    pub builder: UnitId,
    pub definition: String,
    pub position: Point2,
    pub facing: BuildFacing,
    pub source_cost: ResourceAmount,
    pub node_binding: Option<crate::opening::ExtractorNodeBinding>,
    /// Missing means source provenance was not captured; never infer it geometrically.
    pub ranked_site: Option<RankedSiteWitness>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvestmentSiteWitnessRow {
    pub tick: Tick,
    pub decision_index: usize,
    pub offers: Vec<LegalSiteWitness>,
    pub current_contacts: Vec<InvestmentContactWitness>,
    pub nodes: Vec<NodeSiteWitness>,
    pub llt_triggers: Vec<LltTriggerWitness>,
    pub contacts_omitted: u64,
    pub ranked_candidates_omitted: u64,
    pub llt_triggers_omitted: u64,
    pub unknown_facts: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InvestmentSiteWitnesses {
    pub rows: Vec<InvestmentSiteWitnessRow>,
    pub truncated: bool,
    pub dropped_rows: u64,
    pub dropped_nodes: u64,
    pub serialization_failures: u64,
    pub dropped_statuses: u64,
    pub charged_row_bytes: usize,
    pub pass_status_counts: BTreeMap<String, u64>,
    #[serde(skip)]
    nodes: BTreeMap<u16, NodeSiteWitness>,
}
impl InvestmentSiteWitnesses {
    fn node(&mut self, node: u16, tick: Tick) -> Option<&mut NodeSiteWitness> {
        if !self.nodes.contains_key(&node) && self.nodes.len() >= MAX_NODES {
            self.dropped_nodes = self.dropped_nodes.saturating_add(1);
            self.truncated = true;
            return None;
        }
        Some(self.nodes.entry(node).or_insert(NodeSiteWitness {
            node,
            ledger_tick: tick,
            knowledge: "unknown".into(),
            observed: None,
            expires: None,
            ground_los: None,
        }))
    }
    pub(super) fn ground_los(
        &mut self,
        s: &ActorSnapshot,
        node: u16,
        plot: Point2,
        half: f32,
        observer: Option<UnitId>,
    ) {
        if let Some(row) = self.node(node, s.tick) {
            row.ground_los = Some(GroundLosWitness::copy(s, plot, half, observer));
        }
    }
    pub(super) fn ledger(
        &mut self,
        node: u16,
        tick: Tick,
        knowledge: crate::opening::SiteKnowledge,
    ) {
        use crate::opening::SiteKnowledge::*;
        if let Some(row) = self.node(node, tick) {
            row.ledger_tick = tick;
            let (label, observed, expires) = match knowledge {
                Unknown => ("unknown", None, None),
                ObservedVacant { observed, expires } => {
                    ("observed_vacant", Some(observed), Some(expires))
                }
                ObservedOccupied {
                    observed, expires, ..
                } => ("observed_occupied", Some(observed), Some(expires)),
                AttemptRejected {
                    rejected, until, ..
                } => ("attempt_rejected", Some(rejected), Some(until)),
                OwnedBySelf { since } => ("owned", Some(since), None),
            };
            row.knowledge = label.into();
            row.observed = observed;
            row.expires = expires;
        }
    }
    pub(super) fn status(&mut self, status: &str) {
        // Only fixed call-site literals enter this map, never source/user strings.
        if status.len() > 64
            || (!self.pass_status_counts.contains_key(status)
                && self.pass_status_counts.len() >= 32)
        {
            self.dropped_statuses = self.dropped_statuses.saturating_add(1);
            self.truncated = true;
            return;
        }
        let count = self.pass_status_counts.entry(status.into()).or_default();
        *count = count.saturating_add(1);
    }
    pub(super) fn decision(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        offers: &[crate::opening::EconomicConstructionOffer],
        current: &[&Contact],
        pass: Option<PassSiteWitness>,
    ) {
        if self.rows.len() >= MAX_ROWS {
            self.dropped_rows = self.dropped_rows.saturating_add(1);
            self.truncated = true;
            return;
        }
        let pass = pass.unwrap_or_default();
        let mut seen = BTreeSet::new();
        let offers = offers
            .iter()
            .filter(|o| {
                seen.insert(match o.definition.as_str() {
                    "armmex" => 1,
                    "armwin" | "armsolar" => 2,
                    "armllt" => 3,
                    _ => 0,
                })
            })
            .take(4)
            .map(|o| LegalSiteWitness {
                builder: o.builder,
                definition: o.definition.clone(),
                position: o.position,
                facing: o.facing,
                source_cost: o.source_cost,
                node_binding: o.node_binding.clone(),
                ranked_site: pass
                    .candidates
                    .iter()
                    .find(|p| {
                        p.builder == o.builder
                            && p.definition == o.definition
                            && p.position == o.position
                            && p.facing == o.facing
                            && p.expected_return == o.expected_return
                    })
                    .cloned(),
            })
            .collect::<Vec<_>>();
        let current_contacts = current
            .iter()
            .take(MAX_CONTACTS)
            .map(|c| InvestmentContactWitness::copy(s, c))
            .collect::<Vec<_>>();
        let unknown_facts = current_contacts
            .iter()
            .filter(|c| c.source_status != "identified_source_profile")
            .count()
            + offers.iter().filter(|o| o.ranked_site.is_none()).count()
            + pass
                .triggers
                .iter()
                .filter(|t| {
                    t.asset_definition.is_none()
                        || t.trigger.source_status != "identified_source_profile"
                })
                .count()
            + offers
                .iter()
                .filter(|o| o.definition == "armmex")
                .filter(|o| {
                    let Some(site) = &o.ranked_site else {
                        return true;
                    };
                    let Some(node) = site
                        .node
                        .and_then(|n| u16::try_from(n).ok())
                        .and_then(|n| self.nodes.get(&n))
                    else {
                        return true;
                    };
                    node.ledger_tick != s.tick
                        || node.knowledge != "observed_vacant"
                        || node.ground_los.as_ref().is_none_or(|los| {
                            los.observer.is_none()
                                || los.observer_position.is_none()
                                || los.observer_range.is_none()
                                || Some(los.tick) != node.observed
                        })
                })
                .count();
        let row = InvestmentSiteWitnessRow {
            tick: s.tick,
            decision_index: index,
            offers,
            current_contacts,
            nodes: self.nodes.values().cloned().collect(),
            llt_triggers: pass.triggers,
            contacts_omitted: current.len().saturating_sub(MAX_CONTACTS) as u64,
            ranked_candidates_omitted: pass.candidates_omitted,
            llt_triggers_omitted: pass.triggers_omitted,
            unknown_facts: unknown_facts as u64,
        };
        self.retain(row);
    }
    pub(super) fn retain(&mut self, row: InvestmentSiteWitnessRow) {
        // Fixed CLI nests rows below <=16 object/array levels. Charge 32 spaces
        // for EVERY line plus row comma/newline, covering enclosing pretty indent.
        // Serialization failure affects diagnostics only, never acting control.
        let Ok(bytes) = serde_json::to_vec_pretty(&row) else {
            self.serialization_failures = self.serialization_failures.saturating_add(1);
            self.dropped_rows = self.dropped_rows.saturating_add(1);
            self.truncated = true;
            return;
        };
        let lines = bytes.iter().filter(|b| **b == b'\n').count() + 1;
        let charge = bytes.len().saturating_add(32 * lines).saturating_add(2);
        if self.rows.len() >= MAX_ROWS || charge > MAX_ROW_BYTES {
            self.dropped_rows = self.dropped_rows.saturating_add(1);
            self.truncated = true;
            return;
        }
        self.truncated |= row.contacts_omitted > 0
            || row.ranked_candidates_omitted > 0
            || row.llt_triggers_omitted > 0;
        self.charged_row_bytes = self.charged_row_bytes.saturating_add(charge);
        self.rows.push(row);
    }
}
