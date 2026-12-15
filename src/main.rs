#![forbid(unsafe_code)]
//! SigmaOS-ab-boot-slot CLI — A/B boot slot management.
//!
//!   ab-slot list                  Show both slots + current
//!   ab-slot init SLOT VERSION     Create/update a slot
//!   ab-slot current [SLOT]        Show or switch current slot
//!   ab-slot mark-good SLOT        Mark slot good (commit boot)
//!   ab-slot mark-bad SLOT         Mark slot bad
//!   ab-slot tries SLOT            Decrement boot tries
//!   ab-slot decide                Which slot boots next
//!   ab-slot booted                Slot for the running boot
//!
//! Env: SIGMAOS_SLOT_ROOT (default /boot/sigmaos/slots).

use std::path::PathBuf;
use std::process::ExitCode;

use ab_boot_slot::{
    booted_slot, current_slot, decide_next, decrement_tries, list_slots, mark_slot, set_current,
    set_slot, Slot, SlotId, SlotStatus,
};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-ab-boot-slot: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-ab-boot-slot <command>\n\
         \n\
         commands:\n\
         \x20 list\n\
         \x20 init SLOT VERSION [--tries N] [--priority N]\n\
         \x20 current [SLOT]\n\
         \x20 mark-good SLOT\n\
         \x20 mark-bad SLOT\n\
         \x20 tries SLOT\n\
         \x20 decide\n\
         \x20 booted";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn root() -> PathBuf {
    std::env::var_os("SIGMAOS_SLOT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/boot/sigmaos/slots"))
}

fn parse_slot(s: &str) -> Result<SlotId, String> {
    SlotId::parse(s).ok_or_else(|| format!("invalid slot '{s}' (want a|b)"))
}

fn print_slot(s: &ab_boot_slot::Slot, cur: Option<SlotId>) {
    let marker = if Some(s.id) == cur { "*" } else { " " };
    println!(
        "{} {} version={} tries_left={} priority={} status={}",
        marker,
        s.id,
        s.version,
        s.tries_left,
        s.priority,
        s.status.as_str()
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    let root = root();
    match args[0].as_str() {
        "list" => match list_slots(&root) {
            Ok((a, b)) => {
                let cur = current_slot(&root).ok().flatten();
                println!(
                    "current: {}",
                    cur.map(|c| c.to_string()).unwrap_or_else(|| "-".into())
                );
                for s in [a, b].into_iter().flatten() {
                    print_slot(&s, cur);
                }
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "init" => {
            if args.len() < 3 {
                usage();
            }
            let id = match parse_slot(&args[1]) {
                Ok(i) => i,
                Err(e) => return fail(e),
            };
            let mut slot = Slot::new(id, args[2].clone());
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--tries" => {
                        slot.tries_left = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(3);
                        i += 1;
                    }
                    "--priority" => {
                        slot.priority = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                        i += 1;
                    }
                    "--status" => {
                        slot.status = args
                            .get(i + 1)
                            .map(|v| SlotStatus::parse(v))
                            .unwrap_or(SlotStatus::Unknown);
                        i += 1;
                    }
                    _ => return fail(format_args!("unknown option {}", args[i])),
                }
                i += 1;
            }
            match set_slot(&root, &slot) {
                Ok(()) => {
                    println!("slot {} initialized (version {})", id, slot.version);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "current" => {
            if let Some(s) = args.get(1) {
                match parse_slot(s) {
                    Ok(id) => match set_current(&root, id) {
                        Ok(()) => {
                            println!("current → {}", id);
                            ExitCode::SUCCESS
                        }
                        Err(e) => fail(e),
                    },
                    Err(e) => fail(e),
                }
            } else {
                match current_slot(&root) {
                    Ok(Some(id)) => {
                        println!("{id}");
                        ExitCode::SUCCESS
                    }
                    Ok(None) => {
                        println!("-");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                }
            }
        }
        "mark-good" | "mark-bad" => {
            let Some(s) = args.get(1) else { usage() };
            let id = match parse_slot(s) {
                Ok(i) => i,
                Err(e) => return fail(e),
            };
            match mark_slot(&root, id, args[0] == "mark-good") {
                Ok(()) => {
                    println!(
                        "slot {} marked {}",
                        id,
                        if args[0] == "mark-good" {
                            "good"
                        } else {
                            "bad"
                        }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "tries" => {
            let Some(s) = args.get(1) else { usage() };
            let id = match parse_slot(s) {
                Ok(i) => i,
                Err(e) => return fail(e),
            };
            match decrement_tries(&root, id) {
                Ok(t) => {
                    println!("{}", t);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "decide" => match decide_next(&root) {
            Ok(Some(id)) => {
                println!("{id}");
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("-");
                ExitCode::from(1)
            }
            Err(e) => fail(e),
        },
        "booted" => match booted_slot(&root) {
            Ok(Some(id)) => {
                println!("{id}");
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("-");
                ExitCode::from(1)
            }
            Err(e) => fail(e),
        },
        _ => usage(),
    }
}
