//! Command-line front end. Run from an admin terminal.
//!   nullware status
//!   nullware gmode [on|off|toggle]
//!   nullware profile <balanced|performance|quiet|battery|gmode>
//!   nullware rgb <color> [color...] [--save]   e.g. rgb #ff2d55, rgb red blue, rgb 255,0,0
//!   nullware rgb brightness <0-100>
//!   nullware rgb info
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
    if let ["rgb", rest @ ..] = args.as_slice() {
        return rgb_cmd(rest);
    }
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
            eprintln!("usage: nullware [status | profiles | gmode [on|off|toggle] | profile <name> | rgb ...]");
            eprintln!("       nullware rgb info | rgb <color> [color...] [--save] | rgb brightness <0-100> | rgb off [--save]");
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

fn rgb_cmd(args: &[&str]) -> Result<()> {
    use nullware::rgb::{Keyboard, Rgb};
    let kb = Keyboard::open()?;
    let save = args.contains(&"--save");
    let args: Vec<&str> = args.iter().copied().filter(|a| *a != "--save").collect();
    match args.as_slice() {
        [] | ["info"] => {
            let i = kb.info()?;
            println!("Controller: 187C:{:04X}", i.pid);
            println!("Firmware  : {}", i.firmware);
            println!("Platform  : 0x{:04X}", i.platform);
            println!("Zones     : {}", i.zones);
            Ok(())
        }
        ["brightness", n] => {
            let n: u8 = n.parse().map_err(|_| Error("brightness must be 0-100".into()))?;
            kb.set_brightness(n)?;
            println!("Brightness {}%", n.min(100));
            Ok(())
        }
        colors => {
            let parsed = colors
                .iter()
                .map(|c| Rgb::parse(c).ok_or_else(|| Error(format!("can't read color '{c}'"))))
                .collect::<Result<Vec<_>>>()?;
            kb.set_colors(&parsed, save)?;
            let list: Vec<String> = parsed.iter().map(|c| c.to_string()).collect();
            println!(
                "Keyboard: {} across {} zones{}",
                list.join(" "),
                kb.zone_count(),
                if save { " (saved as power-on default)" } else { "" }
            );
            Ok(())
        }
    }
}
