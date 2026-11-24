//! Default-off bounded passive sidecar. No searches, observations, commands or RNG.
use ach_core::{ActorSnapshot,CommandResult,DecisionRecord,ProposalId,UnitRole};
use serde::Serialize;
use std::{fs::File,io::{self,Write},path::Path};

pub const SCHEMA:&str="ach-route-headroom-trace-v1";
pub const MAX_TRACE_BYTES:u64=1<<30;
pub const MAX_LINE_BYTES:usize=1<<20;
pub const MAX_POSE_FRAMES:u64=30001;
pub const MAX_DECISIONS:u64=30002;
pub const MAX_RESULT_FRAMES:u64=30001;

#[derive(Clone,Debug,Serialize)]
pub struct CaptureReport {
    pub schema:String,
    pub complete:bool,
    pub failure:Option<String>,
    pub bytes:u64,
    pub pose_frames:u64,
    pub decisions:u64,
    pub native_result_frames:u64,
    pub producer_frames:u64,
    pub last_pose_tick:Option<u64>,
    pub terminal_tick:Option<u64>,
    pub consumed_catalog_sha256:Option<String>,
    pub consumed_map_sha256:Option<String>,
}

struct LimitedBytes {bytes:Vec<u8>}
impl Write for LimitedBytes {
    fn write(&mut self,bytes:&[u8])->io::Result<usize> {
        if bytes.len()>MAX_LINE_BYTES.saturating_sub(self.bytes.len()) {
            return Err(io::Error::other("capture_line_limit"));
        }
        self.bytes.extend_from_slice(bytes);Ok(bytes.len())
    }
    fn flush(&mut self)->io::Result<()> {Ok(())}
}

pub struct HeadroomRecorder<W:Write> {writer:W,report:CaptureReport}
impl HeadroomRecorder<File> {
    pub fn create(path:&Path)->io::Result<Self> {
        // Exclusive create: evidence must never overwrite or append an old call.
        let file=File::options().write(true).create_new(true).open(path)?;
        Ok(Self::new(file))
    }
}
impl<W:Write> HeadroomRecorder<W> {
    pub fn new(writer:W)->Self {
        Self {writer,report:CaptureReport {schema:SCHEMA.into(),complete:true,failure:None,bytes:0,
            pose_frames:0,decisions:0,native_result_frames:0,producer_frames:0,last_pose_tick:None,terminal_tick:None,
            consumed_catalog_sha256:None,consumed_map_sha256:None}}
    }
    fn fail(&mut self,reason:&str) {if self.report.failure.is_none(){self.report.failure=Some(reason.into());}self.report.complete=false;}
    fn emit<T:Serialize>(&mut self,value:&T) {
        if !self.report.complete {return;}
        let mut encoded=LimitedBytes {bytes:Vec::new()};
        if serde_json::to_writer(&mut encoded,value).is_err() {self.fail("line_serialization_or_limit");return;}
        let bytes=encoded.bytes.len() as u64+1;
        if bytes>MAX_TRACE_BYTES.saturating_sub(self.report.bytes) {self.fail("trace_byte_limit");return;}
        // Count a possibly partial I/O write conservatively by the attempted
        // bounded length; any write failure makes the entire capture incomplete.
        self.report.bytes+=bytes;
        if self.writer.write_all(&encoded.bytes).and_then(|_|self.writer.write_all(b"\n")).is_err() {self.fail("trace_io_failure");}
    }
    pub fn on_snapshot(&mut self,side:u8,snapshot:&ActorSnapshot) {
        if side!=0 || !self.report.complete {return;}
        if snapshot.units.len()>16 || snapshot.units.iter().any(|u|u.definition.len()>128)
            || self.report.pose_frames>=MAX_POSE_FRAMES {self.fail("pose_input_or_frame_limit");return;}
        if snapshot.units.iter().filter(|u|u.active&&u.health>0.&&u.role==UnitRole::Combat).count()>1 {
            self.fail("more_than_one_actual_active_combat_mover");return;
        }
        if self.report.last_pose_tick.map_or(snapshot.tick.0!=0,|t|snapshot.tick.0!=t+1) {self.fail("observed_pose_tick_gap_or_repeat");return;}
        self.emit(&serde_json::json!({"kind":"actor_own_pose","tick":snapshot.tick.0,"own_units":snapshot.units}));
        self.report.pose_frames+=1;self.report.last_pose_tick=Some(snapshot.tick.0);
    }
    pub fn on_decision(&mut self,side:u8,record:&DecisionRecord,sequence:&dyn Fn(ProposalId)->Option<u64>) {
        if side!=0 || !self.report.complete {return;}
        if self.report.decisions>=MAX_DECISIONS || record.issued.len()>16 || record.ownership.len()>16 {
            self.fail("decision_input_or_frame_limit");return;
        }
        let events:Vec<_>=record.events.iter().filter(|e|e.event=="terrain_navigation").take(2).collect();
        if events.len()>1 || events.iter().any(|e|e.detail.len()>MAX_LINE_BYTES) {self.fail("producer_event_bound");return;}
        let producer=match events.first() {
            None=>None,
            Some(event)=>match serde_json::from_str::<serde_json::Value>(&event.detail) {
                Ok(value)=>{
                    if value.get("producer_evidence").is_none() || value["producer_evidence"]["overflow"]!=false {
                        self.fail("producer_evidence_missing_or_incomplete");return;
                    }
                    Some(value)
                },
                Err(_)=>{self.fail("invalid_producer_json");return;}
            }
        };
        let sequences:Vec<_>=record.issued.iter().map(|p|(p.id.0,sequence(p.id))).collect();
        #[derive(Serialize)]
        struct Decision<'a> {kind:&'static str,tick:u64,mission:&'a Option<ach_core::MissionOrder>,
            ownership:&'a [ach_core::OwnershipRecord],issued:&'a [ach_core::CommandProposal],
            native_sequences:Vec<(u64,Option<u64>)>,producer:Option<serde_json::Value>,producer_absence:Option<&'static str>}
        let produced=producer.is_some();
        self.emit(&Decision {kind:"decision",tick:record.tick.0,mission:&record.mission,ownership:&record.ownership,
            issued:&record.issued,native_sequences:sequences,producer,producer_absence:(!produced).then_some("no_route_producer_event_this_update")});
        self.report.decisions+=1;self.report.producer_frames+=u64::from(produced);
    }
    pub fn on_native_results(&mut self,side:u8,tick:u64,results:&[CommandResult]) {
        if side!=0 || results.is_empty() || !self.report.complete {return;}
        if self.report.native_result_frames>=MAX_RESULT_FRAMES || results.len()>16 {self.fail("native_result_bound");return;}
        self.emit(&serde_json::json!({"kind":"native_results","tick":tick,"results":results}));
        self.report.native_result_frames+=1;
    }
    pub fn finish(mut self,summary:&crate::EpisodeSummary)->CaptureReport {
        self.report.terminal_tick=Some(summary.ticks);
        self.emit(&serde_json::json!({"kind":"terminal","summary":summary,
            "last_observed_pose_tick":self.report.last_pose_tick,
            "terminal_pose":"not_inferred_from_summary_or_referee_success"}));
        if self.writer.flush().is_err(){self.fail("trace_flush_failure");}
        self.report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_limit_refuses_before_growth_beyond_fixed_cap() {
        let mut bytes=LimitedBytes {bytes:Vec::new()};
        assert_eq!(bytes.write(&vec![0;MAX_LINE_BYTES]).unwrap(),MAX_LINE_BYTES);
        assert!(bytes.write(&[1]).is_err());assert_eq!(bytes.bytes.len(),MAX_LINE_BYTES);
    }
    #[test]
    fn a_missing_observed_tick_exhausts_capture_without_bridging_motion() {
        let mut recorder=HeadroomRecorder::new(Vec::<u8>::new());
        let mut s=ActorSnapshot::empty(0,ach_core::Tick(0),ach_core::Point2::new(10.,10.));
        recorder.on_snapshot(0,&s);s.tick=ach_core::Tick(2);recorder.on_snapshot(0,&s);
        assert!(!recorder.report.complete);assert_eq!(recorder.report.pose_frames,1);
        assert_eq!(recorder.report.last_pose_tick,Some(0));
    }
    #[test]
    fn cap_failure_never_writes_beyond_byte_reservation_or_rearms() {
        let mut recorder=HeadroomRecorder::new(Vec::<u8>::new());
        recorder.report.bytes=MAX_TRACE_BYTES-1;
        recorder.emit(&"too large");assert!(!recorder.report.complete);assert!(recorder.writer.is_empty());
        recorder.emit(&0);assert!(recorder.writer.is_empty());
    }
    #[test]
    fn capture_io_failure_is_incomplete_and_does_not_escape_into_control() {
        struct Failure;
        impl Write for Failure {fn write(&mut self,_:&[u8])->io::Result<usize>{Err(io::Error::other("test"))}fn flush(&mut self)->io::Result<()>{Ok(())}}
        let mut recorder=HeadroomRecorder::new(Failure);recorder.emit(&1);assert!(!recorder.report.complete);
    }
}
