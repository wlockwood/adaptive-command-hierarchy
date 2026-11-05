use ach_core::{
    opening_investment as investment,
    opening_temporal::{TemporalChannels, TemporalScoreConfig},
};
use ach_train::opening_evidence::*;
use minibar::learn::content_hash::sha256;
use serde_json::{Value, json};
include!("support/side_scope_evidence.rs");

struct Fixture {
    result: Value,
    manifest: Value,
    actor: Value,
    catalog: Value,
    reward: OpeningRewardContract,
}
impl Fixture {
    fn new() -> Self {
        let actor = serde_json::to_value(investment::identity_model().unwrap()).unwrap();
        let scoring = TemporalScoreConfig {
            normalizers: TemporalChannels {
                usable_metal: 10.,
                usable_energy: 20.,
                combat_dps: 30.,
                combat_hp: 40.,
            },
            weights: TemporalChannels {
                usable_metal: 1.,
                usable_energy: 1.,
                combat_dps: 1.,
                combat_hp: 1.,
            },
        };
        let catalog = json!({"unit_catalog":{"armmex":{"metal_cost":50.,"energy_cost":500.}}});
        let catalog_bytes = serde_json::to_vec(&catalog).unwrap();
        let mut h = 0xcbf29ce484222325_u64;
        for b in catalog_bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
        let manifest = json!({"schema_version":1,"scenario":"fixture.json","catalog_identity":format!("fnv1a64:{h:016x}"),"executable_identity":"exe","map_identity":"map","native_map_identity":"nmap","native_patch_identity":"patch","native_world_identity":"world","native_strategy_identity":"strategy","native_placement_identity":"placement","resolved_config":{"name":"fixture","seed":7,"max_ticks":300,"adaptive_economy":{"interval_ticks":90},"investment_policy":{"behavior":"teacher","seed":17},"temporal_scoring":scoring}});
        let mut inputs = vec![0.; investment::FEATURE_COUNT];
        inputs[0] = 0.3;
        inputs[24] = 1.;
        inputs[27] = 1.;
        let logits =
            investment::model_logits_f64(&serde_json::from_value(actor.clone()).unwrap(), &inputs)
                .unwrap();
        let logp = investment::masked_log_probabilities_f64(&logits, &[true, true, false, false])
            .unwrap()[1];
        let temporal = json!({"schema_version":1,"ticks_per_second":30,"observed_through_tick":300,"elapsed_seconds":10.,"cumulative_generated":{"metal":1.,"energy":2.},"cumulative_overflow":{"metal":0.,"energy":0.},"usable_generated":{"metal":1.,"energy":2.},"metal_generated_time":10.,"energy_generated_time":20.,"metal_usable_time":10.,"energy_usable_time":20.,"metal_overflow_time":0.,"energy_overflow_time":0.,"combat_dps_seconds":30.,"combat_hp_seconds":40.});
        let score = json!({"schema_version":1,"normalized":{"usable_metal":1.,"usable_energy":1.,"combat_dps":1.,"combat_hp":1.},"weighted":{"usable_metal":1.,"usable_energy":1.,"combat_dps":1.,"combat_hp":1.},"total":4.});
        let side = json!({"side":0,"rejected":0,"unresolved":0,"jobs":[{"job":40,"definition":"armmex","frame":100,"state":"completed","progress":1.,"spent":{"metal":50.,"energy":500.},"censored":false,"activated":true,"completed_tick":120,"first_income_tick":121}],"economic_decisions":[{"tick":90,"job":40,"definition":"armmex","decision":"offered: fixture"}],"temporal":temporal,"temporal_score":score,"builder_utilization":{"unassigned_builder_seconds":10.},"investment_decisions":[{"side":0,"tick":90,"inputs":inputs,"logits":logits,"mask":[true,true,false,false],"action":1,"log_probability":logp as f32,"teacher_action":1,"behavior":"teacher","job":40}]});
        let mut other = side.clone();
        other["side"] = 1.into();
        other["jobs"] = json!([]);
        other["investment_decisions"] = json!([]);
        let result = json!({"schema_version":1,"name":"fixture","seed":7,"ticks":300,"rejected_actions":0,"sides":[side,other],"referee":{"native_combat_enabled":true,"casualties":[],"unattributed_casualties":[],"destroyed_units":[]}});
        Self {
            result,
            manifest,
            actor,
            catalog,
            reward: OpeningRewardContract {
                id: "explicit-test".into(),
                temporal_scoring: scoring,
                energy_per_metal: 50.,
                casualty_value_normalizer: 100.,
                abandoned_value_normalizer: 100.,
                unassigned_seconds_normalizer: 10.,
                casualty_weight: 1.,
                abandoned_weight: 1.,
                unassigned_weight: 1.,
                horizon_work: HorizonWorkPolicy::RequireTerminal,
            },
        }
    }
    fn convert(
        &self,
        mutate: impl FnOnce(&mut OpeningEvidenceBinding),
    ) -> Result<ValidatedOpeningEvidence, String> {
        let result = serde_json::to_vec(&self.result).unwrap();
        let manifest = serde_json::to_vec(&self.manifest).unwrap();
        let actor = serde_json::to_vec(&self.actor).unwrap();
        let catalog = serde_json::to_vec(&self.catalog).unwrap();
        let sources = [
            "catalog_identity",
            "executable_identity",
            "map_identity",
            "native_map_identity",
            "native_patch_identity",
            "native_world_identity",
            "native_strategy_identity",
            "native_placement_identity",
        ]
        .iter()
        .map(|k| {
            (
                k.to_string(),
                self.manifest[k].as_str().unwrap_or("").into(),
            )
        })
        .collect();
        let mut binding = OpeningEvidenceBinding {
            episode_id: "e".into(),
            pair_key: "p".into(),
            scenario: "fixture.json".into(),
            side: 0,
            seed: 7,
            horizon_ticks: 300,
            decision_interval_ticks: 90,
            actor_update_index: 0,
            source_identities: sources,
            receipts: EvidenceReceipts {
                result_sha256: sha256(&result),
                manifest_sha256: sha256(&manifest),
                actor_sha256: sha256(&actor),
                catalog_sha256: sha256(&catalog),
            },
            reward_identity: self.reward.identity().unwrap(),
        };
        mutate(&mut binding);
        convert_opening_evidence(
            OpeningEvidenceFiles {
                result_json: &result,
                manifest_json: &manifest,
                actor_json: &actor,
                catalog_json: &catalog,
            },
            &binding,
            &self.reward,
        )
    }
}
#[test]
fn teacher_converts_to_critic_evidence_with_explicit_component_arithmetic() {
    let e = Fixture::new().convert(|_| {}).unwrap();
    assert_eq!(e.actor_samples, 0);
    assert_eq!(e.components.total, 3.);
    assert_eq!(e.episode.steps.len(), 1);
    assert_eq!(e.reference.unwrap().reward, Some(3.));
}
#[test]
fn receipt_drift_and_wrong_seed_side_or_source_are_refused() {
    for case in 0..4 {
        let f = Fixture::new();
        assert!(
            f.convert(|b| match case {
                0 => b.receipts.result_sha256 = "0".repeat(64),
                1 => b.seed = 8,
                2 => b.side = 2,
                _ => {
                    b.source_identities
                        .insert("executable_identity".into(), "other".into());
                }
            })
            .is_err()
        );
    }
}
#[test]
fn missing_cost_metric_trace_and_unknown_casualty_never_become_zero() {
    for case in 0..4 {
        let mut f = Fixture::new();
        match case {
            0 => {
                f.result["sides"][0]["builder_utilization"]
                    .as_object_mut()
                    .unwrap()
                    .remove("unassigned_builder_seconds");
            }
            1 => {
                f.result["sides"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("investment_decisions");
            }
            2 => {
                f.result["referee"]["unattributed_casualties"] = json!([{"unit":999,"tick":120}]);
            }
            _ => {
                f.result["referee"]["casualties"] = json!([{"unit":100,"side":0,"tick":120,"definition":"unknown","was_active":true,"source_cost":{"metal":0.,"energy":0.}}]);
                f.result["referee"]["destroyed_units"] = json!([100]);
            }
        }
        assert!(f.convert(|_| {}).is_err());
    }
}
#[test]
fn bad_horizon_rejected_unresolved_and_forged_job_are_refused() {
    for case in 0..5 {
        let mut f = Fixture::new();
        match case {
            0 => f.result["ticks"] = 299.into(),
            1 => f.result["rejected_actions"] = 1.into(),
            2 => f.result["sides"][0]["unresolved"] = 1.into(),
            3 => f.result["sides"][0]["investment_decisions"][0]["job"] = 999.into(),
            _ => f.result["sides"][0]["investment_decisions"][0]["tick"] = 301.into(),
        };
        assert!(f.convert(|_| {}).is_err());
    }
}
#[test]
fn explicit_finite_horizon_wip_is_reported_without_abandonment_penalty() {
    let mut f = Fixture::new();
    f.result["sides"][0]["jobs"][0]["state"] = "progressing".into();
    f.result["sides"][0]["jobs"][0]["progress"] = 0.5.into();
    f.result["sides"][0]["jobs"][0]["spent"] = json!({"metal":25.,"energy":250.});
    f.result["sides"][0]["jobs"][0]["censored"] = true.into();
    f.result["sides"][0]["jobs"][0]["activated"] = false.into();
    f.result["sides"][0]["jobs"][0]["completed_tick"] = Value::Null;
    f.result["sides"][0]["jobs"][0]["first_income_tick"] = Value::Null;
    assert!(f.convert(|_| {}).is_err());
    f.reward.horizon_work = HorizonWorkPolicy::AllowRecordedWip;
    let e = f.convert(|_| {}).unwrap();
    assert_eq!(e.components.wip_jobs, vec![40]);
    assert_eq!(e.components.wip_spend.metal, 25.);
    assert_eq!(e.components.abandoned_penalty, 0.);
    assert_eq!(e.components.total, 3.);
}
#[test]
fn forged_self_consistent_logits_and_duplicate_ticks_are_refused() {
    let mut f = Fixture::new();
    f.manifest["resolved_config"]["investment_policy"]["behavior"] = "sampled".into();
    let d = &mut f.result["sides"][0]["investment_decisions"][0];
    d["behavior"] = "sampled".into();
    d["logits"] = json!([0., 0., 0., 0.]);
    d["log_probability"] = json!(-(2_f32).ln());
    assert!(f.convert(|_| {}).is_err());
    let mut f = Fixture::new();
    let d = f.result["sides"][0]["investment_decisions"][0].clone();
    f.result["sides"][0]["investment_decisions"]
        .as_array_mut()
        .unwrap()
        .push(d);
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn sampled_evidence_is_eligible_but_greedy_is_not() {
    for behavior in ["sampled", "greedy"] {
        let mut f = Fixture::new();
        f.manifest["resolved_config"]["investment_policy"]["behavior"] = behavior.into();
        f.result["sides"][0]["investment_decisions"][0]["behavior"] = behavior.into();
        let e = f.convert(|_| {}).unwrap();
        assert_eq!(e.actor_samples, usize::from(behavior == "sampled"));
        assert!(e.reference.is_none());
    }
}

#[test]
fn native_clock_job_offer_lifecycle_and_opponent_state_must_be_consistent() {
    for case in 0..4 {
        let mut f = Fixture::new();
        match case {
            0 => {
                f.result["sides"][0]["temporal"]["ticks_per_second"] = 60.into();
                f.result["sides"][0]["temporal"]["elapsed_seconds"] = 5.into();
            }
            1 => f.result["sides"][0]["economic_decisions"][0]["tick"] = 89.into(),
            2 => f.result["sides"][0]["jobs"][0]["completed_tick"] = 80.into(),
            _ => {
                let mut j = f.result["sides"][0]["jobs"][0].clone();
                j["job"] = 1000040.into();
                j["frame"] = 101.into();
                j["state"] = "rejected".into();
                f.result["sides"][1]["jobs"] = json!([j]);
            }
        }
        assert!(f.convert(|_| {}).is_err(), "accepted case {case}");
    }
}
#[test]
fn known_frame_casualty_side_cannot_erase_its_owner_loss() {
    let mut f = Fixture::new();
    f.result["referee"]["destroyed_units"] = json!([100]);
    f.result["referee"]["casualties"] = json!([{"unit":100,"side":1,"tick":200,"definition":"armmex","was_active":true,"source_cost":{"metal":50.,"energy":500.}}]);
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn internally_consistent_model_logits_cannot_hide_a_forged_teacher_baseline() {
    let mut f = Fixture::new();
    let d = &mut f.result["sides"][0]["investment_decisions"][0];
    d["inputs"][24] = 0.into();
    d["inputs"][23] = 1.into();
    let inputs: Vec<f32> = serde_json::from_value(d["inputs"].clone()).unwrap();
    let actor = serde_json::from_value(f.actor.clone()).unwrap();
    let logits = investment::model_logits_f64(&actor, &inputs).unwrap();
    d["log_probability"] = json!(
        investment::masked_log_probabilities_f64(&logits, &[true, true, false, false]).unwrap()[1]
            as f32
    );
    d["logits"] = json!(logits);
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn conversion_command_help_is_available_without_opening_any_simulation() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ach-opening-evidence"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("--binding") && text.contains("reward-id"));
}

#[test]
fn censored_work_cannot_claim_completion_activation_or_income() {
    let mut f = Fixture::new();
    f.reward.horizon_work = HorizonWorkPolicy::AllowRecordedWip;
    f.result["sides"][0]["jobs"][0]["state"] = "progressing".into();
    f.result["sides"][0]["jobs"][0]["censored"] = true.into();
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn generic_capture_thinning_preserves_optimizer_evidence_but_not_byte_receipts() {
    let mut f = Fixture::new();
    f.result["decisions"] = json!([{"tick":1,"trace":"generic diagnostic"}]);
    let full = f.convert(|_| {}).unwrap();
    f.result.as_object_mut().unwrap().remove("decisions");
    let compact = f.convert(|_| {}).unwrap();
    assert_eq!(full.episode, compact.episode);
    assert_eq!(
        serde_json::to_value(full.components).unwrap(),
        serde_json::to_value(compact.components).unwrap()
    );
    assert_ne!(full.receipts.result_sha256, compact.receipts.result_sha256);
}
#[test]
fn every_recorded_temporal_score_channel_must_match_raw_evidence() {
    for key in ["total", "weighted", "normalized"] {
        let mut f = Fixture::new();
        if key == "total" {
            f.result["sides"][0]["temporal_score"][key] = 100.into();
        } else {
            f.result["sides"][0]["temporal_score"][key]["usable_energy"] = 100.into();
        }
        assert!(f.convert(|_| {}).is_err());
    }
}
#[test]
fn active_lost_frame_is_not_charged_twice_and_inactive_loss_uses_only_spend() {
    for active in [true, false] {
        let mut f = Fixture::new();
        f.result["referee"]["destroyed_units"] = json!([100]);
        f.result["referee"]["casualties"] = json!([{"unit":100,"side":0,"tick":200,"definition":"armmex","was_active":active,"source_cost":{"metal":50.,"energy":500.}}]);
        f.result["sides"][0]["jobs"][0]["state"] = "lost".into();
        if !active {
            f.result["sides"][0]["jobs"][0]["activated"] = false.into();
            f.result["sides"][0]["jobs"][0]["completed_tick"] = Value::Null;
            f.result["sides"][0]["jobs"][0]["first_income_tick"] = Value::Null;
        }
        let e = f.convert(|_| {}).unwrap();
        assert_eq!(
            e.components.casualty_penalty + e.components.abandoned_penalty,
            0.6
        );
        assert_eq!(e.components.total, 2.4);
    }
}
