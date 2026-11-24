//! Authored public fixtures and static preparation only; no World/history claims.
use super::*;

fn preservation_config(flag:Option<bool>)->OpeningConfig {
    let mut value:serde_json::Value=serde_json::from_str(include_str!(
        "../../tests/fixtures/authored_extractors/opening.json")).unwrap();
    if let Some(flag)=flag {value["preserve_authored_extractors"]=serde_json::json!(flag);}
    let mut c:OpeningConfig=serde_json::from_value(value).expect("explicit extractor preservation contract must deserialize");
    c.resolve_paths(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/authored_extractors"));c
}
#[test]
fn authored_extractors_default_and_explicit_false_are_full_preview_equal() {
    let old=crate::opening::prepare_opening(&preservation_config(None)).unwrap();
    let disabled=crate::opening::prepare_opening(&preservation_config(Some(false))).unwrap();
    assert_eq!(serde_json::to_vec(old.preview()).unwrap(),serde_json::to_vec(disabled.preview()).unwrap());
    let side=&old.preview().sides[0];assert_eq!(side.declared_jobs.len(),13);
    assert_eq!(side.required_initial_jobs,12);assert_eq!(side.bootstrap_jobs.iter().filter(|p|p.definition=="armmex").count(),1);
}
#[test]
fn authored_extractors_true_prepares_exact_two_mex_thirteen_job_source_cost_and_dependencies() {
    let c=preservation_config(Some(true));let p=crate::opening::prepare_opening(&c).unwrap();
    let side=&p.preview().sides[0];assert_eq!(side.required_initial_jobs,13);assert_eq!(side.bootstrap_jobs.len(),13);
    assert_eq!(side.host_jobs.len(),13);
    assert_eq!(side.bootstrap_jobs.iter().filter(|p|p.definition=="armmex").count(),2);
    for i in [0,1] {assert_eq!(side.bootstrap_jobs[i].position,c.plans[0][i].position);assert_eq!(side.bootstrap_jobs[i].after,c.plans[0][i].after);}
    let last=side.bootstrap_jobs.last().unwrap();assert_eq!(last.definition,"armrad");assert_eq!(last.after,Some((0..12).collect()));
    let planned_source_cost=side.bootstrap_jobs.iter().fold(ResourceAmount::default(),|sum,job| {
        let d=p.catalog.get_by_name(&job.definition).unwrap().1;
        sum.plus(ResourceAmount::new(d.metal_cost as f64,d.energy_cost as f64))
    });
    assert_eq!(planned_source_cost,ResourceAmount::new(2062.,7230.));
    assert!(!p.preview().wind.contract_applied);assert!(side.energy.is_none());
}
#[test]
fn authored_extractors_preservation_does_not_waive_dependency_validation() {
    let mut c=preservation_config(Some(true));c.plans[0].last_mut().unwrap().after=Some(vec![13]);
    assert!(c.validate().is_err());assert!(crate::opening::prepare_opening(&c).is_err());
}
#[test]
fn authored_extractors_preservation_does_not_waive_plan_capacity() {
    let mut c=preservation_config(Some(true));let template=c.plans[0].last().unwrap().clone();
    while c.plans[0].len()<=64 {c.plans[0].push(template.clone());}
    assert!(c.validate().is_err());assert!(crate::opening::prepare_opening(&c).is_err());
}
