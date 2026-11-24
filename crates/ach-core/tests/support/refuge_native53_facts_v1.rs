//! Local source-regression projections. Static public map/profile/class facts
//! are explicitly inherited; dynamic fields and callbacks are retained native
//! rows. These tests neither construct a World nor claim a complete replay.
use crate::*;
use serde_json::{json, Value};

pub(super) fn storage() -> (ActorSnapshot, MissionOrder, Value) {
    let value: Value = serde_json::from_str(include_str!("../fixtures/refuge-native53-storage-v1.json")).unwrap();
    let snapshot: ActorSnapshot = serde_json::from_value(value["snapshot"].clone()).unwrap();
    snapshot.validate().unwrap();
    let order: MissionOrder = serde_json::from_value(value["order"].clone()).unwrap();
    order.validate(snapshot.tick).unwrap();
    (snapshot, order, value)
}

pub(super) struct RecoveryFrame {
    pub snapshot: ActorSnapshot,
    pub feedback: AdapterFeedback,
    pub issued: Vec<CommandProposal>,
}

pub(super) fn recovery() -> (Value, MissionOrder, Vec<RecoveryFrame>, Roster) {
    let value: Value = serde_json::from_str(include_str!("../fixtures/refuge-native53-recovery-v1.json")).unwrap();
    let order: MissionOrder = serde_json::from_value(value["order"].clone()).unwrap();
    let mut frames = Vec::new();
    for row in value["frames"].as_array().unwrap() {
        let mut snapshot = value["initial_snapshot"].clone();
        snapshot["tick"] = row["tick"].clone();
        for unit in row["units"].as_array().unwrap() {
            let target = snapshot["units"].as_array_mut().unwrap().iter_mut()
                .find(|u| u["id"] == unit[0]).unwrap();
            target["position"] = json!({"x":unit[1],"z":unit[2]});
            target["health"] = unit[3].clone();
            target["active"] = unit[4].clone();
        }
        let mut kinematics = serde_json::Map::new();
        for unit in row["kinematics"].as_array().unwrap() {
            let mut fact = json!({"heading":unit[1]});
            if !unit[2].is_null() { fact["realized_velocity"] = unit[2].clone(); }
            kinematics.insert(unit[0].as_u64().unwrap().to_string(), fact);
        }
        snapshot["own_kinematics"] = Value::Object(kinematics);
        let mut motion = serde_json::Map::new();
        for unit in row["motion"].as_array().unwrap() {
            let mut fact = json!({"braking_only":unit[3]});
            if !unit[1].is_null() { fact["drive_speed"] = unit[1].clone(); }
            if !unit[2].is_null() { fact["route_destination"] = unit[2].clone(); }
            motion.insert(unit[0].as_u64().unwrap().to_string(), fact);
        }
        snapshot["own_ground_motion"] = Value::Object(motion);
        for status in snapshot["own_ground_updates"].as_object_mut().unwrap().values_mut() {
            status["observed_at"] = row["clock"][0].clone();
            status["combat_time"] = row["clock"][1].clone();
        }
        snapshot["contacts"] = row["contacts"].clone();
        let snapshot: ActorSnapshot = serde_json::from_value(snapshot).unwrap();
        snapshot.validate().unwrap();
        frames.push(RecoveryFrame { snapshot,
            feedback: serde_json::from_value(row["feedback"].clone()).unwrap(),
            issued: serde_json::from_value(row["issued"].clone()).unwrap() });
    }
    let mut roster = Roster::default();
    for row in value["ownership"].as_array().unwrap() {
        let id = UnitId(row["unit"].as_u64().unwrap());
        let owner = ControllerId(row["owner"].as_u64().unwrap());
        let role = frames[0].snapshot.own(id).unwrap().role;
        roster.insert(id, owner, role).unwrap();
        assert_eq!(roster.token(id), Some(OwnershipToken { owner, epoch: row["epoch"].as_u64().unwrap() }));
    }
    (value, order, frames, roster)
}
