use ach_core::*;

fn order(recipient: u64) -> MissionOrder {
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Hold,
        Tick(0),
        Tick(100),
        Region {
            center: Point2::new(50.0, 50.0),
            radius: 40.0,
        },
    );
    order.recipient = ControllerId(recipient);
    order
}

#[test]
fn team_books_accept_only_their_own_recipient_without_changing_legacy_default() {
    let mut first = MissionBook::with_recipient(ControllerId(1024));
    let mut second = MissionBook::with_recipient(ControllerId(1025));
    let mut legacy = MissionBook::default();
    assert_eq!(
        first.apply(order(1024), Tick(0)).result,
        AckResult::Accepted
    );
    assert_eq!(
        second.apply(order(1024), Tick(0)).result,
        AckResult::Rejected(CoreError::AuthorityViolation)
    );
    assert_eq!(
        second.apply(order(1025), Tick(0)).result,
        AckResult::Accepted
    );
    assert_eq!(
        legacy.apply(order(1024), Tick(0)).result,
        AckResult::Rejected(CoreError::AuthorityViolation)
    );
    assert_eq!(legacy.apply(order(10), Tick(0)).result, AckResult::Accepted);
}

#[test]
fn recipient_configuration_never_grants_another_parent_authority() {
    let mut book = MissionBook::with_recipient(ControllerId(1024));
    let mut forged = order(1024);
    forged.parent = ControllerId(1025);
    assert_eq!(
        book.apply(forged, Tick(0)).result,
        AckResult::Rejected(CoreError::AuthorityViolation)
    );
    assert!(book.active().is_none());
}

#[test]
fn one_terminal_book_does_not_terminate_a_sibling() {
    let mut first = MissionBook::with_recipient(ControllerId(1024));
    let mut second = MissionBook::with_recipient(ControllerId(1025));
    let a = order(1024);
    let b = order(1025);
    first.apply(a.clone(), Tick(0));
    second.apply(b, Tick(0));
    let mut report = MissionReport::status(a.key(), MissionStatus::Completed);
    report.progress = 1.0;
    report.terminal_reason = Some(TerminalReason::ObjectiveMet);
    first.report(report).unwrap();
    assert_eq!(first.state(), MissionStatus::Completed);
    assert_eq!(second.state(), MissionStatus::Accepted);
    assert!(second.closures().is_empty());
}
