use crate::*;
pub struct StrategicDirective {
    pub doctrine: Doctrine,
    pub authorization: Authorization,
}
#[derive(Default)]
pub struct StrategyController;
impl StrategyController {
    pub fn update(&mut self, config: &BotConfig, s: &ActorSnapshot) -> StrategicDirective {
        StrategicDirective {
            doctrine: config.doctrine,
            authorization: Authorization {
                id: AuthorizationId(1),
                limit: config.budget,
                expires: Tick(s.tick.0.saturating_add(config.expires.0)),
            },
        }
    }
}
