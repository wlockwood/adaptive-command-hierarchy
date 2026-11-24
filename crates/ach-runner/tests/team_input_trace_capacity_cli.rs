//! Core-only replay CLI tests: no World, physical fixture or qualification.
use ach_core::{team::*, *};
use std::{path::PathBuf,fs};

#[test]
fn replayer_capacity_rejects_invalid_limits_before_opening_the_trace() {
    for value in ["0","4096","536870913","-1","not-a-number"] {
        let out=std::process::Command::new(env!("CARGO_BIN_EXE_team-input-replay"))
            .args(["missing-trace","--max-trace-bytes",value]).output().unwrap();
        assert!(!out.status.success());assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("trace capacity"),"{value}");
    }
}

#[test]
fn replayer_requires_the_declared_nondefault_capacity_and_reports_no_worlds() {
    struct Remove(PathBuf);
    impl Drop for Remove {fn drop(&mut self){let _=fs::remove_file(&self.0);}}
    let path=Remove(std::env::temp_dir().join(format!("ach-replay-capacity-{}-{}.jsonl",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())));
    let region=Region{center:Point2::new(128.,128.),radius:180.};
    let raid=PlatoonSpec{id:PlatoonId(1),members:vec![UnitId(1)],settings:BotConfig{
        mission:MissionKind::Raid,target:Some(UnitId(90)),region,rally:Point2::new(64.,64.),
        budget:ResourceAmount::default(),product:"own".into(),..Default::default()},
        priority:1,objective_region:region,assembly_region:region,desired_combat_value:10.};
    let mut defend=raid.clone();defend.id=PlatoonId(2);defend.members=vec![UnitId(2)];
    defend.settings.mission=MissionKind::Defend;defend.settings.target=Some(UnitId(3));
    let config=TeamConfig{schema_version:1,platoons:vec![raid,defend],reserve:vec![],reserve_region:region,
        allocation:AllocationPolicy::Fixed,operations_interval:30,budget:ResourceAmount::default()};
    let header=serde_json::json!({"header":{"schema":1,"config":config,
        "context":"standard TeamRuntime::new; no external pre-step setters","trace_limit_bytes":268435456}});
    fs::write(&path.0,format!("{header}\n\"complete\"\n")).unwrap();
    let executable=env!("CARGO_BIN_EXE_team-input-replay");
    let refused=std::process::Command::new(executable).arg(&path.0).output().unwrap();
    assert!(!refused.status.success());assert!(String::from_utf8_lossy(&refused.stderr).contains("capacity"));
    let accepted=std::process::Command::new(executable).arg(&path.0).args(["--max-trace-bytes","268435456"]).output().unwrap();
    assert!(accepted.status.success(),"{}",String::from_utf8_lossy(&accepted.stderr));
    let report:serde_json::Value=serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(report["worlds_constructed"],0);
    assert_eq!(report["verified_inputs"],0);assert_eq!(report["verified_outputs"],0);
    // This header-only fixture tests CLI admission, never complete case evidence.
}
