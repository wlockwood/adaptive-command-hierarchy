//! Stable side and ordinal reservations for firing and objective cohorts.
use super::*;

impl CombatPositioner {
    pub(super) fn flank(&mut self, id: UnitId) -> (f32, usize) {
        if let Some(&slot) = self.flanks.get(&id) {
            return slot;
        }
        let left = self.flanks.values().filter(|(side, _)| *side < 0.0).count();
        let right = self.flanks.len() - left;
        let side = if left <= right { -1.0 } else { 1.0 };
        self.reserve_flank(id, side)
    }

    pub(super) fn prepare_flanks(
        &mut self,
        cohort: Vec<(UnitId, Point2)>,
        focus: Point2,
        axis: (f32, f32),
    ) {
        let mut new: Vec<_> = cohort
            .into_iter()
            .filter(|(id, _)| !self.flanks.contains_key(id))
            .map(|(id, p)| {
                let lateral = -(p.x - focus.x) * axis.1 + (p.z - focus.z) * axis.0;
                // Sub-unit offsets do not establish a meaningful side. This
                // also gives centered members a deterministic balanced tie.
                (id, if lateral.abs() <= 1.0 { 0.0 } else { lateral })
            })
            .collect();
        new.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let left = self.flanks.values().filter(|(side, _)| *side < 0.0).count();
        let right = self.flanks.len() - left;
        let cost = |cut: usize| {
            new.iter()
                .enumerate()
                .map(|(index, (_, lateral))| {
                    if (index < cut && *lateral > 0.0) || (index >= cut && *lateral < 0.0) {
                        f64::from(lateral.abs())
                    } else {
                        0.0
                    }
                })
                .sum::<f64>()
        };
        let cut = (0..=new.len())
            .min_by(|a, b| {
                (left + a)
                    .abs_diff(right + new.len() - a)
                    .cmp(&(left + b).abs_diff(right + new.len() - b))
                    .then_with(|| cost(*a).total_cmp(&cost(*b)))
                    .then_with(|| b.cmp(a))
            })
            .expect("cohort always has an empty cut");
        // Inner angular slots go to members nearest the axis; survivors keep
        // their cached side and ordinal even when casualties leave holes.
        for (side, members) in [(-1.0, &new[..cut]), (1.0, &new[cut..])] {
            let mut members: Vec<_> = members.iter().collect();
            members.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()).then_with(|| a.0.cmp(&b.0)));
            for &(id, _) in members {
                self.reserve_flank(id, side);
            }
        }
    }

    fn reserve_flank(&mut self, id: UnitId, side: f32) -> (f32, usize) {
        let ordinal = (0..)
            .find(|ordinal| {
                !self
                    .flanks
                    .values()
                    .any(|&(s, o)| s == side && o == *ordinal)
            })
            .expect("finite allocated slots");
        self.flanks.insert(id, (side, ordinal));
        (side, ordinal)
    }
}
