//! Explicit parent authority for changing the same withdrawal's destination.
//! This permission is separate from survivor release and never changes membership.
use super::refuge_intake::RefugeEvaluation;
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RefugeHysteresis {
    pub switch_margin: f32,
    pub min_dwell_ticks: u64,
    pub max_switches: u8,
}
impl Default for RefugeHysteresis {
    fn default() -> Self {
        Self {
            switch_margin: 48.,
            min_dwell_ticks: 180,
            max_switches: 3,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct RefugeDestinationAuthorization {
    pub id: AuthorizationId,
    pub parent: ControllerId,
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub support: UnitId,
    pub arrival: Region,
    pub observed_at: Tick,
    pub expires: Tick,
}
#[derive(Clone, Debug)]
pub struct RefugeDestinationReceipt {
    pub authorization: AuthorizationId,
    pub before: MissionOrder,
    pub after: MissionOrder,
    pub ack: OrderAck,
    pub support: UnitId,
    pub resets: Vec<(UnitId, OwnershipToken)>,
}
/// One bounded immutable witness of the evaluation actually consumed by an
/// accepted parent revision. It is historical evidence, never a fresh proposal.
#[derive(Clone, Debug)]
pub struct AcknowledgedRefugeEvaluation {
    pub after: MissionKey,
    pub authorization: AuthorizationId,
    pub support: UnitId,
    pub evaluation: RefugeEvaluation,
}
impl AcknowledgedRefugeEvaluation {
    pub fn readiness(&self) -> &[crate::armed_refuge::ReadinessFact] {
        &self.evaluation.readiness
    }
    pub fn catalog_sha256(&self) -> &str {
        &self.evaluation.table.catalog_sha256
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefugeDestinationRefusal {
    Invalid,
    Stale,
    Replay,
    Hysteresis,
    Busy,
    Authority,
    MissionRejected,
}

pub struct RefugeDestinationState {
    config: RefugeHysteresis,
    selected: Option<(UnitId, Region, Tick)>,
    selected_stations: Option<Vec<FormationStation>>,
    switches: u8,
    mission: Option<MissionId>,
    spent: BTreeSet<AuthorizationId>,
    pending: BTreeMap<UnitId, OwnershipToken>,
    acknowledged: Option<AcknowledgedRefugeEvaluation>,
}
impl RefugeDestinationState {
    pub fn new(config: RefugeHysteresis) -> Result<Self, RefugeDestinationRefusal> {
        if !config.switch_margin.is_finite()
            || config.switch_margin < 0.
            || config.min_dwell_ticks == 0
            || config.max_switches == 0
            || config.max_switches > 32
        {
            return Err(RefugeDestinationRefusal::Invalid);
        }
        Ok(Self {
            config,
            selected: None,
            selected_stations: None,
            switches: 0,
            mission: None,
            spent: BTreeSet::new(),
            pending: BTreeMap::new(),
            acknowledged: None,
        })
    }
    pub fn apply(
        &mut self,
        book: &mut MissionBook,
        evaluation: &RefugeEvaluation,
        authorization: RefugeDestinationAuthorization,
        roster: &Roster,
        now: Tick,
    ) -> Result<RefugeDestinationReceipt, RefugeDestinationRefusal> {
        self.apply_inner(book, evaluation, authorization, roster, now, None)
    }
    pub fn apply_settled(
        &mut self,
        book: &mut MissionBook,
        evaluation: &RefugeEvaluation,
        authorization: RefugeDestinationAuthorization,
        roster: &Roster,
        snapshot: &ActorSnapshot,
    ) -> Result<RefugeDestinationReceipt, RefugeDestinationRefusal> {
        self.apply_inner(
            book,
            evaluation,
            authorization,
            roster,
            snapshot.tick,
            Some(snapshot),
        )
    }
    fn apply_inner(
        &mut self,
        book: &mut MissionBook,
        evaluation: &RefugeEvaluation,
        authorization: RefugeDestinationAuthorization,
        roster: &Roster,
        now: Tick,
        settled: Option<&ActorSnapshot>,
    ) -> Result<RefugeDestinationReceipt, RefugeDestinationRefusal> {
        use RefugeDestinationRefusal as R;
        let a = &authorization;
        if self.spent.contains(&a.id) {
            return Err(R::Replay);
        }
        if !self.pending.is_empty() {
            return Err(R::Busy);
        }
        let before = book
            .active()
            .filter(|_| !book.state().terminal())
            .ok_or(R::Authority)?
            .clone();
        let request = &evaluation.request;
        let assessment = &evaluation.assessment;
        if a.id.0 == 0
            || self.spent.len() >= 256
            || before.kind != MissionKind::Withdraw
            || !(matches!(before.success, SuccessCondition::Reach { .. })
                || settled.is_some()
                    && matches!(before.success, SuccessCondition::SettleFormation { .. }))
            || a.parent != before.parent
            || a.mission != before.key()
            || a.roster_revision != before.roster_revision
            || request.mission != before.key()
            || assessment.mission != before.key()
            || request.roster_revision != before.roster_revision
            || assessment.roster_revision != before.roster_revision
        {
            return Err(R::Authority);
        }
        if a.observed_at != now
            || request.observed_at != now
            || assessment.observed_at != now
            || a.expires <= now
            || a.expires
                > request
                    .evidence_expires
                    .min(assessment.evidence_expires)
                    .min(before.deadline)
                    .min(before.expires)
        {
            return Err(R::Stale);
        }
        if let SuccessCondition::SettleFormation {stations,..}=&before.success {
            if request.withdrawing!=stations.iter().map(|p|p.unit).collect::<Vec<_>>()
                || settled.is_none_or(|s|!crate::brains::refuge_formation::named_bodies_unchanged(s,stations)) {
                return Err(R::Authority);
            }
        }
        let index = assessment.recommended.ok_or(R::Invalid)?;
        let site = request.sites.get(index).ok_or(R::Invalid)?;
        let candidate = assessment.candidates.get(index).ok_or(R::Invalid)?;
        if site.support != a.support
            || site.arrival != a.arrival
            || candidate.support != a.support
            || candidate.failure.is_some()
            || candidate.margin.is_none_or(|m| !m.is_finite() || m < 0.)
            || site.route != crate::armed_refuge::RefugeRoute::KnownClear
            || !a.arrival.valid()
            || a.arrival.radius <= 0.
            || a.arrival.center.distance(before.region.center) + a.arrival.radius
                > before.region.radius + 0.01
            || request.withdrawing.is_empty()
            || request.withdrawing.len() > 128
            || !request.withdrawing.windows(2).all(|w| w[0] < w[1])
            || request
                .withdrawing
                .iter()
                .any(|id| roster.role(*id) != Some(UnitRole::Combat))
        {
            return Err(R::Invalid);
        }
        let settled_stations = if let Some(snapshot) = settled {
            let mut stations = site
                .stations
                .iter()
                .map(|p| {
                    snapshot
                        .own(p.unit)
                        .map(|unit| FormationStation {
                            unit: p.unit,
                            definition: unit.definition.clone(),
                            radius: p.radius,
                            position: p.position,
                        })
                        .ok_or(R::Invalid)
                })
                .collect::<Result<Vec<_>, _>>()?;
            stations.sort_by_key(|p| p.unit);
            if !crate::brains::refuge_formation::targets_clear(snapshot, &stations) {
                return Err(R::Invalid);
            }
            Some(stations)
        } else {
            None
        };
        let station_match = |site: &crate::armed_refuge::RefugeSite| {
            self.selected_stations.as_ref().is_none_or(|old| {
                old.len() == site.stations.len()
                    && old.iter().all(|a|site.stations.iter().any(|b| {
                        a.unit == b.unit && a.position == b.position && a.radius == b.radius
                    }))
            })
        };
        let same_mission = self.mission == Some(before.id);
        if same_mission {
            if let Some((support, arrival, last_switch)) = self.selected {
                if support == a.support
                    && arrival == a.arrival
                    && self.selected_stations == settled_stations
                {
                    return Err(R::Hysteresis);
                }
                if self.switches >= self.config.max_switches {
                    return Err(R::Hysteresis);
                }
                let current = request.sites.iter().enumerate().find_map(|(i, s)| {
                    (s.support == support && s.arrival == arrival && station_match(s))
                        .then(|| assessment.candidates.get(i))
                        .flatten()
                        .filter(|c| c.failure.is_none())
                        .and_then(|c| c.margin)
                });
                if let Some(margin) = current {
                    if now.0 < last_switch.0.saturating_add(self.config.min_dwell_ticks)
                        || candidate.margin.unwrap() < margin + self.config.switch_margin
                    {
                        return Err(R::Hysteresis);
                    }
                }
            }
        }
        let resets = request
            .withdrawing
            .iter()
            .map(|id| roster.token(*id).map(|t| (*id, t)).ok_or(R::Authority))
            .collect::<Result<Vec<_>, _>>()?;
        let mut after = before.clone();
        after.revision = before.revision.checked_add(1).ok_or(R::Invalid)?;
        after.rally = a.arrival.center;
        after.success = if let Some(stations) = settled_stations.as_ref() {
            SuccessCondition::SettleFormation {
                region: a.arrival,
                stations: stations.clone(),
                spacing: request.spacing,
                tolerance: crate::brains::refuge_formation::STATION_TOLERANCE,
                max_speed: crate::brains::refuge_formation::MAX_SETTLE_SPEED,
            }
        } else {
            SuccessCondition::Reach { region: a.arrival }
        };
        after.validate(now).map_err(|_| R::Invalid)?;
        // The mission book is the authority. No selected state or replay record
        // changes unless this exact order was actually accepted.
        let ack = book.apply(after.clone(), now);
        if ack.result != AckResult::Accepted
            || ack.proposed != after.key()
            || ack.active_revision != Some(after.revision)
        {
            return Err(R::MissionRejected);
        }
        self.switches = if same_mission {
            self.switches + u8::from(self.selected.is_some())
        } else {
            0
        };
        self.mission = Some(after.id);
        self.selected = Some((a.support, a.arrival, now));
        self.selected_stations = settled_stations;
        self.spent.insert(a.id);
        self.pending = resets.iter().copied().collect();
        self.acknowledged = Some(AcknowledgedRefugeEvaluation {
            after: after.key(), authorization: a.id, support: a.support,
            evaluation: evaluation.clone(),
        });
        Ok(RefugeDestinationReceipt {
            authorization: a.id,
            before,
            after,
            ack,
            support: a.support,
            resets,
        })
    }
    pub fn acknowledged_evaluation(&self) -> Option<&AcknowledgedRefugeEvaluation> {
        self.acknowledged.as_ref()
    }
    pub fn pending_resets(&self) -> &BTreeMap<UnitId, OwnershipToken> {
        &self.pending
    }
    /// Host calls only after both correlated movement-cancel and fire-clear
    /// commands are ACKed under this exact unchanged token. Failed resets stay gated.
    pub(crate) fn reset_ready(
        &mut self,
        unit: UnitId,
        token: OwnershipToken,
    ) -> Result<(), RefugeDestinationRefusal> {
        if self.pending.get(&unit) != Some(&token) {
            return Err(RefugeDestinationRefusal::Authority);
        }
        self.pending.remove(&unit);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_hysteresis_is_refused_and_defaults_are_finite() {
        assert!(
            RefugeDestinationState::new(RefugeHysteresis {
                switch_margin: f32::NAN,
                ..Default::default()
            })
            .is_err()
        );
        assert!(RefugeDestinationState::new(Default::default()).is_ok());
    }
    fn fixture(
        tick: u64,
        support: u64,
        margin: f32,
    ) -> (
        MissionBook,
        RefugeEvaluation,
        RefugeDestinationAuthorization,
        Roster,
    ) {
        use crate::armed_refuge::*;
        let mut order = MissionOrder::new(
            MissionId(8),
            1,
            MissionKind::Withdraw,
            Tick(0),
            Tick(1000),
            Region {
                center: Point2::new(500., 500.),
                radius: 700.,
            },
        );
        order.success = SuccessCondition::Reach {
            region: Region {
                center: Point2::new(100., 100.),
                radius: 20.,
            },
        };
        let mut book = MissionBook::default();
        assert_eq!(
            book.apply(order.clone(), Tick(tick)).result,
            AckResult::Accepted
        );
        let arrival = Region {
            center: Point2::new(600. + support as f32, 600.),
            radius: 30.,
        };
        let request = RefugeRequest {
            mission: order.key(),
            roster_revision: order.roster_revision,
            observed_at: Tick(tick),
            evidence_expires: Tick(tick + 30),
            withdrawing: vec![UnitId(1)],
            spacing: 32.,
            sites: vec![RefugeSite {
                support: UnitId(support),
                arrival,
                entry: arrival.center,
                stations: vec![RefugeStation {
                    unit: UnitId(1),
                    position: arrival.center,
                    radius: 5.,
                }],
                route: RefugeRoute::KnownClear,
            }],
        };
        let assessment = ArmedRefugeAssessment {
            mission: order.key(),
            roster_revision: order.roster_revision,
            observed_at: Tick(tick),
            evidence_expires: Tick(tick + 30),
            candidates: vec![RefugeCandidate {
                support: UnitId(support),
                failure: None,
                margin: Some(margin),
            }],
            recommended: Some(0),
            no_useful_support: None,
            exposure_unknown: true,
        };
        let auth = RefugeDestinationAuthorization {
            id: AuthorizationId(tick + 1),
            parent: order.parent,
            mission: order.key(),
            roster_revision: order.roster_revision,
            support: UnitId(support),
            arrival,
            observed_at: Tick(tick),
            expires: Tick(tick + 20),
        };
        let mut roster = Roster::default();
        roster
            .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
            .unwrap();
        (
            book,
            RefugeEvaluation::destination_fixture(request, assessment),
            auth,
            roster,
        )
    }
    #[test]
    fn actual_ack_moves_rally_and_reach_together_but_never_claims_arrival() {
        let (mut book, e, a, r) = fixture(10, 50, 100.);
        let mut state = RefugeDestinationState::new(Default::default()).unwrap();
        let receipt = state.apply(&mut book, &e, a.clone(), &r, Tick(10)).unwrap();
        assert_eq!(receipt.ack.result, AckResult::Accepted);
        assert_eq!(book.active().unwrap().rally, a.arrival.center);
        assert_eq!(
            book.active().unwrap().success,
            SuccessCondition::Reach { region: a.arrival }
        );
        assert_eq!(book.state(), MissionStatus::Accepted);
        assert_eq!(
            receipt.resets,
            vec![(UnitId(1), r.token(UnitId(1)).unwrap())]
        );
        assert!(state.apply(&mut book, &e, a, &r, Tick(10)).is_err());
    }
    #[test]
    fn consumed_assessment_is_bound_only_to_actual_accepted_revision() {
        let (mut book,mut e,a,r)=fixture(10,50,100.);
        let mut state=RefugeDestinationState::new(Default::default()).unwrap();
        let mut invalid=a.clone();invalid.support=UnitId(999);
        assert!(state.apply(&mut book,&e,invalid,&r,Tick(10)).is_err());
        assert!(state.acknowledged_evaluation().is_none());
        let receipt=state.apply(&mut book,&e,a.clone(),&r,Tick(10)).unwrap();
        let old_request=e.request.clone();let old_assessment=e.assessment.clone();
        e.request.observed_at=Tick(11);e.assessment.recommended=None;
        let saved=state.acknowledged_evaluation().unwrap();
        assert_eq!(saved.after,receipt.after.key());assert_eq!(saved.authorization,a.id);assert_eq!(saved.support,a.support);
        assert_eq!(saved.evaluation.request,old_request);assert_eq!(saved.evaluation.assessment,old_assessment);
        assert!(state.apply(&mut book,&e,a,&r,Tick(11)).is_err());
        assert_eq!(state.acknowledged_evaluation().unwrap().after,receipt.after.key());
        assert_eq!(state.acknowledged_evaluation().unwrap().evaluation.request,old_request);
    }
    #[test]
    fn changed_parent_cohort_expiry_or_goal_is_refused_before_book_mutation() {
        for change in 0..4 {
            let (mut book, mut e, mut a, r) = fixture(10, 50, 100.);
            let before = book.active().cloned();
            match change {
                0 => a.parent = ControllerId(99),
                1 => e.request.withdrawing.push(UnitId(2)),
                2 => a.expires = Tick(10),
                _ => a.arrival.center.x += 1.,
            }
            let mut state = RefugeDestinationState::new(Default::default()).unwrap();
            assert!(state.apply(&mut book, &e, a, &r, Tick(10)).is_err());
            assert_eq!(book.active(), before.as_ref());
        }
    }
    #[test]
    fn fresh_current_margin_dwell_invalid_current_and_switch_cap_control_relocation() {
        let (mut book, first, a, r) = fixture(10, 50, 100.);
        let mut state = RefugeDestinationState::new(RefugeHysteresis {
            max_switches: 1,
            ..Default::default()
        })
        .unwrap();
        state.apply(&mut book, &first, a, &r, Tick(10)).unwrap();
        state
            .reset_ready(UnitId(1), r.token(UnitId(1)).unwrap())
            .unwrap();
        let (_, mut challenge, mut a, _) = fixture(20, 51, 160.);
        challenge.request.sites.push(first.request.sites[0].clone());
        challenge
            .assessment
            .candidates
            .push(first.assessment.candidates[0].clone());
        let rebase = |e: &mut RefugeEvaluation,
                      a: &mut RefugeDestinationAuthorization,
                      tick: u64,
                      book: &MissionBook| {
            e.request.mission = book.active().unwrap().key();
            e.assessment.mission = e.request.mission;
            e.request.observed_at = Tick(tick);
            e.assessment.observed_at = Tick(tick);
            e.request.evidence_expires = Tick(tick + 30);
            e.assessment.evidence_expires = Tick(tick + 30);
            a.id = AuthorizationId(tick + 1);
            a.mission = e.request.mission;
            a.observed_at = Tick(tick);
            a.expires = Tick(tick + 20);
        };
        rebase(&mut challenge, &mut a, 20, &book);
        assert!(matches!(
            state.apply(&mut book, &challenge, a.clone(), &r, Tick(20)),
            Err(RefugeDestinationRefusal::Hysteresis)
        ));
        rebase(&mut challenge, &mut a, 200, &book);
        challenge.assessment.candidates[0].margin = Some(130.);
        assert!(matches!(
            state.apply(&mut book, &challenge, a.clone(), &r, Tick(200)),
            Err(RefugeDestinationRefusal::Hysteresis)
        ));
        challenge.assessment.candidates[1].failure =
            Some(crate::armed_refuge::NoUsefulSupport::ReadinessUnknown);
        rebase(&mut challenge, &mut a, 21, &book);
        state.apply(&mut book, &challenge, a, &r, Tick(21)).unwrap();
        state
            .reset_ready(UnitId(1), r.token(UnitId(1)).unwrap())
            .unwrap();
        let (_, mut third, mut a, _) = fixture(22, 52, 500.);
        rebase(&mut third, &mut a, 22, &book);
        assert!(matches!(
            state.apply(&mut book, &third, a, &r, Tick(22)),
            Err(RefugeDestinationRefusal::Hysteresis)
        ));
    }
}
