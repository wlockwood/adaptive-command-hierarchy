use ach_core::{CombatExecution, policy::DensePolicy};
use ach_train::squad_ppo::{self, SquadFit};
use minibar::learn::content_hash::sha256;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, output, duration, interval, parent, bank]
            if command == "headroom" && duration == "--full-duration" && parent == "--scripted" =>
        {
            let interval = number(Some(interval), 15)?;
            let (bank_sha256, report) = squad_ppo::measure_native_bank_parent_headroom(
                interval, None, Path::new(bank),
            )?;
            write_json(Path::new(output), &serde_json::json!({
                "platoon": "scripted", "combat_execution": CombatExecution::Coordinated,
                "projection_bank_sha256": bank_sha256, "headroom": report,
            }))
        }
        [command, output, duration, interval, platoon, bank]
            if command == "headroom" && duration == "--full-duration" =>
        {
            let interval = number(Some(interval), 15)?;
            let (platoon, sha256) = load_policy(Path::new(platoon))?;
            let (bank_sha256, report) =
                squad_ppo::measure_native_bank_headroom(interval, &platoon, Path::new(bank))?;
            write_json(Path::new(output), &serde_json::json!({
                "frozen_platoon_sha256": sha256, "combat_execution": CombatExecution::Coordinated,
                "projection_bank_sha256": bank_sha256, "headroom": report,
            }))
        }
        [command, output, duration, interval, platoon]
            if command == "headroom" && duration == "--full-duration" =>
        {
            let interval = number(Some(interval), 15)?;
            let (platoon, sha256) = load_policy(Path::new(platoon))?;
            let report = squad_ppo::measure_native_headroom(interval, &platoon)?;
            write_json(Path::new(output), &serde_json::json!({
                "frozen_platoon_sha256": sha256, "combat_execution": CombatExecution::Coordinated,
                "headroom": report,
            }))
        }
        [command, output, rest @ ..] if command == "headroom" && rest.len() <= 4 => {
            let interval = number(rest.first(), 15)?;
            let output = Path::new(output);
            if let Some(bank) = rest.get(1) {
                let platoon = rest.get(2).map(|path| load_policy(Path::new(path))).transpose()?;
                let execution = match rest.get(3).map(String::as_str) {
                    None | Some("coordinated") => CombatExecution::Coordinated,
                    Some("historical") => CombatExecution::Historical,
                    Some(other) => return Err(format!("unknown combat execution {other}")),
                };
                let report = squad_ppo::measure_bank_headroom(
                    interval, Path::new(bank), platoon.as_ref().map(|(parent, _)| (parent, execution))
                )?;
                if let Some((_, sha256)) = platoon {
                    write_json(output, &serde_json::json!({
                        "frozen_platoon_sha256": sha256, "combat_execution": execution, "headroom": report,
                    }))
                } else {
                    write_json(output, &report)
                }
            } else {
                let report = squad_ppo::measure_headroom(interval)?;
                write_json(output, &report)
            }
        }
        [command, output, rest @ ..] if (command == "train" && rest.len() <= 4)
            || (command == "train-delegated" && (4..=6).contains(&rest.len())) =>
        {
            let updates = number(rest.first(), 8)?;
            let interval = number(rest.get(1), 15)?;
            let (mode, platoon, full_duration) = if command == "train-delegated" {
                let (mode, full_duration) = match &rest[4..] {
                    [] => (SquadFit::Standard, false),
                    [duration] if duration == "--full-duration" => (SquadFit::Standard, true),
                    [duration, fit] if duration == "--full-duration" && fit == "--mission-priors" => {
                        (SquadFit::MissionPriors, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--mission-residuals" => {
                        (SquadFit::MissionResiduals, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--counterfactual-teacher" => {
                        (SquadFit::CounterfactualTeacher, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--balanced-parents" => {
                        (SquadFit::BalancedParents, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--role-aware" => {
                        (SquadFit::RoleAware, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--role-aware-casualty-penalty" => {
                        (SquadFit::RoleAwareCasualtyPenalty, true)
                    }
                    [duration, fit] if duration == "--full-duration" && fit == "--role-aware-outcome-retention" => {
                        (SquadFit::RoleAwareOutcomeRetention, true)
                    }
                    _ => return Err("expected --full-duration [--counterfactual-teacher|--mission-priors|--mission-residuals|--balanced-parents|--role-aware|--role-aware-casualty-penalty|--role-aware-outcome-retention]".into()),
                };
                (mode, Some(load_policy(Path::new(&rest[3]))?), full_duration)
            } else {
                let mode = match rest.get(3).map(String::as_str) {
                    None => SquadFit::Standard,
                    Some("--counterfactual-teacher") => SquadFit::CounterfactualTeacher,
                    Some("--mission-priors") => SquadFit::MissionPriors,
                    Some(option) => return Err(format!("unknown Squad training option {option}")),
                };
                (mode, None, false)
            };
            let output = Path::new(output);
            fs::create_dir(output).map_err(|err| format!("create {}: {err}", output.display()))?;
            let bank = rest.get(2);
            let (actor, mut report) = match (bank, &platoon) {
                (Some(bank), Some((parent, _))) => {
                    squad_ppo::train_delegated_with_fit(
                        updates, interval, Path::new(bank), parent, full_duration, mode,
                    )?
                }
                (Some(bank), None) => squad_ppo::train_with_bank(updates, interval, Path::new(bank), mode)?,
                (None, _) => squad_ppo::train(updates, interval)?,
            };
            report.frozen_platoon_sha256 = platoon.as_ref().map(|(_, hash)| hash.clone());
            let actor_path = output.join("best-policy.json");
            let actor_bytes = serde_json::to_vec_pretty(&actor).map_err(|error| error.to_string())?;
            File::create_new(&actor_path)
                .and_then(|mut file| file.write_all(&actor_bytes))
                .map_err(|error| format!("write {}: {error}", actor_path.display()))?;
            if mode.role_aware() {
                report.assessed_actor_sha256 = Some(sha256(&actor_bytes));
            }
            let assessment = bank.zip(report.projection_bank_sha256.as_deref()).map(
                |(path, pin)| squad_ppo::assess_with_bank(
                    &actor, interval, Path::new(path), pin, platoon.as_ref().map(|(parent, _)| parent)
                ),
            ).transpose();
            let mut error = match assessment {
                Ok(assessment) => {
                    report.assessment = assessment;
                    None
                }
                Err(error) => Some(error),
            };
            if mode.role_aware() && error.is_none() {
                let bank = Path::new(bank.ok_or("role-aware Squad assessment requires its bank")?);
                let pin = report.projection_bank_sha256.as_deref().ok_or("missing native bank pin")?;
                match squad_ppo::assess_with_bank(&actor, interval, bank, pin, None) {
                    Ok(assessment) => report.scripted_assessment = Some(assessment),
                    Err(message) => error = Some(message),
                }
            }
            write_json(&output.join("training.json"), &report)?;
            error.map_or(Ok(()), Err)
        }
        [command, bank, interval] if command == "preflight" => {
            let interval = number(Some(interval), 15)?;
            let cases = squad_ppo::preflight_assessment(interval, Path::new(bank))?;
            println!("Validated {cases} held-out Squad cases with the identity actor.");
            Ok(())
        }
        [command, squad, bank, interval, platoon, output] if command == "assess-delegated" => {
            let interval = number(Some(interval), 15)?;
            if !matches!(interval, 15 | 30) {
                return Err("Squad selection interval must be 15 or 30 ticks".into());
            }
            let bank = Path::new(bank);
            let projection = ach_train::squad_projection::ProjectionBank::load(bank)?;
            if !projection.authored_native() {
                return Err("delegated assessment requires an authored native Squad bank".into());
            }
            let (actor, squad_sha256) = load_policy(Path::new(squad))?;
            if !matches!(
                actor.feature_schema.as_str(),
                ach_core::squad_policy::ROLE_FEATURE_SCHEMA
                    | ach_core::squad_policy::OPENING_ROLE_FEATURE_SCHEMA
                    | ach_core::squad_policy::DEFERRED_ROLE_FEATURE_SCHEMA
                    | ach_core::squad_policy::POST_CONTACT_FEATURE_SCHEMA
            ) {
                return Err("delegated paired assessment requires a role-aware Squad checkpoint".into());
            }
            let (parent, platoon_sha256) = load_policy(Path::new(platoon))?;
            let frozen =
                squad_ppo::assess_with_bank(&actor, interval, bank, &projection.sha256, Some(&parent))?;
            let scripted =
                squad_ppo::assess_with_bank(&actor, interval, bank, &projection.sha256, None)?;
            write_json(Path::new(output), &serde_json::json!({
                "bank_sha256": projection.sha256, "squad_sha256": squad_sha256,
                "platoon_sha256": platoon_sha256, "interval": interval, "frozen": frozen, "scripted": scripted,
            }))
        }
        [command, squad, bank, interval, output] if command == "assess-projections" => {
            let interval = number(Some(interval), 15)?;
            let (actor, actor_sha256) = load_policy(Path::new(squad))?;
            let (bank_sha256, assessment) =
                squad_ppo::assess_frozen_projections(&actor, interval, Path::new(bank))?;
            write_json(Path::new(output), &serde_json::json!({
                "projection_bank_sha256": bank_sha256,
                "squad_sha256": actor_sha256,
                "interval": interval,
                "assessment": assessment,
            }))
        }
        [command, platoon, manifest] if command == "preflight-ground-panel" => {
            let (model, pin) = load_policy(Path::new(platoon))?;
            let cases = squad_ppo::preflight_native_panel(
                Path::new(manifest), Path::new(platoon), &pin, &model,
            )?;
            println!("Validated {cases} native case-seeds without running an episode.");
            Ok(())
        }
        [command, platoon, squad, manifest, output] if command == "ground-panel" => {
            if Path::new(output).exists() {
                return Err(format!("Squad panel result already exists: {output}"));
            }
            let (platoon_model, platoon_sha256) = load_policy(Path::new(platoon))?;
            let (squad_model, squad_sha256) = load_policy(Path::new(squad))?;
            let grounding = squad_ppo::ground_native_panel(
                Path::new(manifest), Path::new(platoon), &platoon_sha256, &platoon_model, &squad_model,
            )?;
            let passed = grounding.passed;
            write_json(Path::new(output), &serde_json::json!({
                "panel_path": manifest,
                "panel_sha256": grounding.panel_sha256,
                "platoon_checkpoint": platoon,
                "platoon_sha256": platoon_sha256,
                "squad_checkpoint": squad,
                "squad_sha256": squad_sha256,
                "grounding": grounding,
            }))?;
            if !passed {
                return Err(format!("Squad native panel did not pass. See {output}."));
            }
            Ok(())
        }
        [command, platoon, squad, output] if matches!(command.as_str(), "ground" | "ground-hold-delay") => {
            let (platoon_model, platoon_sha256) = load_policy(Path::new(platoon))?;
            let (squad_model, squad_sha256) = load_policy(Path::new(squad))?;
            let grounding = if command == "ground-hold-delay" {
                squad_ppo::ground_hold_delay(&platoon_model, &squad_model)?
            } else {
                squad_ppo::ground(&platoon_model, &squad_model)?
            };
            let passed = grounding.passed;
            write_json(
                Path::new(output),
                &serde_json::json!({
                    "platoon_checkpoint": platoon,
                    "platoon_sha256": platoon_sha256,
                    "squad_checkpoint": squad,
                    "squad_sha256": squad_sha256,
                    "grounding": grounding,
                }),
            )?;
            if !passed {
                return Err(format!("Squad grounding gate did not pass. See {output}."));
            }
            Ok(())
        }
        _ => Err("Usage from the repository root:\n  ach-squad-train headroom <report.json> [15|30] [projection-bank.json] [platoon-v4.json] [coordinated|historical]\n  ach-squad-train headroom <report.json> --full-duration <15|30> <platoon-v4.json> [native-bank.json]\n  ach-squad-train headroom <report.json> --full-duration <15|30> --scripted <native-bank.json>\n  ach-squad-train preflight <projection-bank.json> <15|30>\n  ach-squad-train train <new-output-directory> [updates] [15|30] [projection-bank.json] [--counterfactual-teacher|--mission-priors]\n  ach-squad-train train-delegated <new-output-directory> <updates> <15|30> <bank.json> <platoon-v4.json> [--full-duration [--counterfactual-teacher|--mission-priors|--mission-residuals|--balanced-parents|--role-aware|--role-aware-casualty-penalty|--role-aware-outcome-retention]]\n  ach-squad-train assess-delegated <squad.json> <native-bank.json> <15|30> <platoon-v4.json> <report.json>\n  ach-squad-train assess-projections <squad-v1.json> <projection-bank.json> <15|30> <report.json>\n  ach-squad-train ground <platoon-v4.json> <squad-v1.json> <report.json>\n  ach-squad-train ground-hold-delay <platoon-v4.json> <squad-v1.json> <report.json>\n  ach-squad-train preflight-ground-panel <platoon-v4.json> <manifest.json>\n  ach-squad-train ground-panel <platoon-v4.json> <squad-v1.json> <manifest.json> <report.json>".into()),
    }
}

fn number<T: std::str::FromStr>(value: Option<&String>, default: T) -> Result<T, String> {
    value.map_or(Ok(default), |value| {
        value.parse().map_err(|_| format!("invalid number {value}"))
    })
}

fn load_policy(path: &Path) -> Result<(DensePolicy, String), String> {
    let bytes = fs::read(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let model =
        serde_json::from_slice(&bytes).map_err(|err| format!("parse {}: {err}", path.display()))?;
    Ok((model, sha256(&bytes)))
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let file = File::create_new(path).map_err(|err| format!("create {}: {err}", path.display()))?;
    serde_json::to_writer_pretty(file, value)
        .map_err(|err| format!("write {}: {err}", path.display()))
}
