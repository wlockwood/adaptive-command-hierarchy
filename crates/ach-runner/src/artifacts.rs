use ach_minibar::{EpisodeConfig, EpisodeResult};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
    process::Command,
};
type Error = Box<dyn std::error::Error>;
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
pub(crate) fn execution_identity(config: &EpisodeConfig) -> (&'static str, &'static str) {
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

pub(crate) fn fire_target_overrides(config: &EpisodeConfig) -> Vec<serde_json::Value> {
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
            disclosure
        })
        .collect()
}

pub(crate) fn configuration_identity_bytes(
    config: &EpisodeConfig,
    version: u32,
    executor: &str,
) -> Result<Vec<u8>, Error> {
    match version {
        1 => Ok(serde_json::to_vec(config)?),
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
fn json(path: &Path, value: &impl serde::Serialize) -> Result<(), Error> {
    let mut writer = BufWriter::new(fs::File::create(path)?);
    serde_json::to_writer_pretty(&mut writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}
pub fn write_artifacts(output: &Path, c: &EpisodeConfig, r: &EpisodeResult) -> Result<(), Error> {
    // Reconstruct and verify before creating any output artifact.
    let capture = ach_minibar::replay::capture_replay(c, &r.actions, &r.state_hashes)?;
    let replay = crate::inspector::payload(c, capture, &r.decisions, &r.summary)?;
    let html = crate::inspector::html(&replay)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let minibar = root.parent().ok_or("missing BAR parent")?.join("minibar");
    let (bundle, executor) = execution_identity(c);
    let config = configuration_identity_bytes(c, 2, executor)?;
    let mut effective_configuration = serde_json::to_value(c)?;
    for (value, bot) in effective_configuration["bots"]
        .as_array_mut()
        .expect("serialized bots")
        .iter_mut()
        .zip(&c.bots)
    {
        value["combat_execution"] = serde_json::to_value(bot.combat_execution)?;
        value["travel_prediction"] = serde_json::to_value(bot.travel_prediction)?;
        value["station_ordering"] = serde_json::to_value(bot.station_ordering)?;
        value["travel_formation"] = serde_json::to_value(bot.travel_formation)?;
        value["raid_plan_mask"] = serde_json::to_value(bot.raid_plan_mask)?;
        value["surround_transit"] = serde_json::to_value(bot.surround_transit)?;
        if !bot.shared_fire_target.is_off() {
            value["shared_fire_target"] = serde_json::to_value(bot.shared_fire_target)?;
        }
    }
    // Disclose a restricted learned action set so it is never read as an
    // old-weights, full-action-set run. Omitted entirely for the default.
    let action_set_overrides: Vec<_> = c
        .bots
        .iter()
        .enumerate()
        .filter(|(_, bot)| !bot.raid_plan_mask.is_all())
        .map(|(side, bot)| {
            // Only the learned selector consults the mask; fixed policies
            // carry the setting (it is hashed) but ignore it.
            let active = bot.platoon_policy == ach_core::PlatoonPolicy::Learned;
            serde_json::json!({
                "side": side,
                "raid_plan_mask": bot.raid_plan_mask,
                "active": active,
                "scope": if active {
                    "learned-policy Raid without protected-asset goal; Screen unavailable once the plan dwell is free"
                } else {
                    "inert: this side's platoon_policy is not learned, so the setting is ignored and actions are unchanged"
                },
                "weights": if active {
                    "unchanged; action set restricted, not equivalent to old-weights training or evaluation"
                } else {
                    "not applicable; no learned policy on this side"
                }
            })
        })
        .collect();
    let external_hash = |p: &Option<std::path::PathBuf>| -> Result<Option<String>, Error> {
        p.as_ref()
            .map(|p| fs::read(p).map(|b| fingerprint(&b)).map_err(Into::into))
            .transpose()
    };
    let fire_target_overrides = fire_target_overrides(c);
    let mut manifest = serde_json::json!({"schema_version":1,"bot":"Adaptive Command Hierarchy","bundle":bundle,"actor_schema":1,"executor_version":executor,"mechanics":"MiniBAR approximate; BAR fidelity unverified","fixture_data":if c.catalog_path.is_none(){"illustrative synthetic units, not BAR stats"}else{"explicit external catalog"},"configuration":effective_configuration,"configuration_identity_version":2,"configuration_fingerprint":fingerprint(&config),"fingerprint_algorithm":"fnv1a64","catalog_fingerprint":external_hash(&c.catalog_path)?,"map_fingerprint":external_hash(&c.map_path)?,"build":build_identity(),"executable":executable_identity()?,"current_worktree":{"identity_stage":"artifact-write","ach":identity(&root)?,"minibar":identity(&minibar)?},"profiling":r.profile,"known_limits":["Loaded weights do not establish learned superiority; compare matched baselines","No BAR/Recoil validation","No explicit focus-fire in bounded formations; uses engine auto acquisition","Fixture ground combat only; no allied-platoon strategy or special abilities","Actor completion and referee outcome can disagree"],"views":{"decisions.jsonl":"side-tagged legal actor decisions","referee.json":"authoritative evaluation, never actor input","actions.jsonl":"actual side-tagged engine orders"}});
    if !fire_target_overrides.is_empty() {
        manifest["known_limits"][2] = "The opt-in shared-combat-focus-v1 requests a soft current-focus preference; native mount, arc, reload, obstruction, and other launch gates still apply, so focus fire is not guaranteed".into();
        if c.bots
            .iter()
            .any(|bot| bot.shared_fire_target == ach_core::SharedFireTarget::MissionTargetFirst)
        {
            manifest["known_limits"][2] = "The diagnostic mission-target-first-v1 requests a soft per-unit mission-target preference after unchanged combat-focus eligibility, falling back to that focus; native mount, arc, reload, obstruction, and other launch gates still apply, so objective fire is not guaranteed; other enabled sides retain their disclosed preference contract".into();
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
    json(
        &output.join("referee.json"),
        &serde_json::json!({"view":"referee_truth","state_hashes":r.state_hashes,"outcomes":r.summary.outcomes,"jobs":r.jobs}),
    )?;
    json(&output.join("summary.json"), &r.summary)?;
    json(&output.join("replay.json"), &replay)?;
    fs::write(output.join("replay.html"), html)?;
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
