use ach_train::{RewardProfile, gradient_training::GradientTrainingConfig};
use serde_json::{Value, json};

/// Preserve the reward under test, including the legacy profile omitted by
/// normal serialization. Fresh test runs acknowledge their research scope.
pub fn wire(config: &GradientTrainingConfig) -> Value {
    let mut wire = serde_json::to_value(config).unwrap();
    wire["reward_profile"] = json!(config.reward_profile);
    if config.reward_profile != RewardProfile::ResourceValueV3 {
        wire["allow_unsafe_reward"] = json!(true);
    }
    wire["research_only"] = json!(true);
    wire
}
