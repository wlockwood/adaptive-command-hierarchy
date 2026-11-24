//! Opt-in exact actor-input capture and deterministic Core-only replay.
//! Recording never supplies a fact, command or parent decision to the bot.
use crate::{AdapterError, err};
use ach_core::{team::*, *};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    sync::Arc,
};

pub const MAX_TRACE_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_SUPPORTED_TRACE_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_RECORD_BYTES: usize = 4 * 1024 * 1024;
const RESERVE_BYTES: usize = 4096;
/// Diagnostic capacity only; no policy/physics/ActorSnapshot input changes.
pub fn validate_trace_capacity(bytes: usize) -> Result<(), AdapterError> {
    if bytes <= RESERVE_BYTES || bytes > MAX_SUPPORTED_TRACE_BYTES {
        return Err(err("team trace capacity must exceed4096 and not exceed536870912 bytes"));
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
// External variant tags keep JSON's typed map-key deserializer intact for
// ActorSnapshot's BTreeMap<UnitId, _>; an internally tagged enum buffers those
// keys as strings before replay and cannot recover newtype u64 map keys.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Record {
    Header {
        schema: u32,
        config: TeamConfig,
        context: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trace_limit_bytes: Option<usize>,
    },
    Input {
        sequence: u64,
        final_observation: bool,
        reuse_terrain: bool,
        reuse_blockers: bool,
        snapshot: ActorSnapshot,
        feedback: AdapterFeedback,
    },
    Output {
        sequence: u64,
        step: TeamStep,
    },
    Failure {
        sequence: u64,
        tick: Tick,
        error: String,
    },
    Complete,
    Truncated {
        reason: String,
    },
}
struct LimitedBuffer {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for LimitedBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(std::io::Error::other("trace record bound"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn encode(record: &Record, limit: usize) -> Result<Vec<u8>, AdapterError> {
    let mut out = LimitedBuffer {
        bytes: vec![],
        limit: limit.min(MAX_RECORD_BYTES - 1),
    };
    serde_json::to_writer(&mut out, record).map_err(err)?;
    Ok(out.bytes)
}
pub(super) struct InputTrace {
    file: File,
    limit: usize,
    written: usize,
    sequence: u64,
    terminal: bool,
    problem: Option<String>,
    terrain: Option<Arc<TerrainKnowledge>>,
    blockers: Option<Arc<static_blockers::StaticBlockerInventory>>,
}
impl InputTrace {
    pub fn new(path: &Path, config: &TeamConfig) -> Result<Self, AdapterError> {
        Self::with_capacity(path, config, MAX_TRACE_BYTES)
    }
    pub fn with_capacity(path: &Path, config: &TeamConfig, limit: usize) -> Result<Self, AdapterError> {
        validate_trace_capacity(limit)?;
        Self::create(path, config, limit, (limit != MAX_TRACE_BYTES).then_some(limit))
    }
    #[cfg(test)]
    fn with_limit(path: &Path, config: &TeamConfig, limit: usize) -> Result<Self, AdapterError> {
        Self::create(path, config, limit, None)
    }
    fn create(path: &Path, config: &TeamConfig, limit: usize, declared: Option<usize>) -> Result<Self, AdapterError> {
        if limit <= RESERVE_BYTES {
            return Err(err("team trace limit below metadata reserve"));
        }
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(err)?;
        let mut trace = Self {
            file,
            limit,
            written: 0,
            sequence: 0,
            terminal: false,
            problem: None,
            terrain: None,
            blockers: None,
        };
        trace.write(&Record::Header {
            schema: 1,
            config: config.clone(),
            context: "standard TeamRuntime::new; no external pre-step setters".into(),
            trace_limit_bytes: declared,
        });
        if let Some(problem) = trace.problem.as_ref() {
            return Err(err(problem.clone()));
        }
        trace.file.sync_data().map_err(err)?;
        Ok(trace)
    }
    fn truncate(&mut self, reason: String) {
        if self.terminal {
            return;
        }
        self.problem = Some(reason.clone());
        self.terminal = true;
        if let Ok(mut bytes) = encode(&Record::Truncated { reason }, RESERVE_BYTES - 1) {
            bytes.push(b'\n');
            if bytes.len() <= self.limit.saturating_sub(self.written)
                && self.file.write_all(&bytes).is_ok() {
                    self.written += bytes.len();
                }
        }
        let _ = self.file.sync_data();
    }
    fn write(&mut self, record: &Record) {
        if self.terminal {
            return;
        }
        let remaining = self
            .limit
            .saturating_sub(RESERVE_BYTES)
            .saturating_sub(self.written);
        let mut bytes = match encode(record, remaining.saturating_sub(1)) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.truncate(error.to_string());
                return;
            }
        };
        bytes.push(b'\n');
        if let Err(error) = self.file.write_all(&bytes).and_then(|_| self.file.flush()) {
            self.problem = Some(format!("team trace I/O: {error}"));
            self.terminal = true;
            return;
        }
        self.written += bytes.len();
    }
    pub fn input(
        &mut self,
        snapshot: &ActorSnapshot,
        feedback: &AdapterFeedback,
        final_observation: bool,
    ) {
        if self.terminal {
            return;
        }
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.truncate("trace sequence overflow".into());
            return;
        };
        self.sequence = sequence;
        let reuse_terrain = snapshot
            .known_terrain
            .as_ref()
            .zip(self.terrain.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(a, b));
        let reuse_blockers = snapshot
            .known_static_blockers
            .as_ref()
            .zip(self.blockers.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(a, b));
        let mut captured = snapshot.clone();
        if reuse_terrain {
            captured.known_terrain = None;
        }
        if reuse_blockers {
            captured.known_static_blockers = None;
        }
        self.write(&Record::Input {
            sequence,
            final_observation,
            reuse_terrain,
            reuse_blockers,
            snapshot: captured,
            feedback: feedback.clone(),
        });
        self.terrain.clone_from(&snapshot.known_terrain);
        self.blockers.clone_from(&snapshot.known_static_blockers);
    }
    pub fn output(&mut self, step: &TeamStep) {
        self.write(&Record::Output {
            sequence: self.sequence,
            step: step.clone(),
        });
    }
    pub fn failure(&mut self, tick: Tick, error: String) {
        self.write(&Record::Failure {
            sequence: self.sequence,
            tick,
            error,
        });
        self.terminal = true;
        let _ = self.file.sync_data();
    }
    pub fn complete(&mut self) -> Result<(), AdapterError> {
        self.write(&Record::Complete);
        self.terminal = true;
        if let Some(problem) = &self.problem {
            return Err(err(problem.clone()));
        }
        self.file.sync_data().map_err(err)
    }
    pub fn unsupported_context(&mut self, reason: &str) {
        self.truncate(format!("unsupported external context: {reason}"));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplayReport {
    pub verified_inputs: u64,
    pub verified_outputs: u64,
    pub failure_tick: Option<Tick>,
    pub failure_error: Option<String>,
    pub worlds_constructed: u64,
}
/// Replay captured, post-adapter actor inputs through a fresh standard
/// TeamRuntime. Requires exact successful outputs and the exact terminal error.
/// This constructs no World, movement kernel, policy parent or native process.
pub fn replay(path: &Path) -> Result<ReplayReport, AdapterError> {
    replay_with_capacity(path, MAX_TRACE_BYTES)
}
/// Explicit per-study reader budget. The header must declare a matching or
/// smaller capacity; a large trace never raises this selected budget itself.
pub fn replay_with_capacity(path: &Path, limit: usize) -> Result<ReplayReport, AdapterError> {
    validate_trace_capacity(limit)?;
    let file = File::open(path).map_err(err)?;
    let file_bytes = file.metadata().map_err(err)?.len();
    if file_bytes > limit as u64 {
        return Err(err("team trace byte bound exceeded"));
    }
    let mut reader = BufReader::new(file);
    let mut runtime: Option<TeamRuntime> = None;
    let mut terrain = None;
    let mut blockers = None;
    let mut pending: Option<(u64, Tick, Result<TeamStep, String>)> = None;
    let mut sequence = 0;
    let mut outputs = 0;
    let mut terminal = false;
    let mut failure_tick = None;
    let mut failure_error = None;
    loop {
        let mut bytes = vec![];
        let count = std::io::Read::take(&mut reader, (MAX_RECORD_BYTES + 1) as u64)
            .read_until(b'\n', &mut bytes)
            .map_err(err)?;
        if count == 0 {
            break;
        }
        if terminal || count > MAX_RECORD_BYTES || bytes.last() != Some(&b'\n') {
            return Err(err("invalid or overlong team trace record"));
        }
        let record: Record = serde_json::from_slice(&bytes).map_err(err)?;
        match record {
            Record::Header {
                schema,
                config,
                context,
                trace_limit_bytes,
            } => {
                if runtime.is_some()
                    || sequence != 0
                    || schema != 1
                    || context != "standard TeamRuntime::new; no external pre-step setters"
                {
                    return Err(err("unsupported team trace header/context"));
                }
                let declared = trace_limit_bytes.unwrap_or(MAX_TRACE_BYTES);
                validate_trace_capacity(declared)?;
                if declared > limit || file_bytes > declared as u64 {
                    return Err(err("team trace capacity differs from selected reader/header budget"));
                }
                runtime = Some(TeamRuntime::new(config)?);
            }
            Record::Input {
                sequence: next,
                final_observation,
                reuse_terrain,
                reuse_blockers,
                mut snapshot,
                feedback,
            } => {
                if pending.is_some() || next != sequence + 1 {
                    return Err(err("team trace input sequence mismatch"));
                }
                if reuse_terrain {
                    if snapshot.known_terrain.is_some() || terrain.is_none() {
                        return Err(err("invalid terrain reference"));
                    }
                    snapshot.known_terrain.clone_from(&terrain);
                }
                if reuse_blockers {
                    if snapshot.known_static_blockers.is_some() || blockers.is_none() {
                        return Err(err("invalid blocker reference"));
                    }
                    snapshot.known_static_blockers.clone_from(&blockers);
                }
                terrain.clone_from(&snapshot.known_terrain);
                blockers.clone_from(&snapshot.known_static_blockers);
                let runtime = runtime
                    .as_mut()
                    .ok_or_else(|| err("team trace lacks header"))?;
                let result = if final_observation {
                    runtime
                        .observe_final(&snapshot, &feedback)
                        .map(|decision| TeamStep {
                            commands: vec![],
                            decision,
                        })
                } else {
                    runtime.step(&snapshot, &feedback)
                };
                sequence = next;
                pending = Some((next, snapshot.tick, result.map_err(|e| e.to_string())));
            }
            Record::Output {
                sequence: expected,
                step,
            } => {
                let (actual, _, result) = pending
                    .take()
                    .ok_or_else(|| err("team trace output lacks input"))?;
                let same=if let Ok(actual_step)=&result {
                    // Compare canonical bytes as well as structure: signed
                    // floating zero must not be silently normalized by Eq.
                    encode(&Record::Output {sequence:actual,step:actual_step.clone()},MAX_RECORD_BYTES)?
                        ==encode(&Record::Output {sequence:expected,step},MAX_RECORD_BYTES)?
                } else {false};
                if expected != actual || !same {
                    return Err(err(format!(
                        "team replay output mismatch at sequence {expected}; actual error: {:?}",result.as_ref().err()
                    )));
                }
                outputs += 1;
            }
            Record::Failure {
                sequence: expected,
                tick,
                error,
            } => {
                let (actual, actual_tick, result) = pending
                    .take()
                    .ok_or_else(|| err("team trace failure lacks input"))?;
                if expected != actual
                    || tick != actual_tick
                    || result.as_ref().err() != Some(&error)
                {
                    return Err(err("team replay failure mismatch"));
                }
                failure_tick = Some(tick);
                failure_error = Some(error);
                terminal = true;
            }
            Record::Complete => {
                if runtime.is_none() || pending.is_some() {
                    return Err(err("incomplete team trace"));
                }
                terminal = true;
            }
            Record::Truncated { reason } => {
                return Err(err(format!("team trace truncated: {reason}")));
            }
        }
    }
    if !terminal || pending.is_some() {
        return Err(err("team trace lacks a terminal disposition"));
    }
    Ok(ReplayReport {
        verified_inputs: sequence,
        verified_outputs: outputs,
        failure_tick,
        failure_error,
        worlds_constructed: 0,
    })
}
#[cfg(test)]
#[path = "team_input_trace_tests.rs"]
mod tests;
