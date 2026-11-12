use super::*;

fn unit(id: u64) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "mobile".into(),
        position: Point2::new(1., 1.),
        health: 10.,
        max_health: 10.,
        active: true,
        role: UnitRole::Combat,
        range: 10.,
        speed: 1.,
    }
}
fn assert_current_lookup(snapshot: &ActorSnapshot) {
    for id in [0, 1, 3, 7, 8, 17, 99, u64::MAX] {
        let expected = snapshot.units.iter().find(|u| u.id == UnitId(id));
        let actual = snapshot.own(UnitId(id));
        assert_eq!(actual, expected, "lookup for {id}");
        if let (Some(actual), Some(expected)) = (actual, expected) {
            assert!(std::ptr::eq(actual, expected));
        }
    }
}
#[test]
fn sorted_and_arbitrarily_reordered_snapshots_resolve_the_same_current_unit() {
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(100., 100.));
    snapshot.units = [0, 1, 3, 7, 8, 17, 99, u64::MAX].map(unit).into();
    for _ in 0..snapshot.units.len() {
        assert_current_lookup(&snapshot);
        snapshot.units.rotate_left(1);
        assert_current_lookup(&snapshot);
        snapshot.units.reverse();
        assert_current_lookup(&snapshot);
    }
}
#[test]
fn lookup_tracks_public_vector_edits_and_does_not_change_snapshot_wire_data() {
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(100., 100.));
    assert_current_lookup(&snapshot);
    snapshot.units = [1, 7, 17].map(unit).into();
    let before = serde_json::to_vec(&snapshot).unwrap();
    assert_current_lookup(&snapshot);
    assert_eq!(serde_json::to_vec(&snapshot).unwrap(), before);
    snapshot.units[1].id = UnitId(3);
    snapshot.units.insert(0, unit(99));
    snapshot.units.push(unit(0));
    assert_current_lookup(&snapshot);
    snapshot.units.retain(|u| u.id != UnitId(17));
    snapshot.units.reverse();
    assert_current_lookup(&snapshot);
    let roundtrip: ActorSnapshot =
        serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
    assert_eq!(snapshot, roundtrip);
    assert_current_lookup(&roundtrip);
}
