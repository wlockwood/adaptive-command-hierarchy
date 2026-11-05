//! Opt-in, risk-priced continuation of an in-progress construction under observed
//! pressure. Pure: plain numbers in, one decision out. It reads no World, no
//! hidden occupancy and no true identity of an anonymous contact.
//!
//! The caller derives the inputs from its legal `ActorSnapshot` (health, profile
//! DPS/range of identified contacts, own armed cover, routed escape exposure) and
//! applies the decision through the unchanged cancel/retreat path. A positive
//! `Continue` under pressure is a bounded lease: it ends on a tick limit, on a
//! health-loss limit, or whenever re-evaluation prices withdrawal lower.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskPoint {
    pub x: f32,
    pub z: f32,
}
impl RiskPoint {
    pub const fn new(x: f32, z: f32) -> Self {
        Self { x, z }
    }
    fn finite(self) -> bool {
        self.x.is_finite() && self.z.is_finite()
    }
    fn distance(self, o: Self) -> f32 {
        (self.x - o.x).hypot(self.z - o.z)
    }
}

/// How the constructor can leave the pressure, as routed by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RiskEscape {
    /// A legal route exists; `exposed_seconds` is the time it spends inside
    /// threat envelopes (zero is a loss-free retreat).
    Clear {
        exposed_seconds: f64,
    },
    Blocked,
    /// Current envelopes do not establish withdrawal exposure. This is not a
    /// blocked route and must never authorize a NoEscape continuation.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskConstructor {
    pub position: RiskPoint,
    pub radius: f32,
    pub health: f64,
    pub max_health: f64,
    /// Metal-equivalent replacement value (a commander is far above a builder).
    pub value: f64,
    /// Fraction of `max_health` the policy refuses to spend while continuing.
    pub reserve_fraction: f64,
    /// The constructor's own weapon: it fires while building, so it is cover
    /// for itself and its site. Zero for an unarmed builder.
    pub self_dps: f64,
    pub self_range: f32,
    pub escape: RiskEscape,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskProject {
    pub position: RiskPoint,
    pub radius: f32,
    /// Seconds to finish at the builder's actual rate; infinity when stalled.
    #[serde(with = "remaining_seconds")]
    pub remaining_seconds: f64,
    /// Metal-equivalent already sunk and lost if abandoned.
    pub spent_value: f64,
    /// Value gained by completion beyond the sunk cost (economy or defense).
    pub completion_value: f64,
    /// Current structure health (grows with progress).
    pub health_now: f64,
    /// A defensive structure whose completion is itself the answer to pressure.
    pub critical_defense: bool,
}

// JSON null denotes the explicit unbounded/stalled finish, not zero seconds.
mod remaining_seconds {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
        if *value == f64::INFINITY {
            serializer.serialize_none()
        } else if value.is_finite() {
            serializer.serialize_f64(*value)
        } else {
            Err(serde::ser::Error::custom("invalid finish horizon"))
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
        Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(f64::INFINITY))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RiskThreat {
    /// Identified contact: its own disclosed profile.
    Known {
        position: RiskPoint,
        position_error: f32,
        range: f32,
        dps: f64,
        health: f64,
    },
    /// Unidentified current echo. Nothing about it is guessed: it is priced from
    /// the configured priors and the public catalog bound.
    Anonymous {
        position: RiskPoint,
        position_error: f32,
    },
}
impl RiskThreat {
    fn position(&self) -> RiskPoint {
        match self {
            Self::Known { position, .. } | Self::Anonymous { position, .. } => *position,
        }
    }
    fn error(&self) -> f32 {
        match self {
            Self::Known { position_error, .. } | Self::Anonymous { position_error, .. } => {
                *position_error
            }
        }
    }
}

/// Own armed unit or static defense able to suppress a threat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskCover {
    pub position: RiskPoint,
    pub range: f32,
    pub dps: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskConfig {
    /// Slack added to every reach test (matches the hard envelope's margin).
    pub reach_margin: f32,
    /// Expected damage fraction (of current health) that is credibly lethal.
    pub lethal_fraction: f64,
    /// Damage fraction below which loss of the constructor is priced at zero;
    /// above it the loss probability rises linearly to one at full health.
    pub risk_free_fraction: f64,
    /// Finish horizon cap; a longer remaining build is never priced as short.
    pub max_horizon_seconds: f64,
    pub anonymous_range: f32,
    pub anonymous_prior_dps: f64,
    /// Public catalog worst case for an anonymous echo (finite, never infinity).
    pub anonymous_worst_dps: f64,
    pub anonymous_health: f64,
    /// 0 prices anonymous echoes at the prior, 1 at the catalog worst case.
    pub anonymous_pessimism: f64,
    /// Multiplier on completion value of a critical defensive structure.
    pub defense_multiplier: f64,
    /// Stop conditions of a continuation lease.
    pub max_continue_ticks: u64,
    pub max_health_loss_fraction: f64,
}
impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            reach_margin: 32.,
            lethal_fraction: 0.6,
            risk_free_fraction: 0.25,
            max_horizon_seconds: 45.,
            anonymous_range: 600.,
            anonymous_prior_dps: 12.,
            anonymous_worst_dps: 160.,
            anonymous_health: 150.,
            anonymous_pessimism: 0.2,
            defense_multiplier: 2.,
            max_continue_ticks: 900,
            max_health_loss_fraction: 0.35,
        }
    }
}
impl RiskConfig {
    fn valid(&self) -> bool {
        [
            self.reach_margin as f64,
            self.lethal_fraction,
            self.risk_free_fraction,
            self.max_horizon_seconds,
            self.anonymous_range as f64,
            self.anonymous_prior_dps,
            self.anonymous_worst_dps,
            self.anonymous_health,
            self.anonymous_pessimism,
            self.defense_multiplier,
            self.max_health_loss_fraction,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.)
            && self.anonymous_range > 0.
            && self.anonymous_health > 0.
            && self.anonymous_pessimism <= 1.
            && self.anonymous_worst_dps >= self.anonymous_prior_dps
            && self.lethal_fraction > 0.
            && self.risk_free_fraction < 1.
            && self.max_horizon_seconds > 0.
            && self.max_continue_ticks > 0
    }
}

/// Started the first tick a construction continues while engaged.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContinuationLease {
    pub started_tick: u64,
    pub start_health: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContinueReason {
    Unthreatened,
    /// Priced continuation is cheaper than abandoning the work.
    Priced,
    /// No legal retreat exists and the finish is survivable.
    NoEscape,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WithdrawReason {
    InvalidInput,
    /// Expected damage before completion is credibly lethal.
    CredibleLethal,
    /// Continuing would spend the constructor's health reserve.
    HealthReserve,
    /// The finish is beyond the horizon while engaged.
    UnboundedFinish,
    /// Withdrawal is priced lower than finishing.
    Priced,
    LeaseExpired,
    LeaseHealthLoss,
    /// A price comparison cannot establish a benefit with unknown escape risk.
    UnprovenEscape,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskAction {
    Continue(ContinueReason),
    Withdraw(WithdrawReason),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskDecision {
    pub action: RiskAction,
    /// Some threat reaches the constructor or the site.
    pub engaged: bool,
    /// Any anonymous echo participates in the estimate.
    pub uncertain: bool,
    /// Expected damage fraction to the constructor if it finishes, with the
    /// anonymous echoes at the prior and at the pessimistic mixture.
    pub continue_damage_low: f64,
    pub continue_damage: f64,
    /// None when withdrawal exposure is unknown; never an invented zero.
    pub withdraw_damage: Option<f64>,
    pub project_loss_probability: f64,
    pub continue_loss: f64,
    pub withdraw_loss: Option<f64>,
}

#[derive(Clone, Copy)]
struct Eval {
    builder_damage: f64,
    site_damage: f64,
    engaged: bool,
}

fn evaluate_damage(
    c: &RiskConstructor,
    p: &RiskProject,
    threats: &[RiskThreat],
    cover: &[RiskCover],
    cfg: &RiskConfig,
    horizon: f64,
    pessimism: f64,
) -> Eval {
    // Nearest-to-site first: cover suppresses one threat at a time using only
    // the cover units that actually reach it.
    let mut order: Vec<&RiskThreat> = threats.iter().collect();
    order.sort_by(|a, b| {
        a.position()
            .distance(p.position)
            .total_cmp(&b.position().distance(p.position))
    });
    let mut out = Eval {
        builder_damage: 0.,
        site_damage: 0.,
        engaged: false,
    };
    let mut suppressed_until = 0.0_f64;
    let own = RiskCover {
        position: c.position,
        range: c.self_range,
        dps: c.self_dps,
    };
    for t in order {
        let (range, dps, health) = match t {
            RiskThreat::Known {
                range, dps, health, ..
            } => (*range, *dps, *health),
            RiskThreat::Anonymous { .. } => (
                cfg.anonymous_range,
                cfg.anonymous_prior_dps
                    + pessimism * (cfg.anonymous_worst_dps - cfg.anonymous_prior_dps),
                cfg.anonymous_health,
            ),
        };
        let reaches_builder =
            t.position().distance(c.position) <= range + t.error() + c.radius + cfg.reach_margin;
        let reaches_site =
            t.position().distance(p.position) <= range + t.error() + p.radius + cfg.reach_margin;
        if !reaches_builder && !reaches_site {
            continue;
        }
        out.engaged = true;
        let pool: f64 = cover
            .iter()
            .chain(std::iter::once(&own))
            .filter(|k| k.dps > 0. && t.position().distance(k.position) <= k.range + t.error())
            .map(|k| k.dps)
            .sum();
        // Alive time: killed after the cover has dealt with nearer threats.
        let alive = if pool > 0. {
            let end = suppressed_until + health / pool;
            suppressed_until = end;
            end.min(horizon)
        } else {
            horizon
        };
        let dealt = dps * alive;
        if reaches_builder {
            out.builder_damage += dealt;
        }
        if reaches_site {
            out.site_damage += dealt;
        }
    }
    out
}

/// Price continuing versus withdrawing. Fails closed (`Withdraw`) on any invalid
/// number; never treats an anonymous echo as infinite danger.
pub fn decide_continuation(
    c: &RiskConstructor,
    p: &RiskProject,
    threats: &[RiskThreat],
    cover: &[RiskCover],
    cfg: &RiskConfig,
    lease: Option<ContinuationLease>,
    tick: u64,
) -> RiskDecision {
    let blank = |action, engaged| RiskDecision {
        action,
        engaged,
        uncertain: false,
        continue_damage_low: 0.,
        continue_damage: 0.,
        withdraw_damage: None,
        project_loss_probability: 0.,
        continue_loss: 0.,
        withdraw_loss: None,
    };
    let finite_threat = |t: &RiskThreat| {
        t.position().finite()
            && t.error().is_finite()
            && t.error() >= 0.
            && match t {
                RiskThreat::Known {
                    range, dps, health, ..
                } => {
                    range.is_finite()
                        && *range >= 0.
                        && dps.is_finite()
                        && *dps >= 0.
                        && health.is_finite()
                        && *health > 0.
                }
                RiskThreat::Anonymous { .. } => true,
            }
    };
    let valid = cfg.valid()
        && c.position.finite()
        && c.radius.is_finite()
        && c.radius >= 0.
        && c.health.is_finite()
        && c.health > 0.
        && c.max_health.is_finite()
        && c.max_health >= c.health
        && c.value.is_finite()
        && c.value >= 0.
        && (0. ..1.).contains(&c.reserve_fraction)
        && c.self_dps.is_finite()
        && c.self_dps >= 0.
        && c.self_range.is_finite()
        && c.self_range >= 0.
        && match c.escape {
            RiskEscape::Clear { exposed_seconds } => {
                exposed_seconds.is_finite() && exposed_seconds >= 0.
            }
            RiskEscape::Blocked | RiskEscape::Unknown => true,
        }
        && p.position.finite()
        && p.radius.is_finite()
        && p.radius >= 0.
        && !p.remaining_seconds.is_nan()
        && p.remaining_seconds >= 0.
        && p.spent_value.is_finite()
        && p.spent_value >= 0.
        && p.completion_value.is_finite()
        && p.completion_value >= 0.
        && p.health_now.is_finite()
        && p.health_now >= 0.
        && threats.iter().all(finite_threat)
        && cover.iter().all(|k| {
            k.position.finite()
                && k.range.is_finite()
                && k.range >= 0.
                && k.dps.is_finite()
                && k.dps >= 0.
        });
    if !valid {
        return blank(RiskAction::Withdraw(WithdrawReason::InvalidInput), true);
    }
    let uncertain = threats
        .iter()
        .any(|t| matches!(t, RiskThreat::Anonymous { .. }));
    let horizon = p.remaining_seconds.min(cfg.max_horizon_seconds);
    let low = evaluate_damage(c, p, threats, cover, cfg, horizon, 0.);
    if !low.engaged {
        return blank(RiskAction::Continue(ContinueReason::Unthreatened), false);
    }
    let mixed = evaluate_damage(c, p, threats, cover, cfg, horizon, cfg.anonymous_pessimism);
    let fraction = |damage: f64| (damage / c.health).clamp(0., 1.);
    let loss_probability =
        |f: f64| ((f - cfg.risk_free_fraction) / (1. - cfg.risk_free_fraction)).clamp(0., 1.);
    let low_fraction = fraction(low.builder_damage);
    let mixed_fraction = fraction(mixed.builder_damage);
    let project_loss = if p.health_now <= 0. {
        1.
    } else {
        (mixed.site_damage / p.health_now).clamp(0., 1.)
    };
    // Withdrawal exposure: threats keep firing for the routed exposed seconds,
    // unsuppressed (suppression is not assumed while leaving).
    let withdraw_fraction = match c.escape {
        RiskEscape::Clear { exposed_seconds } => {
            let leave = evaluate_damage(
                c,
                p,
                threats,
                &[],
                cfg,
                exposed_seconds,
                cfg.anonymous_pessimism,
            );
            Some(fraction(leave.builder_damage))
        }
        RiskEscape::Blocked => Some(1.),
        RiskEscape::Unknown => None,
    };
    let completion = p.completion_value
        * if p.critical_defense {
            cfg.defense_multiplier
        } else {
            1.
        };
    let builder_loss = loss_probability(mixed_fraction);
    let fail = 1. - (1. - builder_loss) * (1. - project_loss);
    let continue_loss = builder_loss * c.value + project_loss * p.spent_value + fail * completion;
    let withdraw_loss = withdraw_fraction
        .map(|fraction| p.spent_value + completion + loss_probability(fraction) * c.value);
    let decision = |action| RiskDecision {
        action,
        engaged: true,
        uncertain,
        continue_damage_low: low_fraction,
        continue_damage: mixed_fraction,
        withdraw_damage: withdraw_fraction,
        project_loss_probability: project_loss,
        continue_loss,
        withdraw_loss,
    };
    if let Some(l) = lease {
        if tick.saturating_sub(l.started_tick) >= cfg.max_continue_ticks {
            return decision(RiskAction::Withdraw(WithdrawReason::LeaseExpired));
        }
        if l.start_health > 0.
            && (l.start_health - c.health) / l.start_health >= cfg.max_health_loss_fraction
        {
            return decision(RiskAction::Withdraw(WithdrawReason::LeaseHealthLoss));
        }
    }
    if p.remaining_seconds > cfg.max_horizon_seconds {
        return decision(RiskAction::Withdraw(WithdrawReason::UnboundedFinish));
    }
    // Credible lethal danger: identified threats and priors only, so a single
    // unidentified echo can price risk but never triggers the hard fallback.
    let blocked = matches!(c.escape, RiskEscape::Blocked);
    if low_fraction >= cfg.lethal_fraction {
        return decision(if blocked && low_fraction < 1. {
            RiskAction::Continue(ContinueReason::NoEscape)
        } else {
            RiskAction::Withdraw(WithdrawReason::CredibleLethal)
        });
    }
    if (c.health - low.builder_damage) / c.max_health < c.reserve_fraction {
        return decision(if blocked {
            RiskAction::Continue(ContinueReason::NoEscape)
        } else {
            RiskAction::Withdraw(WithdrawReason::HealthReserve)
        });
    }
    if blocked {
        return decision(RiskAction::Continue(ContinueReason::NoEscape));
    }
    let Some(withdraw_loss) = withdraw_loss else {
        return decision(RiskAction::Withdraw(WithdrawReason::UnprovenEscape));
    };
    decision(if continue_loss < withdraw_loss {
        RiskAction::Continue(ContinueReason::Priced)
    } else {
        RiskAction::Withdraw(WithdrawReason::Priced)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: RiskPoint = RiskPoint::new(1000., 1000.);

    fn commander() -> RiskConstructor {
        RiskConstructor {
            position: HOME,
            radius: 16.,
            health: 3000.,
            max_health: 3000.,
            value: 2500.,
            reserve_fraction: 0.5,
            self_dps: 150.,
            self_range: 300.,
            escape: RiskEscape::Clear {
                exposed_seconds: 0.,
            },
        }
    }
    fn fragile() -> RiskConstructor {
        RiskConstructor {
            health: 300.,
            max_health: 300.,
            value: 120.,
            reserve_fraction: 0.2,
            self_dps: 0.,
            self_range: 0.,
            ..commander()
        }
    }
    fn llt(remaining: f64) -> RiskProject {
        RiskProject {
            position: RiskPoint::new(1010., 1000.),
            radius: 20.,
            remaining_seconds: remaining,
            spent_value: 180.,
            completion_value: 120.,
            health_now: 400.,
            critical_defense: true,
        }
    }
    fn scout(x: f32) -> RiskThreat {
        RiskThreat::Known {
            position: RiskPoint::new(x, 1000.),
            position_error: 0.,
            range: 150.,
            dps: 12.,
            health: 150.,
        }
    }
    fn tank(x: f32) -> RiskThreat {
        RiskThreat::Known {
            position: RiskPoint::new(x, 1000.),
            position_error: 0.,
            range: 300.,
            dps: 90.,
            health: 900.,
        }
    }
    fn anonymous(x: f32) -> RiskThreat {
        RiskThreat::Anonymous {
            position: RiskPoint::new(x, 1000.),
            position_error: 40.,
        }
    }
    fn run(
        c: &RiskConstructor,
        p: &RiskProject,
        threats: &[RiskThreat],
        cover: &[RiskCover],
    ) -> RiskDecision {
        decide_continuation(c, p, threats, cover, &RiskConfig::default(), None, 0)
    }
    fn turret(dps: f64) -> RiskCover {
        RiskCover {
            position: RiskPoint::new(1020., 1000.),
            range: 400.,
            dps,
        }
    }

    #[test]
    fn unthreatened_construction_continues() {
        let d = run(&commander(), &llt(20.), &[scout(5000.)], &[]);
        assert_eq!(d.action, RiskAction::Continue(ContinueReason::Unthreatened));
        assert!(!d.engaged);
    }

    #[test]
    fn weak_scout_does_not_stop_commander_completing_llt() {
        let d = run(&commander(), &llt(20.), &[scout(1100.)], &[]);
        assert!(d.engaged);
        assert_eq!(d.action, RiskAction::Continue(ContinueReason::Priced));
        assert!(d.continue_damage < 0.1);
    }

    #[test]
    fn same_scout_stops_unsupported_fragile_constructor() {
        let d = run(&fragile(), &llt(40.), &[scout(1100.), scout(1120.)], &[]);
        assert!(matches!(d.action, RiskAction::Withdraw(_)), "{d:?}");
    }

    #[test]
    fn exposed_constructor_withdraws_from_superior_attackers() {
        let d = run(&fragile(), &llt(20.), &[tank(1150.), tank(1170.)], &[]);
        assert_eq!(
            d.action,
            RiskAction::Withdraw(WithdrawReason::CredibleLethal)
        );
        let d = run(&commander(), &llt(40.), &[tank(1150.); 4], &[]);
        assert!(matches!(d.action, RiskAction::Withdraw(_)), "{d:?}");
    }

    #[test]
    fn anonymous_contact_is_priced_not_infinite_or_invented() {
        let d = run(&commander(), &llt(20.), &[anonymous(1300.)], &[]);
        assert!(d.uncertain);
        assert_eq!(d.action, RiskAction::Continue(ContinueReason::Priced));
        assert!(d.continue_loss.is_finite() && d.continue_damage.is_finite());
        // Pessimism raises the estimate between the prior and the catalog worst case.
        assert!(d.continue_damage > d.continue_damage_low);
        let worst = RiskConfig {
            anonymous_pessimism: 1.,
            ..RiskConfig::default()
        };
        let w = decide_continuation(
            &commander(),
            &llt(20.),
            &[anonymous(1300.)],
            &[],
            &worst,
            None,
            0,
        );
        assert!(w.continue_damage > d.continue_damage);
        assert!(w.continue_damage.is_finite());
    }

    #[test]
    fn single_anonymous_echo_never_triggers_hard_fallback() {
        let d = run(&fragile(), &llt(10.), &[anonymous(1300.)], &[]);
        assert_ne!(
            d.action,
            RiskAction::Withdraw(WithdrawReason::CredibleLethal)
        );
    }

    #[test]
    fn several_anonymous_echoes_are_collectively_credible() {
        let echoes = vec![anonymous(1300.); 6];
        let cfg = RiskConfig {
            anonymous_prior_dps: 40.,
            ..RiskConfig::default()
        };
        let d = decide_continuation(&fragile(), &llt(20.), &echoes, &[], &cfg, None, 0);
        assert!(matches!(d.action, RiskAction::Withdraw(_)), "{d:?}");
    }

    #[test]
    fn near_complete_project_finishes_but_long_one_withdraws() {
        let pressure = [tank(1150.)];
        let mut near = llt(1.);
        near.spent_value = 400.;
        let d = run(&fragile(), &near, &pressure, &[]);
        assert_eq!(
            d.action,
            RiskAction::Continue(ContinueReason::Priced),
            "{d:?}"
        );
        let far = llt(30.);
        let d = run(&fragile(), &far, &pressure, &[]);
        assert!(matches!(d.action, RiskAction::Withdraw(_)), "{d:?}");
        let stalled = llt(f64::INFINITY);
        let d = run(&commander(), &stalled, &[scout(1100.)], &[]);
        assert_eq!(
            d.action,
            RiskAction::Withdraw(WithdrawReason::UnboundedFinish)
        );
    }

    #[test]
    fn friendly_cover_changes_the_decision_and_loss_of_it_reverses_it() {
        let pressure = [tank(1150.)];
        let covered = run(&fragile(), &llt(15.), &pressure, &[turret(600.)]);
        assert_eq!(
            covered.action,
            RiskAction::Continue(ContinueReason::Priced),
            "{covered:?}"
        );
        let lost = run(&fragile(), &llt(15.), &pressure, &[]);
        assert!(matches!(lost.action, RiskAction::Withdraw(_)), "{lost:?}");
        // Cover that cannot reach the threats does nothing.
        let far = RiskCover {
            position: RiskPoint::new(0., 0.),
            range: 400.,
            dps: 400.,
        };
        let out_of_reach = run(&fragile(), &llt(15.), &pressure, &[far]);
        assert!(matches!(out_of_reach.action, RiskAction::Withdraw(_)));
    }

    #[test]
    fn retreat_is_loss_free_or_exposed_as_reported() {
        let pressure = [tank(1150.), tank(1170.)];
        let free = run(&fragile(), &llt(20.), &pressure, &[]);
        assert_eq!(free.withdraw_damage, Some(0.));
        assert!(free.continue_damage > free.withdraw_damage.unwrap());
        let exposed = RiskConstructor {
            escape: RiskEscape::Clear {
                exposed_seconds: 1.,
            },
            ..fragile()
        };
        let d = run(&exposed, &llt(20.), &pressure, &[]);
        assert!(d.withdraw_damage.unwrap() > 0. && d.withdraw_damage.unwrap() < d.continue_damage);
        let trapped = RiskConstructor {
            escape: RiskEscape::Blocked,
            ..fragile()
        };
        let d = run(&trapped, &llt(2.), &[scout(1100.)], &[]);
        assert_eq!(d.action, RiskAction::Continue(ContinueReason::NoEscape));
    }

    #[test]
    fn unknown_escape_has_no_withdrawal_price_and_never_authorizes_no_escape() {
        let c = RiskConstructor {
            escape: RiskEscape::Unknown,
            ..commander()
        };
        let d = run(&c, &llt(2.), &[scout(1100.)], &[]);
        assert_eq!(
            d.action,
            RiskAction::Withdraw(WithdrawReason::UnprovenEscape)
        );
        assert_eq!(d.withdraw_loss, None);
        assert_eq!(d.withdraw_damage, None);
        assert!(d.continue_loss.is_finite());
    }

    #[test]
    fn unbounded_project_round_trip_does_not_become_a_zero_second_finish() {
        let bytes = serde_json::to_vec(&llt(f64::INFINITY)).unwrap();
        let restored: RiskProject = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored.remaining_seconds, f64::INFINITY);
        assert_eq!(
            run(&commander(), &restored, &[scout(1100.)], &[]).action,
            RiskAction::Withdraw(WithdrawReason::UnboundedFinish)
        );
    }

    #[test]
    fn site_only_pressure_prices_project_loss_not_builder_loss() {
        let mut p = llt(20.);
        p.position = RiskPoint::new(1250., 1000.);
        let far_builder = RiskConstructor {
            position: RiskPoint::new(1000., 1000.),
            ..fragile()
        };
        let d = run(&far_builder, &p, &[tank(1500.)], &[]);
        assert!(d.engaged);
        assert_eq!(d.continue_damage, 0.);
        assert!(d.project_loss_probability > 0.);
    }

    #[test]
    fn lease_stops_on_ticks_and_on_health_loss() {
        let cfg = RiskConfig::default();
        let lease = ContinuationLease {
            started_tick: 100,
            start_health: 3000.,
        };
        let pressure = [scout(1100.)];
        let early = decide_continuation(
            &commander(),
            &llt(20.),
            &pressure,
            &[],
            &cfg,
            Some(lease),
            200,
        );
        assert_eq!(early.action, RiskAction::Continue(ContinueReason::Priced));
        let late = decide_continuation(
            &commander(),
            &llt(20.),
            &pressure,
            &[],
            &cfg,
            Some(lease),
            100 + cfg.max_continue_ticks,
        );
        assert_eq!(
            late.action,
            RiskAction::Withdraw(WithdrawReason::LeaseExpired)
        );
        let hurt = RiskConstructor {
            health: 1900.,
            ..commander()
        };
        let d = decide_continuation(&hurt, &llt(20.), &pressure, &[], &cfg, Some(lease), 200);
        assert_eq!(
            d.action,
            RiskAction::Withdraw(WithdrawReason::LeaseHealthLoss)
        );
    }

    #[test]
    fn invalid_numbers_fail_closed() {
        let mut p = llt(20.);
        p.spent_value = f64::NAN;
        assert_eq!(
            run(&commander(), &p, &[], &[]).action,
            RiskAction::Withdraw(WithdrawReason::InvalidInput)
        );
        let bad = RiskThreat::Known {
            position: HOME,
            position_error: 0.,
            range: f32::NAN,
            dps: 1.,
            health: 1.,
        };
        assert_eq!(
            run(&commander(), &llt(20.), &[bad], &[]).action,
            RiskAction::Withdraw(WithdrawReason::InvalidInput)
        );
        let cfg = RiskConfig {
            anonymous_range: 0.,
            ..RiskConfig::default()
        };
        let d = decide_continuation(&commander(), &llt(20.), &[], &[], &cfg, None, 0);
        assert_eq!(d.action, RiskAction::Withdraw(WithdrawReason::InvalidInput));
    }
}
