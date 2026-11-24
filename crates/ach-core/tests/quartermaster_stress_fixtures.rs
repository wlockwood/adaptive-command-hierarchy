use ach_core::brains::quartermaster::{JobStage, QuartermasterController, SupplyInput};
use ach_core::{
    ActorSnapshot, AdapterFeedback, Authorization, AuthorizationId, Blocker, BudgetLedger,
    CapabilityRequest, CombatProfile, CommandResult, CoreCommand, JobId, OwnUnit, Point2,
    ProductionEvent, ProposalId, RequestId, ResourceAmount, Tick, UnitId, UnitProfile, UnitRole,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    fixture_count: usize,
    fixtures: Vec<ManifestEntry>,
}

#[derive(Deserialize)]
struct ManifestEntry {
    id: String,
    path: String,
    faction: String,
    seed: u64,
}

#[derive(Deserialize)]
struct Fixture {
    schema_version: u32,
    id: String,
    seed: u64,
    faction: String,
    initial_resources: ResourceAmount,
    authorization: AuthJson,
    unit_catalog: BTreeMap<String, CatalogUnitJson>,
    wind_schedule: Vec<WindSampleJson>,
    steps: Vec<StepJson>,
}

#[derive(Deserialize)]
struct AuthJson {
    id: u64,
    metal: f64,
    energy: f64,
    expires_tick: u64,
}

#[derive(Deserialize)]
struct CatalogUnitJson {
    role: UnitRole,
    metal_cost: f64,
    energy_cost: f64,
    build_time: f64,
    build_power: f64,
    speed: f32,
    health: f32,
    build_options: Vec<String>,
}

#[derive(Deserialize)]
struct WindSampleJson {
    wind_min: f32,
    wind_max: f32,
    wind_speed: f32,
}

#[derive(Deserialize)]
struct StepJson {
    tick: u64,
    due: bool,
    snapshot_units: Vec<SnapshotUnitJson>,
    resources: ResourceAmount,
    request: Option<RequestJson>,
    feedback: FeedbackJson,
    expected_commands: Vec<TraceCommand>,
    ledger_events: Vec<LedgerEvent>,
    mark_proposal_id: Option<u64>,
    expected_stage: Option<JobStage>,
    expected_blocker: Option<Blocker>,
    expected_refusals: Option<usize>,
    expected_deliveries: Vec<DeliveryJson>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TraceCommand {
    QueueProduction { factory: UnitId, job: JobId },
    CancelProduction { factory: UnitId, job: JobId },
    SetBuildPriority {},
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LedgerEvent {
    Reserve {
        reservation: u64,
        metal: f64,
        energy: f64,
    },
    Release {
        reservation: u64,
        spent_metal: f64,
        spent_energy: f64,
        unspent_metal: f64,
        unspent_energy: f64,
    },
}

#[derive(Deserialize)]
struct SnapshotUnitJson {
    id: u64,
    definition: String,
    role: UnitRole,
    position: Point2,
    health: f32,
    max_health: f32,
    active: bool,
    range: f32,
    speed: f32,
}

#[derive(Deserialize)]
struct RequestJson {
    id: u64,
    revision: u32,
    product: String,
    deadline: u64,
    rally: Point2,
}

#[derive(Deserialize)]
struct FeedbackJson {
    commands: Vec<CommandResult>,
    production: Vec<ProductionEventJson>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ProductionEventJson {
    Progress {
        job: u64,
        progress: f64,
        spent: ResourceAmount,
    },
    Released {
        job: u64,
        unit: u64,
    },
    Blocked {
        job: u64,
        blocker: Blocker,
    },
    Canceled {
        job: u64,
    },
}

#[derive(Deserialize)]
struct DeliveryJson {
    unit: u64,
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("examples/quartermaster-stress")
}

fn build_profiles(catalog: &BTreeMap<String, CatalogUnitJson>) -> BTreeMap<String, UnitProfile> {
    catalog
        .iter()
        .map(|(name, u)| {
            (
                name.clone(),
                UnitProfile {
                    name: name.clone(),
                    health: u.health,
                    cost: ResourceAmount::new(u.metal_cost, u.energy_cost),
                    build_time: u.build_time,
                    build_power: u.build_power,
                    speed: u.speed,
                    range: 0.0,
                    damage: 0.0,
                    role: u.role,
                    build_options: u.build_options.clone(),
                    combat: CombatProfile::default(),
                },
            )
        })
        .collect()
}

fn run_single_fixture(fixture: &Fixture) {
    assert_eq!(fixture.schema_version, 1);
    assert!(fixture.initial_resources.valid());
    assert!(!fixture.wind_schedule.is_empty());
    for w in &fixture.wind_schedule {
        assert!(w.wind_speed >= w.wind_min && w.wind_speed <= w.wind_max);
    }

    let profiles = build_profiles(&fixture.unit_catalog);
    let auth_id = AuthorizationId(fixture.authorization.id);
    let auth_limit = ResourceAmount::new(fixture.authorization.metal, fixture.authorization.energy);
    let mut ledger = BudgetLedger::default();
    ledger
        .grant(Authorization {
            id: auth_id,
            limit: auth_limit,
            expires: Tick(fixture.authorization.expires_tick),
        })
        .expect("valid authorization");

    let mut qm = QuartermasterController::default();
    let mut delivered_all = BTreeSet::new();
    let mut observed_orphans = BTreeSet::new();
    let mut expected_used = ResourceAmount::default();

    for step in &fixture.steps {
        let mut snapshot = ActorSnapshot::empty(0, Tick(step.tick), Point2::new(4096.0, 4096.0));
        snapshot.resources = step.resources;
        snapshot.profiles = profiles.clone();
        snapshot.units = step
            .snapshot_units
            .iter()
            .map(|u| OwnUnit {
                id: UnitId(u.id),
                definition: u.definition.clone(),
                position: u.position,
                health: u.health,
                max_health: u.max_health,
                active: u.active,
                role: u.role,
                range: u.range,
                speed: u.speed,
            })
            .collect();

        let request = step.request.as_ref().map(|r| CapabilityRequest {
            id: RequestId(r.id),
            revision: r.revision,
            product: r.product.clone(),
            deadline: Tick(r.deadline),
            rally: r.rally,
        });

        let production = step
            .feedback
            .production
            .iter()
            .map(|ev| match ev {
                ProductionEventJson::Progress {
                    job,
                    progress,
                    spent,
                } => ProductionEvent::Progress {
                    job: JobId(*job),
                    progress: *progress,
                    spent: *spent,
                },
                ProductionEventJson::Released { job, unit } => ProductionEvent::Released {
                    job: JobId(*job),
                    unit: UnitId(*unit),
                },
                ProductionEventJson::Blocked { job, blocker } => ProductionEvent::Blocked {
                    job: JobId(*job),
                    blocker: *blocker,
                },
                ProductionEventJson::Canceled { job } => ProductionEvent::Canceled { job: JobId(*job) },
            })
            .collect();

        let feedback = AdapterFeedback {
            commands: step.feedback.commands.clone(),
            production,
            ..AdapterFeedback::default()
        };

        let out = qm.update(
            &SupplyInput {
                snapshot: &snapshot,
                request: request.as_ref(),
                feedback: &feedback,
                due: step.due,
            },
            &mut ledger,
        );

        let production_commands: Vec<_> = out
            .commands
            .iter()
            .filter_map(|command| match command {
                CoreCommand::QueueProduction { factory, job, .. } => Some(TraceCommand::QueueProduction {
                    factory: *factory,
                    job: *job,
                }),
                CoreCommand::CancelProduction { factory, job } => Some(TraceCommand::CancelProduction {
                    factory: *factory,
                    job: *job,
                }),
                _ => None,
            })
            .collect();
        // Priority changes are scripted host observations, validated separately in Python.
        let expected_commands: Vec<_> = step
            .expected_commands
            .iter()
            .filter(|command| !matches!(command, TraceCommand::SetBuildPriority {}))
            .collect();
        assert_eq!(
            production_commands.iter().collect::<Vec<_>>(), expected_commands,
            "fixture {}: tick {} production command mismatch",
            fixture.id, step.tick
        );

        if let Some(pid) = step.mark_proposal_id {
            let has_prod_cmd = out.commands.iter().any(|c| {
                matches!(
                    c,
                    CoreCommand::QueueProduction { .. } | CoreCommand::CancelProduction { .. }
                )
            });
            assert!(
                has_prod_cmd,
                "fixture {}: tick {} expected QueueProduction or CancelProduction to mark proposal {}",
                fixture.id, step.tick, pid
            );
            qm.mark_proposal(ProposalId(pid));
        }

        // Conservation & accounting invariants at every step
        let used = ledger.used(auth_id);
        for event in &step.ledger_events {
            let reservation = match event {
                LedgerEvent::Reserve { reservation, .. } | LedgerEvent::Release { reservation, .. } => *reservation,
            };
            let job = qm.history.iter().chain(qm.job.iter())
                .find(|job| job.reservation.0 == reservation)
                .unwrap_or_else(|| panic!("fixture {}: tick {} missing reservation {reservation}", fixture.id, step.tick));
            match *event {
                LedgerEvent::Reserve { metal, energy, .. } => {
                    let cost = ResourceAmount::new(metal, energy);
                    assert_eq!(job.cost, cost, "fixture {} reservation {reservation}", fixture.id);
                    expected_used = expected_used.plus(cost);
                }
                LedgerEvent::Release { spent_metal, spent_energy, unspent_metal, unspent_energy, .. } => {
                    let spent = ResourceAmount::new(spent_metal, spent_energy);
                    let released = ResourceAmount::new(unspent_metal, unspent_energy);
                    assert_eq!(job.spent, spent, "fixture {} reservation {reservation}", fixture.id);
                    assert_eq!(job.released, released, "fixture {} reservation {reservation}", fixture.id);
                    assert!(job.stage.terminal(), "fixture {} reservation {reservation}", fixture.id);
                    expected_used = expected_used.minus(released);
                }
            }
        }
        assert_eq!(used, expected_used, "fixture {}: tick {} ledger used", fixture.id, step.tick);
        assert!(
            auth_limit.covers(used),
            "fixture {}: tick {} ledger used {:?} exceeds limit {:?}",
            fixture.id,
            step.tick,
            used,
            auth_limit
        );

        for job in qm.history.iter().chain(qm.job.iter()) {
            assert!(
                job.accounting_errors.is_empty(),
                "fixture {}: tick {} accounting errors: {:?}",
                fixture.id,
                step.tick,
                job.accounting_errors
            );
            if let Some(orphan) = job.orphan {
                observed_orphans.insert(orphan);
            }
            if job.stage.terminal() {
                let accounted = job.spent.plus(job.released);
                assert!(
                    (accounted.metal - job.cost.metal).abs() < 1e-4
                        && (accounted.energy - job.cost.energy).abs() < 1e-4,
                    "fixture {}: terminal job {:?} spent ({:?}) + released ({:?}) != cost ({:?})",
                    fixture.id,
                    job.id,
                    job.spent,
                    job.released,
                    job.cost
                );
            }
        }

        for unit_id in &out.delivered {
            assert!(
                !observed_orphans.contains(unit_id),
                "fixture {}: orphan unit {:?} was delivered",
                fixture.id,
                unit_id
            );
            assert!(
                delivered_all.insert(*unit_id),
                "fixture {}: duplicate unit delivery {:?}",
                fixture.id,
                unit_id
            );
        }

        let expected_step_deliveries: BTreeSet<UnitId> =
            step.expected_deliveries.iter().map(|d| UnitId(d.unit)).collect();
        let actual_step_deliveries: BTreeSet<UnitId> = out.delivered.iter().copied().collect();
        assert_eq!(
            actual_step_deliveries, expected_step_deliveries,
            "fixture {}: tick {} delivery mismatch",
            fixture.id, step.tick
        );

        if let Some(expected_stage) = step.expected_stage {
            let job = qm.job.as_ref().expect("active or closed job");
            assert_eq!(
                job.stage, expected_stage,
                "fixture {}: tick {} stage mismatch (events={:?})",
                fixture.id, step.tick, out.events
            );
        }
        if let Some(expected_blocker) = step.expected_blocker {
            let seen_blocker = out
                .blocker
                .or_else(|| qm.job.as_ref().and_then(|j| j.blocker))
                .or_else(|| qm.refusals.last().and_then(|r| r.blocker));
            assert_eq!(
                seen_blocker,
                Some(expected_blocker),
                "fixture {}: tick {} blocker mismatch",
                fixture.id,
                step.tick
            );
        }
        if let Some(expected_refusals) = step.expected_refusals {
            assert_eq!(
                qm.refusals.len(),
                expected_refusals,
                "fixture {}: tick {} refusal count mismatch: {:?}",
                fixture.id,
                step.tick,
                qm.refusals
            );
        }
    }
}

#[test]
fn quartermaster_stress_manifest_fixtures_execute_with_exact_conservation() {
    let root = fixture_root();
    let manifest: Manifest =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).expect("manifest"))
            .expect("parse manifest");
    assert_eq!(manifest.schema_version, 1);
    assert_eq!(manifest.fixtures.len(), manifest.fixture_count);
    assert_eq!(manifest.fixture_count, 10);

    let mut factions = BTreeSet::new();
    for entry in &manifest.fixtures {
        let fpath = root.join(&entry.path);
        let fixture: Fixture =
            serde_json::from_str(&std::fs::read_to_string(&fpath).expect("fixture json"))
                .expect("parse fixture");
        assert_eq!(fixture.id, entry.id);
        assert_eq!(fixture.faction, entry.faction);
        assert_eq!(fixture.seed, entry.seed);
        factions.insert(fixture.faction.clone());
        run_single_fixture(&fixture);
    }

    assert!(factions.contains("armada"));
    assert!(factions.contains("cortex"));
    assert!(factions.contains("legion"));
}
