//! Pure serialization and export selection; no World or replay reconstruction.
use super::*;
fn directory(label:&str)->std::path::PathBuf {
 let p=std::env::temp_dir().join(format!("ach-machine-evidence-{label}-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
 fs::create_dir(&p).unwrap();p
}
fn cleanup(p:&Path){for name in ["replay.json","replay.html"]{let f=p.join(name);if f.exists(){fs::remove_file(f).unwrap();}}fs::remove_dir(p).unwrap();}
#[test]
fn legacy_pretty_json_and_html_bytes_remain_exact() {
 assert_eq!(ArtifactFormat::default(),ArtifactFormat::Viewer);
 let p=directory("legacy");let value=serde_json::json!({"keep":true,"n":7});
 let html=render_replay_html(ArtifactFormat::Viewer,||Ok("<html>unchanged</html>".into())).unwrap();
 write_replay_exports(&p,&value,ArtifactFormat::Viewer,html.as_deref()).unwrap();
 assert_eq!(fs::read(p.join("replay.json")).unwrap(),b"{\n  \"keep\": true,\n  \"n\": 7\n}\n");
 assert_eq!(fs::read(p.join("replay.html")).unwrap(),b"<html>unchanged</html>");cleanup(&p);
}
#[test]
fn machine_keeps_the_identical_complete_2401_frame_json_value_without_html() {
 let p=directory("machine");let frames:Vec<_>=(0..=2400).map(|tick|serde_json::json!({"tick":tick,"actors":[{"side":0,"units":[{"id":"4294967298","position":{"x":17.25,"z":-0.0},"health":42.5,"shots_fired":[tick],"weapon_heading":1.25}],"contacts":[]},{"side":1,"units":[],"contacts":[]}],"referee":{"units":[]}})).collect();
 let value=serde_json::json!({"sample_stride":1,"final_tick":2400,"frames":frames,"decisions":[{"opaque":"all decision fields and spaces stay"}],"battlefield":{"all_public_data":true},"neutral_features":[]});
 let before=value.clone();
 let html=render_replay_html(ArtifactFormat::Machine,||panic!("optional viewer must not allocate or render in machine mode")).unwrap();
 assert!(html.is_none());write_replay_exports(&p,&value,ArtifactFormat::Machine,html.as_deref()).unwrap();
 let bytes=fs::read(p.join("replay.json")).unwrap();let decoded:serde_json::Value=serde_json::from_slice(&bytes).unwrap();
 assert_eq!(decoded,before);assert_eq!(value,before);assert_eq!(decoded["frames"].as_array().unwrap().len(),2401);
 assert_eq!(decoded["frames"][2400]["actors"][0]["units"][0]["shots_fired"][0],2400);
 assert!(!p.join("replay.html").exists());assert_eq!(bytes.last(),Some(&b'\n'));
 assert!(!bytes.windows(2).any(|w|w==b"\n "));cleanup(&p);
}
