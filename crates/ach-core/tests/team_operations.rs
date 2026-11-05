//! ACH-1099: deterministic Operations reserve allocation. A pure function over
//! root-prequalified (unit, recipient) pairs: it never queries a map, infers
//! hidden data or invents combat power, and it allocates indivisible units.
use ach_core::team::operations::{
    ReserveAllocation, ReserveCandidate, ReserveRequest, allocate_reserves,
};
use ach_core::{CoreError, MissionId, MissionKey, PlatoonId, Tick, UnitId};

fn mission(id: u64) -> MissionKey {
    MissionKey {
        id: MissionId(id),
        revision: 1,
    }
}

fn request(platoon: u64, priority: u8, issued: u64, shortfall: f64) -> ReserveRequest {
    ReserveRequest {
        platoon: PlatoonId(platoon),
        mission: mission(100 + platoon),
        priority,
        issued: Tick(issued),
        shortfall,
    }
}

fn candidate(unit: u64, platoon: u64, value: f64, eta: f64) -> ReserveCandidate {
    ReserveCandidate {
        unit: UnitId(unit),
        platoon: PlatoonId(platoon),
        value,
        eta_seconds: eta,
    }
}

fn units(allocations: &[ReserveAllocation]) -> Vec<(u64, u64)> {
    allocations
        .iter()
        .map(|a| (a.platoon.0, a.unit.0))
        .collect()
}

/// Every ordering of `items` (Heap's algorithm), so determinism is checked
/// against all input permutations of a small case, not a hand-picked few.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    fn heap<T: Clone>(k: usize, work: &mut Vec<T>, out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(work.clone());
            return;
        }
        for i in 0..k {
            heap(k - 1, work, out);
            let swap = if k.is_multiple_of(2) { i } else { 0 };
            work.swap(swap, k - 1);
        }
    }
    let mut out = Vec::new();
    heap(items.len(), &mut items.to_vec(), &mut out);
    out
}

// ---- empty and partial cases ----------------------------------------------

#[test]
fn no_requests_and_no_candidates_succeed_with_an_empty_allocation() {
    assert_eq!(allocate_reserves(&[], &[]), Ok(vec![]));
    assert_eq!(
        allocate_reserves(&[request(1, 5, 10, 100.0)], &[]),
        Ok(vec![])
    );
}

#[test]
fn a_candidate_for_a_platoon_with_no_request_is_an_unknown_recipient() {
    assert_eq!(
        allocate_reserves(&[], &[candidate(1, 1, 50.0, 1.0)]),
        Err(CoreError::Missing)
    );
    assert_eq!(
        allocate_reserves(&[request(1, 5, 10, 100.0)], &[candidate(1, 2, 50.0, 1.0)]),
        Err(CoreError::Missing)
    );
}

#[test]
fn an_insufficient_reserve_allocates_everything_qualified_and_leaves_the_residual_to_the_caller() {
    let requests = [request(1, 5, 10, 500.0)];
    let candidates = [candidate(1, 1, 100.0, 1.0), candidate(2, 1, 150.0, 2.0)];
    let out = allocate_reserves(&requests, &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1), (1, 2)]);
    let credited: f64 = out.iter().map(|a| a.credited_value).sum();
    assert_eq!(credited, 250.0);
    assert!(credited < requests[0].shortfall);
}

#[test]
fn a_request_without_a_route_qualified_pair_gets_nothing_and_cannot_use_another_recipients_pairs() {
    let requests = [request(1, 9, 10, 100.0), request(2, 1, 10, 100.0)];
    let candidates = [candidate(7, 2, 100.0, 1.0)];
    let out = allocate_reserves(&requests, &candidates).unwrap();
    assert_eq!(units(&out), [(2, 7)]);
}

// ---- ordering and tie-breaks ------------------------------------------------

#[test]
fn higher_priority_wins_a_contested_unit_regardless_of_input_order() {
    let candidates = [candidate(1, 1, 100.0, 1.0), candidate(1, 2, 100.0, 5.0)];
    let low_first = [request(1, 3, 10, 100.0), request(2, 8, 10, 100.0)];
    let high_first = [request(2, 8, 10, 100.0), request(1, 3, 10, 100.0)];
    for requests in [low_first, high_first] {
        let out = allocate_reserves(&requests, &candidates).unwrap();
        assert_eq!(units(&out), [(2, 1)], "priority 8 beats priority 3");
    }
}

#[test]
fn equal_priority_is_decided_by_earlier_issue_then_platoon_id() {
    let candidates = [candidate(1, 1, 100.0, 1.0), candidate(1, 2, 100.0, 1.0)];
    let earlier = allocate_reserves(
        &[request(1, 5, 20, 100.0), request(2, 5, 10, 100.0)],
        &candidates,
    )
    .unwrap();
    assert_eq!(units(&earlier), [(2, 1)], "issued tick 10 beats 20");
    let same_tick = allocate_reserves(
        &[request(2, 5, 10, 100.0), request(1, 5, 10, 100.0)],
        &candidates,
    )
    .unwrap();
    assert_eq!(
        units(&same_tick),
        [(1, 1)],
        "lower PlatoonId breaks the tie"
    );
}

#[test]
fn within_a_request_candidates_are_taken_by_eta_then_unit_id() {
    let requests = [request(1, 5, 10, 250.0)];
    let candidates = [
        candidate(9, 1, 100.0, 2.0),
        candidate(4, 1, 100.0, 7.0),
        candidate(6, 1, 100.0, 2.0),
        candidate(2, 1, 100.0, 3.0),
    ];
    let out = allocate_reserves(&requests, &candidates).unwrap();
    // ETA 2.0 twice (units 6 then 9), then ETA 3.0 (unit 2): 300 >= 250 stops there.
    assert_eq!(units(&out), [(1, 6), (1, 9), (1, 2)]);
}

#[test]
fn output_is_identical_for_every_permutation_of_requests_and_candidates() {
    let requests = [
        request(1, 5, 10, 150.0),
        request(2, 5, 10, 150.0),
        request(3, 9, 30, 100.0),
    ];
    let candidates = [
        candidate(1, 1, 100.0, 1.0),
        candidate(1, 2, 100.0, 1.0),
        candidate(1, 3, 100.0, 4.0),
        candidate(2, 1, 100.0, 2.0),
        candidate(2, 3, 100.0, 2.0),
        candidate(3, 2, 100.0, 3.0),
    ];
    let expected = allocate_reserves(&requests, &candidates).unwrap();
    assert!(!expected.is_empty());
    for r in permutations(&requests) {
        for c in permutations(&candidates) {
            assert_eq!(allocate_reserves(&r, &c).unwrap(), expected);
        }
    }
}

// ---- one unit, one recipient; indivisible overshoot ------------------------

#[test]
fn a_unit_is_allocated_at_most_once_across_the_whole_output() {
    let requests = [request(1, 9, 10, 200.0), request(2, 5, 10, 200.0)];
    let candidates = [
        candidate(1, 1, 100.0, 1.0),
        candidate(2, 1, 100.0, 2.0),
        candidate(1, 2, 100.0, 1.0),
        candidate(2, 2, 100.0, 2.0),
        candidate(3, 2, 100.0, 3.0),
    ];
    let out = allocate_reserves(&requests, &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1), (1, 2), (2, 3)]);
    let mut seen: Vec<u64> = out.iter().map(|a| a.unit.0).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), out.len());
}

#[test]
fn units_are_indivisible_so_the_last_one_may_overshoot_the_shortfall() {
    let candidates = [candidate(1, 1, 6.0, 1.0), candidate(2, 1, 6.0, 2.0)];
    let out = allocate_reserves(&[request(1, 5, 10, 10.0)], &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1), (1, 2)]);
    assert_eq!(
        out[1].credited_value, 6.0,
        "credit is the whole unit, not clipped"
    );
    let single = allocate_reserves(&[request(1, 5, 10, 5.0)], &candidates).unwrap();
    assert_eq!(units(&single), [(1, 1)]);
    assert_eq!(single[0].credited_value, 6.0);
}

#[test]
fn allocation_stops_exactly_when_the_shortfall_is_met() {
    let candidates = [candidate(1, 1, 10.0, 1.0), candidate(2, 1, 10.0, 2.0)];
    let out = allocate_reserves(&[request(1, 5, 10, 10.0)], &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1)]);
}

#[test]
fn allocations_carry_the_recipient_and_mission_of_their_request() {
    let requests = [request(4, 5, 10, 10.0)];
    let out = allocate_reserves(&requests, &[candidate(1, 4, 10.0, 1.0)]).unwrap();
    assert_eq!(
        out,
        vec![ReserveAllocation {
            platoon: PlatoonId(4),
            mission: requests[0].mission,
            unit: UnitId(1),
            credited_value: 10.0,
        }]
    );
}

#[test]
fn a_lower_priority_recipient_gets_the_remainder_after_a_higher_one_is_satisfied() {
    let requests = [request(1, 9, 10, 100.0), request(2, 1, 10, 100.0)];
    let candidates = [
        candidate(1, 1, 100.0, 1.0),
        candidate(1, 2, 100.0, 1.0),
        candidate(2, 2, 100.0, 9.0),
    ];
    let out = allocate_reserves(&requests, &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1), (2, 2)]);
}

// ---- validation -------------------------------------------------------------

#[test]
fn malformed_ids_and_numbers_are_invalid_input_with_no_allocation() {
    let good_request = request(1, 5, 10, 100.0);
    let good_candidate = candidate(1, 1, 100.0, 1.0);
    let bad_requests = [
        ReserveRequest {
            platoon: PlatoonId(0),
            ..good_request.clone()
        },
        ReserveRequest {
            mission: MissionKey {
                id: MissionId(0),
                revision: 1,
            },
            ..good_request.clone()
        },
        ReserveRequest {
            mission: MissionKey {
                id: MissionId(7),
                revision: 0,
            },
            ..good_request.clone()
        },
        request(1, 5, 10, 0.0),
        request(1, 5, 10, -1.0),
        request(1, 5, 10, f64::NAN),
        request(1, 5, 10, f64::INFINITY),
    ];
    for bad in bad_requests {
        assert_eq!(
            allocate_reserves(
                std::slice::from_ref(&bad),
                std::slice::from_ref(&good_candidate)
            ),
            Err(CoreError::InvalidInput),
            "{bad:?}"
        );
    }
    let bad_candidates = [
        candidate(0, 1, 100.0, 1.0),
        candidate(1, 0, 100.0, 1.0),
        candidate(1, 1, 0.0, 1.0),
        candidate(1, 1, -5.0, 1.0),
        candidate(1, 1, f64::NAN, 1.0),
        candidate(1, 1, f64::INFINITY, 1.0),
        candidate(1, 1, 100.0, -1.0),
        candidate(1, 1, 100.0, -0.0),
        candidate(1, 1, 100.0, f64::NAN),
        candidate(1, 1, 100.0, f64::INFINITY),
    ];
    for bad in bad_candidates {
        assert_eq!(
            allocate_reserves(
                std::slice::from_ref(&good_request),
                std::slice::from_ref(&bad)
            ),
            Err(CoreError::InvalidInput),
            "{bad:?}"
        );
    }
}

#[test]
fn zero_eta_is_valid_and_sorts_first() {
    let candidates = [candidate(2, 1, 10.0, 0.5), candidate(1, 1, 10.0, 0.0)];
    let out = allocate_reserves(&[request(1, 5, 10, 10.0)], &candidates).unwrap();
    assert_eq!(units(&out), [(1, 1)]);
}

#[test]
fn duplicate_request_platoons_or_mission_keys_are_rejected() {
    let candidates = [candidate(1, 1, 100.0, 1.0)];
    let same_platoon = ReserveRequest {
        mission: mission(500),
        ..request(1, 5, 10, 100.0)
    };
    assert_eq!(
        allocate_reserves(&[request(1, 5, 10, 100.0), same_platoon], &candidates),
        Err(CoreError::Duplicate)
    );
    let same_mission = ReserveRequest {
        mission: mission(101),
        ..request(2, 5, 10, 100.0)
    };
    assert_eq!(
        allocate_reserves(&[request(1, 5, 10, 100.0), same_mission], &candidates),
        Err(CoreError::Duplicate)
    );
}

#[test]
fn a_duplicate_candidate_pair_is_rejected_even_when_identical() {
    let requests = [request(1, 5, 10, 100.0)];
    let one = candidate(1, 1, 100.0, 1.0);
    assert_eq!(
        allocate_reserves(&requests, &[one.clone(), one.clone()]),
        Err(CoreError::Duplicate)
    );
    let slower = candidate(1, 1, 100.0, 9.0);
    assert_eq!(
        allocate_reserves(&requests, &[one, slower]),
        Err(CoreError::Duplicate)
    );
}

#[test]
fn one_unit_with_different_values_for_different_recipients_conflicts() {
    let requests = [request(1, 5, 10, 100.0), request(2, 5, 10, 100.0)];
    assert_eq!(
        allocate_reserves(
            &requests,
            &[candidate(1, 1, 100.0, 1.0), candidate(1, 2, 120.0, 1.0)]
        ),
        Err(CoreError::ConflictingRevision)
    );
    // The same value for the same unit under two recipients is legitimate.
    assert!(
        allocate_reserves(
            &requests,
            &[candidate(1, 1, 100.0, 1.0), candidate(1, 2, 100.0, 5.0)]
        )
        .is_ok()
    );
}

#[test]
fn error_precedence_is_invalid_then_duplicate_then_missing_then_conflict() {
    let requests = [request(1, 5, 10, 100.0)];
    // invalid value + duplicate pair + unknown recipient: invalid input wins.
    assert_eq!(
        allocate_reserves(
            &requests,
            &[
                candidate(1, 1, f64::NAN, 1.0),
                candidate(1, 1, 100.0, 1.0),
                candidate(2, 9, 100.0, 1.0)
            ]
        ),
        Err(CoreError::InvalidInput)
    );
    // duplicate pair + unknown recipient: duplicate wins.
    assert_eq!(
        allocate_reserves(
            &requests,
            &[
                candidate(1, 1, 100.0, 1.0),
                candidate(1, 1, 100.0, 2.0),
                candidate(2, 9, 100.0, 1.0)
            ]
        ),
        Err(CoreError::Duplicate)
    );
    // unknown recipient + conflicting unit values: missing wins.
    let two = [request(1, 5, 10, 100.0), request(2, 5, 10, 100.0)];
    assert_eq!(
        allocate_reserves(
            &two,
            &[
                candidate(1, 1, 100.0, 1.0),
                candidate(1, 2, 120.0, 1.0),
                candidate(3, 9, 100.0, 1.0)
            ]
        ),
        Err(CoreError::Missing)
    );
}

#[test]
fn an_invalid_later_entry_rejects_the_whole_call_with_no_partial_result() {
    let requests = [request(1, 9, 10, 100.0), request(2, 1, 10, 100.0)];
    let candidates = [
        candidate(1, 1, 100.0, 1.0),
        candidate(2, 2, 100.0, 1.0),
        candidate(3, 2, f64::NAN, 1.0),
    ];
    assert_eq!(
        allocate_reserves(&requests, &candidates),
        Err(CoreError::InvalidInput)
    );
}

// ---- purity and serialization ----------------------------------------------

#[test]
fn inputs_are_unchanged_and_repeated_calls_agree() {
    let requests = [request(2, 5, 10, 150.0), request(1, 9, 10, 100.0)];
    let candidates = [
        candidate(5, 2, 100.0, 3.0),
        candidate(1, 1, 100.0, 2.0),
        candidate(2, 2, 100.0, 1.0),
    ];
    let (r, c) = (requests.clone(), candidates.clone());
    let first = allocate_reserves(&requests, &candidates).unwrap();
    assert_eq!(first, allocate_reserves(&requests, &candidates).unwrap());
    assert_eq!(requests, r);
    assert_eq!(candidates, c);
}

#[test]
fn the_three_records_round_trip_and_reject_unknown_fields() {
    let r = request(1, 5, 10, 100.0);
    let c = candidate(1, 1, 100.0, 1.0);
    let a = allocate_reserves(std::slice::from_ref(&r), std::slice::from_ref(&c))
        .unwrap()
        .remove(0);
    for value in [
        serde_json::to_value(&r).unwrap(),
        serde_json::to_value(&c).unwrap(),
        serde_json::to_value(&a).unwrap(),
    ] {
        let mut extra = value.clone();
        extra["surprise"] = serde_json::json!(1);
        match value {
            _ if value.get("shortfall").is_some() => {
                assert_eq!(serde_json::from_value::<ReserveRequest>(value).unwrap(), r);
                assert!(serde_json::from_value::<ReserveRequest>(extra).is_err());
            }
            _ if value.get("eta_seconds").is_some() => {
                assert_eq!(
                    serde_json::from_value::<ReserveCandidate>(value).unwrap(),
                    c
                );
                assert!(serde_json::from_value::<ReserveCandidate>(extra).is_err());
            }
            _ => {
                assert_eq!(
                    serde_json::from_value::<ReserveAllocation>(value).unwrap(),
                    a
                );
                assert!(serde_json::from_value::<ReserveAllocation>(extra).is_err());
            }
        }
    }
}
