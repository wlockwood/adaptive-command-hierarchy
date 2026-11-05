//! ACH-1220: the opt-in route-execution capture through the real native runner. It must not change the episode, and
//! any row it records must be consistent with the selection, the native acceptance and the observed motion.
use ach_core::{platoon_policy::*, *};
use ach_minibar::route_execution::*;
use ach_minibar::{EpisodeConfig, PreparedEpisode};

fn fixture() -> EpisodeConfig {
    let mut c = EpisodeConfig {
        max_ticks: 200,
        ..Default::default()
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(200);
        bot.expires = Tick(230);
        bot.region.radius = 2000.0;
    }
    c.bots[0].mission = MissionKind::Raid;
    c.bots[0].platoon_policy = PlatoonPolicy::Learned;
    c.bots[0].platoon_model = Some(new_model(0).unwrap());
    c.bots[0].terrain_navigation = TerrainNavigation::Safer;
    c.bots[0].terrain_selection_capture = true;
    c
}

#[test]
fn capture_does_not_change_the_episode_and_default_runs_carry_no_trace() {
    let c = fixture();
    let p = PreparedEpisode::new(&c).unwrap();
    let plain = p.run_policy_episode(&c).unwrap();
    let traced = p.run_policy_episode_with_route_execution(&c).unwrap();
    assert!(plain.route_execution.is_none(), "default capture is off");
    assert_eq!(plain.summary, traced.summary);
    assert_eq!(plain.final_state_hash, traced.final_state_hash);
    assert_eq!(plain.objective_success_ticks, traced.objective_success_ticks);
    assert_eq!(plain.decisions, traced.decisions);
    assert_eq!(plain.route_selections, traced.route_selections);
    let trace = traced.route_execution.expect("the opt-in entry point records a trace");
    assert_eq!(trace.schema, EXECUTION_SCHEMA);
    assert_eq!(trace.selections_seen as usize, traced.route_selections.len());
    assert_eq!(
        trace.rows.len() as u64 + trace.dropped_rows,
        trace.selections_seen,
        "every selection is a row or a counted drop"
    );
}

#[test]
fn every_recorded_row_matches_its_selection_and_obeys_the_ack_and_motion_rules() {
    let c = fixture();
    let p = PreparedEpisode::new(&c).unwrap();
    let run = p.run_policy_episode_with_route_execution(&c).unwrap();
    let trace = run.route_execution.unwrap();
    println!("route rows: {} of {} selections", trace.rows.len(), run.route_selections.len());
    for (row, compact) in trace.rows.iter().zip(&run.route_selections) {
        let s = &compact.selection;
        assert_eq!((row.side, row.selection_id, row.unit), (compact.side, s.selection_id, s.unit));
        assert_eq!((row.owner, row.epoch, row.mission_id, row.mission_revision), (s.owner, s.epoch, s.mission_id, s.mission_revision));
        assert_eq!(row.navigator_proposal_id, s.proposal_id);
        match (&row.authorization, &compact.final_issued) {
            (OrderAuthorization::Issued { proposal_id, owner, epoch, .. }, Some(p)) => {
                assert_eq!((*proposal_id, *owner, *epoch), (p.id.0, p.owner.0, p.epoch));
            }
            (OrderAuthorization::NotIssued, None) => assert_eq!(row.native, NativeReceipt::NotApplicable),
            other => panic!("authorization disagrees with final_issued: {other:?}"),
        }
        // Motion is only ever credited after the engine accepted the order.
        if row.motion.first.is_some() {
            assert!(matches!(row.native, NativeReceipt::Accepted { .. }), "{row:?}");
        }
        assert!(row.motion.consecutive_pairs as usize <= row.motion.head.len() + row.motion.tail.len() + row.motion.omitted_samples as usize);
    }
}
