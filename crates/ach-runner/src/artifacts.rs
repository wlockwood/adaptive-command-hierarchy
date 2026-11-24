use ach_minibar::{EpisodeConfig, EpisodeResult};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
    process::Command,
};
type Error = Box<dyn std::error::Error>;
#[cfg(test)]
mod terrain_navigation_identity_tests {
    use super::*;
    #[test]
    fn route_contract_is_disclosed_only_for_enabled_sides_and_bound_to_configuration() {
        let old = EpisodeConfig::default();
        assert!(terrain_navigation_overrides(&old).is_empty());
        let mut explicit = old.clone();
        explicit.bots[0].terrain_navigation = ach_core::TerrainNavigation::Off;
        assert_eq!(
            configuration_identity_bytes(&old, 2, "same-executor").unwrap(),
            configuration_identity_bytes(&explicit, 2, "same-executor").unwrap()
        );
        let mut enabled = old.clone();
        enabled.bots[1].platoon_policy = ach_core::PlatoonPolicy::Direct;
        enabled.bots[1].terrain_navigation = ach_core::TerrainNavigation::Safer;
        assert_ne!(
            configuration_identity_bytes(&old, 2, "same-executor").unwrap(),
            configuration_identity_bytes(&enabled, 2, "same-executor").unwrap()
        );
        let rows = terrain_navigation_overrides(&enabled);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["side"], 1);
        assert_eq!(rows[0]["contract"], "public-body-clear-routes-v1");
        assert_eq!(
            rows[0]["candidate_feature_schema"],
            "ach-terrain-route-features-v1"
        );
    }
}
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
pub(crate) fn execution_identity(config: &EpisodeConfig) -> (&'static str, &'static str) {
    if config.teams.iter().any(Option::is_some) {
        return (
            "adaptive-command-hierarchy-team-v1",
            "deterministic-team-platoons-v1",
        );
    }
    let planned = config
        .bots
        .iter()
        .any(|bot| bot.platoon_policy != ach_core::PlatoonPolicy::Legacy);
    let coordinated = config
        .bots
        .iter()
        .any(|bot| bot.combat_execution.coordinates_engagement());
    let synchronized = config
        .bots
        .iter()
        .any(|bot| bot.combat_execution == ach_core::CombatExecution::Synchronized);
    let turn_aware = config.bots.iter().any(|bot| {
        bot.combat_execution.coordinates_engagement()
            && bot.travel_prediction == ach_core::TravelPrediction::TurnAware
    });
    let approach = config.bots.iter().any(|bot| {
        bot.combat_execution.coordinates_engagement()
            && bot.station_ordering == ach_core::StationOrdering::Approach
    });
    let line = config.bots.iter().any(|bot| {
        bot.combat_execution.coordinates_engagement()
            && bot.travel_formation == ach_core::TravelFormation::Line
    });
    let executor = if line {
        match (synchronized, turn_aware, approach) {
            (false, false, false) => "deterministic-five-modes-advance-line-v20",
            (true, false, false) => "deterministic-five-modes-synchronized-advance-line-v21",
            (false, true, false) => "deterministic-five-modes-turn-aware-advance-line-v22",
            (true, true, false) => {
                "deterministic-five-modes-synchronized-turn-aware-advance-line-v23"
            }
            (false, false, true) => "deterministic-five-modes-approach-advance-line-v24",
            (true, false, true) => {
                "deterministic-five-modes-synchronized-approach-advance-line-v25"
            }
            (false, true, true) => "deterministic-five-modes-turn-aware-approach-advance-line-v26",
            (true, true, true) => {
                "deterministic-five-modes-synchronized-turn-aware-approach-advance-line-v27"
            }
        }
    } else {
        match (synchronized, turn_aware, approach) {
            (false, false, false) => "deterministic-five-modes-geometric-flanks-v10",
            (true, false, false) => "deterministic-five-modes-synchronized-geometric-flanks-v11",
            (false, true, false) => "deterministic-five-modes-turn-aware-ground-v14",
            (true, true, false) => "deterministic-five-modes-synchronized-turn-aware-ground-v15",
            (false, false, true) => "deterministic-five-modes-approach-slots-v16",
            (true, false, true) => "deterministic-five-modes-synchronized-approach-slots-v17",
            (false, true, true) => "deterministic-five-modes-turn-aware-ground-approach-slots-v18",
            (true, true, true) => {
                "deterministic-five-modes-synchronized-turn-aware-ground-approach-slots-v19"
            }
        }
    };
    match (planned, coordinated, synchronized) {
        (_, _, true) => (
            if planned {
                "complete-platoon-v4"
            } else {
                "scripted-poc-v3"
            },
            executor,
        ),
        (true, true, false) => ("complete-platoon-v3", executor),
        (false, true, false) => ("scripted-poc-v2", executor),
        (true, false, false) => (
            "complete-platoon-v2",
            "deterministic-five-modes-coordinated-execution-v3",
        ),
        (false, false, false) => ("scripted-poc-v1", "deterministic-five-modes-v2"),
    }
}

/// Contract name of the opt-in separated surround transit guard. The option is
/// part of the serialized configuration, so it is bound by the configuration
/// fingerprint; executor and bundle identities are intentionally unchanged.
pub(crate) const SURROUND_TRANSIT_CONTRACT: &str = "surround-transit-v3";

/// Disclose nondefault motion overrides per side. Empty (and omitted from the
/// manifest) for every default configuration.
pub(crate) fn motion_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        return scoped_team_overrides(config, motion_overrides);
    }
    config
        .bots
        .iter()
        .enumerate()
        .filter(|(_, bot)| !bot.surround_transit.is_off())
        .map(|(side, bot)| {
            serde_json::json!({
                "side": side,
                "surround_transit": bot.surround_transit,
                "contract": SURROUND_TRANSIT_CONTRACT,
                "scope": "normal Raid surround, no superior-force screening, not terminal; outside-envelope detours require an identified armed Combat focus or a physical passing conflict with a useful firing ally at an unarmed factory; engaged unheld non-front-limited shooters may individually yield on a legal braking path when actual station moves conflict",
                "fixed_reservations": "fixed means actual cancel/settled; protected moving units reserve their outgoing station goal; in-envelope shooters are never detoured",
                "standoff": "detours and their extended chords stay outside the focus's 0.75 x own-range ring plus the unit radius",
                "reaction_lookahead": "yield and factory-peer checks cover 1.25 seconds plus actual execution cadence / 30; cadence over 1.25 seconds is unsupported and produces no yields or factory-peer exceptions, never silently clamped",
                "transit_prediction": "available legal own hull motion is used only for this opt-in focused Raid transit; global Nominal, Off and no-focus behavior remain unchanged",
                "station_progress": "detour and extended waypoints stop at their closest projection toward the existing station; this bound applies only to opt-in focused transit",
                "shooting_yields": "actual CancelOrders with legal own braking, firing-range and spacing forecasts; freshly revalidated each decision and released on clear paths or authority/lifecycle/contact changes",
                "stations": "unchanged: allocation, flanks, ownership and epochs are not touched",
                "identity": "bound by configuration_fingerprint through the serialized setting; executor_version and bundle are unchanged"
            })
        })
        .collect()
}

/// Contract name of the opt-in evasive reconnaissance behavior. The option and
/// its assignments are part of the serialized configuration, so they are bound
/// by the configuration fingerprint; executor and bundle identities are
/// intentionally unchanged.
pub(crate) const SCOUTING_CONTRACT: &str = "evasive-scouting-v1";

/// Disclose evasive reconnaissance per side. Empty (and omitted from the
/// manifest) for every default configuration.
pub(crate) fn scouting_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        return scoped_team_overrides(config, scouting_overrides);
    }
    use ach_core::scouting as s;
    config
        .bots
        .iter()
        .enumerate()
        .filter(|(side, bot)| !bot.scouting.is_off() || !config.scout_assignments[*side].is_empty())
        .map(|(side, bot)| {
            serde_json::json!({
                "side": side,
                "scouting": bot.scouting.policy,
                "seed": bot.scouting.seed,
                "jitter": bot.scouting.jitter,
                "jobs": bot.scouting.jobs,
                "scenario_assignments": config.scout_assignments[side],
                "contract": SCOUTING_CONTRACT,
                "scope": "only units with an explicit active Reconnaissance job are scouts: they leave their squad and platoon plan, receive no platoon, shared-fire or formation orders, and are not formation peers or stationary reservations for the platoon; Chaff is a separate explicit job under which the unit stays an ordinary platoon member; a unit with no job is never inferred to be either",
                "release": "a job ends at its until tick, when a later job for the unit starts, or when the mission is terminal, past deadline/expiry, withdrawing or lacks Reposition; the unit then returns to its home squad",
                "legal_inputs": "own pose/health/sight/profile, hostile contacts with age and position error, known profiles, map bounds and the mission region; no referee state",
                "tactic": "keep-out = reach + both radii + position error + margin + threat motion; orbit/lateral legs on a ring inside own sight and outside every keep-out with a clear straight route; seeded irregular radius, leg length and rare dwell-gated reversal; escape, bounded peek-then-withdraw only against identified slow unguided shots, alternate target, search, then hold",
                "tuning": {
                    "sight_fraction": s::SIGHT_FRACTION,
                    "margin_min": s::MARGIN_MIN,
                    "margin_fraction": s::MARGIN_FRACTION,
                    "wary_factor": s::WARY_FACTOR,
                    "damaged_fraction": s::DAMAGED_FRACTION,
                    "slow_shot_seconds": s::SLOW_SHOT_SECONDS,
                    "stale_forget_seconds": s::STALE_FORGET_SECONDS,
                    "leg_ticks": [s::LEG_TICKS.0, s::LEG_TICKS.1],
                    "min_issue_ticks": s::MIN_ISSUE_TICKS,
                    "reverse_dwell_ticks": s::REVERSE_DWELL_TICKS,
                    "dwell_budget_ticks": s::DWELL_BUDGET_TICKS,
                    "peek_dwell_ticks": s::PEEK_DWELL_TICKS,
                    "peek_cooldown_ticks": s::PEEK_COOLDOWN_TICKS,
                },
                "limits": "no terrain or passability facts reach the controller: legality is map bounds plus mission region, native pathing resolves terrain; MiniBAR accepts positional Move only, so speed variation is approximated by leg length; jitter is a proposed tactic, not a proven counter to any weapon; incidental native fire is not suppressed",
                "identity": "bound by configuration_fingerprint through the serialized scouting and scout_assignments settings; executor_version and bundle are unchanged"
            })
        })
        .collect()
}

/// Disclose the opt-in shared current-focus preference only for sides that
/// enable it. The serialized BotConfig setting is already part of identity.
pub(crate) const SHARED_FIRE_TARGET_CONTRACT: &str = "shared-combat-focus-v1";

/// This opt-in is a bot policy beyond Recoil, not a change to turret arc gates.
/// Its typed configuration is already covered by the configuration fingerprint.
pub(crate) fn idle_arc_alignment_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        return scoped_team_overrides(config, idle_arc_alignment_overrides);
    }
    config.bots.iter().enumerate().filter(|(_, bot)| bot.idle_arc_alignment).map(|(side, _)| {
        serde_json::json!({
            "side":side, "idle_arc_alignment":true, "contract":"idle-arc-alignment-v1",
            "scope":"Explicit bot policy beyond Recoil: an idle ground unit may turn its hull toward a current legal in-reach contact when no eligible mount can bear and a restricted turret needs alignment; Recoil itself does not request owner rotation for a restricted turret.",
            "authority":"Existing movement orders retain authority; native turn rate, mount arcs and firing gates remain authoritative. No instant turret rotation or inferred hidden target is introduced.",
            "identity":"Bound by configuration_fingerprint through the typed serialized option; executor_version and bundle remain unchanged.",
            "limitations":"Stateless single-target policy; may turn farther than needed to enter the cone, and does not make automatic target selection arc-aware. No learned policy or combat superiority is implied."
        })
    }).collect()
}

pub(crate) fn elevation_range_mechanics(
    config: &EpisodeConfig,
) -> Result<Option<serde_json::Value>, Error> {
    let Some(path) = &config.catalog_path else {
        return Ok(None);
    };
    let catalog = serde_json::from_slice(&fs::read(path)?)?;
    elevation_range_mechanics_from_catalog(&catalog)
}

/// Extract declared physics facts without reimplementing the native loader's
/// type defaults, asset-derived firing origin or capability validation.
fn elevation_range_mechanics_from_catalog(
    catalog: &serde_json::Value,
) -> Result<Option<serde_json::Value>, Error> {
    use serde_json::{Map, Value, json};
    let capabilities = |value: Option<&Value>| -> Result<Vec<String>, Error> {
        let Some(value) = value else {
            return Ok(Vec::new());
        };
        let mut names = value
            .as_array()
            .ok_or("catalog capability requirements must be arrays")?
            .iter()
            .map(|name| {
                name.as_str()
                    .map(str::to_owned)
                    .ok_or("catalog capability names must be strings")
            })
            .collect::<Result<Vec<_>, _>>()?;
        names.sort();
        names.dedup();
        Ok(names)
    };
    let units = catalog
        .get("unit_catalog")
        .and_then(Value::as_object)
        .ok_or("external catalog unit_catalog must be an object")?;
    let mut units: Vec<_> = units.iter().collect();
    units.sort_by_key(|(name, _)| *name);
    let mut weapons = Vec::new();
    let mut digest_rows = Vec::new();
    for (unit, definition) in units {
        let Some(raw_weapons) = definition
            .get("simulation")
            .and_then(|simulation| simulation.get("weapons"))
        else {
            continue;
        };
        let mounts = raw_weapons
            .as_array()
            .ok_or("external catalog simulation.weapons must be an array")?;
        for (mount_index, weapon) in mounts.iter().enumerate() {
            let Some(model) = weapon.get("range_model") else {
                continue;
            };
            let model = model
                .as_str()
                .ok_or("external catalog range_model must be a string")?;
            if model == "nominal" {
                continue;
            }
            let mut fields = Map::new();
            for name in [
                "range_model",
                "weapon_type",
                "range",
                "projectile_speed",
                "projectile_gravity",
                "projectile_lifetime",
                "hitscan",
                "high_trajectory",
                "firing_origin",
                "height_mod",
                "height_boost_factor",
                "cylinder_targeting",
            ] {
                fields.insert(
                    name.into(),
                    weapon.get(name).cloned().unwrap_or(Value::Null),
                );
            }
            let name = weapon.get("name").and_then(Value::as_str).unwrap_or("");
            digest_rows.push(json!({"unit":unit, "mount_index":mount_index, "weapon":name, "range_fields":fields}));
            weapons.push(
                json!({"unit":unit, "mount_index":mount_index, "weapon":name, "range_fields":fields,
                "required_capabilities":capabilities(weapon.get("required_capabilities"))?,
                "inferred_required_capabilities":["elevation_range_v1"]}),
            );
        }
    }
    if weapons.is_empty() {
        return Ok(None);
    }
    Ok(Some(json!({
        "contract":"elevation-range-v1", "required_capability":"elevation_range_v1",
        "catalog_required_capabilities":capabilities(catalog.get("required_capabilities"))?,
        "weapon_count":weapons.len(), "weapons":weapons,
        "mount_index_base":0,
        "range_fields_fingerprint":fingerprint(&serde_json::to_vec(&digest_rows)?),
        "fingerprint_algorithm":"fnv1a64",
        "digest_scope":"Sorted unit name, original mount index, weapon name and declared range fields; null means not exported. Native type defaults and asset-derived firing origins are not guessed. The complete catalog_fingerprint binds all remaining unit, target-height and asset-reference inputs.",
        "capability_validation":"Metadata records catalog-declared and per-weapon declared requirements plus the nonnominal range-model requirement; the native catalog loader validates actual supported capabilities before execution.",
        "primary_range_envelope_version":ach_core::range_envelope::RANGE_ENVELOPE_VERSION,
        "candidate_height_contract":"For disclosed ground participants with exact contact positions, primary candidate reach uses public terrain at the candidate plus the known source mount height, and public terrain at the identified contact plus its known target aim height. Nonzero contact position error, missing terrain, identity or aim height is unavailable, never an invented zero or hidden-world lookup. Unknown enabled facts retain a disclosed nominal heuristic. Nominal primaries retain their historical scalar range.",
        "limits":"ACH projects the strongest damaging primary by paper DPS, not a union of all mounts or a target-compatible multi-mount firing solution. Height-aware firing stations retain their allocator-checked destinations: scalar route and surround-transit guards cannot yet certify their asymmetric engagement bands. The native firing gate remains authoritative for each mount's actual range, arc, target category, reload, resources, trajectory and obstruction. A primary candidate range estimate is not proof of an actual shot. MiniBAR's single firing origin remains an approximation of Recoil. No terrain learning or tactical superiority is implied."
    })))
}

pub(crate) fn terrain_navigation_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        return scoped_team_overrides(config, terrain_navigation_overrides);
    }
    config.bots.iter().enumerate().filter(|(_,bot)|!bot.terrain_navigation.is_off()).map(|(side,bot)| {
        let model_fingerprint=bot.terrain_route_model.as_ref().and_then(|model|serde_json::to_vec(model).ok()).map(|bytes|fingerprint(&bytes));
        serde_json::json!({
            "side":side,"terrain_navigation":bot.terrain_navigation,
            "contract":"public-body-clear-routes-v1",
            "candidate_feature_schema":ach_core::terrain_route_policy::FEATURE_SCHEMA,
            "candidate_actions":ach_core::terrain_route_policy::ACTION_NAMES,
            "model_fingerprint":model_fingerprint,
            "scope":"Experimental route proposals after coordinated station allocation; final mission, goal and authority remain with their existing owners.",
            "evidence":"Public movement masks, own disclosed static bodies and current identified ground-threat ranges; unknown contacts supply an explicit unknown feature, never an invented range.",
            "search_limits":{"route_queries_per_decision":32,"passes_per_constrained_query":2,"expanded_nodes_per_pass":65536},
            "cache_contract":"A cached route retains its proof when selection refresh is deferred by the query budget only while mission, owner, epoch, movement class, radius, geometry, speed, goal, deadline and remaining path still validate; geometry invalidation requires a fresh proof or a conservative hold.",
            "focus_proxy":"In-range retention uses the platoon focus and the available primary range estimate as a conservative proxy, not actual per-mount firing state or proof of a shot.",
            "limits":"Static circular-body grid routing; at most 32 route queries per decision and at most two constrained-search passes of 65,536 expanded nodes per query. Budget limits and conservative cell centers can omit useful routes. In-range fire intents conservatively retain the positioner destination using a platoon-focus proxy; they do not prove an actual shot. No trained route policy or tactical superiority is implied."
        })
    }).collect()
}

pub(crate) fn fire_target_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        return scoped_team_overrides(config, fire_target_overrides);
    }
    config
        .bots
        .iter()
        .enumerate()
        .filter(|(_, bot)| !bot.shared_fire_target.is_off())
        .map(|(side, bot)| {
            let mut disclosure = serde_json::json!({
                "side": side,
                "shared_fire_target": bot.shared_fire_target,
                "contract": SHARED_FIRE_TARGET_CONTRACT,
                "scope": "opt-in planned coordinated combat engagement for this side; active own Combat engagement members only; Screen, Regroup, Withdraw and other non-engagement intents are outside scope",
                "focus_eligibility": "current LOS/radar/sonar contact in the mission region with position error at most 64; the current CombatPositioner focus rules and mission permissions still apply",
                "shooter_eligibility": "each shooter must be active, alive, owned by this side, in the engagement cohort, not ApproachPacer-held, and individually in conservative range: distance plus contact position error must not exceed a finite positive observed range",
                "profile_limits": "front-limited profiles are skipped in v1 because the runtime has no per-mount cone proof; CombatPositioner travel-held shooters remain eligible when other checks pass",
                "effect": "soft native fire preference only; it adds no movement, pursuit, or target chase",
                "launch_limit": "a preference does not guarantee a shot; native weapon, category, range, turret arc, reload, obstruction and other firing gates still apply, and no alternate-target fallback is guaranteed for later launch checks",
                "identity": "the enabled typed config value changes configuration_fingerprint; bundle and executor identifiers are unchanged"
            });
            if bot.shared_fire_target == ach_core::SharedFireTarget::MissionTargetFirst {
                disclosure["contract"] = "mission-target-first-v1".into();
                disclosure["target_priority"] = "diagnostic per-unit override only after unchanged current CombatPositioner-focus shooter eligibility: prefer the exact active Raid Destroy mission target only when it is current LOS/radar/sonar, alive if known, in the mission region, has position error at most 64, and distance plus error is within this shooter's observed range; otherwise request the existing combat focus; no cohort or movement change".into();
            }
            if bot.shared_fire_target == ach_core::SharedFireTarget::RaidStrikeTargetFirst {
                disclosure["contract"] = "raid-strike-target-first-v1".into();
                disclosure["target_priority"] = "Direct Spearhead and Pincer flank squads in Commit or Engaged may prefer the current identified living Raid Destroy objective within their own guarded observed range, independently of screen reach. No movement or pursuit change.".into();
                disclosure["focus_eligibility"] = "The ordinary focus remains unchanged; strike eligibility is checked separately against the exact ordered objective, with current identified positive-health observation in region and position error at most 48.".into();
            }
            disclosure
        })
        .collect()
}

/// Reuse the existing option contracts for each actual context. The temporary
/// configuration is metadata-only: no controller or native episode is run.
fn scoped_team_overrides(
    config: &EpisodeConfig,
    describe: fn(&EpisodeConfig) -> Vec<serde_json::Value>,
) -> Vec<serde_json::Value> {
    let mut rows = Vec::new();
    for side in 0..config.bots.len() {
        let contexts: Vec<_> = match &config.teams[side] {
            Some(team) => team
                .platoons
                .iter()
                .map(|platoon| (Some(platoon.id), &platoon.settings))
                .collect(),
            None => vec![(None, &config.bots[side])],
        };
        for (platoon, settings) in contexts {
            let mut local = config.clone();
            local.teams = [None, None];
            local.bots = std::array::from_fn(|_| Default::default());
            local.bots[side] = settings.clone();
            local.scout_assignments = Default::default();
            if platoon.is_none() {
                local.scout_assignments[side] = config.scout_assignments[side].clone();
            }
            for mut row in describe(&local)
                .into_iter()
                .filter(|row| row["side"] == side)
            {
                if let Some(platoon) = platoon {
                    row["platoon"] = serde_json::json!(platoon);
                }
                rows.push(row);
            }
        }
    }
    rows
}

pub(crate) fn external_fingerprint(
    path: &Option<std::path::PathBuf>,
) -> Result<Option<String>, Error> {
    path.as_ref()
        .map(|path| {
            fs::read(path)
                .map(|bytes| fingerprint(&bytes))
                .map_err(Into::into)
        })
        .transpose()
}

fn effective_bot_configuration(bot: &ach_core::BotConfig) -> Result<serde_json::Value, Error> {
    let mut value = serde_json::to_value(bot)?;
    value["combat_execution"] = serde_json::to_value(bot.combat_execution)?;
    value["travel_prediction"] = serde_json::to_value(bot.travel_prediction)?;
    value["station_ordering"] = serde_json::to_value(bot.station_ordering)?;
    value["travel_formation"] = serde_json::to_value(bot.travel_formation)?;
    value["raid_plan_mask"] = serde_json::to_value(bot.raid_plan_mask)?;
    value["surround_transit"] = serde_json::to_value(bot.surround_transit)?;
    if !bot.shared_fire_target.is_off() {
        value["shared_fire_target"] = serde_json::to_value(bot.shared_fire_target)?;
    }
    Ok(value)
}

/// The result roundtrips to the original typed scenario. Inactive legacy bot
/// inputs remain declared inputs, without being annotated as active execution.
pub(crate) fn effective_configuration(config: &EpisodeConfig) -> Result<serde_json::Value, Error> {
    let mut value = serde_json::to_value(config)?;
    for side in 0..config.bots.len() {
        if let Some(team) = &config.teams[side] {
            for (index, platoon) in team.platoons.iter().enumerate() {
                value["teams"][side]["platoons"][index]["settings"] =
                    effective_bot_configuration(&platoon.settings)?;
            }
        } else {
            value["bots"][side] = effective_bot_configuration(&config.bots[side])?;
        }
    }
    Ok(value)
}

pub(crate) fn team_disclosure(config: &EpisodeConfig) -> Result<Option<serde_json::Value>, Error> {
    if config.teams.iter().all(Option::is_none) {
        return Ok(None);
    }
    let effective = effective_configuration(config)?;
    let mut platoons = Vec::new();
    for (side, team) in config
        .teams
        .iter()
        .enumerate()
        .filter_map(|(side, team)| team.as_ref().map(|team| (side, team)))
    {
        for (index, platoon) in team.platoons.iter().enumerate() {
            let model_fingerprint = platoon
                .settings
                .platoon_model
                .as_ref()
                .map(|model| serde_json::to_vec(model).map(|bytes| fingerprint(&bytes)))
                .transpose()?;
            platoons.push(serde_json::json!({
                "side":side,"platoon":platoon.id,
                "scenario_settings":effective["teams"][side]["platoons"][index]["settings"],
                "members":platoon.members,"target_name":platoon.target_name,
                "priority":platoon.priority,"desired_combat_value":platoon.desired_combat_value,
                "objective_region":platoon.objective_region,"assembly_region":platoon.assembly_region,
                "runtime_assembly_override":{"rally":platoon.assembly_region.center,"arrival_radius":platoon.assembly_region.radius},
                "model_fingerprint":model_fingerprint
            }));
        }
    }
    Ok(Some(serde_json::json!({
        "contract":"adaptive-command-hierarchy-team-v1",
        "operations":"Deterministic Operations allocation; no learned Operations policy or demonstrated strategic superiority is claimed. Child platoon policies and any typed model weights are disclosed separately.",
        "teams":effective["teams"],"platoons":platoons,
        "inactive_legacy_bot_sides":config.teams.iter().enumerate().filter_map(|(side, team)|team.as_ref().map(|_|side)).collect::<Vec<_>>(),
        "reserve_sizing":"Living, health-adjusted assigned source value uses metal + energy / 60. This is a deterministic sizing heuristic, not validated combat power. Fixed leaves initial allocation unchanged; reserve_by_shortfall considers only armed mobile reserve candidates with known profiles, a legal public body-clear route and ETA before the receiving deadline. Requests sort by priority, request time and stable platoon identity; candidates by ETA then UnitId. Unqualified or insufficient candidates remain explicitly unmet.",
        "transfer_contract":"One team roster, budget and global command/proposal stream. Atomic assignment changes advance ownership epochs. CancelOrders and SetFireTarget(None) must both be acknowledged under the new epoch before receiving tactics can command the unit; failed, missing or expired resets remain blocked. Old acknowledgments cannot restore old authority. Allocation and reset acknowledgment do not prove physical arrival.",
        "knowledge_and_authority":"Each persistent platoon observes the complete legally disclosed team snapshot; only its explicit assigned members grant local force statistics or command authority. Sibling scouts and protected assets remain visible. Named mission targets resolve through the initial legal snapshot, never hidden referee facts.",
        "objective_accounting":"Raid/Destroy and Defend/ProtectUntil only. Each side/platoon/mission/revision retains independent physical success, success tick and actor confirmation. One completed objective does not end its pending sibling. Losses follow assignment at destruction; team combat losses, reserve losses and whole-side economy appear once in team_outcomes, and assigned losses/resources in platoon_outcomes are not duplicated team totals.",
        "identity":"Configuration identity binds the complete typed team scenario, allocation, assignments, objectives, local settings and embedded models, plus external catalog/map bytes. Build and current-worktree identities independently bind source code. Omitted team mode preserves legacy configuration identity bytes and disclosures."
    })))
}

pub(crate) fn action_set_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
    if config.teams.iter().any(Option::is_some) {
        let mut rows = scoped_team_overrides(config, action_set_overrides);
        for row in &mut rows {
            if row.get("platoon").is_some() && row["active"] == false {
                row["scope"] = "inert: this platoon's platoon_policy is not learned, so the setting is ignored and actions are unchanged".into();
                row["weights"] = "not applicable; no learned policy in this platoon".into();
            }
        }
        return rows;
    }
    config.bots.iter().enumerate().filter(|(_, bot)| !bot.raid_plan_mask.is_all()).map(|(side, bot)| {
        let active = bot.platoon_policy == ach_core::PlatoonPolicy::Learned;
        serde_json::json!({
            "side":side,"raid_plan_mask":bot.raid_plan_mask,"active":active,
            "scope":if active {"learned-policy Raid without protected-asset goal; Screen unavailable once the plan dwell is free"} else {"inert: this side's platoon_policy is not learned, so the setting is ignored and actions are unchanged"},
            "weights":if active {"unchanged; action set restricted, not equivalent to old-weights training or evaluation"} else {"not applicable; no learned policy on this side"}
        })
    }).collect()
}

pub(crate) fn referee_evidence(result: &EpisodeResult) -> serde_json::Value {
    let mut value = serde_json::json!({"view":"referee_truth","state_hashes":result.state_hashes,"outcomes":result.summary.outcomes,"jobs":result.jobs});
    if !result.summary.platoon_outcomes.is_empty() {
        value["platoon_outcomes"] = serde_json::json!(result.summary.platoon_outcomes);
    }
    if !result.summary.team_outcomes.is_empty() {
        value["team_outcomes"] = serde_json::json!(result.summary.team_outcomes);
    }
    value
}

pub(crate) fn configuration_identity_bytes(
    config: &EpisodeConfig,
    version: u32,
    executor: &str,
) -> Result<Vec<u8>, Error> {
    if config.teams.iter().any(Option::is_some) {
        return configuration_identity_bytes_with_sources(
            config,
            version,
            executor,
            external_fingerprint(&config.catalog_path)?,
            external_fingerprint(&config.map_path)?,
        );
    }
    configuration_identity_bytes_with_sources(config, version, executor, None, None)
}

/// Importers can supply hashes of verified relocated sources while retaining
/// the recording's original typed paths in the identity bytes.
pub(crate) fn configuration_identity_bytes_with_sources(
    config: &EpisodeConfig,
    version: u32,
    executor: &str,
    catalog_hash: Option<String>,
    map_hash: Option<String>,
) -> Result<Vec<u8>, Error> {
    match version {
        1 => Ok(serde_json::to_vec(config)?),
        2 if config.teams.iter().any(Option::is_some) => Ok(serde_json::to_vec(&(
            executor,
            config,
            catalog_hash,
            map_hash,
        ))?),
        2 => Ok(serde_json::to_vec(&(executor, config))?),
        _ => Err("unsupported configuration identity version".into()),
    }
}

#[cfg(test)]
mod motion_identity_tests {
    use super::*;
    use ach_core::{CombatExecution, PlatoonPolicy, StationOrdering, TravelPrediction};

    #[test]
    fn independent_motion_flags_select_all_eight_execution_versions() {
        for planned in [false, true] {
            for (travel, ordering, version, synchronized_version) in [
                (
                    TravelPrediction::Nominal,
                    StationOrdering::Stable,
                    "geometric-flanks-v10",
                    "geometric-flanks-v11",
                ),
                (
                    TravelPrediction::TurnAware,
                    StationOrdering::Stable,
                    "turn-aware-ground-v14",
                    "turn-aware-ground-v15",
                ),
                (
                    TravelPrediction::Nominal,
                    StationOrdering::Approach,
                    "approach-slots-v16",
                    "approach-slots-v17",
                ),
                (
                    TravelPrediction::TurnAware,
                    StationOrdering::Approach,
                    "turn-aware-ground-approach-slots-v18",
                    "turn-aware-ground-approach-slots-v19",
                ),
            ] {
                for synchronized in [false, true] {
                    let mut config = EpisodeConfig::default();
                    if planned {
                        config.bots[0].platoon_policy = PlatoonPolicy::Direct;
                    }
                    config.bots[0].travel_prediction = travel;
                    config.bots[0].station_ordering = ordering;
                    if synchronized {
                        config.bots[0].combat_execution = CombatExecution::Synchronized;
                    }
                    let (bundle, executor) = execution_identity(&config);
                    let suffix = if synchronized {
                        synchronized_version
                    } else {
                        version
                    };
                    let prefix = if synchronized {
                        "deterministic-five-modes-synchronized-"
                    } else {
                        "deterministic-five-modes-"
                    };
                    assert_eq!(executor, format!("{prefix}{suffix}"));
                    assert_eq!(
                        bundle,
                        match (planned, synchronized) {
                            (false, false) => "scripted-poc-v2",
                            (false, true) => "scripted-poc-v3",
                            (true, false) => "complete-platoon-v3",
                            (true, true) => "complete-platoon-v4",
                        }
                    );
                }
            }
        }
    }
}
#[cfg(test)]
mod scouting_identity_tests {
    use super::*;
    use ach_core::{ScoutJob, ScoutJobKind, ScoutingPolicy};
    use ach_minibar::ScoutAssignmentSpec;

    fn enabled() -> EpisodeConfig {
        let mut config = EpisodeConfig::default();
        config.bots[0].scouting.policy = ScoutingPolicy::Evasive;
        config.bots[0].scouting.seed = 5;
        config
    }

    #[test]
    fn default_has_no_scouting_disclosure_and_unchanged_identity_bytes() {
        let plain = EpisodeConfig::default();
        assert!(scouting_overrides(&plain).is_empty());
        let (bundle, executor) = execution_identity(&plain);
        let bytes =
            String::from_utf8(configuration_identity_bytes(&plain, 2, executor).unwrap()).unwrap();
        assert!(!bytes.contains("scouting") && !bytes.contains("scout_assignments"));
        assert!(!bytes.contains("sight_range") && !bytes.contains("shot_flight_seconds"));
        let _ = bundle;
    }

    #[test]
    fn scouting_is_disclosed_and_bound_without_changing_executor_ids() {
        let plain = EpisodeConfig::default();
        let mut on = enabled();
        let (bundle, executor) = execution_identity(&plain);
        assert_eq!((bundle, executor), execution_identity(&on));
        let a = configuration_identity_bytes(&plain, 2, executor).unwrap();
        let b = configuration_identity_bytes(&on, 2, executor).unwrap();
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert!(
            String::from_utf8(b.clone())
                .unwrap()
                .contains("\"scouting\"")
        );
        // Jobs and scenario assignments change the identity too.
        on.bots[0].scouting.jobs.push(ScoutJob {
            unit: ach_core::UnitId(1),
            kind: ScoutJobKind::Chaff,
            from: ach_core::Tick(0),
            until: None,
            area: None,
        });
        let c = configuration_identity_bytes(&on, 2, executor).unwrap();
        assert_ne!(fingerprint(&b), fingerprint(&c));
        on.scout_assignments[0].push(ScoutAssignmentSpec {
            name: "scout".into(),
            job: ScoutJobKind::Reconnaissance,
            from: ach_core::Tick(0),
            until: None,
            area: None,
        });
        let d = configuration_identity_bytes(&on, 2, executor).unwrap();
        assert_ne!(fingerprint(&c), fingerprint(&d));
        let disclosed = scouting_overrides(&on);
        assert_eq!(disclosed.len(), 1);
        assert_eq!(disclosed[0]["side"], 0);
        assert_eq!(disclosed[0]["scouting"], "evasive");
        assert_eq!(disclosed[0]["contract"], SCOUTING_CONTRACT);
        assert_eq!(SCOUTING_CONTRACT, "evasive-scouting-v1");
        assert_eq!(disclosed[0]["scenario_assignments"][0]["name"], "scout");
        assert_eq!(disclosed[0]["tuning"]["slow_shot_seconds"], 1.0);
        assert_eq!(disclosed[0]["jitter"], "on");
        // The fixed-orbit control is a different, separately bound configuration.
        let mut control = on.clone();
        control.bots[0].scouting.jitter = ach_core::ScoutJitter::Off;
        assert_ne!(
            fingerprint(&configuration_identity_bytes(&on, 2, executor).unwrap()),
            fingerprint(&configuration_identity_bytes(&control, 2, executor).unwrap())
        );
        assert_eq!(scouting_overrides(&control)[0]["jitter"], "off");
        // Side selection moves only that side.
        let mut other = EpisodeConfig::default();
        other.bots[1].scouting.policy = ScoutingPolicy::Evasive;
        assert_eq!(scouting_overrides(&other)[0]["side"], 1);
    }
}

#[cfg(test)]
mod surround_transit_identity_tests {
    use super::*;
    use ach_core::SurroundTransit;

    fn config(transit: SurroundTransit) -> EpisodeConfig {
        let mut config = EpisodeConfig::default();
        config.bots[0].surround_transit = transit;
        config
    }

    #[test]
    fn default_has_no_override_and_unchanged_identity_bytes() {
        let default = config(SurroundTransit::Off);
        assert!(motion_overrides(&default).is_empty());
        let plain = EpisodeConfig::default();
        let (bundle, executor) = execution_identity(&default);
        assert_eq!((bundle, executor), execution_identity(&plain));
        assert_eq!(
            configuration_identity_bytes(&default, 2, executor).unwrap(),
            configuration_identity_bytes(&plain, 2, executor).unwrap()
        );
        assert!(
            !String::from_utf8(configuration_identity_bytes(&default, 2, executor).unwrap())
                .unwrap()
                .contains("surround_transit")
        );
    }

    #[test]
    fn separated_is_disclosed_and_bound_without_changing_executor_ids() {
        let default = config(SurroundTransit::Off);
        let separated = config(SurroundTransit::Separated);
        let (bundle, executor) = execution_identity(&default);
        assert_eq!((bundle, executor), execution_identity(&separated));
        let a = configuration_identity_bytes(&default, 2, executor).unwrap();
        let b = configuration_identity_bytes(&separated, 2, executor).unwrap();
        assert_ne!(a, b);
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert!(
            String::from_utf8(b)
                .unwrap()
                .contains("\"surround_transit\":\"separated\"")
        );
        let disclosed = motion_overrides(&separated);
        assert_eq!(disclosed.len(), 1);
        assert_eq!(disclosed[0]["side"], 0);
        assert_eq!(disclosed[0]["surround_transit"], "separated");
        assert_eq!(disclosed[0]["contract"], SURROUND_TRANSIT_CONTRACT);
        assert_eq!(SURROUND_TRANSIT_CONTRACT, "surround-transit-v3");
        // Side selection moves only that side.
        let mut other = EpisodeConfig::default();
        other.bots[1].surround_transit = SurroundTransit::Separated;
        assert_eq!(motion_overrides(&other)[0]["side"], 1);
    }
}
fn sources(root: &Path, path: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        for item in fs::read_dir(path)? {
            let p = item?.path();
            let name = p.file_name().unwrap_or_default();
            if ["target", ".git", "node_modules"]
                .iter()
                .any(|n| name == *n)
            {
                continue;
            }
            sources(root, &p, files)?;
        }
    } else if path.extension().is_some_and(|e| {
        ["rs", "html", "js", "css"]
            .iter()
            .any(|extension| e == *extension)
    }) || path
        .file_name()
        .is_some_and(|n| n == "Cargo.toml" || n == "Cargo.lock")
    {
        files.insert(
            path.strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/"),
            fs::read(path)?,
        );
    }
    Ok(())
}
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let result = Command::new("git")
        .arg("-c")
        .arg(format!("safe.directory={}", root.display()))
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).trim().to_string())
}
pub(crate) fn identity(root: &Path) -> Result<serde_json::Value, Error> {
    let mut files = BTreeMap::new();
    for child in ["src", "crates", "Cargo.toml", "Cargo.lock"] {
        sources(root, &root.join(child), &mut files)?;
    }
    let mut bytes = vec![];
    for (name, data) in &files {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(data);
        bytes.push(0);
    }
    let status = git(root, &["status", "--porcelain", "--untracked-files=all"]);
    Ok(
        serde_json::json!({"head":git(root,&["rev-parse","HEAD"]),"dirty":status.as_ref().map(|s|!s.is_empty()),"source_files":files.len(),"content_fingerprint":fingerprint(&bytes),"fingerprint_algorithm":"fnv1a64-path-and-content-v1"}),
    )
}
pub(crate) fn build_identity() -> serde_json::Value {
    let source = |fingerprint: &str, count: &str| {
        serde_json::json!({
            "content_fingerprint": fingerprint,
            "source_files": count.parse::<usize>().expect("build source count"),
            "fingerprint_algorithm": "fnv1a64-path-and-content-v1"
        })
    };
    serde_json::json!({
        "source_identity_stage": "cargo-build",
        "ach": source(env!("ACH_BUILD_ACH_FINGERPRINT"), env!("ACH_BUILD_ACH_FILES")),
        "minibar": source(env!("ACH_BUILD_MINIBAR_FINGERPRINT"), env!("ACH_BUILD_MINIBAR_FILES"))
    })
}
pub(crate) fn executable_identity() -> Result<serde_json::Value, Error> {
    let bytes = fs::read(std::env::current_exe()?)?;
    Ok(serde_json::json!({
        "content_fingerprint": fingerprint(&bytes),
        "fingerprint_algorithm": "fnv1a64",
        "size_bytes": bytes.len()
    }))
}
/// Output packaging only: no EpisodeConfig, policy, physics or RNG field.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) enum ArtifactFormat { #[default] Viewer, Machine }
fn json(path:&Path,value:&impl serde::Serialize)->Result<(),Error> {
    json_with_format(path,value,ArtifactFormat::Viewer)
}
fn json_with_format(path:&Path,value:&impl serde::Serialize,format:ArtifactFormat)->Result<(),Error> {
    let mut writer=BufWriter::new(fs::File::create(path)?);
    match format {
        ArtifactFormat::Viewer=>serde_json::to_writer_pretty(&mut writer,value)?,
        ArtifactFormat::Machine=>serde_json::to_writer(&mut writer,value)?,
    }
    writer.write_all(b"\n")?;writer.flush()?;Ok(())
}
fn render_replay_html(format:ArtifactFormat,render:impl FnOnce()->Result<String,Error>)->Result<Option<String>,Error> {
    match format {ArtifactFormat::Viewer=>Ok(Some(render()?)),ArtifactFormat::Machine=>Ok(None)}
}
fn write_replay_exports(output:&Path,replay:&serde_json::Value,format:ArtifactFormat,html:Option<&str>)->Result<(),Error> {
    json_with_format(&output.join("replay.json"),replay,format)?;
    if format==ArtifactFormat::Viewer&& let Some(html)=html {fs::write(output.join("replay.html"),html)?;}
    Ok(())
}
fn bind_trace_capacity(manifest:&mut serde_json::Value,capacity:Option<usize>)->Result<(),Error> {
    if let Some(bytes)=capacity {
        ach_minibar::team_host::input_trace::validate_trace_capacity(bytes)?;
        if bytes!=ach_minibar::team_host::input_trace::MAX_TRACE_BYTES {
            manifest["team_input_trace_capture"]=serde_json::json!({"schema_version":1,"max_bytes":bytes,
                "max_record_bytes":ach_minibar::team_host::input_trace::MAX_RECORD_BYTES});
        }
    }
    Ok(())
}
#[cfg(test)]
mod trace_capacity_manifest_tests {
    use super::*;
    #[test]
    fn default_capacity_is_absent_and_nondefault_capacity_is_exactly_bound() {
        let old=serde_json::json!({"schema_version":1,"artifact_format":"machine-full-json-v1"});
        for option in [None,Some(128*1024*1024)] {
            let mut actual=old.clone();bind_trace_capacity(&mut actual,option).unwrap();
            assert_eq!(actual,old);
        }
        let mut actual=old.clone();bind_trace_capacity(&mut actual,Some(256*1024*1024)).unwrap();
        assert_eq!(actual["team_input_trace_capture"],serde_json::json!({
            "schema_version":1,"max_bytes":268435456,"max_record_bytes":4194304}));
        let mut refused=old.clone();assert!(bind_trace_capacity(&mut refused,Some(536870913)).is_err());
        assert_eq!(refused,old);
    }
}
pub(crate) fn write_artifacts_with_trace_capacity(output:&Path,c:&EpisodeConfig,r:&EpisodeResult,format:ArtifactFormat,capacity:Option<usize>)->Result<(),Error> {
    if let Some(bytes)=capacity {ach_minibar::team_host::input_trace::validate_trace_capacity(bytes)?;}
    // Reconstruct and verify before creating any output artifact.
    let capture = ach_minibar::replay::capture_replay(c, &r.actions, &r.state_hashes)?;
    let replay = crate::inspector::payload(c, capture, &r.decisions, &r.summary)?;
    let html = render_replay_html(format,||crate::inspector::html(&replay))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let minibar = root.parent().ok_or("missing BAR parent")?.join("minibar");
    let (bundle, executor) = execution_identity(c);
    let config = configuration_identity_bytes(c, 2, executor)?;
    let effective_configuration = effective_configuration(c)?;
    // Disclose a restricted learned action set so it is never read as an
    // old-weights, full-action-set run. Omitted entirely for the default.
    let action_set_overrides = action_set_overrides(c);
    let fire_target_overrides = fire_target_overrides(c);
    let mut manifest = serde_json::json!({"schema_version":1,"bot":"Adaptive Command Hierarchy","bundle":bundle,"actor_schema":1,"executor_version":executor,"mechanics":"MiniBAR approximate; BAR fidelity unverified","fixture_data":if c.catalog_path.is_none(){"illustrative synthetic units, not BAR stats"}else{"explicit external catalog"},"configuration":effective_configuration,"configuration_identity_version":2,"configuration_fingerprint":fingerprint(&config),"fingerprint_algorithm":"fnv1a64","catalog_fingerprint":external_fingerprint(&c.catalog_path)?,"map_fingerprint":external_fingerprint(&c.map_path)?,"build":build_identity(),"executable":executable_identity()?,"current_worktree":{"identity_stage":"artifact-write","ach":identity(&root)?,"minibar":identity(&minibar)?},"profiling":r.profile,"known_limits":["Loaded weights do not establish learned superiority; compare matched baselines","No BAR/Recoil validation","No explicit focus-fire in bounded formations; uses engine auto acquisition","Fixture ground combat only; no allied-platoon strategy or special abilities","Actor completion and referee outcome can disagree"],"views":{"decisions.jsonl":"side-tagged legal actor decisions","referee.json":"authoritative evaluation, never actor input","actions.jsonl":"actual side-tagged engine orders"}});
    if format==ArtifactFormat::Machine {manifest["artifact_format"]="machine-full-json-v1".into();}
    bind_trace_capacity(&mut manifest,capacity)?;
    if let Some(team) = team_disclosure(c)? {
        manifest["team"] = team;
        manifest["known_limits"][0] = "Deterministic Operations is not learned; child weights do not establish learned superiority; compare matched baselines".into();
        manifest["known_limits"][3] = "Supplied-force deterministic Operations with independent Raid/Defend platoons and explicit reserve; no general allied strategy, economy planning or special abilities".into();
    }
    if !fire_target_overrides.is_empty() {
        manifest["known_limits"][2] = "The opt-in shared-combat-focus-v1 requests a soft current-focus preference; native mount, arc, reload, obstruction, and other launch gates still apply, so focus fire is not guaranteed".into();
        if c.effective_bots()
            .any(|bot| bot.shared_fire_target == ach_core::SharedFireTarget::MissionTargetFirst)
        {
            manifest["known_limits"][2] = "The diagnostic mission-target-first-v1 requests a soft per-unit mission-target preference after unchanged combat-focus eligibility, falling back to that focus; native mount, arc, reload, obstruction, and other launch gates still apply, so objective fire is not guaranteed; other enabled sides retain their disclosed preference contract".into();
        }
        if c.effective_bots()
            .any(|bot| bot.shared_fire_target == ach_core::SharedFireTarget::RaidStrikeTargetFirst)
        {
            manifest["known_limits"][2] = "The opt-in raid-strike-target-first-v1 is a soft fire preference for each qualified strike unit, independent of its screen reach. Native firing gates still apply. Each side discloses its own fire preference contract.".into();
        }
        manifest["fire_target_overrides"] = fire_target_overrides.into();
    }
    if !action_set_overrides.is_empty() {
        manifest["action_set_overrides"] = action_set_overrides.into();
    }
    let motion_overrides = motion_overrides(c);
    if !motion_overrides.is_empty() {
        manifest["motion_overrides"] = motion_overrides.into();
    }
    let terrain_navigation_overrides = terrain_navigation_overrides(c);
    if !terrain_navigation_overrides.is_empty() {
        manifest["terrain_navigation_overrides"] = terrain_navigation_overrides.into();
    }
    let idle_arc_alignment_overrides = idle_arc_alignment_overrides(c);
    if !idle_arc_alignment_overrides.is_empty() {
        manifest["idle_arc_alignment_overrides"] = idle_arc_alignment_overrides.into();
    }
    if let Some(mechanics) = elevation_range_mechanics(c)? {
        manifest["elevation_range_mechanics"] = mechanics;
    }
    let scouting_overrides = scouting_overrides(c);
    if !scouting_overrides.is_empty() {
        manifest["scouting_overrides"] = scouting_overrides.into();
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(output)?;
    json(&output.join("manifest.json"), &manifest)?;
    let mut writer = BufWriter::new(fs::File::create(output.join("decisions.jsonl"))?);
    for d in &r.decisions {
        serde_json::to_writer(&mut writer, d)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    let mut writer = BufWriter::new(fs::File::create(output.join("actions.jsonl"))?);
    for a in &r.actions {
        serde_json::to_writer(&mut writer, a)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    json(&output.join("referee.json"), &referee_evidence(r))?;
    json(&output.join("summary.json"), &r.summary)?;
    write_replay_exports(output,&replay,format,html.as_deref())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_edits_change_runtime_identity_without_relabeling_build_sources() {
        let root = std::env::temp_dir().join(format!(
            "ach-provenance-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let compiled = build_identity();
        let before = identity(&root).unwrap();
        fs::write(
            root.join("src/main.rs"),
            "fn main() { println!(\"changed\"); }\n",
        )
        .unwrap();
        let after = identity(&root).unwrap();
        assert_ne!(before["content_fingerprint"], after["content_fingerprint"]);
        fs::create_dir_all(root.join("crates/runner/viewer")).unwrap();
        let mut previous = after;
        for asset in ["index.html", "model.js", "style.css"] {
            let path = root.join("crates/runner/viewer").join(asset);
            fs::write(&path, "first version").unwrap();
            let added = identity(&root).unwrap();
            assert_ne!(
                previous["content_fingerprint"],
                added["content_fingerprint"]
            );
            fs::write(&path, "changed version").unwrap();
            let edited = identity(&root).unwrap();
            assert_ne!(added["content_fingerprint"], edited["content_fingerprint"]);
            previous = edited;
        }
        assert_eq!(compiled, build_identity());
        assert_eq!(compiled["source_identity_stage"], "cargo-build");
        assert_eq!(
            compiled["ach"]["source_files"],
            env!("ACH_BUILD_ACH_FILES").parse::<usize>().unwrap()
        );
        // Only this test-created temporary directory is removed.
        fs::remove_file(root.join("src/main.rs")).unwrap();
        for asset in ["index.html", "model.js", "style.css"] {
            fs::remove_file(root.join("crates/runner/viewer").join(asset)).unwrap();
        }
        fs::remove_dir(root.join("crates/runner/viewer")).unwrap();
        fs::remove_dir(root.join("crates/runner")).unwrap();
        fs::remove_dir(root.join("crates")).unwrap();
        fs::remove_dir(root.join("src")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}

#[cfg(test)]
mod shared_fire_target_identity_tests {
    use super::*;
    use ach_core::{PlatoonPolicy, SharedFireTarget};

    #[test]
    fn mission_target_first_is_a_distinct_diagnostic_disclosure_with_unchanged_base_eligibility() {
        let mut old = EpisodeConfig::default();
        old.bots[0].platoon_policy = PlatoonPolicy::Direct;
        old.bots[0].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
        let before = fire_target_overrides(&old);
        // Frozen ACH-961 macro evaluated independently: exact old disclosure bytes.
        assert_eq!(
            fingerprint(&serde_json::to_vec(&before).unwrap()),
            "f3ee960a885830d3"
        );
        let (_, executor) = execution_identity(&old);
        let mut diagnostic = old.clone();
        diagnostic.bots[0].shared_fire_target = SharedFireTarget::MissionTargetFirst;
        diagnostic.validate().unwrap();
        let after = fire_target_overrides(&diagnostic);
        assert_eq!(after[0]["contract"], "mission-target-first-v1");
        assert_eq!(after[0]["shared_fire_target"], "mission_target_first");
        assert_eq!(before[0]["contract"], SHARED_FIRE_TARGET_CONTRACT);
        assert!(before[0].get("target_priority").is_none());
        assert_eq!(execution_identity(&old), execution_identity(&diagnostic));
        assert_ne!(
            configuration_identity_bytes(&old, 2, executor).unwrap(),
            configuration_identity_bytes(&diagnostic, 2, executor).unwrap()
        );
        for key in [
            "scope",
            "focus_eligibility",
            "shooter_eligibility",
            "profile_limits",
            "effect",
            "launch_limit",
            "identity",
        ] {
            assert_eq!(
                before[0][key], after[0][key],
                "base eligibility/effect cannot expand: {key}"
            );
        }
        for phrase in [
            "diagnostic per-unit",
            "unchanged current CombatPositioner-focus shooter eligibility",
            "exact active Raid Destroy",
            "current LOS/radar/sonar",
            "alive if known",
            "mission region",
            "64",
            "distance plus error",
            "otherwise request the existing combat focus",
            "no cohort or movement change",
        ] {
            assert!(
                after[0]["target_priority"]
                    .as_str()
                    .unwrap()
                    .contains(phrase)
            );
        }
        assert_eq!(
            fire_target_overrides(&old),
            before,
            "metadata evaluation cannot mutate old mode"
        );
    }

    #[test]
    fn omitted_and_explicit_off_have_no_resolved_field_override_or_identity_change() {
        let omitted = EpisodeConfig::default();
        let mut explicit_off = EpisodeConfig::default();
        explicit_off.bots[0].shared_fire_target = SharedFireTarget::Off;

        let (bundle, executor) = execution_identity(&omitted);
        assert_eq!((bundle, executor), execution_identity(&explicit_off));
        assert_eq!(
            configuration_identity_bytes(&omitted, 2, executor).unwrap(),
            configuration_identity_bytes(&explicit_off, 2, executor).unwrap()
        );
        for config in [&omitted, &explicit_off] {
            let resolved = serde_json::to_value(config).unwrap();
            assert!(resolved["bots"][0].get("shared_fire_target").is_none());
            assert!(fire_target_overrides(config).is_empty());
        }
    }

    #[test]
    fn enabled_option_is_bound_and_disclosed_only_for_its_side() {
        for side in 0..EpisodeConfig::default().bots.len() {
            let mut off = EpisodeConfig::default();
            off.bots[side].platoon_policy = PlatoonPolicy::Direct;
            let mut enabled = off.clone();
            enabled.bots[side].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
            let (_, executor) = execution_identity(&off);
            let baseline_identity = configuration_identity_bytes(&off, 2, executor).unwrap();

            let (bundle, enabled_executor) = execution_identity(&enabled);
            assert_eq!(bundle, execution_identity(&off).0);
            assert_eq!(enabled_executor, executor);
            assert_ne!(
                configuration_identity_bytes(&enabled, 2, enabled_executor).unwrap(),
                baseline_identity
            );

            let resolved = serde_json::to_value(&enabled).unwrap();
            assert_eq!(
                resolved["bots"][side]["shared_fire_target"],
                "current_combat_focus"
            );
            let other_side = 1 - side;
            assert!(
                resolved["bots"][other_side]
                    .get("shared_fire_target")
                    .is_none()
            );
            let overrides = fire_target_overrides(&enabled);
            assert_eq!(overrides.len(), 1);
            assert_eq!(overrides[0]["side"], side);
            assert_eq!(overrides[0]["contract"], SHARED_FIRE_TARGET_CONTRACT);
            let disclosure = overrides[0].to_string();
            for required in [
                "current LOS/radar/sonar contact",
                "mission region",
                "64",
                "contact position error",
                "front-limited",
                "ApproachPacer-held",
                "travel-held",
                "soft native fire preference",
                "no movement, pursuit, or target chase",
                "no alternate-target fallback is guaranteed",
            ] {
                assert!(disclosure.contains(required), "missing {required}");
            }
        }
    }
}

#[cfg(test)]
mod optional_mechanics_tests {
    use super::*;
    use serde_json::json;

    fn catalog() -> serde_json::Value {
        json!({"required_capabilities":["catalog-extra"], "unit_catalog":{
            "z-unit":{"simulation":{"weapons":[
                {"name":"flat", "range":90},
                {"name":"z-gun", "range_model":"recoil", "range":100,
                 "weapon_type":"Cannon", "projectile_speed":150, "projectile_gravity":100,
                 "height_mod":0.8, "height_boost_factor":-1, "cylinder_targeting":0,
                 "required_capabilities":["weapon-extra"]}
            ]}},
            "a-unit":{"simulation":{"weapons":[
                {"name":"a-gun", "range_model":"recoil", "range":80, "weapon_type":"BeamLaser", "hitscan":true}
            ]}}
        }})
    }

    #[test]
    fn optional_idle_arc_disclosure_is_side_scoped_and_keeps_default_execution_identity() {
        let old = EpisodeConfig::default();
        assert!(idle_arc_alignment_overrides(&old).is_empty());
        let mut off = old.clone();
        off.bots[1].idle_arc_alignment = false;
        assert_eq!(
            configuration_identity_bytes(&old, 2, "same").unwrap(),
            configuration_identity_bytes(&off, 2, "same").unwrap()
        );
        let mut on = old.clone();
        on.bots[1].idle_arc_alignment = true;
        assert_eq!(execution_identity(&old), execution_identity(&on));
        assert_ne!(
            configuration_identity_bytes(&old, 2, "same").unwrap(),
            configuration_identity_bytes(&on, 2, "same").unwrap()
        );
        let rows = idle_arc_alignment_overrides(&on);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["side"], 1);
        assert_eq!(rows[0]["contract"], "idle-arc-alignment-v1");
        assert!(rows[0]["scope"].as_str().unwrap().contains("beyond Recoil"));
    }

    #[test]
    fn optional_elevation_extraction_is_stable_mount_scoped_and_binds_declared_range_fields() {
        let original = catalog();
        let block = elevation_range_mechanics_from_catalog(&original)
            .unwrap()
            .unwrap();
        assert_eq!(block["contract"], "elevation-range-v1");
        assert_eq!(block["required_capability"], "elevation_range_v1");
        assert_eq!(
            block["catalog_required_capabilities"],
            json!(["catalog-extra"])
        );
        assert_eq!(block["weapon_count"], 2);
        assert_eq!(block["weapons"][0]["unit"], "a-unit");
        assert_eq!(block["weapons"][1]["unit"], "z-unit");
        assert_eq!(block["weapons"][1]["mount_index"], 1);
        assert_eq!(
            block["weapons"][1]["required_capabilities"],
            json!(["weapon-extra"])
        );
        assert_eq!(block["weapons"][1]["range_fields"]["height_mod"], 0.8);
        let mut changed = original.clone();
        changed["unit_catalog"]["z-unit"]["simulation"]["weapons"][1]["height_mod"] = 0.5.into();
        assert_ne!(
            block["range_fields_fingerprint"],
            elevation_range_mechanics_from_catalog(&changed)
                .unwrap()
                .unwrap()["range_fields_fingerprint"]
        );
        let mut irrelevant = original.clone();
        irrelevant["unit_catalog"]["z-unit"]["display_name"] = "format independent".into();
        assert_eq!(
            block["range_fields_fingerprint"],
            elevation_range_mechanics_from_catalog(&irrelevant)
                .unwrap()
                .unwrap()["range_fields_fingerprint"]
        );
        let reparsed: serde_json::Value =
            serde_json::from_str(&serde_json::to_string_pretty(&original).unwrap()).unwrap();
        assert_eq!(
            block,
            elevation_range_mechanics_from_catalog(&reparsed)
                .unwrap()
                .unwrap()
        );
        assert!(
            block["candidate_height_contract"]
                .as_str()
                .unwrap()
                .contains("known target aim height")
        );
        assert!(
            block["limits"]
                .as_str()
                .unwrap()
                .contains("native firing gate")
        );
    }

    #[test]
    fn optional_route_contract_discloses_bounded_search_and_retained_proof_limits() {
        let mut config = EpisodeConfig::default();
        config.bots[0].terrain_navigation = ach_core::TerrainNavigation::Safer;
        let rows = terrain_navigation_overrides(&config);
        let limits = &rows[0]["search_limits"];
        assert_eq!(limits["route_queries_per_decision"], 32);
        assert_eq!(limits["passes_per_constrained_query"], 2);
        assert_eq!(limits["expanded_nodes_per_pass"], 65536);
        assert!(
            rows[0]["cache_contract"]
                .as_str()
                .unwrap()
                .contains("refresh is deferred")
        );
        assert!(
            rows[0]["focus_proxy"]
                .as_str()
                .unwrap()
                .contains("platoon focus")
        );
        assert!(
            rows[0]["limits"]
                .as_str()
                .unwrap()
                .contains("No trained route policy")
        );
    }

    #[test]
    fn optional_elevation_block_omits_nominal_and_reads_only_explicit_external_catalog() {
        let mut config = EpisodeConfig::default();
        assert!(elevation_range_mechanics(&config).unwrap().is_none());
        let nominal = json!({"unit_catalog":{"flat":{"simulation":{"weapons":[
            {"range":100}, {"range_model":"nominal","height_mod":0.9}
        ]}}}});
        assert!(
            elevation_range_mechanics_from_catalog(&nominal)
                .unwrap()
                .is_none()
        );
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ach-elevation-artifact-{}-{nonce}.json",
            std::process::id()
        ));
        fs::write(&path, serde_json::to_vec(&catalog()).unwrap()).unwrap();
        config.catalog_path = Some(path.clone());
        assert_eq!(
            elevation_range_mechanics(&config).unwrap(),
            elevation_range_mechanics_from_catalog(&catalog()).unwrap()
        );
        fs::write(&path, serde_json::to_vec(&nominal).unwrap()).unwrap();
        assert!(elevation_range_mechanics(&config).unwrap().is_none());
        fs::write(&path, b"invalid JSON").unwrap();
        assert!(elevation_range_mechanics(&config).is_err());
        fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
#[path="machine_artifact_tests.rs"]
mod machine_artifact_tests;
