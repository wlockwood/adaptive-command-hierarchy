//! Exactly one separately registered native episode. No retry/training interface.
use ach_minibar::{EpisodeConfig,run_episode_with_headroom_capture};
use ach_train::reward::{self,RewardProfile,SuccessClock};
use minibar::learn::content_hash::sha256;
use serde_json::json;
use std::{fs,path::{Path,PathBuf}};

fn read_bounded(path:&Path,limit:u64)->Result<Vec<u8>,String> {
    use std::io::Read;
    let mut bytes=Vec::new();
    fs::File::open(path).map_err(|e|e.to_string())?.take(limit+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len() as u64>limit {return Err("bounded input exceeded".into());}
    Ok(bytes)
}

fn write_new(path:&Path,value:&serde_json::Value)->Result<(),String> {
    use std::io::Write;
    let bytes=serde_json::to_vec(value).map_err(|e|e.to_string())?;
    if bytes.len()>1<<20 {return Err("bounded terminal metadata exceeded1MiB".into());}
    let mut file=fs::File::options().write(true).create_new(true).open(path).map_err(|e|e.to_string())?;
    file.write_all(&bytes).map_err(|e|e.to_string())?;file.flush().map_err(|e|e.to_string())?;
    file.sync_all().map_err(|e|e.to_string())
}

fn consume_precharge(path:&Path,scenario:&Path,scenario_bytes:&[u8],output:&Path)->Result<serde_json::Value,String> {
    let path=path.canonicalize().map_err(|e|e.to_string())?;
    if fs::metadata(&path).map_err(|e|e.to_string())?.len()>64*1024 {return Err("precharge exceeds64KiB".into());}
    let proof_bytes=read_bounded(&path,64*1024)?;
    let proof:serde_json::Value=serde_json::from_slice(&proof_bytes).map_err(|e|e.to_string())?;
    let maximum=proof["maximum_calls"].as_u64().filter(|n|(1..=12).contains(n)).ok_or("fresh finite12call maximum required")?;
    let ordinal=proof["call_ordinal"].as_u64().filter(|n|(1..=maximum).contains(n)).ok_or("precharge ordinal")?;
    if proof["scope"]!="ach1257_route_source_assisted_pilot_v1" || proof["recorded_before_execution"]!=true || proof["no_refund"]!=true
        || proof["scenario"]["sha256"]!=sha256(scenario_bytes) {return Err("exact durable source-assisted precharge required".into());}
    let exact_path=|value:&serde_json::Value|->Result<PathBuf,String> {
        PathBuf::from(value.as_str().ok_or("receipt path")?).canonicalize().map_err(|e|e.to_string())
    };
    if exact_path(&proof["scenario"]["path"])?!=scenario {return Err("precharge scenario path mismatch".into());}
    let executable=std::env::current_exe().map_err(|e|e.to_string())?.canonicalize().map_err(|e|e.to_string())?;
    if exact_path(&proof["executable"]["path"])?!=executable {return Err("precharge executable mismatch".into());}
    if fs::metadata(&executable).map_err(|e|e.to_string())?.len()>256*(1<<20) {return Err("bounded executable hash input".into());}
    if proof["executable"]["sha256"]!=sha256(&read_bounded(&executable,256*(1<<20))?) {return Err("precharge executable hash mismatch".into());}
    let registration_path=exact_path(&proof["registration"]["path"])?;
    if fs::metadata(&registration_path).map_err(|e|e.to_string())?.len()>1<<20 {return Err("bounded Root registration required".into());}
    let registration_bytes=read_bounded(&registration_path,1<<20)?;
    if proof["registration"]["sha256"]!=sha256(&registration_bytes) {return Err("Root registration hash mismatch".into());}
    let registration:serde_json::Value=serde_json::from_slice(&registration_bytes).map_err(|e|e.to_string())?;
    if !registration["authorization"].as_str().is_some_and(|s|s.starts_with("ROOT_REGISTERED_ACH1257_ROUTE_SOURCE_ASSISTED_PILOT_"))
        || registration["max_calls"].as_u64()!=Some(maximum) {return Err("fresh exact Root12max registration required".into());}
    let calls=registration["calls"].as_array().filter(|c|c.len()==maximum as usize).ok_or("exact registered call list required")?;
    let expected=&calls[ordinal as usize-1];
    if expected["scenario"]!=proof["scenario"] || expected["output"]!=proof["output"]
        || registration["executable"]!=proof["executable"] {return Err("exact Root registered call identity mismatch".into());}
    let parent=path.parent().ok_or("precharge parent")?;
    let actual_parent=output.parent().ok_or("output parent")?.canonicalize().map_err(|e|e.to_string())?;
    if actual_parent!=parent || proof["output"]!=output.to_string_lossy().as_ref() {return Err("precharge exact owned output mismatch".into());}
    // One use even after a crash: claim existence spends the ordinal. It is not
    // removed on errors and cannot be reused by a second child invocation.
    let claim=json!({"schema":"ach-route-native-child-claim-v1","call_ordinal":ordinal,
        "recorded_before_world":true,"no_refund":true,"precharge_sha256":sha256(&proof_bytes),
        "registration":proof["registration"]});
    write_new(&parent.join("native-child-claim.json"),&claim)?;
    Ok(claim)
}

fn run()->Result<(),String> {
    let args:Vec<_>=std::env::args_os().skip(1).collect();
    if args.len()!=6 || args[0]!="--scenario" || args[2]!="--output" || args[4]!="--precharge" {
        return Err("usage: ach-route-headroom --scenario FILE --output FRESH_DIRECTORY --precharge ROOT_RECEIPT (one registered call)".into());
    }
    let scenario=PathBuf::from(&args[1]).canonicalize().map_err(|e|e.to_string())?;
    let output=PathBuf::from(&args[3]);
    let bytes=read_bounded(&scenario,1<<20)?;
    if bytes.len()>1<<20 {return Err("scenario exceeds1MiB input bound".into());}
    let mut config:EpisodeConfig=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    let parent=scenario.parent().ok_or("scenario parent")?;
    for path in [&mut config.catalog_path,&mut config.map_path].into_iter().flatten() {
        if path.is_relative(){*path=parent.join(&*path);}
    }
    config.validate().map_err(|e|e.to_string())?;
    let claim=consume_precharge(&PathBuf::from(&args[5]),&scenario,&bytes,&output)?;
    fs::create_dir(&output).map_err(|e|e.to_string())?;
    write_new(&output.join("input.json"),&json!({"schema":"ach-route-headroom-native-input-v1",
        "scenario_sha256":sha256(&bytes),"catalog_path":config.catalog_path,"map_path":config.map_path,
        "maximum_world_runs":1,"retries":0,"optimizer_updates":0,"native_child_claim":claim}))?;
    let (metrics,capture)=run_episode_with_headroom_capture(&config,&output.join("route-trace.jsonl")).map_err(|e|e.to_string())?;
    let outcome=metrics.summary.outcomes.iter().find(|o|o.side==0).ok_or("side0 outcome absent")?;
    let bot=&config.bots[0];
    let clock=SuccessClock {success_tick:metrics.objective_success_ticks[0],issue_tick:reward::ISSUE_TICK,
        deadline:bot.deadline.0,expires:bot.expires.0,episode_ticks:metrics.summary.ticks};
    // The source runner checked actual initial combat role count==1. All action
    // costs use the same whole-episode action count as the existing trainer.
    let score=reward::score_components(RewardProfile::ResourceValueV1,outcome,bot.mission,1,
        metrics.summary.actions_for_reward(0, RewardProfile::ResourceValueV1.uses_side_action_count()).expect("live episode has action counts"),Some(&clock));
    let terminal=json!({"schema":"ach-route-headroom-terminal-state-v1","native_state_hash":metrics.final_state_hash.to_string(),
        "summary":metrics.summary,"objective_success_ticks":metrics.objective_success_ticks});
    write_new(&output.join("terminal-state.json"),&terminal)?;
    write_new(&output.join("reward.json"),&json!({"schema":"ach-route-headroom-reward-v1","profile":"resource_value_v1",
        "raw_score":score.total,"normalized_reward":score.total/1000.,"components":score,
        "requested_mission":bot.mission,"initial_combat_count":1,"actions":metrics.summary.issued_actions,
        "clock":{"success_tick":clock.success_tick,"issue_tick":clock.issue_tick,"deadline":clock.deadline,
            "expires":clock.expires,"episode_ticks":clock.episode_ticks}}))?;
    write_new(&output.join("capture.json"),&serde_json::to_value(capture).map_err(|e|e.to_string())?)?;
    println!("{}",json!({"status":"CLOSED_ONE_NATIVE_EPISODE","output":output,"ticks":metrics.summary.ticks,"raw_score":score.total}));
    Ok(())
}
fn main(){if let Err(error)=run(){eprintln!("ach-route-headroom: {error}");std::process::exit(1);}}
