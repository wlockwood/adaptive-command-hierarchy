//! ACH-1306: finite, explicitly configured allowance for completion-triggered
//! (`event_driven_refill`) economic passes of the TEACHER investment policy.
//!
//! This module is pure bookkeeping. It owns no selector, quote bank, snapshot or
//! ledger and it grants no work or spending authority: it only decides whether a
//! completion wake may start one EXTRA off-cadence economic pass, and counts the
//! charge. Every placement, ownership, safety, bootstrap, category/lifetime-cap
//! and donor-protection gate stays in the Host and is unchanged.
//!
//! Semantics (all exercised by the tests below):
//! - Absent allowance (`RefillBudget::unmetered`) is an exact pass-through of the
//!   previous behavior. The Host separately keeps refusing the refill/investment
//!   combination when no allowance is declared.
//! - A metered budget charges ONE unit when it admits an extra pass, inside
//!   `admit`, i.e. before the caller can prepare, quote or select anything. The
//!   unit stays spent even when the pass is later declined (bootstrap, safety,
//!   plan bound, empty book).
//! - A wake that coincides with the periodic cadence is not charged: that pass
//!   runs anyway.
//! - A repeated or stale callback for a tick already decided is never charged and
//!   never selects again.
//! - After exhaustion further wakes are suppressed. Periodic passes are decided
//!   by the caller's cadence and are never touched by this type.
//! - The decision bound is `periodic upper bound + allowance <= 256`, validated
//!   with checked arithmetic by [`validate_decision_bound`].

use serde::{Deserialize, Serialize};
use std::fmt;

/// Existing investment-trace limit (`choose_investment_offer` and the evidence
/// validator both refuse more than this many decisions per side).
pub const MAX_INVESTMENT_DECISIONS: u64 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefillBudgetError {
    ZeroHorizon,
    ZeroInterval,
    ZeroAllowance,
    Overflow,
    PeriodicBoundExceeded {
        periodic: u64,
    },
    CombinedBoundExceeded {
        periodic: u64,
        allowance: u64,
    },
    AllowanceTooLarge {
        allowance: u64,
    },
}

impl fmt::Display for RefillBudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroHorizon => f.write_str("investment refill allowance needs a nonzero horizon"),
            Self::ZeroInterval => {
                f.write_str("investment refill allowance needs a nonzero economic interval")
            }
            Self::ZeroAllowance => f.write_str(
                "investment refill allowance must be at least one pass; omit it to keep refill refused",
            ),
            Self::Overflow => f.write_str("investment refill decision bound overflowed"),
            Self::PeriodicBoundExceeded { periodic } => write!(
                f,
                "investment trace exceeds {MAX_INVESTMENT_DECISIONS} bounded decision opportunities ({periodic} periodic)"
            ),
            Self::CombinedBoundExceeded {
                periodic,
                allowance,
            } => write!(
                f,
                "periodic investment opportunities {periodic} plus refill allowance {allowance} exceed {MAX_INVESTMENT_DECISIONS}"
            ),
            Self::AllowanceTooLarge { allowance } => write!(
                f,
                "investment refill allowance {allowance} cannot fit within {MAX_INVESTMENT_DECISIONS} decisions"
            ),
        }
    }
}

impl std::error::Error for RefillBudgetError {}

/// Result of a successful bound check, for diagnostics and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecisionBound {
    pub periodic: u64,
    pub allowance: u64,
    pub total: u64,
}

/// Number of cadence ticks `0, i, 2i, ...` that can fall in `[0, max_ticks]`.
/// This is the existing periodic proof, `max_ticks / interval + 1`, made checked.
pub fn periodic_upper_bound(max_ticks: u64, interval_ticks: u64) -> Result<u64, RefillBudgetError> {
    if max_ticks == 0 {
        return Err(RefillBudgetError::ZeroHorizon);
    }
    if interval_ticks == 0 {
        return Err(RefillBudgetError::ZeroInterval);
    }
    (max_ticks / interval_ticks)
        .checked_add(1)
        .ok_or(RefillBudgetError::Overflow)
}

/// Validates the complete per-side decision bound. `allowance == None` is the
/// compatibility case and checks the periodic proof only, exactly as before.
pub fn validate_decision_bound(
    max_ticks: u64,
    interval_ticks: u64,
    allowance: Option<u64>,
) -> Result<DecisionBound, RefillBudgetError> {
    let periodic = periodic_upper_bound(max_ticks, interval_ticks)?;
    if periodic > MAX_INVESTMENT_DECISIONS {
        return Err(RefillBudgetError::PeriodicBoundExceeded { periodic });
    }
    let Some(allowance) = allowance else {
        return Ok(DecisionBound {
            periodic,
            allowance: 0,
            total: periodic,
        });
    };
    if allowance == 0 {
        return Err(RefillBudgetError::ZeroAllowance);
    }
    let total = periodic
        .checked_add(allowance)
        .ok_or(RefillBudgetError::Overflow)?;
    if total > MAX_INVESTMENT_DECISIONS {
        return Err(RefillBudgetError::CombinedBoundExceeded {
            periodic,
            allowance,
        });
    }
    Ok(DecisionBound {
        periodic,
        allowance,
        total,
    })
}

/// The cadence predicate used by the Host's `work_due`, with a zero interval
/// never due (such a configuration is rejected by validation). The Host passes
/// its own `is_multiple_of` cadence expression instead, to stay bit-identical.
#[allow(dead_code)]
pub fn periodic_due(tick: u64, interval_ticks: u64) -> bool {
    interval_ticks != 0 && tick % interval_ticks == 0
}

/// How one wake was timed. Decided exactly once per tick by [`RefillBudget::admit`]
/// and then consumed unchanged by both the accounting frame and the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefillTiming {
    /// No completion wake on this call.
    NoWake,
    /// Compatibility pass-through: the wake is honored and nothing is counted.
    Unmetered,
    /// One allowance unit was charged; an extra off-cadence pass is admitted.
    ExtraPass,
    /// The wake coincides with a periodic pass; nothing is charged or added.
    CoincidentPeriodic,
    /// Allowance exhausted; the wake is suppressed.
    Exhausted,
    /// Same or earlier tick than one already decided; never charges or selects.
    Repeated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefillAdmission {
    tick: u64,
    timing: RefillTiming,
}

impl RefillAdmission {
    #[allow(dead_code)]
    pub fn tick(&self) -> u64 {
        self.tick
    }
    #[allow(dead_code)]
    pub fn timing(&self) -> RefillTiming {
        self.timing
    }
    /// The only value the Host passes as the existing `refill` argument of both
    /// the whole-job frame and the economic pass.
    pub fn refill(&self) -> bool {
        matches!(self.timing, RefillTiming::ExtraPass | RefillTiming::Unmetered)
    }
    /// Whether an economic pass is due on this tick given the periodic cadence.
    #[allow(dead_code)]
    pub fn work_due(&self, periodic_due: bool) -> bool {
        periodic_due || self.refill()
    }
}

/// Bounded, reconcilable counters. `configured == admitted + remaining` always.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefillCounters {
    pub configured: u32,
    pub admitted: u32,
    pub remaining: u32,
    pub exhausted: bool,
    /// Tick whose charge spent the final unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exhausted_at_tick: Option<u64>,
    /// Wakes that coincided with a periodic pass (not charged).
    pub coincident_periodic: u64,
    /// Repeated or stale callbacks refused without effect.
    pub repeated_or_stale: u64,
    /// Wakes suppressed because the allowance was already spent.
    pub suppressed_after_exhaustion: u64,
}

impl RefillCounters {
    /// Internal consistency check usable by reviewers and Host assertions.
    #[allow(dead_code)]
    pub fn reconciles(&self) -> bool {
        self.admitted.checked_add(self.remaining) == Some(self.configured)
            && self.exhausted == (self.remaining == 0)
            && self.exhausted_at_tick.is_some() == (self.exhausted && self.admitted > 0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    Unmetered,
    Metered { configured: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefillBudget {
    mode: Mode,
    remaining: u32,
    admitted: u32,
    exhausted_at_tick: Option<u64>,
    coincident_periodic: u64,
    repeated_or_stale: u64,
    suppressed_after_exhaustion: u64,
    last_wake_tick: Option<u64>,
}

impl RefillBudget {
    /// No declared allowance: every wake passes through exactly as before.
    pub fn unmetered() -> Self {
        Self {
            mode: Mode::Unmetered,
            remaining: 0,
            admitted: 0,
            exhausted_at_tick: None,
            coincident_periodic: 0,
            repeated_or_stale: 0,
            suppressed_after_exhaustion: 0,
            last_wake_tick: None,
        }
    }

    /// `None` is unmetered. `Some(0)` and values that cannot fit the 256-decision
    /// limit even with a single periodic pass are invalid.
    pub fn new(allowance: Option<u64>) -> Result<Self, RefillBudgetError> {
        let Some(allowance) = allowance else {
            return Ok(Self::unmetered());
        };
        if allowance == 0 {
            return Err(RefillBudgetError::ZeroAllowance);
        }
        if allowance >= MAX_INVESTMENT_DECISIONS {
            return Err(RefillBudgetError::AllowanceTooLarge { allowance });
        }
        let configured = allowance as u32;
        Ok(Self {
            mode: Mode::Metered { configured },
            remaining: configured,
            ..Self::unmetered()
        })
    }

    #[allow(dead_code)]
    pub fn is_metered(&self) -> bool {
        matches!(self.mode, Mode::Metered { .. })
    }

    /// Decide the timing of this tick's wake. `wake` is the Host's validated
    /// completion/activation/new-builder observation; `periodic_due` is the
    /// periodic cadence predicate for the same tick. The charge, when any, is
    /// taken here, before the caller prepares or selects anything.
    pub fn admit(&mut self, tick: u64, wake: bool, periodic_due: bool) -> RefillAdmission {
        let timing = self.decide(tick, wake, periodic_due);
        RefillAdmission { tick, timing }
    }

    fn decide(&mut self, tick: u64, wake: bool, periodic_due: bool) -> RefillTiming {
        let Mode::Metered { .. } = self.mode else {
            return if wake {
                RefillTiming::Unmetered
            } else {
                RefillTiming::NoWake
            };
        };
        if !wake {
            return RefillTiming::NoWake;
        }
        if self.last_wake_tick.is_some_and(|last| tick <= last) {
            self.repeated_or_stale = self.repeated_or_stale.saturating_add(1);
            return RefillTiming::Repeated;
        }
        self.last_wake_tick = Some(tick);
        if periodic_due {
            self.coincident_periodic = self.coincident_periodic.saturating_add(1);
            return RefillTiming::CoincidentPeriodic;
        }
        if self.remaining == 0 {
            self.suppressed_after_exhaustion = self.suppressed_after_exhaustion.saturating_add(1);
            return RefillTiming::Exhausted;
        }
        self.remaining -= 1;
        self.admitted += 1;
        if self.remaining == 0 {
            self.exhausted_at_tick = Some(tick);
        }
        RefillTiming::ExtraPass
    }

    /// `None` when unmetered, so default output stays byte-identical.
    pub fn counters(&self) -> Option<RefillCounters> {
        let Mode::Metered { configured } = self.mode else {
            return None;
        };
        Some(RefillCounters {
            configured,
            admitted: self.admitted,
            remaining: self.remaining,
            exhausted: self.remaining == 0,
            exhausted_at_tick: self.exhausted_at_tick,
            coincident_periodic: self.coincident_periodic,
            repeated_or_stale: self.repeated_or_stale,
            suppressed_after_exhaustion: self.suppressed_after_exhaustion,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HORIZON: u64 = 9000;
    const INTERVAL: u64 = 90;

    fn metered(n: u64) -> RefillBudget {
        RefillBudget::new(Some(n)).unwrap()
    }

    #[test]
    fn periodic_bound_matches_the_existing_proof_and_is_checked() {
        assert_eq!(periodic_upper_bound(HORIZON, INTERVAL), Ok(101));
        assert_eq!(periodic_upper_bound(1, 90), Ok(1));
        assert_eq!(periodic_upper_bound(90, 90), Ok(2));
        assert_eq!(periodic_upper_bound(0, 90), Err(RefillBudgetError::ZeroHorizon));
        assert_eq!(periodic_upper_bound(90, 0), Err(RefillBudgetError::ZeroInterval));
        assert_eq!(
            periodic_upper_bound(u64::MAX, 1),
            Err(RefillBudgetError::Overflow)
        );
    }

    #[test]
    fn absent_allowance_keeps_the_periodic_only_proof() {
        let b = validate_decision_bound(HORIZON, INTERVAL, None).unwrap();
        assert_eq!((b.periodic, b.allowance, b.total), (101, 0, 101));
        // 301 periodic opportunities already exceed the limit with no refill.
        assert_eq!(
            validate_decision_bound(HORIZON, 30, None),
            Err(RefillBudgetError::PeriodicBoundExceeded { periodic: 301 })
        );
    }

    #[test]
    fn periodic_plus_refill_is_validated_against_256_exactly() {
        // 101 periodic + 155 refill == 256 is the last admissible allowance.
        let ok = validate_decision_bound(HORIZON, INTERVAL, Some(155)).unwrap();
        assert_eq!((ok.periodic, ok.allowance, ok.total), (101, 155, 256));
        assert_eq!(
            validate_decision_bound(HORIZON, INTERVAL, Some(156)),
            Err(RefillBudgetError::CombinedBoundExceeded {
                periodic: 101,
                allowance: 156
            })
        );
        // A coarser cadence leaves more room.
        let ok = validate_decision_bound(HORIZON, 180, Some(205)).unwrap();
        assert_eq!(ok.total, 51 + 205);
        assert!(validate_decision_bound(HORIZON, 180, Some(206)).is_err());
    }

    #[test]
    fn invalid_zero_and_overflowing_controls_are_refused() {
        assert_eq!(
            validate_decision_bound(HORIZON, INTERVAL, Some(0)),
            Err(RefillBudgetError::ZeroAllowance)
        );
        assert_eq!(
            validate_decision_bound(0, INTERVAL, Some(1)),
            Err(RefillBudgetError::ZeroHorizon)
        );
        assert_eq!(
            validate_decision_bound(HORIZON, 0, Some(1)),
            Err(RefillBudgetError::ZeroInterval)
        );
        assert_eq!(
            validate_decision_bound(HORIZON, INTERVAL, Some(u64::MAX)),
            Err(RefillBudgetError::Overflow)
        );
        assert_eq!(
            validate_decision_bound(u64::MAX, 1, Some(1)),
            Err(RefillBudgetError::Overflow)
        );
        assert_eq!(RefillBudget::new(Some(0)), Err(RefillBudgetError::ZeroAllowance));
        assert_eq!(
            RefillBudget::new(Some(256)),
            Err(RefillBudgetError::AllowanceTooLarge { allowance: 256 })
        );
        assert_eq!(
            RefillBudget::new(Some(u64::MAX)),
            Err(RefillBudgetError::AllowanceTooLarge {
                allowance: u64::MAX
            })
        );
        assert!(RefillBudget::new(Some(255)).is_ok());
        // Errors render without panicking.
        assert!(!RefillBudgetError::Overflow.to_string().is_empty());
        assert!(
            RefillBudgetError::CombinedBoundExceeded {
                periodic: 101,
                allowance: 156
            }
            .to_string()
            .contains("256")
        );
    }

    #[test]
    fn unmetered_budget_is_an_exact_pass_through_with_no_counters() {
        let mut b = RefillBudget::unmetered();
        assert!(!b.is_metered());
        assert_eq!(b, RefillBudget::new(None).unwrap());
        for tick in [5, 5, 4, 90, 91, 91] {
            // Even repeated/stale ticks behave as before: the Host's own wake
            // observer already de-duplicates them; this type adds nothing.
            let wake = b.admit(tick, true, tick % 90 == 0);
            assert_eq!(wake.timing(), RefillTiming::Unmetered);
            assert!(wake.refill());
            let none = b.admit(tick, false, tick % 90 == 0);
            assert_eq!(none.timing(), RefillTiming::NoWake);
            assert!(!none.refill());
        }
        assert_eq!(b.counters(), None);
    }

    #[test]
    fn charge_is_taken_inside_admission_before_any_pass_can_start() {
        let mut b = metered(3);
        let before = b.counters().unwrap();
        assert_eq!((before.configured, before.admitted, before.remaining), (3, 0, 3));
        let a = b.admit(10, true, false);
        assert_eq!(a.timing(), RefillTiming::ExtraPass);
        assert!(a.refill() && a.work_due(false));
        // The unit is already spent when `admit` returns; nothing the caller
        // does afterward (declining, erroring, selecting nothing) can refund it.
        let after = b.counters().unwrap();
        assert_eq!((after.admitted, after.remaining), (1, 2));
        assert!(after.reconciles());
    }

    #[test]
    fn a_coincident_periodic_pass_does_not_consume_allowance() {
        let mut b = metered(1);
        let a = b.admit(180, true, true);
        assert_eq!(a.timing(), RefillTiming::CoincidentPeriodic);
        // The periodic pass still runs through its own cadence, once, and the
        // wake adds no second pass or charge.
        assert!(!a.refill());
        assert!(a.work_due(true));
        let c = b.counters().unwrap();
        assert_eq!((c.admitted, c.remaining, c.coincident_periodic), (0, 1, 1));
        assert!(!c.exhausted && c.reconciles());
        // The full allowance remains available for the next off-cadence wake.
        assert_eq!(b.admit(181, true, false).timing(), RefillTiming::ExtraPass);
    }

    #[test]
    fn repeated_or_stale_callbacks_cannot_charge_or_select_twice() {
        let mut b = metered(5);
        assert_eq!(b.admit(100, true, false).timing(), RefillTiming::ExtraPass);
        for tick in [100, 100, 99, 0] {
            let r = b.admit(tick, true, false);
            assert_eq!(r.timing(), RefillTiming::Repeated);
            assert!(!r.refill() && !r.work_due(false));
        }
        let c = b.counters().unwrap();
        assert_eq!((c.admitted, c.remaining, c.repeated_or_stale), (1, 4, 4));
        assert!(c.reconciles());
        // A repeated coincident-periodic tick is also inert.
        assert_eq!(b.admit(180, true, true).timing(), RefillTiming::CoincidentPeriodic);
        assert_eq!(b.admit(180, true, true).timing(), RefillTiming::Repeated);
        assert_eq!(b.counters().unwrap().coincident_periodic, 1);
        // A later tick is a new decision.
        assert_eq!(b.admit(181, true, false).timing(), RefillTiming::ExtraPass);
    }

    #[test]
    fn a_no_wake_call_changes_nothing() {
        let mut b = metered(2);
        let snapshot = b.clone();
        for tick in [0, 1, 1, 90, 7] {
            let a = b.admit(tick, false, tick % 90 == 0);
            assert_eq!(a.timing(), RefillTiming::NoWake);
            assert!(!a.refill());
            // The periodic cadence alone still determines due work.
            assert_eq!(a.work_due(tick % 90 == 0), tick % 90 == 0);
        }
        assert_eq!(b, snapshot);
        // A no-wake call does not consume the tick for a later real wake.
        assert_eq!(b.admit(1, true, false).timing(), RefillTiming::ExtraPass);
    }

    #[test]
    fn exhaustion_suppresses_extra_passes_but_never_periodic_work() {
        let mut b = metered(2);
        assert_eq!(b.admit(10, true, false).timing(), RefillTiming::ExtraPass);
        assert!(!b.counters().unwrap().exhausted);
        assert_eq!(b.admit(20, true, false).timing(), RefillTiming::ExtraPass);
        let c = b.counters().unwrap();
        assert!(c.exhausted && c.remaining == 0 && c.exhausted_at_tick == Some(20));
        assert!(c.reconciles());
        let s = b.admit(30, true, false);
        assert_eq!(s.timing(), RefillTiming::Exhausted);
        assert!(!s.refill() && !s.work_due(false));
        // Periodic cadence is independent: due ticks stay due with or without a
        // wake, and a coincident wake after exhaustion is still not "suppressed".
        let p = b.admit(180, true, true);
        assert_eq!(p.timing(), RefillTiming::CoincidentPeriodic);
        assert!(p.work_due(true));
        let q = b.admit(270, false, true);
        assert!(q.work_due(true));
        let c = b.counters().unwrap();
        assert_eq!(c.suppressed_after_exhaustion, 1);
        assert_eq!(c.coincident_periodic, 1);
        assert_eq!((c.configured, c.admitted, c.remaining), (2, 2, 0));
        assert!(c.reconciles());
    }

    #[test]
    fn total_passes_stay_within_periodic_plus_allowance_over_a_full_horizon() {
        // Worst case: a wake on EVERY tick of a 9000-tick horizon at cadence 90.
        let bound = validate_decision_bound(HORIZON, INTERVAL, Some(155)).unwrap();
        let mut b = metered(155);
        let (mut periodic_passes, mut extra_passes) = (0u64, 0u64);
        for tick in 0..=HORIZON {
            let due = periodic_due(tick, INTERVAL);
            let a = b.admit(tick, true, due);
            if due {
                periodic_passes += 1;
            } else if a.refill() {
                extra_passes += 1;
            }
            // Exactly the Host's rule: one pass iff cadence or admitted refill.
            assert_eq!(a.work_due(due), due || a.timing() == RefillTiming::ExtraPass);
            let c = b.counters().unwrap();
            assert!(c.reconciles());
            assert!(u64::from(c.admitted) <= 155);
        }
        assert_eq!(periodic_passes, bound.periodic);
        assert_eq!(extra_passes, 155);
        assert!(periodic_passes + extra_passes <= bound.total);
        let c = b.counters().unwrap();
        assert_eq!(u64::from(c.coincident_periodic), periodic_passes);
        assert_eq!(c.exhausted_at_tick, Some(extra_tick_of_nth(155)));
        // 9001 ticks - 101 periodic - 155 admitted == suppressed.
        assert_eq!(c.suppressed_after_exhaustion, 9001 - 101 - 155);
    }

    fn extra_tick_of_nth(n: u64) -> u64 {
        // Ticks 1.. excluding multiples of 90, counting from the first wake.
        let mut seen = 0;
        let mut tick = 0;
        while seen < n {
            tick += 1;
            if !periodic_due(tick, INTERVAL) {
                seen += 1;
            }
        }
        tick
    }

    #[test]
    fn periodic_selection_is_unchanged_by_wakes_budget_size_and_exhaustion() {
        // The set of cadence-due ticks that run a pass must be identical for an
        // unmetered baseline with no wakes, a generous budget and a spent budget.
        let baseline: Vec<u64> = (0..=HORIZON).filter(|t| periodic_due(*t, INTERVAL)).collect();
        for allowance in [1u64, 2, 155] {
            let mut b = metered(allowance);
            let mut ran = Vec::new();
            for tick in 0..=HORIZON {
                let due = periodic_due(tick, INTERVAL);
                let wake = tick % 7 == 3; // arbitrary deterministic wake pattern
                let a = b.admit(tick, wake, due);
                if due && a.work_due(due) {
                    ran.push(tick);
                }
            }
            assert_eq!(ran, baseline, "allowance {allowance}");
        }
    }

    #[test]
    fn counters_reconcile_after_arbitrary_interleavings() {
        // Deterministic pseudo-random walk; includes stale and repeated ticks.
        let mut b = metered(9);
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut tick = 0u64;
        for _ in 0..5000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            tick = match x % 5 {
                0 => tick.saturating_sub(x % 3),
                1 => tick,
                _ => tick + 1 + x % 40,
            };
            let a = b.admit(tick, x % 3 != 0, periodic_due(tick, INTERVAL));
            let c = b.counters().unwrap();
            assert!(c.reconciles(), "{c:?} after {a:?}");
            assert!(c.admitted <= c.configured);
        }
        assert_eq!(b.counters().unwrap().configured, 9);
    }
}
