//! Argument validation only: every request exits before loading any scenario.
use std::process::Command;

#[test]
fn full_rate_cli_refuses_inapplicable_or_malformed_capture_before_native_setup() {
    for (args, diagnostic) in [
        (
            vec![
                "--scenario",
                "missing-replay-capture-fixture.json",
                "--replay-full-rate",
                "yes",
            ],
            "invalid replay-full-rate",
        ),
        (
            vec![
                "--scenario",
                "missing-replay-capture-fixture.json",
                "--evidence",
                "metrics",
                "--replay-full-rate",
                "true",
            ],
            "requires --evidence full",
        ),
        (
            vec![
                "--inspect",
                "missing-replay-capture-run",
                "--replay-full-rate",
                "false",
            ],
            "requires a single full-evidence episode",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(diagnostic),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
