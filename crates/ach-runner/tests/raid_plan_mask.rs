use ach_core::{PlatoonPolicy, RaidPlanMask};
use ach_minibar::EpisodeConfig;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ach-raid-plan-mask-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

fn fnv1a64(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn learned(mask: RaidPlanMask) -> EpisodeConfig {
    let mut config = EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    };
    config.bots[0].platoon_policy = PlatoonPolicy::Learned;
    config.bots[0].platoon_model = Some(ach_core::platoon_policy::new_model(0).unwrap());
    config.bots[0].raid_plan_mask = mask;
    config
}

fn run(root: &Path, label: &str, scenario: &[u8]) -> (Output, PathBuf) {
    let source = root.join(format!("{label}.json"));
    let out = root.join(label);
    fs::write(&source, scenario).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            source.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    (result, out)
}

fn manifest(root: &Path, label: &str, scenario: &[u8]) -> Value {
    let (result, out) = run(root, label, scenario);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap()
}

#[test]
fn raid_plan_mask_is_identity_neutral_by_default_and_distinct_when_selected() {
    let root = scratch();
    let omitted_bytes = serde_json::to_vec(&learned(RaidPlanMask::All)).unwrap();
    assert!(
        !String::from_utf8_lossy(&omitted_bytes).contains("raid_plan_mask"),
        "the default must not alter serialized configuration bytes"
    );
    // The same scenario with an explicit default value parses to identical bytes.
    let mut explicit: Value = serde_json::from_slice(&omitted_bytes).unwrap();
    explicit["bots"][0]["raid_plan_mask"] = "all".into();
    let explicit_bytes = serde_json::to_vec(&explicit).unwrap();
    let parsed: EpisodeConfig = serde_json::from_slice(&explicit_bytes).unwrap();
    assert_eq!(serde_json::to_vec(&parsed).unwrap(), omitted_bytes);

    let omitted = manifest(&root, "omitted", &omitted_bytes);
    let all = manifest(&root, "all", &explicit_bytes);
    assert_eq!(
        omitted["configuration_fingerprint"],
        all["configuration_fingerprint"]
    );
    assert_eq!(omitted["executor_version"], all["executor_version"]);
    assert_eq!(omitted["bundle"], all["bundle"]);
    // Published fingerprint contract, recomputed independently of the runner.
    let executor = omitted["executor_version"].as_str().unwrap();
    assert_eq!(
        omitted["configuration_fingerprint"],
        fnv1a64(&serde_json::to_vec(&(executor, learned(RaidPlanMask::All))).unwrap())
    );
    for m in [&omitted, &all] {
        assert_eq!(m["configuration"]["bots"][0]["raid_plan_mask"], "all");
        assert_eq!(m["configuration"]["bots"][1]["raid_plan_mask"], "all");
        assert!(m.get("action_set_overrides").is_none());
    }

    let restricted_bytes = serde_json::to_vec(&learned(RaidPlanMask::NoScreen)).unwrap();
    let restricted = manifest(&root, "no-screen", &restricted_bytes);
    assert_ne!(
        restricted["configuration_fingerprint"],
        omitted["configuration_fingerprint"]
    );
    // The option changes the action set, not the executor or the bundle.
    assert_eq!(restricted["executor_version"], omitted["executor_version"]);
    assert_eq!(restricted["bundle"], omitted["bundle"]);
    assert_eq!(
        restricted["configuration"]["bots"][0]["raid_plan_mask"],
        "no_screen"
    );
    // Opposition configuration is untouched.
    assert_eq!(
        restricted["configuration"]["bots"][1],
        omitted["configuration"]["bots"][1]
    );
    assert_eq!(
        restricted["configuration"]["bots"][1]["raid_plan_mask"],
        "all"
    );
    let disclosed = restricted["action_set_overrides"].as_array().unwrap();
    assert_eq!(disclosed.len(), 1);
    assert_eq!(disclosed[0]["side"], 0);
    assert_eq!(disclosed[0]["raid_plan_mask"], "no_screen");
    assert!(
        disclosed[0]["weights"]
            .as_str()
            .unwrap()
            .contains("not equivalent to old-weights")
    );

    // Side 1 selection moves only the opposite side's identity.
    let mut other = learned(RaidPlanMask::All);
    other.bots[1].platoon_policy = PlatoonPolicy::Learned;
    other.bots[1].platoon_model = Some(ach_core::platoon_policy::new_model(0).unwrap());
    other.bots[1].raid_plan_mask = RaidPlanMask::NoScreen;
    let other = manifest(&root, "side-one", &serde_json::to_vec(&other).unwrap());
    assert_eq!(other["action_set_overrides"][0]["side"], 1);
    assert_eq!(
        other["configuration"]["bots"][0],
        omitted["configuration"]["bots"][0]
    );

    // Unknown values fail before output.
    let mut unknown: Value = serde_json::from_slice(&omitted_bytes).unwrap();
    unknown["bots"][0]["raid_plan_mask"] = "no_pincer".into();
    let (result, out) = run(&root, "unknown", &serde_json::to_vec(&unknown).unwrap());
    assert!(!result.status.success());
    assert!(!out.exists());
    assert_eq!(disclosed[0]["active"], true);

    // A fixed policy carries the setting but ignores it: accepted, the
    // fingerprint still binds it, and the disclosure says it is inert.
    let mut fixed = EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    };
    fixed.bots[0].platoon_policy = PlatoonPolicy::Direct;
    let fixed_plain = manifest(&root, "fixed-plain", &serde_json::to_vec(&fixed).unwrap());
    fixed.bots[0].raid_plan_mask = RaidPlanMask::NoScreen;
    let fixed_masked = manifest(&root, "fixed-masked", &serde_json::to_vec(&fixed).unwrap());
    assert_ne!(
        fixed_plain["configuration_fingerprint"],
        fixed_masked["configuration_fingerprint"]
    );
    assert!(fixed_plain.get("action_set_overrides").is_none());
    let inert = &fixed_masked["action_set_overrides"][0];
    assert_eq!(inert["side"], 0);
    assert_eq!(inert["raid_plan_mask"], "no_screen");
    assert_eq!(inert["active"], false);
    assert!(inert["scope"].as_str().unwrap().starts_with("inert"));
    assert!(!inert["weights"].as_str().unwrap().contains("restricted"));
    let _ = fs::remove_dir_all(root);
}
