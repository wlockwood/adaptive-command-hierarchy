//! ACH-1138: actor-legal metal-node knowledge. Pure; no World. The module is
//! included by path so this test compiles before and after root exports it.
#![allow(dead_code)]
#[path = "../src/opening/expansion_knowledge.rs"]
mod expansion_knowledge;

use ach_core::terrain::PublicMetalNode;
use ach_core::{Contact, Point2, Tick, UnitId, Visibility};
use expansion_knowledge::*;

fn node(x: f32, z: f32, y: f32) -> PublicMetalNode {
    PublicMetalNode {
        x,
        y: 0.,
        z,
        yield_value: y,
    }
}
fn nodes() -> Vec<PublicMetalNode> {
    vec![
        node(1000., 0., 2.),   // 0 near
        node(2000., 0., 3.),   // 1 mid, richer
        node(2000., 400., 3.), // 2 mid, same distance class as 1 but farther
        node(4000., 0., 2.),   // 3 far
        node(500., 0., 0.),    // 4 zero yield
    ]
}
fn ledger() -> ExpansionLedger {
    ExpansionLedger::new(&nodes(), ExpansionConfig::default()).unwrap()
}
fn contact(x: f32, z: f32, vis: Visibility, age: f32, err: f32) -> Contact {
    Contact {
        id: UnitId(900),
        position: Point2::new(x, z),
        identity: None,
        health_fraction: None,
        visibility: vis,
        age_seconds: age,
        position_error: err,
    }
}
fn clear_all(_: NodeKey) -> HostChecks {
    HostChecks::clear()
}
fn see(l: &mut ExpansionLedger, key: u16, t: u64) {
    assert_eq!(
        l.apply(
            Tick(t),
            SiteEvidence::vacant(NodeKey(key), Tick(t), Some(UnitId(1)), true, true)
        ),
        EvidenceOutcome::Applied
    );
}
fn keys(v: &[SiteOffer]) -> Vec<u16> {
    v.iter().map(|o| o.node.0).collect()
}

#[test]
fn absence_of_contacts_is_not_vacancy() {
    let mut l = ledger();
    let o = Point2::new(0., 0.);
    // Nothing observed: nothing offered, whatever the host says.
    assert!(l.offers(Tick(100), o, &clear_all).is_empty());
    assert_eq!(
        l.decide(NodeKey(0), Tick(100), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::NoFreshVacancy)
    );
    // A sweep that does not cover the footprint proves nothing, even with an
    // empty contact list; sight 1000 does not reach node 1 or 3.
    let n = l.observe_sight_sweep(
        Tick(100),
        UnitId(1),
        Point2::new(0., 0.),
        1000.,
        &[],
        &|_, _| true,
    );
    assert_eq!(n, 1, "only zero-yield node 4 (500 away) is wholly in sight");
    // Node 0: footprint 64 + distance 1000 exceeds sight 1000.
    assert_eq!(l.knowledge(NodeKey(0), Tick(100)), Some(SiteKnowledge::Unknown));
    assert!(l.offers(Tick(100), o, &clear_all).is_empty());
}

#[test]
fn confirmed_sight_makes_an_offer_but_blocked_los_does_not() {
    let mut l = ledger();
    let me = Point2::new(0., 0.);
    // Terrain blocks LOS to node 0 and node 1 is out of sight range.
    let n = l.observe_sight_sweep(Tick(10), UnitId(1), me, 1200., &[], &|_, _| false);
    assert_eq!(n, 0);
    assert!(l.offers(Tick(10), me, &clear_all).is_empty());
    let n = l.observe_sight_sweep(Tick(10), UnitId(1), me, 1200., &[], &|_, _| true);
    // nodes 0 and 4 (zero yield) are in sight; only 0 is offerable.
    assert_eq!(n, 2);
    let offers = l.offers(Tick(10), me, &clear_all);
    assert_eq!(keys(&offers), vec![0]);
    assert_eq!(offers[0].observed, Tick(10));
    assert_eq!(offers[0].expires, Tick(10 + 600));
    assert_eq!(
        l.decide(NodeKey(4), Tick(10), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::ZeroYield)
    );
    // Vacancy claims without both confirmations are ignored.
    for (fv, tc) in [(false, true), (true, false), (false, false)] {
        let mut l = ledger();
        assert_eq!(
            l.apply(Tick(5), SiteEvidence::vacant(NodeKey(0), Tick(5), None, fv, tc)),
            EvidenceOutcome::Ignored(IgnoreReason::VacancyNotConfirmed)
        );
        assert_eq!(l.knowledge(NodeKey(0), Tick(5)), Some(SiteKnowledge::Unknown));
    }
}

#[test]
fn radar_sonar_ghost_remembered_can_block_but_never_prove_empty() {
    for vis in [
        Visibility::Radar,
        Visibility::Sonar,
        Visibility::Ghost,
        Visibility::Remembered,
    ] {
        let mut l = ledger();
        let c = [contact(1000., 20., vis, 0., 0.)];
        assert_eq!(l.ingest_contacts(Tick(50), &c), 1);
        assert!(matches!(
            l.knowledge(NodeKey(0), Tick(50)),
            Some(SiteKnowledge::ObservedOccupied { .. })
        ));
        assert_eq!(
            l.decide(NodeKey(0), Tick(50), HostChecks::clear()),
            OfferDecision::Withhold(WithholdReason::Occupied)
        );
    }
    // Radar blips that merely sit near a node while the footprint is seen
    // keep the node out of the vacant set (a contact is not proof of absence).
    let mut l = ledger();
    let c = [contact(1000., 20., Visibility::Radar, 0., 0.)];
    let n = l.observe_sight_sweep(
        Tick(50),
        UnitId(1),
        Point2::new(500., 0.),
        2000.,
        &c,
        &|_, _| true,
    );
    assert!(n >= 1, "other nodes in sight are still seen vacant");
    assert!(matches!(
        l.knowledge(NodeKey(0), Tick(50)),
        Some(SiteKnowledge::ObservedOccupied { .. })
    ));
    // Radar occupancy lasts only the shorter inferred TTL, then Unknown, which
    // is still not offerable.
    assert!(matches!(
        l.knowledge(NodeKey(0), Tick(50 + 899)),
        Some(SiteKnowledge::ObservedOccupied { .. })
    ));
    assert_eq!(
        l.knowledge(NodeKey(0), Tick(50 + 900)),
        Some(SiteKnowledge::Unknown)
    );
}

#[test]
fn contact_age_and_position_error_are_respected() {
    let mut l = ledger();
    // 10 s old contact -> observed 300 ticks before now.
    let c = [contact(1000., 0., Visibility::Remembered, 10., 0.)];
    l.ingest_contacts(Tick(1000), &c);
    match l.knowledge(NodeKey(0), Tick(1000)).unwrap() {
        SiteKnowledge::ObservedOccupied { observed, .. } => assert_eq!(observed, Tick(700)),
        k => panic!("{k:?}"),
    }
    // Position error widens coverage, capped, never narrower than the radius.
    let mut l = ledger();
    let c = [contact(1000., 200., Visibility::Radar, 0., 100.)];
    assert_eq!(l.ingest_contacts(Tick(10), &c), 1);
    let mut l = ledger();
    let c = [contact(1000., 200., Visibility::Radar, 0., 10.)];
    assert_eq!(l.ingest_contacts(Tick(10), &c), 0);
    // NaN contacts and NaN errors are handled without panic or corruption.
    let mut l = ledger();
    let c = [
        contact(f32::NAN, 0., Visibility::Radar, 0., 0.),
        contact(1000., 0., Visibility::Radar, f32::NAN, f32::NAN),
    ];
    assert_eq!(l.ingest_contacts(Tick(10), &c), 1);
}

#[test]
fn vacancy_goes_stale_and_old_or_future_evidence_is_ignored() {
    let mut l = ledger();
    see(&mut l, 0, 100);
    let o = Point2::new(0., 0.);
    assert_eq!(keys(&l.offers(Tick(699), o, &clear_all)), vec![0]);
    // Exactly at observed + ttl it is no longer fresh.
    assert!(l.offers(Tick(700), o, &clear_all).is_empty());
    assert_eq!(
        l.decide(NodeKey(0), Tick(700), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::NoFreshVacancy)
    );
    // Future-dated and unknown-node evidence are refused.
    assert_eq!(
        l.apply(Tick(100), SiteEvidence::vacant(NodeKey(1), Tick(101), None, true, true)),
        EvidenceOutcome::Ignored(IgnoreReason::FutureTick)
    );
    assert_eq!(
        l.apply(Tick(100), SiteEvidence::vacant(NodeKey(99), Tick(100), None, true, true)),
        EvidenceOutcome::Ignored(IgnoreReason::UnknownNode)
    );
    // An older or equal-tick vacancy never overturns newer/equal knowledge.
    let mut l = ledger();
    see(&mut l, 0, 100);
    assert_eq!(
        l.apply(Tick(200), SiteEvidence::vacant(NodeKey(0), Tick(90), None, true, true)),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
    assert_eq!(
        l.apply(Tick(200), SiteEvidence::vacant(NodeKey(0), Tick(100), None, true, true)),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
    // Occupied seen at the same tick wins over vacancy (conservative).
    assert_eq!(
        l.apply(Tick(200), SiteEvidence::occupied(NodeKey(0), Tick(100), Provenance::Sight)),
        EvidenceOutcome::Applied
    );
    assert!(l.offers(Tick(200), Point2::new(0., 0.), &clear_all).is_empty());
    // A stale occupied report cannot hide a newer vacancy.
    see(&mut l, 0, 300);
    assert_eq!(
        l.apply(Tick(310), SiteEvidence::occupied(NodeKey(0), Tick(250), Provenance::Radar)),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
    assert_eq!(keys(&l.offers(Tick(310), Point2::new(0., 0.), &clear_all)), vec![0]);
    // Newer confirmed sight overturns older occupancy (building destroyed).
    l.apply(Tick(320), SiteEvidence::occupied(NodeKey(0), Tick(320), Provenance::Sight));
    assert!(l.offers(Tick(320), Point2::new(0., 0.), &clear_all).is_empty());
    see(&mut l, 0, 330);
    assert_eq!(keys(&l.offers(Tick(330), Point2::new(0., 0.), &clear_all)), vec![0]);
}

#[test]
fn rejection_cooldown_escalates_is_coarse_and_needs_fresh_sight() {
    let mut l = ledger();
    see(&mut l, 0, 100);
    assert_eq!(
        l.apply(Tick(120), SiteEvidence::rejected(NodeKey(0), Tick(120))),
        EvidenceOutcome::Applied
    );
    // The earlier vacancy no longer counts.
    match l.knowledge(NodeKey(0), Tick(121)).unwrap() {
        SiteKnowledge::AttemptRejected {
            rejected,
            until,
            count,
        } => {
            assert_eq!((rejected, until, count), (Tick(120), Tick(1020), 1));
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(
        l.decide(NodeKey(0), Tick(500), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::RejectedCooldown)
    );
    // Vacancy that predates the rejection cannot revive the site.
    assert_eq!(
        l.apply(Tick(130), SiteEvidence::vacant(NodeKey(0), Tick(110), None, true, true)),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
    // After the cooldown ends the node is Unknown, not vacant.
    assert_eq!(
        l.knowledge(NodeKey(0), Tick(1020)),
        Some(SiteKnowledge::Unknown)
    );
    assert!(l.offers(Tick(1020), Point2::new(0., 0.), &clear_all).is_empty());
    // Fresh sight after the rejection is held but gated by the cooldown...
    see(&mut l, 0, 900);
    assert!(l.offers(Tick(900), Point2::new(0., 0.), &clear_all).is_empty());
    // ...and becomes offerable once the cooldown ends (still within its TTL).
    assert_eq!(keys(&l.offers(Tick(1020), Point2::new(0., 0.), &clear_all)), vec![0]);
    // Repeat rejections double up to the cap.
    let mut l = ledger();
    let mut t = 0u64;
    let mut spans = vec![];
    for _ in 0..8 {
        l.apply(Tick(t), SiteEvidence::rejected(NodeKey(0), Tick(t)));
        let Some(SiteKnowledge::AttemptRejected { until, .. }) = l.knowledge(NodeKey(0), Tick(t))
        else {
            panic!()
        };
        spans.push(until.0 - t);
        t = until.0; // retry as soon as the cooldown ends
    }
    assert_eq!(spans, vec![900, 1800, 3600, 7200, 7200, 7200, 7200, 7200]);
    // A long quiet period resets the escalation.
    let q = t + 7200 + 7200 + 1;
    l.apply(Tick(q), SiteEvidence::rejected(NodeKey(0), Tick(q)));
    let Some(SiteKnowledge::AttemptRejected { count, until, .. }) =
        l.knowledge(NodeKey(0), Tick(q))
    else {
        panic!()
    };
    assert_eq!((count, until.0 - q), (1, 900));
    // Out-of-order rejection is ignored.
    assert_eq!(
        l.apply(Tick(q + 10), SiteEvidence::rejected(NodeKey(0), Tick(q - 5))),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
}

#[test]
fn rejection_carries_no_identity_and_does_not_mark_occupied() {
    // The only record of a rejection is its tick/cooldown; the public view has
    // no provenance or identity field, and it is distinct from Occupied.
    let mut l = ledger();
    l.apply(Tick(10), SiteEvidence::rejected(NodeKey(1), Tick(10)));
    let k = l.knowledge(NodeKey(1), Tick(11)).unwrap();
    assert!(matches!(k, SiteKnowledge::AttemptRejected { .. }));
    assert!(!matches!(k, SiteKnowledge::ObservedOccupied { .. }));
    // A rejected node can later be positively seen vacant and re-offered.
    see(&mut l, 1, 20);
    assert_eq!(
        l.decide(NodeKey(1), Tick(20), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::RejectedCooldown)
    );
    see(&mut l, 1, 850);
    assert!(matches!(
        l.decide(NodeKey(1), Tick(910), HostChecks::clear()),
        OfferDecision::Offer { .. }
    ));
}

#[test]
fn ownership_and_loss() {
    let mut l = ledger();
    see(&mut l, 0, 10);
    l.apply(Tick(20), SiteEvidence::own(NodeKey(0), Tick(20)));
    assert_eq!(
        l.knowledge(NodeKey(0), Tick(5000)),
        Some(SiteKnowledge::OwnedBySelf { since: Tick(20) }),
        "ownership does not expire"
    );
    assert_eq!(
        l.decide(NodeKey(0), Tick(30), HostChecks::clear()),
        OfferDecision::Withhold(WithholdReason::OwnedBySelf)
    );
    // Sensor claims cannot disturb an owned site.
    for ev in [
        SiteEvidence::vacant(NodeKey(0), Tick(40), None, true, true),
        SiteEvidence::occupied(NodeKey(0), Tick(40), Provenance::Sight),
        SiteEvidence::rejected(NodeKey(0), Tick(40)),
    ] {
        assert_eq!(l.apply(Tick(40), ev), EvidenceOutcome::Ignored(IgnoreReason::OwnedBySelf));
    }
    // Loss of the structure returns to Unknown (not vacant, not occupied).
    assert_eq!(
        l.apply(Tick(100), SiteEvidence::own_lost(NodeKey(0), Tick(100))),
        EvidenceOutcome::Applied
    );
    assert_eq!(l.knowledge(NodeKey(0), Tick(101)), Some(SiteKnowledge::Unknown));
    assert!(l.offers(Tick(101), Point2::new(0., 0.), &clear_all).is_empty());
    // Loss without ownership, or older than ownership, does nothing.
    assert_eq!(
        l.apply(Tick(110), SiteEvidence::own_lost(NodeKey(0), Tick(110))),
        EvidenceOutcome::Ignored(IgnoreReason::Stale)
    );
    // After loss it must be re-observed before it is offered again.
    see(&mut l, 0, 150);
    assert_eq!(keys(&l.offers(Tick(150), Point2::new(0., 0.), &clear_all)), vec![0]);
    // Owning clears a pending rejection cooldown.
    let mut l = ledger();
    l.apply(Tick(1), SiteEvidence::rejected(NodeKey(2), Tick(1)));
    l.apply(Tick(2), SiteEvidence::own(NodeKey(2), Tick(2)));
    assert!(matches!(
        l.knowledge(NodeKey(2), Tick(3)),
        Some(SiteKnowledge::OwnedBySelf { .. })
    ));
}

#[test]
fn host_checks_gate_a_fresh_vacancy_in_documented_order() {
    let mut l = ledger();
    see(&mut l, 0, 10);
    let d = |c| l.decide(NodeKey(0), Tick(20), c);
    let ok = HostChecks::clear();
    assert!(matches!(d(ok), OfferDecision::Offer { .. }));
    assert_eq!(
        d(HostChecks {
            contact_conflict: true,
            route_safe: false,
            exposure_acceptable: false
        }),
        OfferDecision::Withhold(WithholdReason::ContactConflict)
    );
    assert_eq!(
        d(HostChecks {
            route_safe: false,
            exposure_acceptable: false,
            ..ok
        }),
        OfferDecision::Withhold(WithholdReason::UnsafeRoute)
    );
    assert_eq!(
        d(HostChecks {
            exposure_acceptable: false,
            ..ok
        }),
        OfferDecision::Withhold(WithholdReason::ExposureTooHigh)
    );
    // The default HostChecks is fail-closed.
    assert!(matches!(
        d(HostChecks::default()),
        OfferDecision::Withhold(WithholdReason::UnsafeRoute)
    ));
    // Per-node host facts feed `offers`.
    let mut l = ledger();
    see(&mut l, 0, 10);
    see(&mut l, 1, 10);
    let o = Point2::new(0., 0.);
    let only1 = |k: NodeKey| HostChecks {
        route_safe: k.0 == 1,
        ..HostChecks::clear()
    };
    assert_eq!(keys(&l.offers(Tick(20), o, &only1)), vec![1]);
}

#[test]
fn offers_have_deterministic_order() {
    let mut l = ledger();
    for k in [3u16, 2, 1, 0] {
        see(&mut l, k, 10);
    }
    let from_origin = |p| l.offers(Tick(20), p, &clear_all);
    assert_eq!(keys(&from_origin(Point2::new(0., 0.))), vec![0, 1, 2, 3]);
    assert_eq!(keys(&from_origin(Point2::new(4200., 0.))), vec![3, 1, 2, 0]);
    // Equal distance: higher yield first, then lower key.
    let tie = vec![node(100., 0., 2.), node(-100., 0., 5.), node(0., 100., 2.), node(0., -100., 5.)];
    let mut t = ExpansionLedger::new(&tie, ExpansionConfig::default()).unwrap();
    for k in (0..4u16).rev() {
        assert_eq!(
            t.apply(Tick(5), SiteEvidence::vacant(NodeKey(k), Tick(5), None, true, true)),
            EvidenceOutcome::Applied
        );
    }
    assert_eq!(
        keys(&t.offers(Tick(6), Point2::new(0., 0.), &clear_all)),
        vec![1, 3, 0, 2]
    );
    // Repeated calls are stable.
    assert_eq!(
        t.offers(Tick(6), Point2::new(0., 0.), &clear_all),
        t.offers(Tick(6), Point2::new(0., 0.), &clear_all)
    );
}

#[test]
fn paired_hidden_worlds_with_identical_actor_evidence_agree() {
    // Two hidden worlds differ only in occupancy the actor cannot see. The
    // ledger takes no world input, so identical actor evidence (incl. identical
    // sight sweeps that saw nothing, and a coarse rejection) must give
    // identical state and offers, regardless of evidence arrival order for
    // different nodes.
    let run = |reversed: bool| {
        let mut l = ledger();
        let mut evs = vec![
            SiteEvidence::vacant(NodeKey(0), Tick(10), Some(UnitId(1)), true, true),
            SiteEvidence::rejected(NodeKey(1), Tick(12)),
            SiteEvidence::occupied(NodeKey(2), Tick(14), Provenance::Radar),
            SiteEvidence::vacant(NodeKey(3), Tick(16), Some(UnitId(2)), true, true),
        ];
        if reversed {
            evs.reverse();
        }
        for e in evs {
            l.apply(Tick(20), e);
        }
        l.observe_sight_sweep(
            Tick(20),
            UnitId(1),
            Point2::new(0., 0.),
            1500.,
            &[],
            &|_, _| true,
        );
        l.expire(Tick(20));
        l
    };
    let (a, b) = (run(false), run(true));
    assert_eq!(a, b);
    let o = Point2::new(0., 0.);
    assert_eq!(a.offers(Tick(25), o, &clear_all), b.offers(Tick(25), o, &clear_all));
    // The unseen far node 3 was reported vacant by confirmed sight only.
    let unseen = ledger();
    assert!(unseen.offers(Tick(25), o, &clear_all).is_empty());
}

#[test]
fn state_is_bounded_and_invalid_input_is_rejected() {
    let l = ledger();
    let size = std::mem::size_of_val(&l);
    let mut l = l;
    let n = l.len();
    for t in 1..20_000u64 {
        let k = NodeKey((t % n as u64) as u16);
        match t % 5 {
            0 => {
                l.apply(Tick(t), SiteEvidence::vacant(k, Tick(t), None, true, true));
            }
            1 => {
                l.apply(Tick(t), SiteEvidence::rejected(k, Tick(t)));
            }
            2 => {
                l.apply(Tick(t), SiteEvidence::occupied(k, Tick(t), Provenance::Radar));
            }
            3 => {
                l.apply(Tick(t), SiteEvidence::own(k, Tick(t)));
            }
            _ => {
                l.apply(Tick(t), SiteEvidence::own_lost(k, Tick(t)));
            }
        }
        if t % 997 == 0 {
            l.expire(Tick(t));
        }
    }
    assert_eq!(l.len(), n);
    assert_eq!(std::mem::size_of_val(&l), size);
    // Counts are saturated: even with constant rejection, cooldown <= cap.
    let mut l = ledger();
    for t in 0..10_000u64 {
        l.apply(Tick(t), SiteEvidence::rejected(NodeKey(0), Tick(t)));
    }
    let Some(SiteKnowledge::AttemptRejected { count, until, .. }) =
        l.knowledge(NodeKey(0), Tick(9_999))
    else {
        panic!()
    };
    assert!(count <= 32);
    assert!(until.0 - 9_999 <= 7200);
    // Contact floods are truncated.
    let many: Vec<_> = (0..5_000)
        .map(|_| contact(1000., 0., Visibility::Radar, 0., 0.))
        .collect();
    let mut l = ledger();
    l.ingest_contacts(Tick(1), &many);
    // Over-large and non-finite node lists, and bad configs, are refused.
    let big: Vec<_> = (0..=MAX_EXPANSION_NODES).map(|i| node(i as f32, 0., 1.)).collect();
    assert_eq!(
        ExpansionLedger::new(&big, ExpansionConfig::default()).unwrap_err(),
        ExpansionError::TooManyNodes
    );
    assert_eq!(
        ExpansionLedger::new(&[node(f32::NAN, 0., 1.)], ExpansionConfig::default()).unwrap_err(),
        ExpansionError::InvalidNode
    );
    for bad in [
        ExpansionConfig { vacant_ttl: 0, ..Default::default() },
        ExpansionConfig { max_rejection_cooldown: 1, ..Default::default() },
        ExpansionConfig { contact_radius: f32::NAN, ..Default::default() },
    ] {
        assert_eq!(
            ExpansionLedger::new(&nodes(), bad).unwrap_err(),
            ExpansionError::InvalidConfig
        );
    }
}

#[test]
fn expire_is_canonicalizing_and_does_not_change_answers() {
    let mut l = ledger();
    see(&mut l, 0, 10);
    l.apply(Tick(10), SiteEvidence::occupied(NodeKey(1), Tick(10), Provenance::Radar));
    l.apply(Tick(10), SiteEvidence::rejected(NodeKey(2), Tick(10)));
    let before: Vec<_> = l.keys().map(|k| l.knowledge(k, Tick(5000))).collect();
    let mut m = l.clone();
    m.expire(Tick(5000));
    let after: Vec<_> = m.keys().map(|k| m.knowledge(k, Tick(5000))).collect();
    assert_eq!(before, after);
    assert_ne!(l, m, "expired records were dropped");
}

#[test]
fn helpers() {
    let l = ledger();
    assert_eq!(l.key_near(Point2::new(1010., 5.), 50.), Some(NodeKey(0)));
    assert_eq!(l.key_near(Point2::new(1500., 5.), 50.), None);
    assert_eq!(l.key_near(Point2::new(f32::NAN, 0.), 50.), None);
    assert!(footprint_in_sight(Point2::new(0., 0.), 100., Point2::new(30., 0.), 70.));
    assert!(!footprint_in_sight(Point2::new(0., 0.), 100., Point2::new(31., 0.), 70.));
    assert!(!footprint_in_sight(Point2::new(0., 0.), f32::NAN, Point2::new(1., 0.), 1.));
}
