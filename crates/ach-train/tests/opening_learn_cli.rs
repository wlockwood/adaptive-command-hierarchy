//! Pure optimizer fixtures only: no simulator/native episodes are run.
use ach_core::opening_investment;
use ach_train::opening_ppo::{
    ACTION_NAMES, DecisionBehavior, FEATURE_SCHEMA, OpeningEpisode, OpeningPpoConfig,
    OpeningPpoState, OpeningStep, PairedReference,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ach-opening-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn write(&self, name: &str, value: &impl Serialize) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
        path
    }
    fn init(&self, name: &str, actor: &str) -> PathBuf {
        let config = self.write("config.json", &OpeningPpoConfig::new("fixture-reward-v1"));
        let out = self.path(name);
        good(&[
            "init",
            "--config",
            s(&config),
            "--actor",
            actor,
            "--max-episodes",
            "2",
            "--seed",
            "42",
            "--out",
            s(&out),
        ]);
        out
    }
    fn transition(&self, command: &str, from: &Path, to: &str, count: &str) -> PathBuf {
        let checkpoint = from.join("checkpoint.json");
        let out = self.path(to);
        good(&[
            command,
            "--checkpoint",
            s(&checkpoint),
            "--count",
            count,
            "--out",
            s(&out),
        ]);
        out
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ach-opening-learn"))
        .args(args)
        .output()
        .unwrap()
}
fn good(args: &[&str]) {
    let output = run(args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn bad(args: &[&str], message: &str) {
    let output = run(args);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(message),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn state(path: &Path) -> OpeningPpoState {
    OpeningPpoState::from_json(&fs::read_to_string(path.join("checkpoint.json")).unwrap()).unwrap()
}
fn json_file(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn evidence(
    f: &Fixture,
    actor: &OpeningPpoState,
    behavior: DecisionBehavior,
    id: &str,
) -> (PathBuf, PathBuf) {
    let inputs = vec![0.; opening_investment::FEATURE_COUNT];
    let mask = [true; 4];
    let logits = opening_investment::model_logits_f64(actor.actor(), &inputs).unwrap();
    let log_probability =
        opening_investment::masked_log_probabilities_f64(&logits, &mask).unwrap()[1] as f32;
    let episode = OpeningEpisode {
        episode_id: id.into(),
        pair_key: "fixture-pair".into(),
        side: 0,
        horizon_ticks: 10,
        decision_interval_ticks: 1,
        actor_update_index: actor.updates(),
        feature_schema: FEATURE_SCHEMA.into(),
        action_names: ACTION_NAMES.iter().map(|s| s.to_string()).collect(),
        reward_contract: "fixture-reward-v1".into(),
        reward: Some(2.),
        rejected_orders: 0,
        unresolved_jobs: 0,
        steps: vec![OpeningStep {
            side: 0,
            tick: 0,
            inputs,
            mask,
            action: 1,
            log_probability,
            behavior,
        }],
    };
    let reference = PairedReference {
        pair_key: "fixture-pair".into(),
        side: 0,
        horizon_ticks: 10,
        decision_interval_ticks: 1,
        reward_contract: "fixture-reward-v1".into(),
        reward: Some(1.),
        rejected_orders: 0,
        unresolved_jobs: 0,
    };
    (
        f.write(&format!("{id}-episodes.json"), &vec![episode]),
        f.write(&format!("{id}-references.json"), &vec![reference]),
    )
}
fn update(f: &Fixture, from: &Path, to: &str, episodes: &Path, references: &Path) -> PathBuf {
    let out = f.path(to);
    good(&[
        "update",
        "--checkpoint",
        s(&from.join("checkpoint.json")),
        "--episodes",
        s(episodes),
        "--references",
        s(references),
        "--out",
        s(&out),
    ]);
    out
}

#[test]
fn deterministic_initialization_sampled_update_and_checkpoint_continuation() {
    let f = Fixture::new();
    let a = f.init("a", "identity");
    let supplied = f.write(
        "supplied-actor.json",
        &opening_investment::identity_model().unwrap(),
    );
    let b = f.init("b", s(&supplied));
    assert_eq!(state(&a), state(&b));
    assert_eq!(
        state(&a).actor(),
        &opening_investment::identity_model().unwrap()
    );
    assert_eq!(state(&a).critic().hidden, 0);
    let ar = f.transition("reserve", &a, "ar", "2");
    let br = f.transition("reserve", &b, "br", "2");
    let (episodes, references) = evidence(&f, &state(&ar), DecisionBehavior::Sampled, "one");
    let au = update(&f, &ar, "au", &episodes, &references);
    let bu = update(&f, &br, "bu", &episodes, &references);
    assert_eq!(state(&au), state(&bu));
    assert_ne!(state(&au).actor(), state(&a).actor());
    assert_eq!(
        json_file(&au.join("receipt.json"))["learning"],
        "sampled_actor_optimization"
    );
    assert_eq!(state(&au).budget().outstanding(), 1);
    let (episodes, references) = evidence(&f, &state(&au), DecisionBehavior::Sampled, "two");
    let au2 = update(&f, &au, "au2", &episodes, &references);
    let bu2 = update(&f, &bu, "bu2", &episodes, &references);
    assert_eq!(state(&au2), state(&bu2));
    assert_eq!(state(&au2).budget().completed(), 2);
    assert_eq!(state(&au2).updates(), 2);
    assert_eq!(state(&a).budget().reserved(), 0);
}

#[test]
fn requires_reservation_preserves_failures_and_refuses_overwrite() {
    let f = Fixture::new();
    let a = f.init("a", "identity");
    let before = fs::read(a.join("checkpoint.json")).unwrap();
    let (episodes, references) = evidence(&f, &state(&a), DecisionBehavior::Teacher, "teacher");
    let denied = f.path("denied");
    bad(
        &[
            "update",
            "--checkpoint",
            s(&a.join("checkpoint.json")),
            "--episodes",
            s(&episodes),
            "--references",
            s(&references),
            "--out",
            s(&denied),
        ],
        "outstanding reserved",
    );
    assert!(!denied.exists());
    bad(
        &[
            "reserve",
            "--checkpoint",
            s(&a.join("checkpoint.json")),
            "--count",
            "3",
            "--out",
            s(&denied),
        ],
        "budget",
    );
    let ar = f.transition("reserve", &a, "ar", "2");
    let failed = f.transition("fail", &ar, "failed", "1");
    assert_eq!(state(&failed).budget().failed(), 1);
    let result = update(&f, &failed, "teacher-update", &episodes, &references);
    assert_eq!(state(&result).actor(), state(&a).actor());
    assert_ne!(state(&result).critic(), state(&a).critic());
    assert_eq!(state(&result).budget().failed(), 1);
    assert_eq!(
        json_file(&result.join("receipt.json"))["learning"],
        "critic_only_no_actor_learning"
    );
    bad(
        &[
            "reserve",
            "--checkpoint",
            s(&a.join("checkpoint.json")),
            "--count",
            "1",
            "--out",
            s(&a),
        ],
        "already exists",
    );
    assert_eq!(fs::read(a.join("checkpoint.json")).unwrap(), before);
}

#[test]
fn rejects_wrong_duplicate_and_nonfinite_actor_and_bad_flags() {
    let f = Fixture::new();
    let config = f.write("config.json", &OpeningPpoConfig::new("fixture-reward-v1"));
    let mut actor = opening_investment::identity_model().unwrap();
    actor.input_names[1] = actor.input_names[0].clone();
    let wrong = f.write("wrong.json", &actor);
    let out = f.path("invalid");
    bad(
        &[
            "init",
            "--config",
            s(&config),
            "--actor",
            s(&wrong),
            "--max-episodes",
            "2",
            "--seed",
            "1",
            "--out",
            s(&out),
        ],
        "opening actor",
    );
    actor = opening_investment::identity_model().unwrap();
    actor.feature_schema = "wrong-schema".into();
    let wrong = f.write("schema.json", &actor);
    bad(
        &[
            "init",
            "--config",
            s(&config),
            "--actor",
            s(&wrong),
            "--max-episodes",
            "2",
            "--seed",
            "1",
            "--out",
            s(&out),
        ],
        "opening actor",
    );
    let mut value = serde_json::to_value(opening_investment::identity_model().unwrap()).unwrap();
    value["parameters"][0] = Value::Null;
    let wrong = f.write("nonfinite.json", &value);
    bad(
        &[
            "init",
            "--config",
            s(&config),
            "--actor",
            s(&wrong),
            "--max-episodes",
            "2",
            "--seed",
            "1",
            "--out",
            s(&out),
        ],
        "invalid JSON",
    );
    bad(
        &["init", "--out", s(&out), "--out", s(&out)],
        "duplicate flag",
    );
    assert!(!out.exists());
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("external"));
}
