//! Supplied-force physical isolation of ACH-1164. --check constructs no World.
//! --execute requires a separately root-registered, unused finite contract.
//! This probes the normal team host; it does not qualify force production.
use ach_core::{team::*, *};
use ach_minibar::{team_host::MiniBarTeamStrategy, *};
use minibar::{StrategyCadence, StrategyController, learn::content_hash::sha256};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeConfig {
    schema_version: u32,
    case_id: String,
    episode: EpisodeConfig,
    guard_names: Vec<String>,
    local_enemy_names: Vec<String>,
    distant_enemy_names: Vec<String>,
    objective_region: Region,
    minimum_simultaneous_guards: usize,
    #[serde(default)]
    scripted_pressure: Option<ScriptedPressure>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ScriptedPressure {
    destination: Point2,
    start_tick: u64,
}

struct PressureStrategy {
    settings: ScriptedPressure,
    local: BTreeSet<UnitId>,
    sent: bool,
}

impl minibar::Strategy for PressureStrategy {
    fn update(
        &mut self,
        observation: &minibar::StrategyObservation,
        emitter: &mut minibar::ActionEmitter,
    ) {
        if self.sent || observation.tick < self.settings.start_tick {
            return;
        }
        self.sent = true;
        let entities = observation
            .entities
            .iter()
            .filter(|entity| {
                entity.side == observation.side
                    && entity.visibility == minibar::ObservationVisibility::Own
                    && entity.kind == minibar::StrategyEntityKind::Mobile
                    && self.local.contains(&UnitId(entity.id.to_raw()))
            })
            .map(|entity| entity.id)
            .collect::<Vec<_>>();
        if !entities.is_empty() {
            emitter.emit(minibar::StrategyAction::Move {
                entities,
                destination: minibar::Vec2::new(
                    self.settings.destination.x,
                    self.settings.destination.z,
                ),
                mode: minibar::OrderMode::Replace,
            });
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    schema_version: u32,
    contract_id: String,
    authorization: String,
    maximum_native_calls: usize,
    maximum_ticks: u64,
    maximum_wall_seconds: u64,
    no_retries: bool,
    calls: Vec<Call>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Call {
    case_id: String,
    config_sha256: String,
    catalog_sha256: String,
    map_sha256: String,
    executable_sha256: String,
    output_path: PathBuf,
}

fn require(ok: bool, reason: &str) -> Result<(), AdapterError> {
    if ok { Ok(()) } else { Err(err(reason)) }
}

fn hash_file(path: &Path) -> Result<String, AdapterError> {
    Ok(sha256(&fs::read(path).map_err(err)?))
}

fn load(path: &Path) -> Result<ProbeConfig, AdapterError> {
    let mut config: ProbeConfig =
        serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)?;
    let parent = path.parent().unwrap_or(Path::new("."));
    for p in [
        &mut config.episode.catalog_path,
        &mut config.episode.map_path,
    ] {
        let name = p
            .as_ref()
            .ok_or_else(|| err("source catalog and map paths are required"))?;
        *p = Some(parent.join(name).canonicalize().map_err(err)?);
    }
    Ok(config)
}

fn team_config(
    c: &ProbeConfig,
    side: u8,
    members: Vec<UnitId>,
    target: Option<UnitId>,
) -> TeamConfig {
    let mut settings = c.episode.bots[usize::from(side)].clone();
    settings.target = target;
    let site = c.objective_region;
    let objective = if settings.mission == MissionKind::Hold {
        site
    } else {
        settings.region
    };
    TeamConfig {
        schema_version: 1,
        platoons: vec![PlatoonSpec {
            id: PlatoonId(1),
            settings,
            members,
            priority: 1,
            objective_region: objective,
            assembly_region: site,
            desired_combat_value: 100.,
        }],
        reserve: vec![],
        reserve_region: site,
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    }
}

/// Pure input/catalog/map/constructor validation. No World, spawn, poll or step.
fn check(c: &ProbeConfig) -> Result<Value, AdapterError> {
    require(
        c.schema_version == 1 && !c.case_id.is_empty(),
        "invalid probe identity",
    )?;
    require(
        c.episode.max_ticks > 0 && c.episode.max_ticks <= 1200,
        "probe horizon must be1..1200",
    )?;
    require(
        c.guard_names.len() >= c.minimum_simultaneous_guards
            && (3..=16).contains(&c.minimum_simultaneous_guards)
            && c.guard_names.len() <= 16,
        "probe requires3..16 supplied guards",
    )?;
    require(
        !c.local_enemy_names.is_empty() && !c.distant_enemy_names.is_empty(),
        "local and distant names required",
    )?;
    require(
        c.objective_region.valid() && c.objective_region.radius > 0.,
        "invalid occupation site",
    )?;
    require(
        c.episode.spawns.len() <= 128
            && c.episode.teams.iter().all(Option::is_none)
            && c.episode.scout_assignments.iter().all(Vec::is_empty),
        "supplied forces only; no scenario teams/scout supplements",
    )?;
    require(
        c.episode.bots[0].mission == MissionKind::Hold
            || c.episode.bots[0].mission == MissionKind::Raid,
        "side0 must be Hold or Raid control",
    )?;
    require(
        c.episode.bots[1].mission == MissionKind::Raid,
        "side1 must compete through a normal Raid controller",
    )?;
    let mut names = BTreeMap::new();
    for spawn in &c.episode.spawns {
        let name = spawn
            .name
            .as_ref()
            .ok_or_else(|| err("every supplied entity needs a stable name"))?;
        require(
            names.insert(name.clone(), spawn).is_none(),
            "duplicate spawn name",
        )?;
    }
    let mut claimed = BTreeSet::new();
    for (side, members) in [
        (0, &c.guard_names),
        (1, &c.local_enemy_names),
        (1, &c.distant_enemy_names),
    ] {
        for name in members {
            require(claimed.insert(name), "named sets overlap or duplicate")?;
            let spawn = names
                .get(name)
                .ok_or_else(|| err("named member missing from spawns"))?;
            require(
                spawn.side == side
                    && (c.distant_enemy_names.contains(name)
                        || ["armpw", "armrock", "armwar"].contains(&spawn.definition.as_str())),
                "guard/pressure members must be source armpw/armrock/armwar on the declared side",
            )?;
        }
    }
    for bot in &c.episode.bots {
        require(
            !bot.request_reinforcement
                && bot.budget == ResourceAmount::default()
                && bot.combat_execution == CombatExecution::Coordinated
                && bot.platoon_policy == PlatoonPolicy::Coordinated
                && bot.terrain_navigation.is_off()
                && bot.terrain_positioning.is_off()
                && bot.deadline.0 >= c.episode.max_ticks,
            "probe requires fixed coordinated supplied-force controllers, no terrain intervention, finite live mission",
        )?;
    }
    let catalog =
        minibar::catalog::load_catalog(c.episode.catalog_path.as_ref().unwrap()).map_err(err)?;
    for name in c.guard_names.iter().chain(&c.local_enemy_names) {
        let definition = catalog
            .units
            .get(&names[name].definition)
            .ok_or_else(|| err("source combat definition absent from catalog"))?;
        require(
            observation::role(definition) == UnitRole::Combat
                && definition.movement.max_speed > 0.
                && definition.weapons.iter().any(|w| w.range > 0.),
            "source member is not an armed mobile combat unit",
        )?;
    }
    for name in &c.distant_enemy_names {
        let definition = catalog
            .units
            .get(&names[name].definition)
            .ok_or_else(|| err("distant source definition absent from catalog"))?;
        require(
            matches!(
                observation::role(definition),
                UnitRole::Combat | UnitRole::Structure | UnitRole::Factory
            ),
            "distant source must be an identified combat unit or static structure/factory",
        )?;
    }
    // A nominal source-sight bound can reject an impossible initial Raid target
    // without constructing World. Passing it does not prove terrain LOS; actual
    // execute still requires the current legal contact before polling either bot.
    for side in 0..2usize {
        if c.episode.bots[side].mission != MissionKind::Raid
            || (side == 1 && c.scripted_pressure.is_some())
        {
            continue;
        }
        let target_name = c.episode.mission_targets[side]
            .as_ref()
            .unwrap_or(&c.guard_names[0]);
        let target = names
            .get(target_name)
            .ok_or_else(|| err("named initial Raid target absent"))?;
        require(target.side as usize != side, "Raid target must be hostile")?;
        let possible = c
            .episode
            .spawns
            .iter()
            .filter(|s| s.side as usize == side)
            .any(|s| {
                catalog.units.get(&s.definition).is_some_and(|definition| {
                    let sight = definition.strategic.sight_distance.unwrap_or(0.);
                    sight.is_finite() && sight > 0. && s.position.distance(target.position) <= sight
                })
            });
        require(
            possible,
            "initial Raid target is outside every owned source sight bound; actual legal LOS remains required",
        )?;
    }
    if let Some(script) = &c.scripted_pressure {
        require(
            c.episode.bots[0].mission == MissionKind::Hold,
            "scripted pressure is a Hold isolation mode; Raid control keeps both normal controllers",
        )?;
        require(
            script.destination.finite()
                && script.destination.x >= 0.
                && script.destination.z >= 0.
                && script.destination.x < c.episode.map_size.x
                && script.destination.z < c.episode.map_size.z
                && script.start_tick < c.episode.max_ticks,
            "scripted pressure destination/start must be finite and inside map/horizon",
        )?;
        let source = fs::read_to_string(c.episode.map_path.as_ref().unwrap()).map_err(err)?;
        let (source, _) =
            minibar::MapSource::from_json(&source, minibar::map::HelloMapOptions::default())
                .map_err(err)?;
        let map = minibar::CompiledMap::compile(source).map_err(err)?;
        for name in &c.local_enemy_names {
            let spawn = names[name];
            let definition = catalog
                .units
                .get(&spawn.definition)
                .ok_or_else(|| err("scripted local source missing"))?;
            let class = definition
                .strategic
                .movement_class
                .as_deref()
                .ok_or_else(|| err("scripted local movement class unknown"))?;
            require(
                map.is_passable(class, spawn.position.x, spawn.position.z)
                    && map.is_passable(class, script.destination.x, script.destination.z),
                "scripted local spawn/destination is not source-class passable",
            )?;
        }
    }
    let _prepared = PreparedEpisode::new(&c.episode)?;
    let guard_ids: Vec<_> = (1..=c.guard_names.len())
        .map(|id| UnitId(id as u64))
        .collect();
    let pressure_count = c
        .episode
        .spawns
        .iter()
        .filter(|s| s.side == 1)
        .filter(|s| {
            catalog
                .units
                .get(&s.definition)
                .is_some_and(|d| observation::role(d) == UnitRole::Combat)
        })
        .count();
    let pressure_ids: Vec<_> = (101..101 + pressure_count)
        .map(|id| UnitId(id as u64))
        .collect();
    let target = (c.episode.bots[0].mission == MissionKind::Raid).then_some(UnitId(101));
    MiniBarTeamStrategy::new_opening(team_config(c, 0, guard_ids, target))?;
    if c.scripted_pressure.is_none() {
        MiniBarTeamStrategy::new_opening(team_config(c, 1, pressure_ids, Some(UnitId(1))))?;
    }
    Ok(
        json!({"status":"source_checked", "worlds_constructed":0, "case_id":c.case_id,
        "maximum_ticks":c.episode.max_ticks, "guards":c.guard_names.len(),
        "qualification":"unavailable: no native execution", "source_catalog":true,
        "opponent_behavior":if c.scripted_pressure.is_some(){"named-local normal native Move; ordinary auto-fire"}else{"normal Raid team host"},
        "scripted_pressure":c.scripted_pressure}),
    )
}

fn resolve_names(
    c: &ProbeConfig,
    views: &[ActorSnapshot; 2],
) -> Result<BTreeMap<String, UnitId>, AdapterError> {
    let mut names = BTreeMap::new();
    for spawn in &c.episode.spawns {
        let candidates: Vec<_> = views[usize::from(spawn.side)]
            .units
            .iter()
            .filter(|u| {
                u.definition == spawn.definition && u.position.distance(spawn.position) < 0.01
            })
            .collect();
        require(
            candidates.len() == 1,
            "spawn name must resolve uniquely through its owner's legal observation",
        )?;
        names.insert(spawn.name.clone().unwrap(), candidates[0].id);
    }
    Ok(names)
}

#[derive(Default)]
struct PlanCache {
    stage: String,
    roles: BTreeMap<SquadId, String>,
}
fn id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}
fn retain_plan(plan: &mut PlanCache, record: &DecisionRecord) {
    for event in &record.events {
        if event.event != "platoon_plan" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&event.detail) else {
            continue;
        };
        plan.stage = v["stage"].as_str().unwrap_or("").into();
        plan.roles.clear();
        for s in v["squads"].as_array().into_iter().flatten() {
            if let (Some(squad), Some(role)) = (id(&s["squad"]), s["role"].as_str()) {
                plan.roles.insert(SquadId(squad), role.into());
            }
        }
    }
}

fn role_for<'a>(
    plan: &'a PlanCache,
    record: &DecisionRecord,
    owner: ControllerId,
) -> Option<&'a str> {
    let squad = record
        .team
        .as_ref()?
        .platoons
        .iter()
        .flat_map(|p| &p.squad_owners)
        .find(|s| s.owner == owner)?
        .squad;
    plan.roles.get(&squad).map(String::as_str)
}
fn narrow_role(stage: &str, role: Option<&str>) -> bool {
    ["screen", "engaged"].contains(&stage)
        && role.is_some_and(|r| ["screen", "cover_left", "cover_right"].contains(&r))
}

#[derive(Default, Serialize)]
struct Counts {
    checked_narrow_commands: u64,
    outside_scope_commands: u64,
    unknown_role_commands: u64,
    mixed_range_frames: u64,
    approaching_pressure_frames: u64,
    distant_current_contact_frames: u64,
    simultaneous_mixed_boundary_crowding_frames: u64,
    simultaneous_guard_fire_frames: u64,
    guard_launch_events: u64,
    guard_boundary_approach_frames: u64,
    rejected_native_actions: u64,
    physical_scope_excess_max: f32,
    raid_commands_beyond_hold_scope: u64,
    raid_physical_beyond_hold_scope_frames: u64,
}

/// ACH-1197 BODY_ALLOWANCE is a physical gate, never command authority.
const PHYSICAL_BODY_ALLOWANCE: f32 = 32.;
fn verdict(is_hold: bool, counts: &Counts) -> (&'static str, Vec<&'static str>) {
    let mut missing = Vec::new();
    if is_hold && counts.outside_scope_commands > 0 {
        return ("fail", vec!["final command exceeded narrow guard scope"]);
    }
    if is_hold
        && (!counts.physical_scope_excess_max.is_finite()
            || counts.physical_scope_excess_max > PHYSICAL_BODY_ALLOWANCE)
    {
        return (
            "fail",
            vec!["observed physical scope excess exceeded32-unit body allowance"],
        );
    }
    if counts.rejected_native_actions > 0 {
        return (
            "unsuitable",
            vec!["native action rejection prevents clean physical qualification"],
        );
    }
    if !is_hold {
        return if counts.raid_commands_beyond_hold_scope > 0
            && counts.raid_physical_beyond_hold_scope_frames > 0
        {
            ("pass", missing)
        } else {
            (
                "unsuitable",
                vec!["Raid control did not visibly leave counterfactual Hold scope"],
            )
        };
    }
    if counts.checked_narrow_commands == 0 {
        missing.push("no final narrow-role commands");
    }
    if counts.unknown_role_commands > 0 {
        missing.push("guard command role unavailable");
    }
    if counts.simultaneous_mixed_boundary_crowding_frames == 0 {
        missing.push("no simultaneous mixed-range near-boundary crowding/local approaching pressure/distant contact");
    }
    if counts.simultaneous_guard_fire_frames == 0 {
        missing.push("no observed guard fire during simultaneous conditions");
    }
    if counts.guard_boundary_approach_frames == 0 {
        missing.push("no observed boundary approach");
    }
    (
        if missing.is_empty() {
            "pass"
        } else {
            "unsuitable"
        },
        missing,
    )
}

#[derive(Clone, Copy)]
struct BoundaryMember {
    unit: UnitId,
    position: Point2,
    radius: f32,
    range: f32,
}

/// Return only members of connected, mixed-range, sufficiently large NEAR
/// cohorts. A pair plus a distant long-range member is not a crowded witness.
fn boundary_cohort(
    members: &[BoundaryMember],
    site: Point2,
    scope: f32,
    minimum: usize,
) -> BTreeSet<UnitId> {
    let near = members
        .iter()
        .filter(|u| {
            u.position.finite()
                && u.radius.is_finite()
                && u.radius > 0.
                && u.range.is_finite()
                && u.range > 0.
                && (u.position.distance(site) - scope).abs() <= 64.
        })
        .collect::<Vec<_>>();
    let mut visited = BTreeSet::new();
    for start in 0..near.len() {
        if !visited.insert(start) {
            continue;
        }
        let mut component = vec![start];
        let mut cursor = 0;
        while cursor < component.len() {
            let a = near[component[cursor]];
            cursor += 1;
            for (j, b) in near.iter().enumerate() {
                if !visited.contains(&j)
                    && a.position.distance(b.position) <= a.radius + b.radius + 64.
                {
                    visited.insert(j);
                    component.push(j);
                }
            }
        }
        let shortest = component
            .iter()
            .map(|i| near[*i].range)
            .fold(f32::INFINITY, f32::min);
        let longest = component.iter().map(|i| near[*i].range).fold(0., f32::max);
        if component.len() >= minimum && longest > shortest {
            // One coherent witness, never the union of disconnected cohorts.
            return component.iter().map(|i| near[*i].unit).collect();
        }
    }
    BTreeSet::new()
}
fn cohort_fired(cohort: &BTreeSet<UnitId>, fired: &BTreeSet<UnitId>) -> bool {
    cohort.iter().any(|unit| fired.contains(unit))
}

fn validate_contract(contract: &Contract, ticks: u64) -> Result<(), AdapterError> {
    require(
        contract.schema_version == 1
            && !contract.contract_id.is_empty()
            && contract.authorization == "ROOT_REGISTERED"
            && contract.no_retries
            && (1..=3).contains(&contract.maximum_native_calls)
            && !contract.calls.is_empty()
            && contract.calls.len() <= contract.maximum_native_calls
            && (1..=1200).contains(&contract.maximum_ticks)
            && ticks <= contract.maximum_ticks
            && ticks > 0
            && (1..=1800).contains(&contract.maximum_wall_seconds),
        "new finite root contract required",
    )?;
    let ids: BTreeSet<_> = contract.calls.iter().map(|x| &x.case_id).collect();
    require(
        ids.len() == contract.calls.len(),
        "duplicate contract cases",
    )
}

fn execute(
    c: &ProbeConfig,
    config_path: &Path,
    contract_path: &Path,
) -> Result<(Value, PathBuf), AdapterError> {
    check(c)?;
    let contract: Contract =
        serde_json::from_slice(&fs::read(contract_path).map_err(err)?).map_err(err)?;
    validate_contract(&contract, c.episode.max_ticks)?;
    let call = contract
        .calls
        .iter()
        .find(|x| x.case_id == c.case_id)
        .ok_or_else(|| err("case absent from root contract"))?;
    require(
        hash_file(config_path)? == call.config_sha256
            && hash_file(c.episode.catalog_path.as_ref().unwrap())? == call.catalog_sha256
            && hash_file(c.episode.map_path.as_ref().unwrap())? == call.map_sha256
            && hash_file(&std::env::current_exe().map_err(err)?)? == call.executable_sha256,
        "contract byte identity mismatch",
    )?;
    let output = contract_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(&call.output_path);
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(err)?;
    }
    fs::create_dir(&output).map_err(|e| err(format!("unused output required (no retry): {e}")))?;
    fs::write(
        output.join("claim.json"),
        serde_json::to_vec(&json!({"contract_id":contract.contract_id,
        "case_id":c.case_id,"call":call,"status":"claimed_before_world_no_retry"}))
        .map_err(err)?,
    )
    .map_err(err)?;
    // No World construction occurs above this line. The fresh claim is spent
    // even when construction or subsequent native evidence is unsuitable.
    let started = Instant::now();
    let mut world = build_world(&c.episode)?;
    let initial = [actor_snapshot(&world, 0)?, actor_snapshot(&world, 1)?];
    let names = resolve_names(c, &initial)?;
    let guards: BTreeSet<_> = c.guard_names.iter().map(|n| names[n]).collect();
    let local: BTreeSet<_> = c.local_enemy_names.iter().map(|n| names[n]).collect();
    let far: BTreeSet<_> = c.distant_enemy_names.iter().map(|n| names[n]).collect();
    let mut controllers = Vec::new();
    for side in 0..2u8 {
        if side == 1 && c.scripted_pressure.is_some() {
            continue;
        }
        let members = if side == 0 {
            guards.iter().copied().collect()
        } else {
            initial[1]
                .units
                .iter()
                .filter(|u| u.role == UnitRole::Combat)
                .map(|u| u.id)
                .collect()
        };
        let target = if c.episode.bots[usize::from(side)].mission == MissionKind::Hold {
            None
        } else {
            let named = c.episode.mission_targets[usize::from(side)].as_ref();
            let target = named
                .map(|name| {
                    names
                        .get(name)
                        .copied()
                        .ok_or_else(|| err("named Raid target missing"))
                })
                .transpose()?
                .unwrap_or(*guards.first().unwrap());
            require(
                initial[usize::from(side)]
                    .current_contacts()
                    .any(|p| p.id == target),
                "Raid target must be currently legally disclosed initially",
            )?;
            Some(target)
        };
        controllers.push(StrategyController::new(
            side,
            StrategyCadence::EVERY_TICK,
            MiniBarTeamStrategy::new_opening(team_config(c, side, members, target))?,
        ));
    }
    let mut pressure_controller = c.scripted_pressure.clone().map(|settings| {
        StrategyController::new(
            1,
            StrategyCadence::EVERY_TICK,
            PressureStrategy {
                settings,
                local: local.clone(),
                sent: false,
            },
        )
    });
    let mut counts = Counts::default();
    let mut plan = PlanCache::default();
    let mut frames = Vec::new();
    let mut previous_contacts = BTreeMap::<UnitId, f32>::new();
    let mut previous_guards = BTreeMap::<UnitId, f32>::new();
    while world.tick < c.episode.max_ticks {
        require(
            started.elapsed().as_secs() < contract.maximum_wall_seconds,
            "native call wall limit exhausted; no retry",
        )?;
        let tick = world.tick;
        let mut view0 = None;
        let mut record0 = None;
        let mut native0 = Vec::new();
        let mut pressure_actions = Vec::new();
        for (side, controller) in controllers.iter_mut().enumerate() {
            let observation = world.observation(side as u8).map_err(err)?;
            let snapshot = observation::from_observation(&world, &observation)?;
            if side == 0 {
                view0 = Some(snapshot.clone());
            }
            controller.strategy_mut().supply_snapshot(snapshot);
            let actions = controller.poll(&observation);
            if let Some(error) = controller.strategy_mut().error.take() {
                return Err(error);
            }
            if side == 0 {
                record0 = controller.strategy_mut().last.take();
                native0 = actions.clone();
            }
            world.enqueue_actions(actions);
        }
        if let Some(controller) = &mut pressure_controller {
            let observation = world.observation(1).map_err(err)?;
            pressure_actions = controller.poll(&observation);
            world.enqueue_actions(pressure_actions.clone());
        }
        let view = view0.unwrap();
        let record = record0.ok_or_else(|| err("normal host omitted current decision"))?;
        retain_plan(&mut plan, &record);
        let active: Vec<_> = view
            .units
            .iter()
            .filter(|u| guards.contains(&u.id) && u.active && u.health > 0.)
            .collect();
        let longest = active.iter().map(|u| u.range).fold(0., f32::max);
        let shortest = active.iter().map(|u| u.range).fold(f32::INFINITY, f32::min);
        let scope = c.objective_region.radius + longest.max(90.);
        let is_hold = c.episode.bots[0].mission == MissionKind::Hold;
        let mixed = longest > shortest && shortest.is_finite();
        counts.mixed_range_frames += u64::from(mixed);
        let mut owner_roles = BTreeMap::new();
        let mut guard_rows = Vec::new();
        let mut before_shots = BTreeMap::new();
        let mut eligible = BTreeSet::new();
        for u in &active {
            let token = controllers[0]
                .strategy()
                .bot
                .roster()
                .token(u.id)
                .ok_or_else(|| err("live guard lacks host ownership"))?;
            let role = role_for(&plan, &record, token.owner);
            owner_roles.insert(token.owner, role.map(str::to_owned));
            if is_hold && narrow_role(&plan.stage, role) {
                eligible.insert(u.id);
            }
            let distance = u.position.distance(c.objective_region.center);
            if previous_guards
                .get(&u.id)
                .is_some_and(|d| distance > *d + 0.01)
                && distance >= scope - 64.
            {
                counts.guard_boundary_approach_frames += 1;
            }
            previous_guards.insert(u.id, distance);
            let shots: u64 = world
                .weapon_shot_sequences(minibar::EntityId::from_raw(u.id.0))
                .unwrap_or_default()
                .iter()
                .sum();
            before_shots.insert(u.id, shots);
            guard_rows.push(
                json!({"id":u.id,"position":u.position,"health":u.health,"range":u.range,
                "body_radius":view.profiles.get(&u.definition).map(|p|p.combat.radius),
                "owner":token.owner,"epoch":token.epoch,"role":role,"stage":plan.stage,
                "narrow":eligible.contains(&u.id),"scope_radius":scope,"shots_before":shots}),
            );
        }
        let cohort_members = active
            .iter()
            .filter(|u| eligible.contains(&u.id))
            .filter_map(|u| {
                let profile = view.profiles.get(&u.definition)?;
                Some(BoundaryMember {
                    unit: u.id,
                    position: u.position,
                    radius: profile.combat.radius,
                    range: u.range,
                })
            })
            .collect::<Vec<_>>();
        let near_cohort = boundary_cohort(
            &cohort_members,
            c.objective_region.center,
            scope,
            c.minimum_simultaneous_guards,
        );
        let near_shortest = cohort_members
            .iter()
            .filter(|u| near_cohort.contains(&u.unit))
            .map(|u| u.range)
            .fold(f32::INFINITY, f32::min);
        let mut local_rows = Vec::new();
        let mut far_rows = Vec::new();
        let mut unknown_far_rows = Vec::new();
        let mut approaching = false;
        for contact in view.current_contacts() {
            let distance = contact.position.distance(c.objective_region.center);
            if local.contains(&contact.id) {
                let profile = view.profile_for_contact(contact);
                let dangerous = profile.is_some_and(|p| {
                    p.damage > 0. && p.range > near_shortest && distance <= scope + p.range
                });
                let closes = previous_contacts
                    .get(&contact.id)
                    .is_some_and(|d| distance + 0.01 < *d);
                approaching |= dangerous && closes;
                local_rows.push(json!({"contact":contact,"range":profile.map(|p|p.range),"damaging":profile.is_some_and(|p|p.damage>0.),
                    "approaching":closes,"outranges_short_guard":dangerous}));
            }
            if far.contains(&contact.id) && distance > scope + 1. {
                if view.profile_for_contact(contact).is_some() {
                    far_rows.push(serde_json::to_value(contact).map_err(err)?);
                } else {
                    unknown_far_rows.push(serde_json::to_value(contact).map_err(err)?);
                }
            }
            previous_contacts.insert(contact.id, distance);
        }
        counts.approaching_pressure_frames += u64::from(approaching);
        counts.distant_current_contact_frames += u64::from(!far_rows.is_empty());
        let simultaneous = !near_cohort.is_empty() && approaching && !far_rows.is_empty();
        counts.simultaneous_mixed_boundary_crowding_frames += u64::from(simultaneous);
        for proposal in &record.issued {
            if !guards.contains(&proposal.command.unit()) {
                continue;
            }
            let role = owner_roles.get(&proposal.owner).and_then(Option::as_deref);
            let needs_role = matches!(
                &proposal.command,
                CoreCommand::CombatIntent { .. }
                    | CoreCommand::SetFireTarget {
                        target: Some(_),
                        ..
                    }
            );
            if is_hold && role.is_none() && needs_role {
                counts.unknown_role_commands += 1;
            }
            if let CoreCommand::CombatIntent {
                destination,
                target,
                pursuit,
                ..
            } = &proposal.command
            {
                if is_hold && narrow_role(&plan.stage, role) {
                    counts.checked_narrow_commands += 1;
                    let outside_move = destination
                        .is_some_and(|p| p.distance(c.objective_region.center) > scope + 1.);
                    let outside_target = target.as_ref().is_some_and(|t| match t {
                        Target::Ground { position } => {
                            position.distance(c.objective_region.center) > scope + 1.
                        }
                        Target::Entity { unit } => view
                            .current_contacts()
                            .find(|p| p.id == *unit)
                            .is_none_or(|p| {
                                p.position.distance(c.objective_region.center) > scope + 1.
                            }),
                    });
                    counts.outside_scope_commands +=
                        u64::from(outside_move || outside_target || *pursuit);
                } else if !is_hold
                    && destination
                        .is_some_and(|p| p.distance(c.objective_region.center) > scope + 1.)
                {
                    counts.raid_commands_beyond_hold_scope += 1;
                }
            }
            if let CoreCommand::SetFireTarget {
                target: Some(target),
                ..
            } = &proposal.command
            {
                if is_hold && narrow_role(&plan.stage, role) {
                    counts.checked_narrow_commands += 1;
                    counts.outside_scope_commands += u64::from(
                        view.current_contacts()
                            .find(|c| c.id == *target)
                            .is_none_or(|contact| {
                                contact.position.distance(c.objective_region.center) > scope + 1.
                            }),
                    );
                }
            }
        }
        world.step();
        let mut launches = Vec::new();
        let mut fired = BTreeSet::new();
        for u in &active {
            let entity = minibar::EntityId::from_raw(u.id.0);
            let after = world
                .weapon_shot_sequences(entity)
                .map(|v| v.iter().sum::<u64>());
            if let Some(after) = after {
                let delta = after.saturating_sub(before_shots[&u.id]);
                counts.guard_launch_events += delta;
                if delta > 0 {
                    fired.insert(u.id);
                }
                if delta > 0 {
                    launches.push(json!({"unit":u.id,"launch_events":delta,"target_attribution":"unavailable"}));
                }
            }
            if let Some(own) = world.entities.get(entity).filter(|e| e.owner == 0) {
                let distance =
                    Point2::new(own.position.x, own.position.z).distance(c.objective_region.center);
                if is_hold && eligible.contains(&u.id) {
                    counts.physical_scope_excess_max =
                        counts.physical_scope_excess_max.max(distance - scope);
                }
                if !is_hold && distance > scope + 32. {
                    counts.raid_physical_beyond_hold_scope_frames += 1;
                }
            }
        }
        counts.simultaneous_guard_fire_frames +=
            u64::from(simultaneous && cohort_fired(&near_cohort, &fired));
        let native_decisions: Vec<_> = world
            .action_decisions
            .iter()
            .filter(|d| d.queued.side == 0)
            .collect();
        counts.rejected_native_actions += world
            .action_decisions
            .iter()
            .filter(|d| d.result.is_err())
            .count() as u64;
        frames.push(json!({"command_tick":tick,"native_after_tick":world.tick,"guards":guard_rows,
            "local_contacts":local_rows,"distant_contacts":far_rows,"distant_unidentified_contacts":unknown_far_rows,"eligible_guard_count":eligible.len(),"near_mixed_connected_cohort":near_cohort,
            "simultaneous_required_conditions":simultaneous,"issued":record.issued,"native_actions":native0,"scripted_pressure_actions":pressure_actions,
            "native_action_decisions":native_decisions.iter().map(|d|json!({"queued":d.queued,"accepted":d.result.is_ok(),"rejection":d.result.err().map(|e|format!("{e:?}"))})).collect::<Vec<_>>(),"launches":launches,
            "native_damage_events":world.events.iter().filter(|e|matches!(e,minibar::WorldEvent::CombatDamage{..})).collect::<Vec<_>>() }));
        for (side, controller) in controllers.iter_mut().enumerate() {
            let commands = controller
                .strategy_mut()
                .pending
                .feedback(&world, side as u8);
            controller.strategy_mut().supply_feedback(AdapterFeedback {
                commands,
                ..Default::default()
            });
        }
    }
    let (status, missing) = verdict(is_hold_mode(c), &counts);
    let result = json!({"schema":"ach-1164-supplied-force-guard-probe-v1","case_id":c.case_id,
        "contract_id":contract.contract_id,"call":call,"status":status,"missing":missing,
        "ticks":world.tick,"final_state_hash":world.state_hash(),"counts":counts,"frames":frames,
        "qualification_scope":"supplied-force normal host physical isolation; opening production pipeline unqualified",
        "scope_formula":"occupation radius + max(longest CURRENT active assigned guard range,90); narrow only actual Screen/Cover roles in screen/engaged stages",
        "physical_excess":"separate physical gate: maximum32-unit BODY_ALLOWANCE; command scope never widens",
        "physical_body_allowance":PHYSICAL_BODY_ALLOWANCE,"native_rejection_gate":"zero rejections on both sides required",
        "shot_evidence":"native own weapon launch deltas; no target/hit attribution or hidden state supplied to actors"});
    let mut result = result;
    result["scripted_pressure"] = serde_json::to_value(&c.scripted_pressure).map_err(err)?;
    result["opponent_behavior"] = json!(if c.scripted_pressure.is_some() {
        "named-local normal native Move; ordinary auto-fire"
    } else {
        "normal Raid team host"
    });
    Ok((result, output))
}

fn is_hold_mode(c: &ProbeConfig) -> bool {
    c.episode.bots[0].mission == MissionKind::Hold
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = (|| -> Result<Value, AdapterError> {
        require(
            args.len() == 2 || args.len() == 4,
            "usage: guard_boundary_probe --check CONFIG | --execute CONFIG --contract CONTRACT",
        )?;
        let path = Path::new(&args[1]).canonicalize().map_err(err)?;
        let config = load(&path)?;
        if args[0] == "--check" && args.len() == 2 {
            return check(&config);
        }
        require(
            args[0] == "--execute" && args.len() == 4 && args[2] == "--contract",
            "explicit --execute plus root contract required",
        )?;
        let (result, output) = execute(
            &config,
            &path,
            &Path::new(&args[3]).canonicalize().map_err(err)?,
        )?;
        let bytes = serde_json::to_vec(&result).map_err(err)?;
        require(bytes.len() <= 1_073_741_824, "compact output exceeds1GiB")?;
        fs::write(output.join("result.json"), bytes).map_err(err)?;
        Ok(
            json!({"status":result["status"],"output":output,"counts":result["counts"],"missing":result["missing"]}),
        )
    })();
    match result {
        Ok(value) => {
            println!("{}", serde_json::to_string_pretty(&value).unwrap());
            if value["status"] == "unsuitable" {
                std::process::exit(3);
            }
            if value["status"] == "fail" {
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(mission: MissionKind) -> ProbeConfig {
        let mut episode = EpisodeConfig::default();
        episode.bots[0].mission = mission;
        ProbeConfig {
            schema_version: 1,
            case_id: "pure".into(),
            episode,
            guard_names: vec![],
            local_enemy_names: vec![],
            distant_enemy_names: vec![],
            objective_region: Region {
                center: Point2::new(250., 200.),
                radius: 50.,
            },
            minimum_simultaneous_guards: 3,
            scripted_pressure: None,
        }
    }

    #[test]
    fn hold_narrows_only_occupation_and_raid_keeps_broad_objective() {
        let c = probe(MissionKind::Hold);
        let team = team_config(&c, 0, vec![UnitId(1)], None);
        assert_eq!(team.platoons[0].objective_region, c.objective_region);
        assert_eq!(team.platoons[0].settings.region, c.episode.bots[0].region);
        let c = probe(MissionKind::Raid);
        let team = team_config(&c, 0, vec![UnitId(1)], Some(UnitId(99)));
        assert_eq!(team.platoons[0].objective_region, c.episode.bots[0].region);
        assert_ne!(team.platoons[0].objective_region, c.objective_region);
    }

    #[test]
    fn only_actual_screen_cover_roles_in_active_stages_are_narrow() {
        assert!(narrow_role("engaged", Some("screen")));
        assert!(narrow_role("screen", Some("cover_left")));
        assert!(!narrow_role("approach", Some("screen")));
        assert!(!narrow_role("withdraw", Some("screen")));
        assert!(!narrow_role("screen", Some("support")));
        assert!(!narrow_role("screen", None));
    }

    fn contract() -> Contract {
        Contract {
            schema_version: 1,
            contract_id: "NEW-PROSPECTIVE".into(),
            authorization: "ROOT_REGISTERED".into(),
            maximum_native_calls: 3,
            maximum_ticks: 1200,
            maximum_wall_seconds: 1800,
            no_retries: true,
            calls: vec![Call {
                case_id: "one".into(),
                config_sha256: "a".repeat(64),
                catalog_sha256: "b".repeat(64),
                map_sha256: "c".repeat(64),
                executable_sha256: "d".repeat(64),
                output_path: "unused".into(),
            }],
        }
    }

    #[test]
    fn contract_caps_and_no_retry_authority_are_required_before_world() {
        assert!(validate_contract(&contract(), 1200).is_ok());
        assert!(validate_contract(&contract(), 1201).is_err());
        let mut c = contract();
        c.no_retries = false;
        assert!(validate_contract(&c, 1200).is_err());
        let mut c = contract();
        c.authorization = "PROPOSED".into();
        assert!(validate_contract(&c, 1200).is_err());
        let mut c = contract();
        c.maximum_native_calls = 4;
        assert!(validate_contract(&c, 1200).is_err());
        let mut c = contract();
        c.maximum_wall_seconds = 1801;
        assert!(validate_contract(&c, 1200).is_err());
    }

    #[test]
    fn scripted_pressure_emits_one_normal_move_for_owned_named_local_only() {
        use minibar::{EntityId, ObservationVisibility as Visibility, StrategyEntityKind as Kind};
        let entity = |raw, side, kind, visibility| minibar::strategy::ObservedEntity {
            id: EntityId::from_raw(raw),
            side,
            definition: Some("source".into()),
            kind,
            position: minibar::Vec2::new(200., 200.),
            health_fraction: Some(1.),
            visibility,
            age_seconds: 0.,
            position_error: 0.,
            reclaim_resources: None,
            reclaim_time: None,
        };
        let mut observation = minibar::StrategyObservation {
            tick: 0,
            side: 1,
            map_size: minibar::Vec2::new(1000., 1000.),
            metal: Default::default(),
            energy: Default::default(),
            fire_intents: vec![],
            resource_sites: vec![],
            entities: vec![
                entity(1, 1, Kind::Mobile, Visibility::Own),
                entity(2, 1, Kind::Structure, Visibility::Own),
                entity(3, 0, Kind::Mobile, Visibility::LineOfSight),
                entity(4, 1, Kind::Mobile, Visibility::Own),
            ],
        };
        let mut controller = StrategyController::new(
            1,
            StrategyCadence::EVERY_TICK,
            PressureStrategy {
                settings: ScriptedPressure {
                    destination: Point2::new(500., 500.),
                    start_tick: 30,
                },
                local: BTreeSet::from([UnitId(1), UnitId(3)]),
                sent: false,
            },
        );
        assert!(controller.poll(&observation).is_empty());
        observation.tick = 29;
        assert!(controller.poll(&observation).is_empty());
        observation.tick = 30;
        let actions = controller.poll(&observation);
        assert_eq!(actions.len(), 1);
        assert!(
            matches!(&actions[0].action,minibar::StrategyAction::Move {entities,destination,mode}
            if *entities==vec![EntityId::from_raw(1)] && *destination==minibar::Vec2::new(500.,500.) && *mode==minibar::OrderMode::Replace)
        );
        observation.tick = 31;
        assert!(controller.poll(&observation).is_empty());
    }

    #[test]
    fn physical_escape_and_rejection_cannot_pass_positive_condition_counts() {
        let positive = || Counts {
            checked_narrow_commands: 1,
            simultaneous_mixed_boundary_crowding_frames: 1,
            simultaneous_guard_fire_frames: 1,
            guard_boundary_approach_frames: 1,
            ..Default::default()
        };
        assert_eq!(verdict(true, &positive()).0, "pass");
        let mut c = positive();
        c.physical_scope_excess_max = 32.;
        assert_eq!(verdict(true, &c).0, "pass");
        c.physical_scope_excess_max = 32.01;
        assert_eq!(verdict(true, &c).0, "fail");
        let mut c = positive();
        c.rejected_native_actions = 1;
        assert_eq!(verdict(true, &c).0, "unsuitable");
        let mut c = positive();
        c.outside_scope_commands = 1;
        assert_eq!(verdict(true, &c).0, "fail");
        assert_eq!(verdict(true, &Counts::default()).0, "unsuitable");
    }

    #[test]
    fn raid_control_needs_clean_actions_and_actual_authorized_escape() {
        let mut c = Counts {
            raid_commands_beyond_hold_scope: 1,
            raid_physical_beyond_hold_scope_frames: 1,
            physical_scope_excess_max: 1000.,
            ..Default::default()
        };
        assert_eq!(verdict(false, &c).0, "pass");
        c.rejected_native_actions = 1;
        assert_eq!(verdict(false, &c).0, "unsuitable");
    }

    #[test]
    fn two_short_near_guards_and_distant_long_guard_are_not_a_witness() {
        let member = |unit, x, range| BoundaryMember {
            unit: UnitId(unit),
            position: Point2::new(x, 0.),
            radius: 12.,
            range,
        };
        let members = [
            member(1, 740., 180.),
            member(2, 750., 180.),
            member(3, 300., 475.),
        ];
        assert!(boundary_cohort(&members, Point2::new(0., 0.), 795., 3).is_empty());
        let members = [
            member(1, 740., 180.),
            member(2, 750., 180.),
            member(3, 760., 475.),
            member(4, 300., 475.),
        ];
        let cohort = boundary_cohort(&members, Point2::new(0., 0.), 795., 3);
        assert_eq!(cohort, BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]));
        assert!(!cohort_fired(&cohort, &BTreeSet::from([UnitId(4)])));
        assert!(cohort_fired(&cohort, &BTreeSet::from([UnitId(1)])));
    }

    #[test]
    fn disconnected_near_third_member_cannot_complete_crowding() {
        let members = [
            BoundaryMember {
                unit: UnitId(1),
                position: Point2::new(740., 0.),
                radius: 12.,
                range: 180.,
            },
            BoundaryMember {
                unit: UnitId(2),
                position: Point2::new(750., 0.),
                radius: 12.,
                range: 180.,
            },
            BoundaryMember {
                unit: UnitId(3),
                position: Point2::new(-760., 0.),
                radius: 12.,
                range: 475.,
            },
        ];
        assert!(boundary_cohort(&members, Point2::new(0., 0.), 795., 3).is_empty());
    }
}
