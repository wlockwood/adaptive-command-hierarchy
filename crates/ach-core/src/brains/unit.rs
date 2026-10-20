use crate::*;
pub struct ExecutionContext<'a> {
    pub roster: &'a Roster,
    pub expected_owner: ControllerId,
    pub mission: Option<MissionKey>,
    pub valid_until: Tick,
    pub next_id: &'a mut u64,
}
#[derive(Default)]
pub struct UnitExecutor;
impl UnitExecutor {
    pub fn propose(
        &self,
        out: &FormationOutput,
        c: &mut ExecutionContext<'_>,
    ) -> Vec<CommandProposal> {
        out.intents
            .iter()
            .filter_map(|i| {
                let token = c.roster.token(i.unit)?;
                if token.owner != c.expected_owner {
                    return None;
                }
                *c.next_id += 1;
                Some(CommandProposal {
                    id: ProposalId(*c.next_id),
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: c.mission,
                    valid_until: c.valid_until,
                    command: CoreCommand::CombatIntent {
                        unit: i.unit,
                        destination: Some(i.destination),
                        target: None,
                        pursuit: false,
                    },
                })
            })
            .collect()
    }
}
