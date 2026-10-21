//! Presentation-only reconstruction. Referee fields never enter a controller.
use crate::{AdapterError, EpisodeConfig, build_world, err, observation};
use ach_core::{Point2, ResourceAmount, UnitRole, Visibility};
use minibar::{EntityId, QueuedAction, World};
use serde::{Deserialize, Serialize};

const DISPLAY_INTERVALS: u64 = 2_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayUnit {
    pub id: String,
    pub side: u8,
    pub definition: String,
    pub position: Point2,
    pub heading: Option<f32>,
    pub weapon_heading: Option<f32>,
    /// Cumulative native launch events in weapon-mount order; one event may
    /// emit multiple projectiles. Presentation-only, absent in older captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots_fired: Vec<u64>,
    pub health: f32,
    pub max_health: f32,
    pub active: bool,
    pub role: UnitRole,
    pub range: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayContact {
    pub id: String,
    pub position: Point2,
    pub identity: Option<String>,
    pub health_fraction: Option<f32>,
    pub visibility: Visibility,
    pub age_seconds: f32,
    pub position_error: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActorView {
    pub side: u8,
    pub units: Vec<ReplayUnit>,
    pub contacts: Vec<ReplayContact>,
    pub resources: ResourceAmount,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefereeView {
    pub units: Vec<ReplayUnit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayFrame {
    pub tick: u64,
    pub actors: [ActorView; 2],
    pub referee: RefereeView,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayCapture {
    pub sample_stride: u64,
    pub verified_ticks: u64,
    pub frames: Vec<ReplayFrame>,
}

fn referee_unit(world: &World, id: EntityId) -> Result<ReplayUnit, AdapterError> {
    let unit = world
        .entities
        .get(id)
        .ok_or_else(|| err("missing replay entity"))?;
    let definition = world
        .catalog
        .get(unit.definition)
        .ok_or_else(|| err("missing replay definition"))?;
    Ok(ReplayUnit {
        id: id.to_raw().to_string(),
        side: unit.owner,
        definition: definition.name.clone(),
        position: Point2::new(unit.position.x, unit.position.z),
        heading: Some(unit.heading),
        weapon_heading: world.primary_turret_heading(id),
        shots_fired: world.weapon_shot_sequences(id).unwrap_or_default(),
        health: unit.health as f32,
        max_health: definition.health,
        active: unit.is_active(),
        role: observation::role(definition),
        range: definition
            .weapons
            .iter()
            .map(|w| w.range)
            .fold(0.0, f32::max),
    })
}

fn actor_view(world: &World, snapshot: ach_core::ActorSnapshot) -> Result<ActorView, AdapterError> {
    let units = snapshot
        .units
        .into_iter()
        .map(|unit| {
            let id = EntityId::from_raw(unit.id.0);
            // A known owned entity may supply presentation direction. Never use
            // the authoritative lookup to enrich an enemy contact.
            let owned = world
                .entities
                .get(id)
                .filter(|u| u.owner == snapshot.side)
                .ok_or_else(|| err("replay own-unit supplement failed ownership check"))?;
            Ok(ReplayUnit {
                id: unit.id.0.to_string(),
                side: snapshot.side,
                definition: unit.definition,
                position: unit.position,
                heading: Some(owned.heading),
                weapon_heading: world.primary_turret_heading(id),
                shots_fired: world.weapon_shot_sequences(id).unwrap_or_default(),
                health: unit.health,
                max_health: unit.max_health,
                active: unit.active,
                role: unit.role,
                range: unit.range,
            })
        })
        .collect::<Result<Vec<_>, AdapterError>>()?;
    let contacts = snapshot
        .contacts
        .into_iter()
        .map(|contact| ReplayContact {
            id: contact.id.0.to_string(),
            position: contact.position,
            identity: contact.identity,
            health_fraction: contact.health_fraction,
            visibility: contact.visibility,
            age_seconds: contact.age_seconds,
            position_error: contact.position_error,
        })
        .collect();
    Ok(ActorView {
        side: snapshot.side,
        units,
        contacts,
        resources: snapshot.resources,
    })
}

/// Rebuild actual action history and check every native state hash before
/// returning any presentation data. Sampling never skips observation history.
pub fn capture_replay(
    config: &EpisodeConfig,
    actions: &[QueuedAction],
    expected: &[(u64, u64)],
) -> Result<ReplayCapture, AdapterError> {
    let ticks = expected
        .last()
        .map(|p| p.0)
        .ok_or_else(|| err("replay requires recorded world hashes"))?;
    if ticks == 0
        || ticks > config.max_ticks
        || expected.len() as u64 != ticks
        || expected
            .iter()
            .enumerate()
            .any(|(i, p)| p.0 != i as u64 + 1)
    {
        return Err(err(
            "replay hashes must cover consecutive native ticks within the scenario limit",
        ));
    }
    if actions
        .iter()
        .any(|a| a.apply_at_tick >= ticks || a.side > 1)
    {
        return Err(err("replay action outside the recorded episode"));
    }
    let mut ordered = actions.to_vec();
    ordered.sort_by_key(|a| (a.apply_at_tick, a.side, a.sequence));
    let mut world = build_world(config)?;
    let sample_stride = ticks.div_ceil(DISPLAY_INTERVALS).max(1);
    let mut frames = Vec::new();
    let mut action_index = 0;
    loop {
        let retain = world.tick.is_multiple_of(sample_stride) || world.tick == ticks;
        // This is the original actor polling order. Calling it even for
        // discarded frames preserves sensor/history semantics.
        let side_zero = world.observation(0).map_err(err)?;
        let side_one = world.observation(1).map_err(err)?;
        if retain {
            let actors = [
                actor_view(&world, observation::from_observation(&world, &side_zero)?)?,
                actor_view(&world, observation::from_observation(&world, &side_one)?)?,
            ];
            let units = world
                .entities
                .iter()
                .filter(|(_, u)| u.owner < 2)
                .map(|(id, _)| referee_unit(&world, id))
                .collect::<Result<Vec<_>, _>>()?;
            frames.push(ReplayFrame {
                tick: world.tick,
                actors,
                referee: RefereeView { units },
            });
        }
        if world.tick == ticks {
            break;
        }
        while action_index < ordered.len() && ordered[action_index].apply_at_tick <= world.tick {
            world.enqueue_action(ordered[action_index].clone());
            action_index += 1;
        }
        world.step();
        let recorded = expected[(world.tick - 1) as usize].1;
        let actual = world.state_hash();
        if actual != recorded {
            return Err(err(format!(
                "replay world hash mismatch at tick {}: recorded {recorded:016x}, reconstructed {actual:016x}; use the original MiniBAR source and scenario inputs",
                world.tick
            )));
        }
    }
    Ok(ReplayCapture {
        sample_stride,
        verified_ticks: ticks,
        frames,
    })
}
