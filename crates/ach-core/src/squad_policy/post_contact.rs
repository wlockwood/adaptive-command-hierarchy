use super::*;

/// The override can last for one complete executor dwell. The same-tick
/// handoff may shorten this interval when the learned authority expires.
pub(crate) const OVERRIDE_TICKS: u64 = crate::formations::FORMATION_DWELL_TICKS;

const EXTRA_NAMES: [&str; 3] = [
    "in_known_enemy_reach",
    "has_return_fire_reach",
    "post_contact_window",
];

pub(super) fn input_names() -> impl Iterator<Item = &'static str> {
    INPUT_NAMES
        .into_iter()
        .chain(ROLE_FEATURES.map(|(name, _)| name))
        .chain(deferred::LOCAL_INPUTS)
        .chain(EXTRA_NAMES)
}

/// Greedy Tactical identity, including at the eligible post-contact poll.
pub fn identity_model_with_post_contact_role() -> Result<DensePolicy, CoreError> {
    Ok(with_tactical_prior(DensePolicy::zeroed(
        POST_CONTACT_FEATURE_SCHEMA,
        input_names().map(String::from).collect(),
        ACTION_NAMES.map(String::from).into(),
        0,
    )?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostContactEvent {
    Activated,
    Expired,
    LocalContactLost,
    UnsafeHold,
    AssignmentChanged,
    AuthorityLost,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ContactReach {
    pub(crate) local_contact: bool,
    exposed: bool,
    return_fire: bool,
}

impl ContactReach {
    pub(crate) fn observe(a: &SquadAssignment, s: &ActorSnapshot) -> Self {
        let mut reach = Self::default();
        let mut range_context = None;
        for enemy in s.current_contacts() {
            if enemy.health_fraction == Some(0.) {
                continue;
            }
            let armed_enemy = s.profile_for_contact(enemy).filter(|profile| {
                profile.range > 0. && (profile.damage > 0. || profile.combat.nominal_dps > 0.)
            });
            let allowed = a.region.contains(enemy.position);
            for unit in a
                .units
                .iter()
                .filter_map(|id| s.own(*id))
                .filter(|u| u.active && u.health > 0.)
            {
                let distance = unit.position.distance(enemy.position);
                // Require known incoming nominal reach even at the far edge
                // of the contact's reported uncertainty. Possible return
                // fire is enough to avoid suppressing Hold.
                let incoming = armed_enemy.and_then(|p| {
                    if p.combat.range_envelope.is_none() {
                        Some(p.range)
                    } else {
                        range_context
                            .get_or_insert_with(|| crate::combat_range::CombatRangeContext::new(s))
                            .contact_primary_reach(enemy, unit)
                    }
                });
                let exposed = incoming.is_some_and(|r| distance + enemy.position_error <= r);
                let own = s.profiles.get(&unit.definition);
                let weapon = unit.range > 0.
                    && own.is_none_or(|profile| {
                        profile.damage > 0. || profile.combat.nominal_dps > 0.
                    });
                let outgoing = if own.is_some_and(|p| p.combat.range_envelope.is_some()) {
                    range_context
                        .get_or_insert_with(|| crate::combat_range::CombatRangeContext::new(s))
                        .primary_reach_at(unit, unit.position, enemy)
                } else {
                    Some(unit.range)
                };
                let reachable = allowed
                    && weapon
                    && outgoing.is_some_and(|r| distance - enemy.position_error <= r);
                reach.local_contact |= (allowed && exposed) || reachable;
                reach.exposed |= exposed;
                reach.return_fire |= reachable && armed_enemy.is_some();
            }
        }
        reach
    }

    pub(crate) fn unsafe_hold(self) -> bool {
        self.exposed && !self.return_fire
    }
}

/// Return whether the single window was evaluated. Unsafe scripted Hold
/// stays scripted, while learned Hold cannot enter the candidate set.
pub(crate) fn choose(
    context: &SquadPolicyContext,
    a: &SquadAssignment,
    s: &ActorSnapshot,
    role: Option<SquadRole>,
    reach: ContactReach,
    offer: Option<(&DensePolicy, Option<u64>)>,
    leased: Option<FormationMode>,
) -> Result<(SquadDecision, bool), CoreError> {
    let tactical = tactical_logits(context);
    let mut inputs = context.inputs.to_vec();
    inputs.extend(ROLE_FEATURES.map(|(_, expected)| f32::from(role == Some(expected))));
    if let Some((model, seed)) = offer.filter(|_| {
        context.mask.iter().filter(|&&legal| legal).count() > 1
            && !(reach.unsafe_hold() && context.tactical == FormationMode::Hold)
    }) {
        inputs.extend(local_combat_inputs(s, a, a.region));
        inputs.extend([f32::from(reach.exposed), f32::from(reach.return_fire), 1.]);
        let mut legal = context.clone();
        if reach.unsafe_hold() {
            legal.mask[HOLD] = false;
        }
        let logits = model.logits(&inputs)?;
        return Ok((choose_from_logits(&legal, inputs, &logits, seed)?, true));
    }
    inputs.resize(input_names().count(), 0.);
    let mut held = [0.; 5];
    let logits = if let Some(mode) = leased {
        held[action_index(mode)] = 1.;
        held.as_slice()
    } else {
        tactical
    };
    Ok((choose_from_logits(context, inputs, logits, None)?, false))
}
