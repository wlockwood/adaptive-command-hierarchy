use crate::*;
#[derive(Default)]
pub struct OperationsController;
impl OperationsController {
    pub fn order(
        &mut self,
        c: &BotConfig,
        s: &ActorSnapshot,
        active: Option<&MissionOrder>,
        report: Option<&MissionReport>,
    ) -> Option<MissionOrder> {
        if active.is_none() {
            let mut o = MissionOrder::new(MissionId(1), 1, c.mission, s.tick, c.expires, c.region);
            o.intent = c.doctrine;
            o.deadline = c.deadline;
            o.target = c.target;
            if c.mission == MissionKind::Defend {
                o.success = SuccessCondition::ProtectUntil {
                    target: c.target?,
                    tick: c.deadline,
                };
            } else if c.mission == MissionKind::Raid && c.target.is_some() {
                o.success = SuccessCondition::Destroy { target: c.target? };
            } else if c.mission == MissionKind::Raid {
                o.success = SuccessCondition::Attrition {
                    region: c.region,
                    min_enemy_losses: 1,
                };
            } else if !matches!(c.mission, MissionKind::Withdraw) {
                o.success = SuccessCondition::OccupyUntil {
                    region: c.region,
                    tick: c.deadline,
                };
            }
            o.rally = c.rally;
            if c.mission == MissionKind::Withdraw {
                o.success = SuccessCondition::Reach {
                    region: Region {
                        center: c.rally,
                        radius: c.arrival_radius,
                    },
                };
            }
            if c.mission == MissionKind::Delay {
                o.max_expected_loss_metal = 10000.0;
            }
            return Some(o);
        }
        let old = active?;
        // Troop preservation does not authorize abandoning a protected asset.
        // Keep the defense mission active and report risk to the parent.
        if old.kind != MissionKind::Hold || report?.status != MissionStatus::AtRisk {
            return None;
        }
        let mut o = old.clone();
        o.revision += 1;
        o.issued = s.tick;
        if c.doctrine == Doctrine::Sacrifice {
            o.kind = MissionKind::Delay;
            o.max_expected_loss_metal = 10000.0;
            o.deviations
                .retain(|d| *d != PermittedDeviation::EmergencyRetreat);
        } else {
            o.kind = MissionKind::Withdraw;
            o.deviations.push(PermittedDeviation::EmergencyRetreat);
            o.success = SuccessCondition::Reach {
                region: Region {
                    center: c.rally,
                    radius: c.arrival_radius,
                },
            };
        }
        Some(o)
    }
}
