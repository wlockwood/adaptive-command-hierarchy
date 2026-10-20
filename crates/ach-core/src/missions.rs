use crate::*;
#[derive(Default)]
pub struct MissionBook {
    order: Option<MissionOrder>,
    status: MissionStatus,
    objection: Option<(MissionKey, Option<Blocker>)>,
    legal_targets: std::collections::BTreeMap<UnitId, Point2>,
    closures: Vec<MissionClosure>,
}
impl MissionBook {
    pub fn set_legal_targets(&mut self, s: &ActorSnapshot) {
        self.legal_targets = s.current_contacts().map(|c| (c.id, c.position)).collect();
    }
    pub fn closures(&self) -> &[MissionClosure] {
        &self.closures
    }
    pub fn reason(&self) -> Option<TerminalReason> {
        self.closures
            .last()
            .filter(|c| self.active().is_some_and(|o| o.key() == c.mission))
            .map(|c| c.reason)
    }
    pub fn active(&self) -> Option<&MissionOrder> {
        self.order.as_ref()
    }
    pub fn state(&self) -> MissionStatus {
        self.status
    }
    pub fn apply(&mut self, order: MissionOrder, now: Tick) -> OrderAck {
        let proposed = order.key();
        let result = (|| {
            if order.parent != ControllerId(2) || order.recipient != ControllerId(10) {
                return Err(CoreError::AuthorityViolation);
            }
            if order.target.is_some_and(|id| {
                self.legal_targets
                    .get(&id)
                    .is_none_or(|p| !order.region.contains(*p))
            }) {
                return Err(CoreError::InvalidTarget);
            }
            if let Some(active) = &self.order {
                if active.id == order.id {
                    if order.revision < active.revision {
                        return Err(CoreError::StaleRevision);
                    }
                    if self.status.terminal() {
                        return Err(CoreError::TerminalMission);
                    }
                    if order.revision == active.revision {
                        return if *active == order {
                            Ok(AckResult::Duplicate)
                        } else {
                            Err(CoreError::ConflictingRevision)
                        };
                    }
                } else {
                    return Err(CoreError::ConflictingRevision);
                }
            }
            order.validate(now)?;
            if let Some(previous) = &self.order {
                self.closures.push(MissionClosure {
                    mission: previous.key(),
                    status: MissionStatus::Canceled,
                    reason: TerminalReason::Superseded,
                });
            }
            self.order = Some(order);
            self.status = MissionStatus::Accepted;
            self.objection = None;
            Ok(AckResult::Accepted)
        })()
        .unwrap_or_else(AckResult::Rejected);
        OrderAck {
            proposed,
            active_revision: self.order.as_ref().map(|o| o.revision),
            result,
        }
    }
    pub fn report(&mut self, report: MissionReport) -> Result<(), CoreError> {
        if self.order.as_ref().map(MissionOrder::key) != Some(report.mission) {
            return Err(CoreError::StaleRevision);
        }
        if self.status.terminal() {
            return Err(CoreError::TerminalMission);
        }
        if !report.progress.is_finite() || !(0.0..=1.0).contains(&report.progress) {
            return Err(CoreError::InvalidInput);
        }
        if matches!(
            report.status,
            MissionStatus::Proposed | MissionStatus::Accepted
        ) {
            return Err(CoreError::InvalidInput);
        }
        self.status = report.status;
        if report.status.terminal() {
            self.closures.push(MissionClosure {
                mission: report.mission,
                status: report.status,
                reason: report.terminal_reason.unwrap_or(
                    if report.status == MissionStatus::Completed {
                        TerminalReason::ObjectiveMet
                    } else {
                        TerminalReason::EvidenceUnavailable
                    },
                ),
            });
        }
        Ok(())
    }
    pub fn expire(&mut self, now: Tick) -> bool {
        if !self.status.terminal() && self.order.as_ref().is_some_and(|o| now >= o.expires) {
            self.status = MissionStatus::Canceled;
            self.closures.push(MissionClosure {
                mission: self.order.as_ref().expect("present").key(),
                status: self.status,
                reason: TerminalReason::Expired,
            });
            true
        } else {
            false
        }
    }
    pub fn note_objection(&mut self, report: &MissionReport) -> bool {
        let key = (report.mission, report.blocker);
        if self.order.as_ref().map(MissionOrder::key) != Some(report.mission)
            || self.objection == Some(key)
        {
            false
        } else {
            self.objection = Some(key);
            true
        }
    }
}
