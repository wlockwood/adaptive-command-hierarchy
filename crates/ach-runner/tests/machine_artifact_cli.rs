//! Invalid mode combinations stop before loading a scenario or World.
#[test]
fn machine_artifact_mode_is_explicit_and_single_full_episode_only() {
 let exe=env!("CARGO_BIN_EXE_ach-runner");
 for args in [vec!["--artifact-format","machine","--evidence","metrics"],vec!["--artifact-format","machine","--inspect","missing"],vec!["--artifact-format","machine","--compare-formations","missing"],vec!["--artifact-format","machine","--compare-platoons","missing"]] {
  let out=std::process::Command::new(exe).args(args).output().unwrap();assert!(!out.status.success());
  assert!(String::from_utf8_lossy(&out.stderr).contains("--artifact-format requires a single full-evidence episode"));
 }
 let out=std::process::Command::new(exe).args(["--artifact-format","not-a-format"]).output().unwrap();assert!(!out.status.success());
 assert!(String::from_utf8_lossy(&out.stderr).contains("invalid artifact format; use viewer or machine"));
 let help=std::process::Command::new(exe).arg("--help").output().unwrap();assert!(help.status.success());
 let text=String::from_utf8(help.stdout).unwrap();assert!(text.contains("--artifact-format viewer|machine"));assert!(text.contains("default viewer"));

}
