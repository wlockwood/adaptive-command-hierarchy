//! Register a declared native mechanics fixture before an external test runner.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 4 {
        return Err("use ach-register-qualification MANIFEST STAGE CASE MAX_TICKS; registration only, no simulation".into());
    }
    let call = ach_minibar::opening::register_manifest_call(
        std::path::Path::new(&args[0]),
        &args[1],
        &args[2],
        args[3].parse()?,
        false,
    )?;
    println!("Registered native call {call}; no simulation executed.");
    Ok(())
}
