//! Opt-in observed producer evidence. This module never searches or decides.
use crate::{CommandProposal, Contact, OwnUnit, OwnershipRecord, Point2, UnitProfile};
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "ach-route-producer-evidence-v1";
pub const MAX_INPUT_UNITS: usize = 16;
pub const MAX_INPUT_CONTACTS: usize = 16;
pub const MAX_INPUT_COMMANDS: usize = 16;
pub const MAX_UPDATES: usize = 16;
pub const MAX_CANDIDATE_POINTS: usize = 4096;
pub const MAX_GUARD_RANGES: usize = 64;

/// A produced candidate or an explicit absence. N/A never becomes an empty
/// successful route and never triggers a second search to fill evidence.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag="state",rename_all="snake_case",deny_unknown_fields)]
pub enum CandidateGeometry {
    Produced { points: Vec<[f32;2]> },
    Unavailable { reason: String },
    NotProduced { reason: String },
}
impl CandidateGeometry {
    pub fn observed(points: Option<&[Point2]>, failure: Option<&str>) -> Self {
        match points {
            Some(points) if points.len() <= MAX_CANDIDATE_POINTS => Self::Produced {
                points: points.iter().map(|p|[p.x,p.z]).collect()
            },
            Some(_) => Self::Unavailable {reason:"capture_point_bound_exceeded".into()},
            None => Self::Unavailable {reason:failure.unwrap_or("producer_returned_no_candidate").into()},
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteUpdateEvidence {
    pub unit: u64,
    pub proposal_id: u64,
    pub owner: u64,
    pub epoch: u64,
    pub goal: [f32;2],
    pub pin_class_hash: Option<u64>,
    pub pin_goal_bits: Option<[u32;2]>,
    pub prior_selected_tick: Option<u64>,
    pub prior_geometry_signature: Option<u64>,
    pub prior_selection_signature: Option<u64>,
    pub geometry_signature: u64,
    pub selection_signature: u64,
    pub geometry_revalidated: bool,
    pub selection_age_due: bool,
    pub selection_signature_changed: bool,
    pub direct_segment_proved: bool,
    pub required_searches: usize,
    pub searches_before: usize,
    pub searches_after: usize,
    pub maximum_searches: usize,
    pub refresh_deferred: bool,
    pub reused: bool,
    /// Actual paths from THIS producer invocation. A cache hit is N/A here;
    /// the prior full geometry remains identified by selected tick/signatures.
    pub candidates: [CandidateGeometry;2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteProducerEvidence {
    pub schema: String,
    pub tick: u64,
    pub roster: Vec<OwnershipRecord>,
    pub own_units: Vec<OwnUnit>,
    pub contacts: Vec<Contact>,
    pub movement_classes: Vec<(u64,String)>,
    /// Exact actor profiles used by current own units or identified contacts.
    /// Absence remains explicit; an anonymous contact never gains a profile.
    pub used_profiles: Vec<UnitProfile>,
    pub mission: Option<crate::MissionOrder>,
    pub paused_units: Vec<u64>,
    pub passed_guards: Vec<(u64,serde_json::Value)>,
    pub input_commands: Vec<CommandProposal>,
    pub updates: Vec<RouteUpdateEvidence>,
    pub overflow: bool,
}

impl RouteProducerEvidence {
    /// Enforce all input caps before copying. An over-limit capture becomes
    /// incomplete evidence; it cannot stop or change the ordinary navigator.
    pub fn begin(snapshot:&crate::ActorSnapshot,roster:&crate::Roster,commands:&[CommandProposal])->Self {
        let mut value=Self {schema:SCHEMA.into(),tick:snapshot.tick.0,roster:vec![],own_units:vec![],contacts:vec![],movement_classes:vec![],used_profiles:vec![],
            mission:None,paused_units:vec![],passed_guards:vec![],
            input_commands:vec![],updates:vec![],overflow:false};
        if snapshot.units.len()>MAX_INPUT_UNITS
            || snapshot.contacts.len()>MAX_INPUT_CONTACTS || commands.len()>MAX_INPUT_COMMANDS
            || snapshot.units.iter().any(|u|u.definition.len()>128)
            || snapshot.contacts.iter().any(|c|c.identity.as_ref().is_some_and(|s|s.len()>128))
            || snapshot.own_movement_classes.len()>MAX_INPUT_UNITS
            || snapshot.own_movement_classes.values().any(|s|s.len()>128)
            || commands.iter().filter(|p|matches!(p.command,crate::CoreCommand::CombatIntent {destination:Some(_),..})).count()>1
            || commands.iter().any(|p|!matches!(p.command,crate::CoreCommand::CombatIntent {..}|crate::CoreCommand::CancelOrders {..})) {
            value.overflow=true;
            return value;
        }
        let Some(records)=roster.records_bounded(MAX_INPUT_UNITS) else {value.overflow=true;return value;};
        let mut names=std::collections::BTreeSet::new();
        for unit in &snapshot.units {names.insert(unit.definition.as_str());}
        for contact in &snapshot.contacts {if let Some(name)=contact.identity.as_deref(){names.insert(name);}}
        for name in names {
            if let Some(profile)=snapshot.profiles.get(name) {
                if profile.name.len()>128 || profile.build_options.len()>128 || profile.build_options.iter().any(|s|s.len()>128) {
                    value.overflow=true;return value;
                }
                value.used_profiles.push(profile.clone());
            }
        }
        value.roster=records;
        value.own_units=snapshot.units.clone();
        value.contacts=snapshot.contacts.clone();
        value.movement_classes=snapshot.own_movement_classes.iter().map(|(id,class)|(id.0,class.clone())).collect();
        value.input_commands=commands.to_vec();
        value
    }
    pub fn observe_context(&mut self,order:&crate::MissionOrder,paused:&std::collections::BTreeSet<crate::UnitId>,
        guards:&std::collections::BTreeMap<crate::UnitId,crate::terrain_route_guards::RouteMovementGuard>) {
        if self.overflow {return;}
        if paused.len()>MAX_INPUT_UNITS || guards.len()>MAX_INPUT_UNITS || order.constraints.len()>16 || order.deviations.len()>16
            || guards.values().any(|g|g.minimum_ranges.len()>MAX_GUARD_RANGES) {self.overflow=true;return;}
        let finite_limit=|v:Option<(Point2,f32)>|v.is_none_or(|(p,r)|p.finite()&&r.is_finite());
        if guards.values().any(|g|!finite_limit(g.movement_limit)||!finite_limit(g.maximum_distance)
            || g.forward_limit.is_some_and(|(a,b)|!a.finite()||!b.finite())
            || g.minimum_ranges.iter().any(|(p,r)|!p.finite()||!r.is_finite())
            || g.prequalified_transit.as_ref().is_some_and(|p|!p.from.finite()||!p.to.finite())) {
            self.overflow=true;return;
        }
        // Each guard's only variable collection was prechecked before copying.
        // Full real guard fields are retained; this does not adapt a predicate.
        let mut values=Vec::with_capacity(guards.len());
        for (unit,guard) in guards {
            let Ok(value)=serde_json::to_value(guard) else {self.overflow=true;return;};
            values.push((unit.0,value));
        }
        self.mission=Some(order.clone());
        self.paused_units=paused.iter().map(|u|u.0).collect();
        self.passed_guards=values;
    }
    pub fn push(&mut self,update:RouteUpdateEvidence)->Option<usize> {
        if self.overflow || self.updates.len()>=MAX_UPDATES {self.overflow=true;return None;}
        let index=self.updates.len();
        self.updates.push(update);
        Some(index)
    }
}
