//! Bounded Core-only replay of retained actor inputs. Constructs no World.
use std::path::PathBuf;

fn execute(args: impl IntoIterator<Item=String>) -> Result<(),String> {
    let mut args=args.into_iter();let mut path=None;let mut capacity=None;
    while let Some(arg)=args.next() {
        if arg=="--max-trace-bytes" {
            if capacity.is_some() {return Err("duplicate --max-trace-bytes".into());}
            capacity=Some(args.next().ok_or("missing trace capacity")?.parse::<usize>().map_err(|_|"invalid trace capacity")?);
        } else if arg.starts_with("--") || path.is_some() {
            return Err("use team-input-replay FILE [--max-trace-bytes BYTES]".into());
        } else {path=Some(PathBuf::from(arg));}
    }
    let capacity=capacity.unwrap_or(ach_minibar::team_host::input_trace::MAX_TRACE_BYTES);
    ach_minibar::team_host::input_trace::validate_trace_capacity(capacity).map_err(|e|e.to_string())?;
    let path=path.ok_or("use team-input-replay FILE [--max-trace-bytes BYTES]")?;
    let report=ach_minibar::team_host::input_trace::replay_with_capacity(&path,capacity).map_err(|e|e.to_string())?;
    println!("{}",serde_json::to_string(&report).map_err(|e|e.to_string())?);
    Ok(())
}
fn main() {
    if let Err(error)=execute(std::env::args().skip(1)) {
        eprintln!("team-input-replay: {error}");std::process::exit(2);
    }
}
