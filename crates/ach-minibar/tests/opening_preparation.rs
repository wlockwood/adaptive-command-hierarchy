use ach_minibar::opening::{OpeningConfig, OpeningStepKind, prepare_opening};

fn config() -> OpeningConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut c: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    c.resolve_paths(path.parent().unwrap());
    c
}

#[test]
fn explicit_continued_production_off_keeps_builder_work_and_exact_bootstrap_queue() {
    let c = config();
    assert!(c.builder_work);
    let mut wire = serde_json::to_value(&c).unwrap();
    wire["continued_production"] = false.into();
    let bounded: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(bounded.builder_work);
    let preview = prepare_opening(&bounded).unwrap();
    for side in &preview.preview().sides {
        assert_eq!(
            serde_json::to_value(&side.host_jobs).unwrap(),
            serde_json::to_value(&side.bootstrap_jobs).unwrap()
        );
        assert_eq!(side.required_initial_jobs, side.bootstrap_jobs.len());
    }
}

#[test]
fn continued_production_defaults_preserve_wire_and_require_a_boolean() {
    let c = config();
    let wire = serde_json::to_value(&c).unwrap();
    assert!(wire.get("continued_production").is_none());
    let mut explicit = wire.clone();
    explicit["continued_production"] = true.into();
    let explicit: OpeningConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(
        serde_json::to_value(prepare_opening(&c).unwrap().preview()).unwrap(),
        serde_json::to_value(prepare_opening(&explicit).unwrap().preview()).unwrap()
    );
    let mut invalid = wire;
    invalid["continued_production"] = 0.into();
    assert!(serde_json::from_value::<OpeningConfig>(invalid).is_err());
}

#[test]
fn exact_host_queue_and_required_boundary_are_deterministic() {
    let c = config();
    let a = prepare_opening(&c).unwrap();
    let b = prepare_opening(&c).unwrap();
    assert_eq!(
        serde_json::to_value(a.preview()).unwrap(),
        serde_json::to_value(b.preview()).unwrap()
    );
    assert_eq!(a.preview().plan_sha256.len(), 64);
    for side in &a.preview().sides {
        assert_eq!(side.required_initial_jobs, side.bootstrap_jobs.len());
        assert_eq!(side.host_jobs.len(), side.required_initial_jobs + 24);
        assert_eq!(
            side.host_jobs[side.required_initial_jobs].definition,
            "armwar"
        );
        assert_eq!(
            side.bootstrap_jobs
                .iter()
                .filter(|p| p.definition == "armmex")
                .count(),
            1
        );
        assert_eq!(
            serde_json::to_value(&side.host_jobs[..side.required_initial_jobs]).unwrap(),
            serde_json::to_value(&side.bootstrap_jobs).unwrap()
        );
        for (i, job) in side.host_jobs.iter().enumerate() {
            assert!(
                job.after
                    .as_ref()
                    .is_none_or(|deps| deps.iter().all(|j| *j < i))
            );
        }
        assert_eq!(side.stages.len(), 4);
    }
}

#[test]
fn disabling_builder_work_does_not_append_production() {
    let mut c = config();
    c.adaptive_economy = None;
    c.adaptive_energy = None;
    c.builder_scheduling = Default::default();
    c.builder_work = false;
    let p = prepare_opening(&c).unwrap();
    for side in &p.preview().sides {
        assert_eq!(side.host_jobs.len(), c.plans[side.side as usize].len());
        assert_eq!(side.required_initial_jobs, side.host_jobs.len());
        assert_eq!(
            serde_json::to_value(&side.host_jobs).unwrap(),
            serde_json::to_value(&c.plans[side.side as usize]).unwrap()
        );
    }
}

#[test]
fn no_wind_builds_four_solars_and_records_input_receipts() {
    let mut c = config();
    c.map_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/adaptive-inputs/no-wind-map.json");
    let p = prepare_opening(&c).unwrap();
    assert_eq!(p.preview().inputs.catalog_sha256.len(), 64);
    assert_eq!(p.preview().inputs.map_sha256.len(), 64);
    assert_eq!(
        p.preview()
            .inputs
            .wind_contract_sha256
            .as_ref()
            .unwrap()
            .len(),
        64
    );
    for side in &p.preview().sides {
        assert!(!side.host_jobs.iter().any(|j| j.definition == "armwin"));
        assert_eq!(
            side.bootstrap_jobs
                .iter()
                .filter(|j| j.definition == "armsolar")
                .count(),
            4
        );
        assert!(!side.energy.as_ref().unwrap().wind_build_allowed);
    }
}

#[test]
fn queue_receipt_changes_with_declared_program() {
    let mut c = config();
    let before = prepare_opening(&c).unwrap();
    c.plans[0][0].deadline_ticks -= 1;
    let after = prepare_opening(&c).unwrap();
    assert_ne!(before.preview().plan_sha256, after.preview().plan_sha256);
    assert_ne!(
        before.preview().inputs.config_sha256,
        after.preview().inputs.config_sha256
    );
}

#[test]
fn rejects_missing_producer_even_if_catalog_has_its_menu() {
    let mut c = config();
    c.adaptive_energy = None;
    c.adaptive_economy = None;
    for jobs in &mut c.plans {
        let mut product = jobs
            .iter()
            .find(|j| j.kind == OpeningStepKind::Produce)
            .unwrap()
            .clone();
        product.after = Some(vec![]);
        *jobs = vec![product];
    }
    let error = prepare_opening(&c)
        .err()
        .expect("missing factory must be rejected");
    assert!(error.to_string().contains("reachable producer"), "{error}");
}

#[test]
fn rejects_cycles_before_preparing() {
    let mut c = config();
    c.plans[0][0].after = Some(vec![1]);
    assert!(prepare_opening(&c).is_err());
}

#[test]
fn rejects_income_dependency_on_a_non_income_factory() {
    let mut c = config();
    c.adaptive_energy = None;
    c.adaptive_economy = None;
    let factory = c.plans[0]
        .iter()
        .position(|j| j.definition == "armlab")
        .unwrap();
    let product = c.plans[0]
        .iter_mut()
        .find(|j| j.kind == OpeningStepKind::Produce)
        .unwrap();
    product.after = Some(vec![factory]);
    product.require_previous_productive = true;
    let error = prepare_opening(&c)
        .err()
        .expect("zero-income dependency must be rejected");
    assert!(error.to_string().contains("income dependency"), "{error}");
}

#[test]
fn high_wind_and_removed_extractors_keep_exact_aliases_and_one_llt() {
    let mut c = config();
    c.map_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/adaptive-inputs/high-wind-map.json");
    // The Flea depends on the second later extractor. Removing both later
    // extractors must leave its dependency on the original constructor job.
    let last_mex = c.plans[0]
        .iter()
        .rposition(|j| j.definition == "armmex")
        .unwrap();
    let flea = c.plans[0]
        .iter_mut()
        .find(|j| j.definition == "armflea")
        .unwrap();
    flea.after = Some(vec![last_mex]);
    let p = prepare_opening(&c).unwrap();
    for side in &p.preview().sides {
        let jobs = &side.bootstrap_jobs;
        assert_eq!(jobs.iter().filter(|j| j.definition == "armllt").count(), 1);
        assert!(jobs.iter().any(|j| j.definition == "armwin"));
        assert!(side.energy.as_ref().unwrap().wind_build_allowed);
        let ck = jobs.iter().position(|j| j.definition == "armck").unwrap();
        let flea = jobs.iter().find(|j| j.definition == "armflea").unwrap();
        assert_eq!(flea.after, Some(vec![ck]));
        let radar = jobs.iter().position(|j| j.definition == "armrad").unwrap();
        let llt = jobs.iter().find(|j| j.definition == "armllt").unwrap();
        assert_eq!(llt.after, Some(vec![radar]));
    }
}

#[test]
fn retained_copy_must_match_prepared_bytes() {
    let c = config();
    let p = prepare_opening(&c).unwrap();
    let dir = std::env::temp_dir().join(format!("ach-prepared-copies-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&c.catalog_path, dir.join("catalog.json")).unwrap();
    std::fs::copy(&c.map_path, dir.join("map.json")).unwrap();
    std::fs::copy(
        &c.adaptive_energy.as_ref().unwrap().wind_contract_path,
        dir.join("wind-contract.json"),
    )
    .unwrap();
    p.preview().inputs.verify_copies(&dir).unwrap();
    std::fs::write(dir.join("map.json"), b"changed map").unwrap();
    assert!(
        p.preview()
            .inputs
            .verify_copies(&dir)
            .unwrap_err()
            .to_string()
            .contains("frozen map.json differs")
    );
    for name in ["catalog.json", "map.json", "wind-contract.json"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn continued_production_stops_at_lifetime_authority_and_sixty_four_jobs() {
    let mut c = config();
    c.adaptive_energy = None;
    c.adaptive_economy = None;
    let units = minibar::catalog::load_catalog(&c.catalog_path)
        .unwrap()
        .units;
    let total = c.plans[0]
        .iter()
        .fold(ach_core::ResourceAmount::default(), |sum, job| {
            let d = &units[&job.definition];
            sum.plus(ach_core::ResourceAmount::new(
                d.metal_cost as f64,
                d.energy_cost as f64,
            ))
        });
    c.investment_limit = total;
    let p = prepare_opening(&c).unwrap();
    assert!(
        p.preview()
            .sides
            .iter()
            .all(|s| s.host_jobs.len() == s.required_initial_jobs)
    );
    c.investment_limit = ach_core::ResourceAmount::new(100_000., 1_000_000.);
    for jobs in &mut c.plans {
        let template = jobs
            .iter()
            .find(|j| j.definition == "armsolar")
            .unwrap()
            .clone();
        while jobs.len() < 63 {
            let mut next = template.clone();
            next.after = Some(vec![jobs.len() - 1]);
            jobs.push(next);
        }
    }
    let p = prepare_opening(&c).unwrap();
    assert!(
        p.preview()
            .sides
            .iter()
            .all(|s| s.host_jobs.len() == 64 && s.required_initial_jobs == 63)
    );
}
