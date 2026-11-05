//! Presentation-only reconstruction. Referee fields never enter a controller.
use crate::{AdapterError, EpisodeConfig, build_world, err, observation};
use ach_core::{Point2, ResourceAmount, UnitRole, Visibility};
use minibar::{EntityId, EntityRole, QueuedAction, StaticBlocker, World, WorldEntity, WorldEvent};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DISPLAY_INTERVALS: u64 = 2_000;

/// Evidence retention only. Native steps and observations still run every tick.
struct ReplayFramePlan {
    sample_stride: u64,
    last_tick: u64,
}
impl ReplayFramePlan {
    fn new(ticks: u64, full_rate: bool) -> Self {
        Self {
            sample_stride: if full_rate { 1 } else { ticks.div_ceil(DISPLAY_INTERVALS).max(1) },
            last_tick: ticks,
        }
    }
    fn retains(&self, tick: u64) -> bool {
        tick <= self.last_tick && (tick.is_multiple_of(self.sample_stride) || tick == self.last_tick)
    }
}

#[cfg(test)]
mod frame_plan_tests {
    use super::ReplayFramePlan;

    #[test]
    fn capture_plan_preserves_default_grid_and_full_rate_whole_tick_history() {
        for ticks in [1, 1999, 2000, 2001, 2400, 2401, 4001] {
            let default=ReplayFramePlan::new(ticks,false);
            let stride=ticks.div_ceil(2000).max(1);
            let expected:Vec<_>=(0..=ticks).filter(|t|t.is_multiple_of(stride)||*t==ticks).collect();
            assert_eq!((0..=ticks).filter(|t|default.retains(*t)).collect::<Vec<_>>(),expected);
            assert_eq!(default.sample_stride,stride);
            let full=ReplayFramePlan::new(ticks,true);
            assert_eq!(full.sample_stride,1);
            assert_eq!((0..=ticks).filter(|t|full.retains(*t)).collect::<Vec<_>>(),(0..=ticks).collect::<Vec<_>>());
            assert!(!full.retains(ticks+1));
        }
    }
}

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
    /// Referee-only neutral native features (map cover, wrecks, heaps). `None`
    /// means the capture predates feature recording or did not record it; it
    /// must never be read as "the map had no features". `Some(vec![])` is a
    /// recorded empty set. Actor views and decision inputs never carry this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neutral_features: Option<Vec<ReplayFeature>>,
    /// Immutable public map data, independently available in either actor view.
    /// None preserves compatibility with captures made before terrain recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battlefield: Option<ReplayBattlefield>,
}

/// Exact native cell mask. Unlike height vertices, these entries cover areas
/// starting at (0,0), with X changing fastest. Dynamic occupancy is excluded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayPassability {
    pub movement_class: String,
    pub cols: u32,
    pub rows: u32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub passable: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayBattlefield {
    pub schema_version: u32,
    pub map_name: String,
    pub content_hash: String,
    pub width: f32,
    pub depth: f32,
    pub water_level: f32,
    pub heights: minibar::map::QuantizedGrid,
    pub passability: Vec<ReplayPassability>,
    pub metal_nodes: Vec<minibar::map::ResourceNode>,
    /// Metal-field density is not converted into invented discrete nodes.
    pub continuous_metal_present: bool,
}

impl ReplayBattlefield {
    pub(crate) fn from_world(world: &World) -> Result<Self, AdapterError> {
        let map = &world.map;
        // Refuse oversized exact terrain rather than silently dropping narrow
        // chokes through resampling. This budget is independent of frame count.
        let cells = map
            .passability
            .iter()
            .try_fold(map.heights.samples.len(), |total, layer| {
                (layer.cols as usize)
                    .checked_mul(layer.rows as usize)
                    .and_then(|count| total.checked_add(count))
            })
            .ok_or_else(|| err("replay public battlefield grid size overflow"))?;
        if cells > 4_194_304 {
            return Err(err(
                "exact replay battlefield exceeds 4,194,304 total grid samples/cells; terrain was not downsampled",
            ));
        }
        Ok(Self {
            schema_version: 1,
            map_name: map.map_name.clone(),
            content_hash: map.content_hash.clone(),
            width: map.width,
            depth: map.depth,
            water_level: map.water_level,
            heights: map.heights.clone(),
            passability: map
                .passability
                .iter()
                .map(|layer| ReplayPassability {
                    movement_class: layer.movement_class.clone(),
                    cols: layer.cols,
                    rows: layer.rows,
                    cell_size_x: layer.cell_size_x,
                    cell_size_z: layer.cell_size_z,
                    passable: (0..layer.rows)
                        .flat_map(|row| {
                            (0..layer.cols).map(move |col| {
                                layer.is_passable(
                                    (col as f32 + 0.5) * layer.cell_size_x,
                                    (row as f32 + 0.5) * layer.cell_size_z,
                                )
                            })
                        })
                        .collect(),
                })
                .collect(),
            metal_nodes: map.metal_nodes.clone(),
            continuous_metal_present: map.metal_field.is_some(),
        })
    }
}

/// How a neutral feature entered the native world. This comes from the actual
/// capture/creation path, never from a definition-name prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureKind {
    /// Present at tick 0 and matched to a captured map blocker.
    MapFeature,
    /// Created by the native destruction of a non-feature entity.
    Wreck,
    /// Created by the native destruction of another feature (wreck successor).
    Heap,
    /// A neutral feature whose origin was not established by native evidence.
    Unclassified,
}

/// Where `max_health` and `health` come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureHealthBasis {
    /// Captured map blockers carry no native health; MiniBAR gives each proxy
    /// a single simulator hit point. Not BAR feature health.
    SimulatorProxy,
    /// The definition's corpse/heap health from the loaded catalog.
    NativeDefinition,
    Unknown,
}

/// Native cause evidence for a feature leaving the entity store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureRemovalCause {
    /// `WorldEvent::EntityDestroyed` fired for the entity in that native step.
    Destroyed,
    /// `WorldEvent::Reclaimed` fired for the entity in that native step.
    Reclaimed,
    /// The entity left the store without either native event.
    Unclassified,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureRemoval {
    /// First native tick at which the entity is absent from world state.
    pub tick: u64,
    pub cause: FeatureRemovalCause,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureFootprint {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureHealthSample {
    pub tick: u64,
    pub health: f32,
}

/// Presentation-only record of one neutral native feature. Shapes are the
/// simplified collision geometry MiniBAR uses for occupancy and fire, not the
/// BAR model mesh.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayFeature {
    /// Exact native entity id (decimal string of the 64-bit handle).
    pub id: String,
    pub kind: FeatureKind,
    /// Native definition name: the captured map feature name for map features,
    /// the catalog corpse/heap definition otherwise.
    pub definition: String,
    /// Captured engine feature id; provenance for map features only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_feature_id: Option<u32>,
    /// Exact id of the entity whose destruction created this wreck or heap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_entity: Option<String>,
    pub position: Point2,
    /// Absent when native data carries no heading (captured map features).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<f32>,
    /// Captured axis-aligned bounds used for occupancy (map features).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footprint: Option<FeatureFootprint>,
    /// Collision radius of the definition (wrecks and heaps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// Native collision height that obstructs fire; absent if unknown or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire_height: Option<f32>,
    pub blocks_movement: bool,
    pub blocks_fire: bool,
    pub health_basis: FeatureHealthBasis,
    pub max_health: f32,
    /// First native tick at which the entity exists in world state.
    pub first_tick: u64,
    /// Health at `first_tick` and at every later tick where it changed.
    pub health: Vec<FeatureHealthSample>,
    /// Native removal; `None` means present through the final recorded tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removal: Option<FeatureRemoval>,
}

/// Neutral native features are `EntityRole::Feature` entities that no player
/// owns. The role and owner are native fields; the definition name is not used.
fn is_neutral_feature(entity: &WorldEntity) -> bool {
    entity.role == EntityRole::Feature && entity.owner == u8::MAX
}

struct FeatureTracker {
    features: Vec<ReplayFeature>,
    index: BTreeMap<EntityId, usize>,
    live: BTreeSet<EntityId>,
}

impl FeatureTracker {
    fn new(world: &World) -> Self {
        let mut tracker = Self {
            features: Vec::new(),
            index: BTreeMap::new(),
            live: BTreeSet::new(),
        };
        tracker.observe(world);
        tracker
    }

    /// Reads state after a native step. This borrows the world immutably and
    /// never feeds an actor observation, so it cannot change simulation state.
    fn observe(&mut self, world: &World) {
        let tick = world.tick;
        let current: BTreeMap<EntityId, &WorldEntity> = world
            .entities
            .iter()
            .filter(|(_, entity)| is_neutral_feature(entity))
            .collect();
        let gone: Vec<EntityId> = self
            .live
            .iter()
            .filter(|id| !current.contains_key(id))
            .copied()
            .collect();
        for id in gone {
            self.live.remove(&id);
            let cause = if world
                .events
                .iter()
                .any(|e| matches!(e, WorldEvent::Reclaimed { entity, .. } if *entity == id))
            {
                FeatureRemovalCause::Reclaimed
            } else if world
                .events
                .iter()
                .any(|e| matches!(e, WorldEvent::EntityDestroyed { entity } if *entity == id))
            {
                FeatureRemovalCause::Destroyed
            } else {
                FeatureRemovalCause::Unclassified
            };
            self.features[self.index[&id]].removal = Some(FeatureRemoval { tick, cause });
        }
        let initial = tick == 0 && self.features.is_empty();
        let blockers = &world.map.static_blockers;
        let arrivals: Vec<EntityId> = current
            .keys()
            .filter(|id| !self.index.contains_key(id))
            .copied()
            .collect();
        // new_with_static_features inserts blockers in map order before any
        // other entity. Accept that provenance only when every position agrees.
        let matched = initial
            && arrivals.len() == blockers.len()
            && arrivals.iter().zip(blockers).all(|(id, b)| {
                let p = current[id].position;
                p.x.to_bits() == b.x.to_bits() && p.z.to_bits() == b.z.to_bits()
            });
        for (n, id) in arrivals.into_iter().enumerate() {
            let entity = current[&id];
            let blocker = matched.then(|| &blockers[n]);
            let created = world.events.iter().find_map(|e| match e {
                WorldEvent::WreckCreated { source, wreck } if *wreck == id => Some(*source),
                _ => None,
            });
            let kind = if blocker.is_some() {
                FeatureKind::MapFeature
            } else if let Some(source) = created {
                if self.index.contains_key(&source) {
                    FeatureKind::Heap
                } else {
                    FeatureKind::Wreck
                }
            } else {
                FeatureKind::Unclassified
            };
            if let Some(feature) = describe_feature(world, id, entity, kind, blocker, created) {
                self.index.insert(id, self.features.len());
                self.live.insert(id);
                self.features.push(feature);
            }
        }
        for id in &self.live {
            let feature = &mut self.features[self.index[id]];
            let health = current[id].health as f32;
            if feature.health.last().is_none_or(|s| s.health != health) {
                feature.health.push(FeatureHealthSample { tick, health });
            }
        }
    }

    fn finish(self) -> Vec<ReplayFeature> {
        self.features
    }
}

fn describe_feature(
    world: &World,
    id: EntityId,
    entity: &WorldEntity,
    kind: FeatureKind,
    blocker: Option<&StaticBlocker>,
    source: Option<EntityId>,
) -> Option<ReplayFeature> {
    let definition = world.catalog.get(entity.definition)?;
    let movement = &definition.movement;
    let tick = world.tick;
    let health = entity.health as f32;
    let (footprint, radius, fire_height, blocks_movement, blocks_fire, health_basis) =
        if let Some(b) = blocker {
            (
                Some(FeatureFootprint {
                    min_x: b.min_x,
                    min_z: b.min_z,
                    max_x: b.max_x,
                    max_z: b.max_z,
                }),
                None,
                // Zero is unknown/no obstruction in the capture, not a height.
                (b.blocks_fire && b.fire_height > 0.0).then_some(b.fire_height),
                b.blocks_movement,
                b.blocks_fire,
                FeatureHealthBasis::SimulatorProxy,
            )
        } else {
            (
                None,
                Some(movement.radius),
                movement
                    .blocks_fire
                    .then(|| movement.collision_vertical_bounds(0.0).1),
                movement.blocks_movement,
                movement.blocks_fire,
                if kind == FeatureKind::Unclassified {
                    FeatureHealthBasis::Unknown
                } else {
                    FeatureHealthBasis::NativeDefinition
                },
            )
        };
    Some(ReplayFeature {
        id: id.to_raw().to_string(),
        kind,
        definition: blocker.map_or_else(|| definition.name.clone(), |b| b.definition.clone()),
        native_feature_id: blocker.map(|b| b.feature_id),
        source_entity: source.map(|s| s.to_raw().to_string()),
        position: Point2::new(entity.position.x, entity.position.z),
        heading: blocker.is_none().then_some(entity.heading),
        footprint,
        radius,
        fire_height,
        blocks_movement,
        blocks_fire,
        health_basis,
        max_health: definition.health,
        first_tick: tick,
        health: vec![FeatureHealthSample { tick, health }],
        removal: None,
    })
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
pub(crate) fn capture_live_frame(world: &World) -> Result<ReplayFrame, AdapterError> {
    let actors = [
        actor_view(world, observation::actor_snapshot(world, 0)?)?,
        actor_view(world, observation::actor_snapshot(world, 1)?)?,
    ];
    let units = world
        .entities
        .iter()
        .filter(|(_, u)| u.owner < 2)
        .map(|(id, _)| referee_unit(world, id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ReplayFrame {
        tick: world.tick,
        actors,
        referee: RefereeView { units },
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
    let battlefield = ReplayBattlefield::from_world(&world)?;
    let frame_plan = ReplayFramePlan::new(ticks, config.replay_full_rate);
    let sample_stride = frame_plan.sample_stride;
    let mut frames = Vec::new();
    let mut action_index = 0;
    let mut features = FeatureTracker::new(&world);
    loop {
        let retain = frame_plan.retains(world.tick);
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
        features.observe(&world);
    }
    Ok(ReplayCapture {
        sample_stride,
        verified_ticks: ticks,
        frames,
        neutral_features: Some(features.finish()),
        battlefield: Some(battlefield),
    })
}
