//! ACH-1104: paired-hidden-world regression for the actual `OpeningHost`.
//! Pure; no `World`, no native episode. Mounted from `expansion_runner.rs` as a
//! `cfg(test)` child module because `OpeningHost` and its legal-snapshot slot
//! are private to the opening runner.
//!
//! Two hidden worlds differ only in state no legal sensor of the acting side
//! reaches: an enemy extractor on a distant public node, and enemy army and
//! factory placement far outside every sight radius. The acting side's legal
//! evidence (`ActorSnapshot`) is therefore bit-identical. To make the check
//! stricter than production, the raw `StrategyObservation` handed to the host
//! carries the full hidden world, enemy entities flagged as line-of-sight. A
//! host that read anything but its legal snapshot would diverge.
//!
//! Scope limit: the referee-to-legal projection (`actor_snapshot`) itself needs a
//! physical `World` and is not exercised here.
use super::*;
use minibar::{
    ObservationVisibility as Vis, ObservedEntity, QueuedAction, ResourceObservation,
    StrategyEntityKind as Kind,
};

/// A hidden world: every enemy entity, wherever it is.
#[derive(Clone)]
struct Hidden {
    enemies: Vec<(u64, &'static str, Kind, Point2)>,
}

const SIGHT: f32 = 450.;

fn config() -> OpeningConfig {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut cfg: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-protected.json")).unwrap()).unwrap();
    cfg.resolve_paths(&root);
    cfg
}

fn siting(cfg: &OpeningConfig) -> Arc<crate::opening::DefenseSiting> {
    let (source, _) = minibar::MapSource::from_json(
        &std::fs::read_to_string(&cfg.map_path).unwrap(),
        Default::default(),
    )
    .unwrap();
    let map = Arc::new(minibar::CompiledMap::compile(source).unwrap());
    let catalog = Arc::new(
        WorldCatalog::new(
            minibar::catalog::load_catalog(&cfg.catalog_path)
                .unwrap()
                .units
                .into_values()
                .collect(),
        )
        .unwrap(),
    );
    Arc::new(crate::opening::DefenseSiting::new(map, catalog))
}

/// Same capability table the runner derives from the catalog.
fn capabilities(
    siting: &crate::opening::DefenseSiting,
) -> Arc<BTreeMap<String, ach_core::opening::ConstructionCapability>> {
    Arc::new(
        siting
            .catalog
            .definitions()
            .iter()
            .map(|d| {
                (
                    d.name.clone(),
                    ach_core::opening::ConstructionCapability {
                        build_distance: d.strategic.build_distance,
                        footprint: [
                            d.strategic.footprint[0] as u32,
                            d.strategic.footprint[1] as u32,
                        ],
                        extracts_metal: d.strategic.extracts_metal,
                        extract_range: d.strategic.extract_range,
                        upkeep: ResourceAmount::new(
                            d.strategic.metal_upkeep.max(0.0) as f64,
                            d.strategic.energy_upkeep.max(0.0) as f64,
                        ),
                    },
                )
            })
            .collect(),
    )
}

fn controller() -> StrategyController<OpeningHost> {
    let cfg = config();
    let siting = siting(&cfg);
    let capabilities = capabilities(&siting);
    let prepared = crate::opening::prepare_opening(&cfg).unwrap();
    let mut host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        capabilities,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    // The shipped fixture leaves public-node knowledge off; this regression is
    // about that path, so enable it exactly as the expansion tests do.
    host.expansion = ExpansionRuntime::new(true, &host.siting.map).unwrap();
    StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), host)
}

fn node(host: &OpeningHost, i: usize) -> Point2 {
    let n = &host.siting.map.metal_nodes[i];
    Point2::new(n.x, n.z)
}

/// The acting side's legal evidence: own units plus only those enemies inside
/// some own unit's sight radius (flat terrain, so LOS is range).
fn legal_snapshot(host: &OpeningHost, tick: u64, hidden: &Hidden) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(
        0,
        Tick(tick),
        Point2::new(host.siting.map.width, host.siting.map.depth),
    );
    s.resources = ResourceAmount::new(1000., 1000.);
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&host.siting.map).unwrap());
    let near = node(host, 0);
    for (id, name, position) in [
        (1, "armcom", Point2::new(near.x - 128., near.z)),
        (2, "armck", Point2::new(near.x, near.z + 100.)),
    ] {
        let d = host.siting.catalog.get_by_name(name).unwrap().1;
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position,
            health: d.health,
            max_health: d.health,
            active: true,
            role: crate::observation::role(d),
            range: 0.,
            speed: d.movement.max_speed,
        });
        s.own_sight_ranges.insert(UnitId(id), SIGHT);
        if let Some(class) = &d.strategic.movement_class {
            s.own_movement_classes.insert(UnitId(id), class.clone());
        }
    }
    for d in host.siting.catalog.definitions() {
        s.profiles
            .insert(d.name.clone(), crate::observation::profile(d));
    }
    for (id, def, _, p) in &hidden.enemies {
        if s.units.iter().any(|u| u.position.distance(*p) <= SIGHT) {
            s.contacts.push(Contact {
                id: UnitId(*id),
                position: *p,
                identity: Some((*def).into()),
                health_fraction: Some(1.),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.,
                position_error: 0.,
            });
        }
    }
    s
}

/// Deliberately over-generous raw observation: the entire hidden world as if
/// in line of sight. Production never hands this to a host.
fn leaky_observation(tick: u64, hidden: &Hidden, map: Point2) -> StrategyObservation {
    StrategyObservation {
        tick,
        side: 0,
        map_size: Vec2::new(map.x, map.z),
        metal: ResourceObservation {
            stored: 1000.,
            capacity: 1000.,
            income_per_second: 0.,
            expense_per_second: 0.,
        },
        energy: ResourceObservation {
            stored: 1000.,
            capacity: 1000.,
            income_per_second: 0.,
            expense_per_second: 0.,
        },
        entities: hidden
            .enemies
            .iter()
            .map(|(id, def, kind, p)| ObservedEntity {
                id: minibar::EntityId::from_raw(*id),
                side: 1,
                definition: Some((*def).into()),
                kind: *kind,
                position: Vec2::new(p.x, p.z),
                health_fraction: Some(1.),
                visibility: Vis::LineOfSight,
                age_seconds: 0.,
                position_error: 0.,
                reclaim_resources: None,
                reclaim_time: None,
            })
            .collect(),
        fire_intents: vec![],
        resource_sites: vec![],
    }
}

/// Pre-attempt: no command has ever been placed, so every poll is a decision
/// made purely from legal evidence. Returns every poll's commands plus the
/// host's recorded decisions.
struct Trace {
    commands: Vec<Vec<QueuedAction>>,
    decisions: Vec<String>,
    knowledge: Vec<String>,
}

fn run(hidden: &Hidden, ticks: &[u64]) -> Trace {
    let mut c = controller();
    let map = {
        let h = c.strategy();
        Point2::new(h.siting.map.width, h.siting.map.depth)
    };
    let mut commands = vec![];
    for &t in ticks {
        let s = legal_snapshot(c.strategy(), t, hidden);
        c.strategy_mut().snapshot = Some(s);
        commands.push(c.poll(&leaky_observation(t, hidden, map)));
        assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    }
    let h = c.strategy();
    Trace {
        commands,
        decisions: h
            .economic_decisions
            .iter()
            .map(|d| format!("{:?}", d))
            .collect(),
        knowledge: h
            .expansion
            .ledger
            .iter()
            .flat_map(|l| {
                l.keys()
                    .map(|k| format!("{:?}={:?}", k, l.knowledge(k, Tick(*ticks.last().unwrap()))))
                    .collect::<Vec<_>>()
            })
            .collect(),
    }
}

/// Probe for placing hidden state: a public node the actor cannot see.
fn far_node() -> Point2 {
    let c = controller();
    let h = c.strategy();
    let near = node(h, 0);
    let far = h
        .siting
        .map
        .metal_nodes
        .iter()
        .map(|n| Point2::new(n.x, n.z))
        .filter(|p| p.distance(near) > SIGHT + 600.)
        .max_by(|a, b| a.distance(near).partial_cmp(&b.distance(near)).unwrap())
        .unwrap();
    far
}

const TICKS: [u64; 4] = [90, 180, 270, 360];

fn world_a() -> Hidden {
    // Enemy extractor on a distant node plus a gathered army and a factory.
    let far = far_node();
    Hidden {
        enemies: vec![
            (100, "armmex", Kind::Structure, far),
            (101, "armpw", Kind::Mobile, Point2::new(far.x - 60., far.z)),
            (
                102,
                "armlab",
                Kind::Factory,
                Point2::new(far.x, far.z - 200.),
            ),
        ],
    }
}
fn world_b() -> Hidden {
    // Same public map, same actor; the distant node is vacant and the enemy
    // army sits elsewhere, equally far outside all sight.
    let far = far_node();
    Hidden {
        enemies: vec![
            (
                200,
                "armflea",
                Kind::Mobile,
                Point2::new(far.x, far.z + 150.),
            ),
            (
                201,
                "armpw",
                Kind::Mobile,
                Point2::new(far.x + 90., far.z + 90.),
            ),
        ],
    }
}

#[test]
fn identical_legal_evidence_gives_identical_pre_attempt_decisions_and_commands() {
    let (a, b) = (world_a(), world_b());
    // Precondition: the hidden worlds really differ, yet project to the very
    // same legal evidence at every poll.
    let c = controller();
    for &t in &TICKS {
        let sa = legal_snapshot(c.strategy(), t, &a);
        let sb = legal_snapshot(c.strategy(), t, &b);
        assert!(sa.contacts.is_empty(), "hidden state must be unseen");
        assert_eq!(sa, sb);
    }
    assert_ne!(
        a.enemies.iter().map(|e| e.0).collect::<Vec<_>>(),
        b.enemies.iter().map(|e| e.0).collect::<Vec<_>>()
    );
    let (ta, tb) = (run(&a, &TICKS), run(&b, &TICKS));
    assert_eq!(ta.commands, tb.commands);
    assert_eq!(ta.decisions, tb.decisions);
    assert_eq!(ta.knowledge, tb.knowledge);
    // Not vacuous: the host actually acted on the shared evidence by issuing
    // real extractor Build commands before any attempt result existed.
    assert!(
        ta.commands
            .iter()
            .flatten()
            .any(|q| matches!(&q.action, minibar::StrategyAction::Build { definition, .. } if definition == "armmex")),
        "expected extractor Build commands from legal evidence"
    );
    // Repeating the same world is deterministic.
    let again = run(&a, &TICKS);
    assert_eq!(ta.commands, again.commands);
}

#[test]
fn legal_evidence_difference_is_what_changes_decisions() {
    // Control: the very same enemy extractor, once inside the builder's sight,
    // becomes legal evidence and must be allowed to change the outcome.
    let c = controller();
    let near = node(c.strategy(), 0);
    let seen = Hidden {
        enemies: vec![(100, "armmex", Kind::Structure, near)],
    };
    let unseen = world_a();
    let (ts, tu) = (run(&seen, &TICKS), run(&unseen, &TICKS));
    assert!(
        ts.commands != tu.commands || ts.decisions != tu.decisions || ts.knowledge != tu.knowledge,
        "a visible occupier must change host state; the regression would otherwise be vacuous"
    );
}
