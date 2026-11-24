//! Invalid CLI modes stop before scenario loading or World construction.
#[test]
fn trace_requires_a_single_full_team_episode_before_loading_inputs() {
    let executable = env!("CARGO_BIN_EXE_ach-runner");
    for args in [
        vec![
            "--team-input-trace",
            "unused-trace",
            "--evidence",
            "metrics",
        ],
        vec![
            "--team-input-trace",
            "unused-trace",
            "--inspect",
            "missing-recording",
        ],
    ] {
        let out = std::process::Command::new(executable)
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("single full-evidence team episode"));
    }
}

#[test]
fn trace_capacity_invalid_modes_fail_before_scenario_loading() {
    let executable = env!("CARGO_BIN_EXE_ach-runner");
    for value in ["0", "4096", "536870913", "-1", "not-a-number"] {
        let out = std::process::Command::new(executable).args([
            "--scenario", "missing-scenario", "--team-input-trace", "unused-trace",
            "--team-input-trace-max-bytes", value,
        ]).output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("trace capacity"), "{value}");
    }
    let out = std::process::Command::new(executable).args([
        "--scenario", "missing-scenario", "--team-input-trace-max-bytes", "268435456",
    ]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("requires --team-input-trace"));
}
