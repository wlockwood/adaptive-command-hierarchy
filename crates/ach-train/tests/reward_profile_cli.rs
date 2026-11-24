use std::process::Command;

#[test]
fn collector_and_headroom_require_explicit_reward_contract() {
    for (exe, args) in [
        (env!("CARGO_BIN_EXE_ach-macro-train"), vec!["collect", "--scenarios-dir", "unused", "--out", "unused-output.json"]),
        (env!("CARGO_BIN_EXE_ach-platoon-headroom"), vec!["--scenarios-dir", "unused", "--out", "unused-output.json"]),
    ] {
        let output = Command::new(exe).args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--reward-profile is required"), "{}", String::from_utf8_lossy(&output.stderr));
    }
}
