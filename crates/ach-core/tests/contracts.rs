use ach_core::*;

fn order(revision: u32) -> MissionOrder {
    MissionOrder::new(
        MissionId(1),
        revision,
        MissionKind::Hold,
        Tick(0),
        Tick(90),
        Region {
            center: Point2::new(100.0, 100.0),
            radius: 60.0,
        },
    )
}

#[test]
fn stale_duplicate_and_rejected_revision() {
    let mut book = MissionBook::default();
    assert_eq!(book.apply(order(1), Tick(0)).result, AckResult::Accepted);
    assert_eq!(book.apply(order(1), Tick(1)).result, AckResult::Duplicate);
    let mut conflict = order(1);
    conflict.priority = 9;
    assert_eq!(
        book.apply(conflict, Tick(1)).result,
        AckResult::Rejected(CoreError::ConflictingRevision)
    );
    assert_eq!(book.apply(order(2), Tick(2)).active_revision, Some(2));
    assert_eq!(
        book.apply(order(1), Tick(2)).result,
        AckResult::Rejected(CoreError::StaleRevision)
    );
    let mut bad = order(3);
    bad.expires = Tick(0);
    assert!(matches!(
        book.apply(bad, Tick(2)).result,
        AckResult::Rejected(_)
    ));
    assert_eq!(book.active().unwrap().revision, 2);
    assert_eq!(
        book.report(MissionReport::status(order(1).key(), MissionStatus::Active)),
        Err(CoreError::StaleRevision)
    );
    assert!(
        book.report(MissionReport::status(order(2).key(), MissionStatus::Active))
            .is_ok()
    );
}

#[test]
fn expiry_and_terminal_revision_cannot_reactivate() {
    let mut book = MissionBook::default();
    book.apply(order(1), Tick(0));
    assert!(!book.expire(Tick(89)));
    assert!(book.expire(Tick(90)));
    assert_eq!(book.state(), MissionStatus::Canceled);
    assert!(matches!(
        book.apply(order(1), Tick(91)).result,
        AckResult::Rejected(_)
    ));
    assert!(
        book.report(MissionReport::status(order(1).key(), MissionStatus::Active))
            .is_err()
    );
}

#[test]
fn objections_are_deduplicated_by_revision_and_blocker() {
    let mut book = MissionBook::default();
    book.apply(order(1), Tick(0));
    let mut report = MissionReport::status(order(1).key(), MissionStatus::AtRisk);
    report.blocker = Some(Blocker::InsufficientForce);
    assert!(book.note_objection(&report));
    assert!(!book.note_objection(&report));
    book.apply(order(2), Tick(1));
    report.mission = order(2).key();
    assert!(book.note_objection(&report));
}

#[test]
fn schema_and_condition_roundtrip() {
    let a = order(1);
    let b: MissionOrder = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(a, b);
    let mut bad = a;
    bad.schema_version = 2;
    assert_eq!(bad.validate(Tick(0)), Err(CoreError::UnsupportedSchema));
}

#[test]
fn forged_authority_and_unsupported_constraints_preserve_prior_revision() {
    for bad in 0..5 {
        let mut book = MissionBook::default();
        book.apply(order(1), Tick(0));
        let mut o = order(2);
        match bad {
            0 => o.parent = ControllerId(999),
            1 => o.recipient = ControllerId(999),
            2 => o.target = Some(UnitId(999)),
            3 => o
                .constraints
                .push(HardConstraint::Preserve { unit: UnitId(1) }),
            _ => {
                o.success = SuccessCondition::Reach {
                    region: Region {
                        center: Point2::new(f32::NAN, 0.0),
                        radius: 1.0,
                    },
                }
            }
        }
        assert!(
            matches!(book.apply(o, Tick(1)).result, AckResult::Rejected(_)),
            "case {bad}"
        );
        assert_eq!(book.active().unwrap().revision, 1);
    }
}

#[test]
fn revision_closes_the_previous_mission_and_delay_needs_explicit_authority() {
    let mut book = MissionBook::default();
    book.apply(order(1), Tick(0));
    book.apply(order(2), Tick(1));
    assert_eq!(book.closures().len(), 1);
    assert_eq!(book.closures()[0].reason, TerminalReason::Superseded);
    assert_eq!(book.closures()[0].mission, order(1).key());
    let mut delay = order(3);
    delay.kind = MissionKind::Delay;
    assert_eq!(
        book.apply(delay.clone(), Tick(2)).result,
        AckResult::Rejected(CoreError::AuthorityViolation)
    );
    delay.intent = Doctrine::Sacrifice;
    delay.max_expected_loss_metal = 100.0;
    assert_eq!(book.apply(delay, Tick(2)).result, AckResult::Accepted);
}
