//! Opt-in station/default selection; route/refusal slots remain unavailable.
use crate::{
    terrain_choice::{self as choice, CandidateFacts, ChoiceContext, Reach},
    *,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainStationChoice {
    #[default]
    Off,
    Default,
    Station,
    /// Existing evidence-priced chooser; height alone never grants benefit.
    Deterministic,
}
impl TerrainStationChoice {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StationSelectionRecord {
    pub schema: &'static str,
    pub tick: Tick,
    pub unit: UnitId,
    pub mission: MissionKey,
    pub original_request: Point2,
    pub original_mission: MissionOrder,
    pub owner: ControllerId,
    pub epoch: u64,
    pub inputs: Vec<f32>,
    pub mask: [bool; 5],
    pub requested: TerrainStationChoice,
    pub selected_slot: Option<usize>,
    pub candidate_station: Option<Point2>,
    pub proposed_station: Option<Point2>,
    pub allocated_station: Option<Point2>,
    pub allocation_accepted: bool,
    pub retained_lease: bool,
    pub default_path: Option<crate::terrain_choice_facts::PathFacts>,
    pub station_path: Option<crate::terrain_choice_facts::PathFacts>,
    pub reason: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
pub fn capture(
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    own: &OwnUnit,
    owner: ControllerId,
    epoch: u64,
    requested: TerrainStationChoice,
    baseline: Point2,
    station: Option<Point2>,
    lengths: [Option<f64>; 2],
    paths: [Option<crate::terrain_choice_facts::PathFacts>; 2],
    retained: bool,
) -> Option<StationSelectionRecord> {
    let unavailable = CandidateFacts::unavailable();
    let mut facts = std::array::from_fn(|_| unavailable.clone());
    for (index, slot) in [choice::DEFAULT, choice::STATION].into_iter().enumerate() {
        if let Some(length) = lengths[index] {
            let proof = paths[index].as_ref();
            if proof.is_some_and(|p| {
                p.own_structure_clear == Some(true)
                    && p.disclosed_static_bodies_clear == Some(true)
                    && p.physical_static_shapes.as_ref().is_some_and(|s| s.admission_clear() == Some(true))
                    && p.nominal_disclosed_threat_cost.is_some()
            }) {
                facts[slot] = CandidateFacts {
                    reach: Reach::Reachable,
                    length,
                    height_change: None,
                    relief: None,
                    min_width: None,
                    threat_cost: proof.and_then(|p| p.nominal_disclosed_threat_cost)?,
                    sensor_gain: None,
                    fire_gain: None,
                    own_structure_clear: proof.and_then(|p| p.own_structure_clear),
                    retains_final_goal: true,
                };
            }
        }
    }
    let (threats, unknown) = crate::terrain_choice_facts::current_nominal_threats(snapshot);
    let context = ChoiceContext {
        mission: match order.kind {
            MissionKind::Hold => choice::Mission::Hold,
            MissionKind::Withdraw => choice::Mission::Withdraw,
            MissionKind::Delay => choice::Mission::Delay,
            MissionKind::Defend => choice::Mission::Defend,
            MissionKind::Raid => choice::Mission::Raid,
        },
        speed: own.speed,
        radius: snapshot.profiles.get(&own.definition)?.combat.radius,
        remaining_ticks: order
            .deadline
            .min(order.expires)
            .0
            .saturating_sub(snapshot.tick.0),
        map_diagonal: snapshot.map_size.x.hypot(snapshot.map_size.z),
        known_threats: threats.len(),
        unknown_threats: unknown,
        threats_complete: false,
        force_units: 1,
        formation_width: 0.,
        stage_gap_seconds: 0.,
        baseline_legal: facts[choice::DEFAULT].reach == Reach::Reachable,
        refusal_allowed: false,
    };
    let features = choice::choice_features(&context, &facts).ok()?;
    let applied = match requested {
        TerrainStationChoice::Deterministic => choice::choose_deterministic(
            &context, &facts, &features, choice::ChooserParams::default()).slot,
        TerrainStationChoice::Station if features.action_mask[choice::STATION] => Some(choice::STATION),
        TerrainStationChoice::Off | TerrainStationChoice::Default | TerrainStationChoice::Station =>
            features.action_mask[choice::DEFAULT].then_some(choice::DEFAULT),
    };
    Some(StationSelectionRecord {
        schema: "ach-terrain-station-selection-v1",
        tick: snapshot.tick,
        unit: own.id,
        mission: order.key(),
        original_request: baseline,
        original_mission: order.clone(),
        owner,
        epoch,
        inputs: features.inputs,
        mask: features.action_mask,
        requested,
        selected_slot: applied,
        candidate_station: station,
        proposed_station: (applied == Some(choice::STATION))
            .then_some(station)
            .flatten(),
        allocated_station: None,
        allocation_accepted: false,
        retained_lease: retained,
        default_path: paths[0].clone(),
        station_path: paths[1].clone(),
        reason: if requested == TerrainStationChoice::Deterministic {
            Some(match applied {
                Some(choice::STATION) if !features.action_mask[choice::DEFAULT] =>
                    "default_unavailable_station_admitted",
                Some(choice::STATION) => "measured_station_improvement",
                Some(choice::DEFAULT) => "no_measured_station_benefit_keep_default",
                _ => "no_admissible_station_or_default",
            })
        } else if requested == TerrainStationChoice::Station && applied != Some(choice::STATION) {
            Some("station_unavailable_keep_ordinary_executor")
        } else if applied.is_none() {
            Some("ordinary_executor_geometry_unknown")
        } else {
            None
        },
    })
}
