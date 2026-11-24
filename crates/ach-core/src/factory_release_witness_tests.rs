//! ACH-1223 source tests: the passive factory station/ingress witnesses.
use crate::combat_positioning::{CombatPositioner, tests::leased_release_ingress_fixture};
use crate::factory_release_ingress::{eligible_checked, plan};
use crate::factory_release_witness::*;
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

type Fixture = (
    MissionOrder,
    ActorSnapshot,
    Vec<CommandProposal>,
    crate::factory_release_lanes::FactoryReleaseLanes,
);

const UNIT: UnitId = UnitId(1);

fn run(
    positioner: &mut CombatPositioner,
    f: &Fixture,
) -> (Vec<CommandProposal>, Option<crate::combat_positioning::PositioningReport>) {
    positioner.configure_navigation_guards(true);
    positioner.set_factory_release_lanes(f.3.clone());
    positioner.process(&f.0, &f.1, f.2.clone(), false, &BTreeSet::new(), &BTreeSet::new())
}

fn witnessed(f: &Fixture, roster: &[u64]) -> (Vec<CommandProposal>, IngressWitnessBatch) {
    let mut positioner = CombatPositioner::default();
    positioner.configure_ingress_witnesses(true, roster.iter().map(|&u| UnitId(u)).collect());
    let (commands, _) = run(&mut positioner, f);
    let batch = positioner.take_ingress_witnesses().expect("capture on yields a batch");
    (commands, batch)
}

fn witness_of(batch: &IngressWitnessBatch, unit: UnitId) -> &IngressWitness {
    batch.witnesses.iter().find(|w| w.unit == unit).expect("unit witnessed")
}

#[test]
fn codex_review_witness_retains_actual_role_class_and_route_caps() {
    let f=leased_release_ingress_fixture();let (_,batch)=witnessed(&f,&[1]);
    let row=witness_of(&batch,UNIT);let value=serde_json::to_value(row).unwrap();
    assert_eq!(value["movement_class"],serde_json::json!(f.1.own_movement_classes[&UNIT]),"actual supplied class must not disappear from diagnostics");
    assert_eq!(value["role"],serde_json::json!("combat"));
    assert_eq!(value["route"]["waypoint_cap"],serde_json::json!(128));
    assert_eq!(value["route"]["expansion_cap"],serde_json::json!(8192));
}

/// Block a vertical wall of 64-unit cells at `col`, except rows in `gap`.
fn wall(s: &mut ActorSnapshot, col: u32, gap: std::ops::Range<u32>) {
    let layer = &mut std::sync::Arc::make_mut(s.known_terrain.as_mut().unwrap()).passability[0];
    for row in 0..layer.rows {
        if !gap.contains(&row) {
            layer.passable[(row * layer.cols + col) as usize] = false;
        }
    }
}

/// A lane whose capsule covers the whole neighborhood of the final asset.
fn wide_lane(f: &Fixture) -> crate::factory_release_lanes::FactoryReleaseLane {
    // Same factory id: lanes of absent factories are dropped by `current`.
    let mut lane = f.3.lanes[0].clone();
    lane.start = Point2::new(300., 768.);
    lane.end = Point2::new(1000., 768.);
    lane.product_radius = 600.;
    lane
}

fn path_length(path: &[Point2]) -> f64 {
    path.windows(2).map(|e| f64::from(e[0].distance(e[1]))).sum()
}

fn is_cancel(commands: &[CommandProposal]) -> bool {
    matches!(commands[0].command, CoreCommand::CancelOrders { .. })
}

/// The final point the ordinary positioner selects for the unchanged fixture.
fn actual_station(f: &Fixture) -> Point2 {
    let mut positioner = CombatPositioner::default();
    let (_, report) = run(&mut positioner, f);
    report.unwrap().stations.iter().find(|(u, _)| *u == UNIT).unwrap().1
}

#[test]
fn accepted_path_records_the_one_query_measured_length_and_cap() {
    let f = leased_release_ingress_fixture();
    let mut positioner = CombatPositioner::default();
    positioner.configure_ingress_witnesses(true, BTreeSet::from([UNIT]));
    let (commands, report) = run(&mut positioner, &f);
    let report = report.unwrap();
    let batch = positioner.take_ingress_witnesses().unwrap();
    assert_eq!((batch.schema, batch.tick, batch.mission), (WITNESS_SCHEMA, f.1.tick, f.0.key()));
    assert_eq!(batch.entry, BatchEntry::Evaluated);
    let w = witness_of(&batch, UNIT);
    let path = &report.release_ingress[0].path;
    assert!(matches!(w.decision, IngressDecision::Planned { path_waypoints } if path_waypoints == path.len()));
    let route = w.route.as_ref().unwrap();
    assert!(route.query_issued && route.accepted && route.error.is_none());
    assert_eq!(route.length_cap, 2048.);
    assert_eq!(route.waypoints, Some(path.len()));
    let measured = route.measured_length.unwrap();
    assert!((measured - path_length(path)).abs() < 1e-3, "{measured}");
    assert!(measured <= route.length_cap);
    assert!(route.straight_distance.unwrap() <= measured + 1e-6);
    assert_eq!(w.selected_final, Some(report.release_ingress[0].final_station));
    assert_eq!(route.final_station, w.selected_final);
    // Identity is copied from the actual proposal, order and snapshot.
    let p = &f.2[0];
    assert_eq!((w.owner, w.epoch, w.proposal, w.tick, w.mission), (Some(p.owner), Some(p.epoch), Some(p.id), f.1.tick, f.0.key()));
    assert_eq!(w.unit_position, Some(f.1.units[0].position));
    // Parent movement authority and the final asset leash are separate facts.
    assert_eq!(w.parent_authority.mission_region, f.0.region);
    assert_eq!(w.parent_authority.stay_within, vec![f.0.region]);
    assert!(w.parent_authority.reposition && w.parent_authority.change_formation);
    assert_eq!(w.parent_authority.proposal_valid_until, Some(p.valid_until));
    assert_eq!(w.final_leash, Some(Region { center: Point2::new(768., 768.), radius: 256. }));
    assert_ne!(w.final_leash.unwrap().radius, w.parent_authority.mission_region.radius);
    assert_eq!(w.source_lane_factory, Some(UnitId(10)));
    assert!(w.unknown.is_empty());
    assert!(!is_cancel(&commands));
}

#[test]
fn route_longer_than_the_cap_is_a_measured_refusal_not_a_straight_line_cap_claim() {
    let mut f = leased_release_ingress_fixture();
    wall(&mut f.1, 15, 26..29);
    let (commands, batch) = witnessed(&f, &[1]);
    let w = witness_of(&batch, UNIT);
    assert!(matches!(
        w.decision,
        IngressDecision::IngressRefused { refusal: IngressRefusal::RouteLengthOverCap }
    ));
    let route = w.route.as_ref().unwrap();
    assert!(route.query_issued && !route.accepted && route.error.is_none());
    // The straight lower bound is under the cap; the measured legal path is over it.
    assert!(route.straight_distance.unwrap() < route.length_cap);
    assert!(route.measured_length.unwrap() > route.length_cap);
    assert!(route.expanded.is_some() && route.waypoints.is_some());
    assert!(is_cancel(&commands), "the refusal still leaves the unit unplaced");
}

#[test]
fn search_edge_cap_and_no_route_keep_measured_length_unknown() {
    // The only gap is beyond the 2048-unit displacement from the unit.
    let mut f = leased_release_ingress_fixture();
    wall(&mut f.1, 15, 50..52);
    let (_, batch) = witnessed(&f, &[1]);
    let w = witness_of(&batch, UNIT);
    let IngressDecision::IngressRefused { refusal: IngressRefusal::RouteQueryFailed(error) } = w.decision else {
        panic!("expected a failed route query")
    };
    assert!(matches!(error, RouteErrorKind::NoRoute | RouteErrorKind::SearchLimit));
    let route = w.route.as_ref().unwrap();
    assert_eq!(route.error, Some(error));
    assert!(route.measured_length.is_none() && route.expanded.is_none() && !route.accepted);
    // Counts are observations of the existing edge predicate inside the one
    // query. They do not say the cap CAUSED the failure.
    assert!(route.refused_edges.calls > 0);
    assert!(route.refused_edges.displacement_over_cap > 0);
    // Fully blocked terrain: same typed error, no cap-limited edge needed.
    let mut f = leased_release_ingress_fixture();
    let layer = &mut std::sync::Arc::make_mut(f.1.known_terrain.as_mut().unwrap()).passability[0];
    layer.passable.iter_mut().for_each(|c| *c = false);
    let (_, batch) = witnessed(&f, &[1]);
    let w = witness_of(&batch, UNIT);
    assert!(matches!(w.decision, IngressDecision::IngressRefused { refusal: IngressRefusal::RouteQueryFailed(_) }));
    let route = w.route.as_ref().unwrap();
    assert!(route.query_issued && route.measured_length.is_none());
}

#[test]
fn every_eligibility_return_is_named_in_evaluation_order() {
    use EligibilityRefusal as R;
    let base = leased_release_ingress_fixture();
    let check = |name: &str, want: R, edit: &dyn Fn(&mut Fixture)| {
        let mut f = base.clone();
        edit(&mut f);
        let got = eligible_checked(&f.1, &f.3, &f.0, &f.2[0]);
        assert!(got == Err(want), "{name}: {:?}", got.err());
    };
    assert!(eligible_checked(&base.1, &base.3, &base.0, &base.2[0]).is_ok());
    check("kind", R::MissionNotDefend, &|f| f.0.kind = MissionKind::Raid);
    check("expired", R::OrderOrProposalExpired, &|f| f.2[0].valid_until = f.1.tick);
    check("mission", R::ProposalMissionMismatch, &|f| f.2[0].mission = None);
    check("reposition", R::RepositionNotPermitted, &|f| f.0.deviations.retain(|d| *d != PermittedDeviation::Reposition));
    check("formation", R::ChangeFormationNotPermitted, &|f| f.0.deviations.retain(|d| *d != PermittedDeviation::ChangeFormation));
    check("stale lanes", R::LanesStale, &|f| f.3.tick = Tick(f.1.tick.0 + 1));
    check("no lanes", R::NoLanes, &|f| f.3.lanes.clear());
    check("not quiet", R::NotQuietDestinationIntent, &|f| {
        if let CoreCommand::CombatIntent { target, .. } = &mut f.2[0].command {
            *target = Some(Target::Entity { unit: UnitId(99) });
        }
    });
    check("inactive", R::UnitNotActiveCombatMover, &|f| f.1.units[0].active = false);
    check("no profile", R::UnitProfileMissing, &|f| {
        f.1.profiles.remove("armpw");
    });
    check("not ground", R::UnitNotGroundMovable, &|f| f.1.profiles.get_mut("armpw").unwrap().combat.ground_movement = false);
    check("no target", R::AssetMissing, &|f| f.0.target = None);
    check("absent asset", R::AssetMissing, &|f| f.1.units.retain(|u| u.id != UnitId(30)));
    check("asset role", R::AssetNotActiveStructure, &|f| f.1.units.iter_mut().find(|u| u.id == UnitId(30)).unwrap().role = UnitRole::Combat);
    check("inside leash", R::InsideFinalLeash, &|f| f.1.units[0].position = Point2::new(800., 768.));
    check("inside lane", R::InsideQuietStation, &|f| f.1.units[0].position = Point2::new(1400., 1400.));
    // The Option wrapper used by the positioner agrees with the typed result.
    let mut f = base.clone();
    f.0.kind = MissionKind::Raid;
    assert!(crate::factory_release_ingress::eligible(&f.1, &f.3, &f.0, &f.2[0]).is_none());
}

#[test]
fn ineligible_unit_is_witnessed_with_the_first_failing_predicate() {
    let mut f = leased_release_ingress_fixture();
    f.1.units[0].position = Point2::new(800., 768.);
    let (commands, batch) = witnessed(&f, &[1]);
    let w = witness_of(&batch, UNIT);
    assert!(matches!(
        w.decision,
        IngressDecision::NotEligible { refusal: EligibilityRefusal::InsideFinalLeash }
    ));
    assert!(w.route.is_none() && w.selected_final.is_none());
    assert!(w.eligibility.as_ref().unwrap().lane_unit);
    let _ = commands;
}

fn local_defended_factory_fixture() -> Fixture {
    let mut f = leased_release_ingress_fixture();
    let asset = f.1.units.iter_mut().find(|u| u.id == UnitId(30)).unwrap();
    asset.position = Point2::new(1024., 768.);
    let bounds = f.3.static_bodies.as_mut().unwrap().get_mut(&UnitId(30)).unwrap();
    bounds.min = Point2::new(1008., 752.); bounds.max = Point2::new(1040., 784.);
    f
}

#[test]
fn defended_factory_lane_must_clear_even_inside_the_final_asset_leash() {
    let f = local_defended_factory_fixture();
    let leash = Region { center: Point2::new(1024., 768.), radius: 256. };
    assert!(leash.contains(f.1.units[0].position));
    assert!(!f.3.allows_station(f.1.units[0].position, 11.));
    assert!(eligible_checked(&f.1, &f.3, &f.0, &f.2[0]).is_ok(),
        "a legal defense leash is not permission to block its own factory");
    let mut positioner = CombatPositioner::default();
    let (commands, report) = run(&mut positioner, &f);
    let report = report.unwrap();
    assert!(!is_cancel(&commands));
    let ingress = report.release_ingress.iter().find(|r| r.unit == UNIT).unwrap();
    assert!(leash.contains(ingress.final_station));
    assert!(f.3.allows_station(ingress.final_station, 11.));
    let guard = crate::factory_release_lanes::QuietStationGuard::new(&f.1, &f.3);
    assert!(ingress.path.windows(2).all(|edge| guard.allows_segment(UNIT, edge[0], edge[1])
        && f.3.allows_transit_segment(f.1.units[0].position, edge[0], edge[1], 11.)));
    assert_eq!((commands[0].owner, commands[0].epoch, commands[0].mission),
        (f.2[0].owner, f.2[0].epoch, f.2[0].mission));
}

#[test]
fn defended_factory_lane_local_continuation_rechecks_after_capsule_exit() {
    let mut f = local_defended_factory_fixture();
    let mut positioner = CombatPositioner::default();
    let (_, report) = run(&mut positioner, &f);
    let report = report.unwrap();
    let first = report.travel_waypoints.iter().find(|(u,_)| *u == UNIT).unwrap().1;
    let goal = report.release_ingress[0].final_station;
    assert!(f.3.allows_station(first, 11.));
    assert!(first.distance(goal) > 1., "fixture needs another route leg");
    f.1.units[0].position = first;
    f.1.tick = Tick(2565); f.3.tick = f.1.tick; f.2[0].id = ProposalId(36);
    let (_, report) = run(&mut positioner, &f);
    let report = report.unwrap();
    assert!(!report.release_ingress.is_empty(), "local multi-leg route must remain guarded after exiting the capsule");
    let proof = positioner.navigation_guards()[&UNIT].prequalified_transit.as_ref().unwrap();
    assert_eq!((proof.tick, proof.from), (f.1.tick, first));
    for tick in [2580, 2595] {
        f.1.tick = Tick(tick); f.3.tick = f.1.tick; f.3.public_map_rectangles = None;
        let (commands, report) = run(&mut positioner, &f);
        assert!(is_cancel(&commands), "unknown geometry cannot reuse the old path or direct chord");
        assert!(report.unwrap().release_ingress.is_empty());
        assert!(positioner.navigation_guards().get(&UNIT).is_none_or(|g|g.prequalified_transit.is_none()));
    }
}

#[test]
fn refusals_before_the_query_do_not_claim_one() {
    use IngressRefusal as R;
    let base = leased_release_ingress_fixture();
    let station = actual_station(&base);
    let try_plan = |f: &Fixture, station: Point2| {
        let mut facts = RouteFacts::default();
        let result = plan(&f.1, &f.3, &f.0, &f.2[0], station, None, &mut facts);
        (result.err(), facts)
    };
    let (none, facts) = try_plan(&base, station);
    assert!(none.is_none() && facts.accepted && facts.query_issued);
    type RefusalCase = (&'static str, R, Box<dyn Fn(&mut Fixture)>, Point2);
    let cases: Vec<RefusalCase> = vec![
        ("outside leash", R::StationOutsideFinalLeash, Box::new(|_| {}), Point2::new(2000., 2000.)),
        ("in lane", R::StationInsideQuietLane, Box::new(|f| {
            let mut lane = f.3.lanes[0].clone();
            lane.factory = UnitId(11);
            lane.start = Point2::new(850., 768.);
            lane.end = Point2::new(880., 768.);
            f.3.lanes.push(lane);
        }), Point2::new(864., 768.)),
        ("unit illegal", R::UnitPositionIllegalForMission, Box::new(|f| {
            f.0.constraints = vec![HardConstraint::StayWithin { region: Region { center: Point2::new(768., 768.), radius: 256. } }];
        }), station),
        ("station illegal", R::StationIllegalForMission, Box::new(|f| {
            f.0.constraints = vec![HardConstraint::StayWithin { region: Region { center: Point2::new(1195., 736.), radius: 100. } }];
        }), station),
        ("no terrain", R::TerrainKnowledgeMissing, Box::new(|f| f.1.known_terrain = None), station),
        ("no class", R::MovementClassUnknown, Box::new(|f| f.1.own_movement_classes.clear()), station),
        ("ineligible", R::NotEligible(EligibilityRefusal::MissionNotDefend), Box::new(|f| f.0.kind = MissionKind::Raid), station),
    ];
    for (name, want, edit, point) in cases {
        let mut f = base.clone();
        edit(&mut f);
        let (got, facts) = try_plan(&f, point);
        assert!(got == Some(want), "{name}: {got:?}");
        assert!(!facts.query_issued && facts.measured_length.is_none() && !facts.accepted, "{name}");
        assert_eq!(facts.refused_edges, EdgeRefusals::default(), "{name}");
    }
    // Authority that expires before the measured path can be travelled.
    let mut f = base.clone();
    f.0.deadline = Tick(f.1.tick.0 + 15);
    f.0.expires = f.0.deadline;
    f.2[0].valid_until = f.0.deadline;
    let (got, facts) = try_plan(&f, station);
    assert!(got == Some(R::TravelTimeExceedsAuthority), "{got:?}");
    assert!(facts.query_issued && facts.measured_length.is_some() && !facts.accepted);
}

#[test]
fn units_outside_the_ingress_population_name_the_failing_terms() {
    let base = leased_release_ingress_fixture();
    for mode in ["held", "assignment", "targeted", "terminal", "raid"] {
        let mut f = base.clone();
        let mut positioner = CombatPositioner::default();
        positioner.configure_ingress_witnesses(true, BTreeSet::from([UNIT]));
        positioner.configure_navigation_guards(true);
        let mut held = BTreeSet::new();
        match mode {
            "held" => {
                held.insert(UNIT);
            }
            "assignment" => positioner.set_assignment_limits(BTreeMap::from([(UNIT, Region { center: Point2::new(768., 768.), radius: 256. })])),
            "targeted" => {
                if let CoreCommand::CombatIntent { target, .. } = &mut f.2[0].command {
                    *target = Some(Target::Entity { unit: UnitId(99) });
                }
            }
            "raid" => f.0.kind = MissionKind::Raid,
            _ => {}
        }
        positioner.set_factory_release_lanes(f.3.clone());
        positioner.process(&f.0, &f.1, f.2.clone(), mode == "terminal", &BTreeSet::new(), &held);
        let batch = positioner.take_ingress_witnesses().unwrap();
        let w = witness_of(&batch, UNIT);
        let e = w.eligibility.as_ref().unwrap();
        assert!(matches!(w.decision, IngressDecision::NotIngressUnit), "{mode}");
        assert!(!e.lane_unit || mode == "assignment", "{mode}");
        assert!(w.route.is_none() && w.selected_final.is_none(), "{mode}");
        match mode {
            "held" => assert!(e.held && e.quiet_intent == Some(true) && e.positioning_allowed),
            "assignment" => assert!(e.explicit_assignment && e.lane_unit),
            "targeted" => assert!(e.quiet_intent == Some(false) && !e.held),
            "terminal" => assert!(!e.positioning_allowed),
            _ => assert!(!e.kind_hold_or_defend),
        }
    }
}

#[test]
fn no_candidate_is_distinct_from_a_refused_ingress() {
    // A second lane covering every candidate station leaves nothing to select.
    let mut f = leased_release_ingress_fixture();
    f.3.lanes.push(wide_lane(&f));
    let (commands, batch) = witnessed(&f, &[1]);
    let w = witness_of(&batch, UNIT);
    assert!(
        matches!(w.decision, IngressDecision::NoCandidate { unplaced: true }),
        "{}",
        serde_json::to_string(&w.decision).unwrap()
    );
    assert!(w.selected_final.is_none() && w.route.is_none());
    assert!(is_cancel(&commands));
}

#[test]
fn missing_proposals_and_missing_movers_are_not_inferred_from_absence() {
    let f = leased_release_ingress_fixture();
    // Unit 2 is on the roster but has no proposal in the batch: NoProposal.
    let (_, batch) = witnessed(&f, &[1, 2]);
    assert_eq!(batch.entry, BatchEntry::Evaluated);
    let w2 = witness_of(&batch, UnitId(2));
    assert!(matches!(w2.decision, IngressDecision::NoProposal { command: None }));
    assert!(w2.owner.is_none() && w2.epoch.is_none() && w2.proposal.is_none() && w2.eligibility.is_none());
    assert!(w2.unknown.contains(&"eligibility"));
    // A roster unit with a non-move proposal names that command kind only.
    let mut g = f.clone();
    g.2.push(CommandProposal { id: ProposalId(99), command: CoreCommand::CancelOrders { unit: UnitId(2) }, ..g.2[0].clone() });
    let (_, batch) = witnessed(&g, &[1, 2]);
    let w2 = witness_of(&batch, UnitId(2));
    assert!(matches!(w2.decision, IngressDecision::NoProposal { command: Some("cancel_orders") }));
    assert_eq!(w2.proposal, Some(ProposalId(99)));
    // No mover at all: entry says so and every roster unit is NoProposal.
    let mut h = f.clone();
    h.2[0].command = CoreCommand::CancelOrders { unit: UNIT };
    let (_, batch) = witnessed(&h, &[1]);
    assert_eq!(batch.entry, BatchEntry::NoMoverProposals);
    assert!(matches!(witness_of(&batch, UNIT).decision, IngressDecision::NoProposal { command: Some("cancel_orders") }));
    // Reposition not permitted: positioning never ran, no per-unit claims.
    let mut k = f.clone();
    k.0.deviations.retain(|d| *d != PermittedDeviation::Reposition);
    let (_, batch) = witnessed(&k, &[1]);
    assert_eq!(batch.entry, BatchEntry::RepositionNotPermitted);
    assert!(batch.witnesses.is_empty() && batch.roster == vec![UNIT]);
}

#[test]
fn witness_identity_follows_the_actual_proposal_and_never_a_stale_or_wrong_unit() {
    let f = leased_release_ingress_fixture();
    let (_, first) = witnessed(&f, &[1]);
    let mut g = f.clone();
    g.2[0].owner = ControllerId(2000);
    g.2[0].epoch = 9;
    g.2[0].id = ProposalId(77);
    g.1.tick = Tick(2565);
    g.3.tick = g.1.tick;
    let (_, second) = witnessed(&g, &[1]);
    let (a, b) = (witness_of(&first, UNIT), witness_of(&second, UNIT));
    assert_eq!((a.owner, a.epoch, a.tick), (Some(ControllerId(1030)), Some(2), Tick(2550)));
    assert_eq!((b.owner, b.epoch, b.tick, b.proposal), (Some(ControllerId(2000)), Some(9), Tick(2565), Some(ProposalId(77))));
    // A revised mission carries the new key; the old batch is untouched.
    let mut h = f.clone();
    h.0.revision += 1;
    h.2[0].mission = Some(h.0.key());
    let (_, third) = witnessed(&h, &[1]);
    assert_ne!(witness_of(&third, UNIT).mission, a.mission);
    assert_eq!(first.mission, f.0.key());
    // A roster unit that no proposal names never inherits another unit's facts.
    let (_, batch) = witnessed(&f, &[1, 5]);
    let other = witness_of(&batch, UnitId(5));
    assert!(other.owner.is_none() && other.epoch.is_none() && other.route.is_none());
}

fn scenarios() -> Vec<(&'static str, Fixture)> {
    let base = leased_release_ingress_fixture();
    let mut over = base.clone();
    wall(&mut over.1, 15, 26..29);
    let mut far = base.clone();
    wall(&mut far.1, 15, 50..52);
    let mut bodies = base.clone();
    bodies.3.lanes.push(wide_lane(&base));
    let mut inside = base.clone();
    inside.1.units[0].position = Point2::new(800., 768.);
    let mut raid = base.clone();
    raid.0.kind = MissionKind::Raid;
    vec![("accepted", base), ("over cap", over), ("far gap", far), ("no candidate", bodies), ("ineligible", inside), ("raid", raid)]
}

#[test]
fn capture_does_not_change_commands_reports_cohorts_or_guards() {
    for (name, f) in scenarios() {
        let mut off = CombatPositioner::default();
        let mut on = CombatPositioner::default();
        on.configure_ingress_witnesses(true, BTreeSet::from([UNIT, UnitId(2)]));
        let (c_off, r_off) = run(&mut off, &f);
        let (c_on, r_on) = run(&mut on, &f);
        assert!(c_off == c_on, "{name}: commands");
        assert_eq!(
            serde_json::to_string(&r_off).unwrap(),
            serde_json::to_string(&r_on).unwrap(),
            "{name}: report"
        );
        assert_eq!(off.navigation_guards().keys().collect::<Vec<_>>(), on.navigation_guards().keys().collect::<Vec<_>>(), "{name}");
        assert_eq!(
            off.navigation_guards().get(&UNIT).map(|g| g.prequalified_transit.is_some()),
            on.navigation_guards().get(&UNIT).map(|g| g.prequalified_transit.is_some()),
            "{name}: proof"
        );
        // A second cadence from the same state, so retained cohorts are compared too.
        let mut next = f.clone();
        next.1.tick = Tick(f.1.tick.0 + 15);
        next.3.tick = next.1.tick;
        next.2[0].id = ProposalId(36);
        let (c_off, _) = run(&mut off, &next);
        let (c_on, _) = run(&mut on, &next);
        assert!(c_off == c_on, "{name}: second cadence");
        assert!(off.take_ingress_witnesses().is_none(), "{name}: off yields nothing");
        assert!(on.take_ingress_witnesses().is_some(), "{name}");
        // The legacy report never carries witnesses, even when capture is on.
        assert!(!serde_json::to_string(&r_on).unwrap().contains("witness"), "{name}");
    }
}

#[test]
fn capture_preserves_ingress_continuation_after_the_capsule_exit() {
    let f = leased_release_ingress_fixture();
    let mut results = vec![];
    for capture in [false, true] {
        let mut p = CombatPositioner::default();
        if capture {
            p.configure_ingress_witnesses(true, BTreeSet::from([UNIT]));
        }
        let (_, report) = run(&mut p, &f);
        let first = report.unwrap().travel_waypoints.iter().find(|(u, _)| *u == UNIT).unwrap().1;
        let mut g = f.clone();
        g.1.units[0].position = first;
        g.1.tick = Tick(2565);
        g.3.tick = g.1.tick;
        g.2[0].id = ProposalId(36);
        let (commands, report) = run(&mut p, &g);
        results.push((commands, report.unwrap().release_ingress.len()));
    }
    assert!(results[0].0 == results[1].0, "continued commands differ with capture on");
    assert_eq!(results[0].1, results[1].1);
    assert!(results[1].1 > 0, "the cohort must still continue the ingress with capture on");
}

#[test]
fn disabling_capture_discards_the_pending_batch() {
    let f = leased_release_ingress_fixture();
    let mut p = CombatPositioner::default();
    p.configure_ingress_witnesses(true, BTreeSet::new());
    run(&mut p, &f);
    p.configure_ingress_witnesses(false, BTreeSet::from([UNIT]));
    assert!(p.take_ingress_witnesses().is_none());
    run(&mut p, &f);
    assert!(p.take_ingress_witnesses().is_none());
}

#[test]
fn batches_are_bounded_and_count_what_they_drop() {
    let f = leased_release_ingress_fixture();
    let roster: Vec<u64> = (1..=300).collect();
    let (_, batch) = witnessed(&f, &roster);
    assert_eq!(batch.witnesses.len(), MAX_WITNESSES);
    assert_eq!(batch.dropped as usize, 300 - MAX_WITNESSES);
    assert!(batch.roster.len() <= MAX_WITNESSES);
    // The mover sorts first, so truncation does not hide the subject unit.
    assert!(batch.witnesses.iter().any(|w| w.unit == UNIT));
    assert!(serde_json::to_string(&batch).unwrap().len() < 128 * 1024);
    let mut many = f.clone();
    many.0.constraints = (0..20)
        .map(|i| HardConstraint::StayWithin { region: Region { center: Point2::new(i as f32, 0.), radius: 1e6 } })
        .collect();
    let (_, batch) = witnessed(&many, &[1]);
    let auth = &witness_of(&batch, UNIT).parent_authority;
    assert!(auth.stay_within.len() <= MAX_STAY_WITHIN && auth.stay_within_truncated);
}

#[test]
fn ingress_planner_still_has_exactly_one_route_query_call_site() {
    let source = include_str!("factory_release_ingress.rs");
    let constrained = source.matches(".route_with_constraints(").count()
        + source.matches(".route_with_constraints_and_start_connectors(").count()
        + source.matches(".route_with_constraints_and_start_connector_fallbacks(").count();
    assert_eq!(constrained, 1, "ingress has one guarded query, including the bounded connector API");
    assert_eq!(source.matches("route_search(").count(), 0);
    for unguarded in [".route(", ".route_with_obstacles(", ".route_candidates("] {
        assert_eq!(source.matches(unguarded).count(), 0, "no alternative unconstrained query: {unguarded}");
    }
}

#[test]
fn config_flag_defaults_off_and_is_omitted_from_the_wire() {
    let value = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(value.get("ingress_witness_capture").is_none());
    let on = BotConfig { ingress_witness_capture: true, ..Default::default() };
    assert_eq!(serde_json::to_value(on).unwrap()["ingress_witness_capture"], true);
}
