//! Simulator-independent Adaptive Command Hierarchy runtime.
mod contracts;
mod missions;
pub mod navigation;
pub use navigation::*;
mod observation;
pub use contracts::*;
pub use missions::*;
pub use observation::*;
pub mod terrain;
pub use terrain::TerrainKnowledge;
pub mod terrain_positioning;
pub use terrain_positioning::TerrainPositioning;
pub mod terrain_navigation;
pub mod terrain_route_guards;
pub mod coherent_terrain;
pub mod terrain_choice;
pub mod terrain_choice_capture;
pub mod terrain_route_diagnostics;
pub mod static_footprint;
pub mod own_static_occupancy;
pub use own_static_occupancy::{OwnStaticOccupancy,OwnRouteGrid,OwnGroundUpdate};
pub mod static_blockers;
pub mod terrain_route_policy;
pub use terrain_navigation::TerrainNavigation;
pub mod evidence;
pub use evidence::*;
mod budget;
pub mod budget_funding;
pub mod capability_supply;
mod roster;
mod scheduler;
pub use budget::*;
pub use roster::*;
pub use scheduler::*;
mod formations;
pub use formations::*;
pub mod brains;
mod combat_positioning;
pub mod combat_range;
mod formation_slots;
pub mod platoon_policy;
pub mod policy;
pub mod squad_policy;
pub mod range_envelope;
mod runtime;
pub mod stage_profile;
mod shared_fire_target;
pub mod team;
pub use runtime::*;

mod ground_forecast;
pub mod scouting;
mod travel_separation;
pub use scouting::{
    ScoutAssignmentView, ScoutController, ScoutJitter, ScoutJob, ScoutJobKind, ScoutMode,
    ScoutStepOut, ScoutingConfig, ScoutingPolicy,
};

pub mod outpost_outcome;
pub mod opening;
pub mod strategic_opening;
pub mod strategy_policy;
pub mod strategy_policy_v3;
pub mod opening_policy;
pub mod opening_temporal;

pub mod build_priority;
pub mod opening_investment;
pub mod progress_watch;
pub mod factory_release_lanes;
pub mod factory_release_ingress;
pub mod factory_release_witness;
pub mod terrain_choice_facts;
pub mod terrain_station_capture;
pub mod terrain_refusal;

pub mod armed_refuge;

pub mod progress_recovery;

pub mod armed_refuge_adapter;

pub mod progress_recovery_runtime;
pub mod own_lifecycle;
pub use own_lifecycle::{OwnLifecycleEvent, OwnLifecycleKind};

pub mod whole_job_allocation;
pub mod operations_ranking;
pub mod operations_continuity;
pub mod operations_policy;
pub mod capability_batches;
pub mod build_power_allocation;
