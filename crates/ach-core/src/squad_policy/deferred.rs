use super::*;
use crate::{Region, UnitRole};

pub(super) const LOCAL_INPUTS: [&str; 11] = [
    "near_contact_share",
    "near_identified_coverage",
    "near_health_coverage",
    "friendly_known_dps_share",
    "friendly_known_hp_share",
    "nearest_relative_range",
    "nearest_visible_health_known",
    "nearest_visible_health",
    "plan_target_visible",
    "plan_target_relative_range",
    "plan_target_health",
];
const ROLE_WIDTH: usize = INPUT_NAMES.len() + ROLE_FEATURES.len();
const LATER_START: usize = ROLE_WIDTH + 1;
const LOCAL_START: usize = LATER_START + ROLE_WIDTH;
const CHANGE_START: usize = LOCAL_START + LOCAL_INPUTS.len();
const ELAPSED: usize = CHANGE_START + LOCAL_INPUTS.len();
const LATER_WINDOW: usize = ELAPSED + 1;

pub(super) fn deferred_input_names() -> Vec<String> {
    let role_names = INPUT_NAMES
        .into_iter()
        .chain(ROLE_FEATURES.map(|(name, _)| name));
    role_names
        .clone()
        .map(String::from)
        .chain(["opening_window".into()])
        .chain(
            role_names
                .chain(LOCAL_INPUTS)
                .map(|name| format!("later_{name}")),
        )
        .chain(LOCAL_INPUTS.map(|name| format!("later_change_{name}")))
        .chain(["later_elapsed_since_opening".into(), "later_window".into()])
        .collect()
}

/// Exact Tactical identity in both selectable windows of a deferred actor.
pub fn identity_model_with_deferred_role() -> Result<DensePolicy, CoreError> {
    let mut model = DensePolicy::zeroed(
        DEFERRED_ROLE_FEATURE_SCHEMA,
        deferred_input_names(),
        ACTION_NAMES.map(String::from).into(),
        0,
    )?;
    let stride = model.input_names.len() + 1;
    for action in 0..MODES.len() {
        let input = action * stride + 1 + BASELINE_START + action;
        model.parameters[input] = 1.;
        model.parameters[input + LATER_START] = 1.;
    }
    Ok(model)
}

/// Shared across subordinate platoons. Tactical at the opening leaves one
/// later free decision available after a formation has already been active.
#[derive(Clone, Copy, Default)]
pub(crate) enum DeferredSquadChoice {
    #[default]
    Opening,
    Waiting {
        tick: Tick,
        inputs: [f32; LOCAL_INPUTS.len()],
    },
    Closed,
}

impl DeferredSquadChoice {
    pub(crate) fn decide(
        &mut self,
        model: &DensePolicy,
        context: &SquadPolicyContext,
        role: Option<SquadRole>,
        tick: Tick,
        observe_local: impl FnOnce() -> [f32; LOCAL_INPUTS.len()],
        seed: Option<u64>,
    ) -> Result<SquadDecision, CoreError> {
        let mut inputs = vec![0.; LATER_WINDOW + 1];
        let free = context.mask.iter().filter(|&&enabled| enabled).count() > 1;
        let later = match *self {
            Self::Waiting {
                tick: opening,
                inputs,
            } if free && tick > opening && context.inputs[5..10].iter().any(|&x| x > 0.) => {
                Some((opening, inputs))
            }
            _ => None,
        };
        let offset = if later.is_some() { LATER_START } else { 0 };
        inputs[offset..offset + INPUT_NAMES.len()].copy_from_slice(&context.inputs);
        for (destination, (_, expected)) in inputs[offset + INPUT_NAMES.len()..offset + ROLE_WIDTH]
            .iter_mut()
            .zip(ROLE_FEATURES)
        {
            *destination = f32::from(role == Some(expected));
        }

        if let Some((opening, initial)) = later {
            let current = observe_local();
            inputs[LOCAL_START..CHANGE_START].copy_from_slice(&current);
            for (delta, (before, after)) in inputs[CHANGE_START..ELAPSED]
                .iter_mut()
                .zip(initial.into_iter().zip(current))
            {
                *delta = after - before;
            }
            inputs[ELAPSED] = ((tick.0 - opening.0) as f32 / 300.).min(1.);
            inputs[LATER_WINDOW] = 1.;
            let logits = model.logits(&inputs)?;
            let decision = choose_from_logits(context, inputs, &logits, seed)?;
            *self = Self::Closed;
            return Ok(decision);
        }

        if free && matches!(self, Self::Opening) {
            inputs[ROLE_WIDTH] = 1.;
            let logits = model.logits(&inputs)?;
            let decision = choose_from_logits(context, inputs, &logits, seed)?;
            let tactical = tactical_logits(context);
            let mut baseline = context
                .mask
                .iter()
                .position(|&legal| legal)
                .ok_or(CoreError::InvalidInput)?;
            for (index, &legal) in context.mask.iter().enumerate() {
                if legal && tactical[index] > tactical[baseline] {
                    baseline = index;
                }
            }
            *self = if decision.action == baseline {
                Self::Waiting {
                    tick,
                    inputs: observe_local(),
                }
            } else {
                Self::Closed
            };
            return Ok(decision);
        }

        choose_from_logits(context, inputs, tactical_logits(context), None)
    }
}

fn share(a: f32, b: f32) -> f32 {
    if a + b > 0. { a / (a + b) } else { 0.5 }
}

pub(crate) fn local_combat_inputs(
    snapshot: &ActorSnapshot,
    assignment: &SquadAssignment,
    region: Region,
) -> [f32; LOCAL_INPUTS.len()] {
    let own: Vec<_> = assignment
        .units
        .iter()
        .filter_map(|id| snapshot.own(*id))
        .filter(|unit| unit.active && unit.health > 0.)
        .collect();
    if own.is_empty() {
        return [0.; LOCAL_INPUTS.len()];
    }
    let mut center = Point2::new(0., 0.);
    let mut longest = 1.0_f32;
    let mut hp = 0.;
    let mut dps = 0.;
    for unit in &own {
        center.x += unit.position.x;
        center.z += unit.position.z;
        longest = longest.max(unit.range);
        hp += unit.health;
        if let Some(profile) = snapshot.profiles.get(&unit.definition) {
            dps += profile.combat.nominal_dps;
        }
    }
    center.x /= own.len() as f32;
    center.z /= own.len() as f32;
    let mut seen = 0.0_f32;
    let mut identified = 0.;
    let mut health_known = 0.;
    let mut enemy_dps = 0.;
    let mut enemy_hp = 0.;
    let mut closest = None;
    for contact in snapshot
        .current_contacts()
        .filter(|c| region.contains(c.position))
    {
        let profile = snapshot.profile_for_contact(contact);
        if profile.is_some_and(|p| p.role != UnitRole::Combat && p.combat.nominal_dps <= 0.) {
            continue;
        }
        let distance = own
            .iter()
            .map(|u| u.position.distance(contact.position))
            .min_by(f32::total_cmp)
            .expect("nonempty squad");
        if closest.as_ref().is_none_or(|(d, _)| distance < *d) {
            closest = Some((distance, contact.health_fraction));
        }
        if distance > 2. * longest {
            continue;
        }
        seen += 1.;
        if let Some(profile) = profile {
            identified += 1.;
            enemy_dps += profile.combat.nominal_dps;
            if let Some(fraction) = contact.health_fraction {
                health_known += 1.;
                enemy_hp += profile.health * fraction.clamp(0., 1.);
            }
        }
    }
    let (nearest, nearest_hp) = closest.map_or((1., None), |(d, h)| (share(d, longest), h));
    let own_target = assignment
        .target
        .and_then(|id| snapshot.own(id))
        .filter(|unit| unit.active && unit.health > 0.);
    let opposing_target = assignment
        .target
        .and_then(|id| snapshot.current_contacts().find(|c| c.id == id));
    let target = own_target
        .map(|u| (u.position, Some(u.health / u.max_health)))
        .or_else(|| opposing_target.map(|c| (c.position, c.health_fraction)));
    let (target_known, target_distance, target_health) =
        target.map_or((0., 1., 0.), |(position, health)| {
            (
                1.,
                share(center.distance(position), longest),
                health.unwrap_or(0.).clamp(0., 1.),
            )
        });
    [
        share(seen, 4.),
        identified / seen.max(1.),
        health_known / seen.max(1.),
        share(dps, enemy_dps),
        share(hp, enemy_hp),
        nearest,
        f32::from(nearest_hp.is_some()),
        nearest_hp.unwrap_or(0.).clamp(0., 1.),
        target_known,
        target_distance,
        target_health,
    ]
}
