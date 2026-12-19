//! Command-line front end. Run from an admin terminal.
//!   nullware status
//!   nullware gmode [on|off|toggle]
//!   nullware profile <balanced|performance|quiet|battery|gmode>
use nullware::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    com_init()?;
    let aw = Awcc::open()?;
    match args.as_slice() {
        [] | ["status"] => print_status(&aw),
        ["gmode"] | ["gmode", "toggle"] => {
            let on = toggle_gmode(&aw)?;
            println!("G-mode {}", if on { "ON" } else { "OFF" });
            Ok(())
        }
        ["gmode", "on"] => {
            if !aw.gmode()? {
                toggle_gmode(&aw)?;
            }
            println!("G-mode ON");
            Ok(())
        }
        ["gmode", "off"] => {
            if aw.gmode()? {
                toggle_gmode(&aw)?;
            }
            println!("G-mode OFF");
            Ok(())
        }
        ["profile", name] => {
            let p = Profile::parse(name).ok_or_else(|| Error(format!("unknown profile '{name}'")))?;
            set_profile_remembering(&aw, p)?;
            println!("Profile set: {}", p.name());
            Ok(())
        }
        ["profiles"] => {
            for p in aw.profiles() {
                println!("{}", p.name());
            }
            Ok(())
        }
        _ => {
            eprintln!("usage: nullware [status | profiles | gmode [on|off|toggle] | profile <name>]");
            Err(Error("bad arguments".into()))
        }
    }
}

fn print_status(aw: &Awcc) -> Result<()> {
    let s = aw.status()?;
    match s.profile {
        Some(p) => println!("Profile : {}", p.name()),
        None => println!("Profile : unknown (0x{:08X})", s.raw_profile),
    }
    println!("G-mode  : {}", if s.gmode { "ON" } else { "off" });
    for f in &s.fans {
        println!("{:<8}: {} RPM (max {}, boost {}%)", fan_label(f.id), f.rpm, f.max_rpm, f.boost);
    }
    for t in &s.temps {
        println!("{:<8}: {} C", temp_label(t.id), t.celsius);
    }
    let names: Vec<_> = aw.profiles().iter().map(|p| p.name()).collect();
    println!("Supports: {}", names.join(", "));
    Ok(())
}
