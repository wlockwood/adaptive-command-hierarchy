use ach_core::{CombatExecution, PlatoonPolicy, SurroundTransit};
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
        "ach-surround-transit-{}-{}",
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

fn scenario(transit: SurroundTransit) -> EpisodeConfig {
    let mut config = EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    };
    config.bots[0].platoon_policy = PlatoonPolicy::Direct;
    config.bots[0].surround_transit = transit;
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
fn surround_transit_is_identity_neutral_by_default_and_bound_when_selected() {
    let root = scratch();
    let omitted_bytes = serde_json::to_vec(&scenario(SurroundTransit::Off)).unwrap();
    assert!(
        !String::from_utf8_lossy(&omitted_bytes).contains("surround_transit"),
        "the default must not alter serialized configuration bytes"
    );
    let mut explicit: Value = serde_json::from_slice(&omitted_bytes).unwrap();
    explicit["bots"][0]["surround_transit"] = "off".into();
    let explicit_bytes = serde_json::to_vec(&explicit).unwrap();
    let parsed: EpisodeConfig = serde_json::from_slice(&explicit_bytes).unwrap();
    assert_eq!(serde_json::to_vec(&parsed).unwrap(), omitted_bytes);

    let omitted = manifest(&root, "omitted", &omitted_bytes);
    let off = manifest(&root, "off", &explicit_bytes);
    assert_eq!(
        omitted["configuration_fingerprint"],
        off["configuration_fingerprint"]
    );
    assert_eq!(omitted["executor_version"], off["executor_version"]);
    assert_eq!(omitted["bundle"], off["bundle"]);
    // Published fingerprint contract, recomputed independently of the runner.
    let executor = omitted["executor_version"].as_str().unwrap();
    assert_eq!(
        omitted["configuration_fingerprint"],
        fnv1a64(&serde_json::to_vec(&(executor, scenario(SurroundTransit::Off))).unwrap())
    );
    for m in [&omitted, &off] {
        assert_eq!(m["configuration"]["bots"][0]["surround_transit"], "off");
        assert_eq!(m["configuration"]["bots"][1]["surround_transit"], "off");
        assert!(m.get("motion_overrides").is_none());
    }

    let separated_bytes = serde_json::to_vec(&scenario(SurroundTransit::Separated)).unwrap();
    let separated = manifest(&root, "separated", &separated_bytes);
    // The setting is bound into the fingerprint, not into the executor/bundle ids.
    assert_ne!(
        separated["configuration_fingerprint"],
        omitted["configuration_fingerprint"]
    );
    assert_eq!(
        separated["configuration_fingerprint"],
        fnv1a64(&serde_json::to_vec(&(executor, scenario(SurroundTransit::Separated))).unwrap())
    );
    assert_eq!(separated["executor_version"], omitted["executor_version"]);
    assert_eq!(separated["bundle"], omitted["bundle"]);
    assert_eq!(
        separated["configuration"]["bots"][0]["surround_transit"],
        "separated"
    );
    assert_eq!(
        separated["configuration"]["bots"][1],
        omitted["configuration"]["bots"][1]
    );
    let disclosed = separated["motion_overrides"].as_array().unwrap();
    assert_eq!(disclosed.len(), 1);
    assert_eq!(disclosed[0]["side"], 0);
    assert_eq!(disclosed[0]["surround_transit"], "separated");
    assert_eq!(disclosed[0]["contract"], "surround-transit-v1");

    // Side selection moves only the opposite side's disclosure and identity.
    let mut other = scenario(SurroundTransit::Off);
    other.bots[1].surround_transit = SurroundTransit::Separated;
    let other = manifest(&root, "side-one", &serde_json::to_vec(&other).unwrap());
    assert_eq!(other["motion_overrides"][0]["side"], 1);
    assert_eq!(
        other["configuration"]["bots"][0],
        omitted["configuration"]["bots"][0]
    );
    assert_ne!(
        other["configuration_fingerprint"],
        separated["configuration_fingerprint"]
    );

    // Unknown values fail before output.
    let mut unknown: Value = serde_json::from_slice(&omitted_bytes).unwrap();
    unknown["bots"][0]["surround_transit"] = "nearest".into();
    let (result, out) = run(&root, "unknown", &serde_json::to_vec(&unknown).unwrap());
    assert!(!result.status.success());
    assert!(!out.exists());

    // Historical independent execution cannot carry it; the default still runs.
    let mut historical = scenario(SurroundTransit::Off);
    historical.bots[0].platoon_policy = PlatoonPolicy::Legacy;
    historical.bots[0].combat_execution = CombatExecution::Historical;
    manifest(
        &root,
        "historical-default",
        &serde_json::to_vec(&historical).unwrap(),
    );
    historical.bots[0].surround_transit = SurroundTransit::Separated;
    let (result, out) = run(
        &root,
        "historical-separated",
        &serde_json::to_vec(&historical).unwrap(),
    );
    assert!(!result.status.success());
    assert!(!out.exists());

    // Fixed coordinated policies other than the learned one may use it.
    for policy in [
        PlatoonPolicy::Coordinated,
        PlatoonPolicy::Screen,
        PlatoonPolicy::Pincer,
        PlatoonPolicy::Regroup,
    ] {
        let mut fixed = scenario(SurroundTransit::Separated);
        fixed.bots[0].platoon_policy = policy;
        let m = manifest(&root, "fixed", &serde_json::to_vec(&fixed).unwrap());
        assert_eq!(m["motion_overrides"][0]["contract"], "surround-transit-v1");
        let _ = fs::remove_dir_all(root.join("fixed"));
    }
    let _ = fs::remove_dir_all(root);
}
