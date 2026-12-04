//! Command-line interface. Everything except starting the app runs without
//! any GUI or permissions, so it is safe to call from scripts.

use std::io::{self, Read, Write};

use fixgibberish_core::{convert, dominant_layout, Detector, Layout};

use crate::command::Command;

pub enum Mode {
    /// Start the menu-bar app.
    App,
    /// A CLI action ran; exit with this code.
    Exit(i32),
}

const USAGE: &str = "\
FixGibberish — fix text typed in the wrong keyboard layout (Hebrew, English, Russian)

USAGE:
    fixgibberish                         Start the menu-bar app
    fixgibberish convert [--to he|en|ru] [--] [TEXT...]
                                      Convert TEXT (or stdin) and print it
    fixgibberish send <COMMAND>          Send a command to the running app
    fixgibberish --help | --version

COMMANDS (also available as fixgibberish://<COMMAND> URLs):
    fix                 Fix the last typed text, or the selected text
    fix-selection       Fix the selected text
    convert-clipboard   Convert the clipboard text in place
    auto-detect/on | auto-detect/off | auto-detect/toggle
";

/// Max bytes accepted on stdin for `convert`.
const MAX_INPUT: u64 = 1 << 20;

pub fn parse(args: &[String]) -> Mode {
    // Finder may pass `-psn_…` on old macOS; never treat it as a command.
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("-psn_")).collect();
    match args.first().copied() {
        None => Mode::App,
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            Mode::Exit(0)
        }
        Some("-V" | "--version") => {
            println!("fixgibberish {}", env!("CARGO_PKG_VERSION"));
            Mode::Exit(0)
        }
        Some("convert") => Mode::Exit(cmd_convert(&args[1..])),
        Some("send") => Mode::Exit(cmd_send(&args[1..])),
        // Windows launches the registered protocol handler as
        // `fixgibberish.exe fixgibberish://fix`.
        Some(url) if url.starts_with("fixgibberish:") => match Command::from_url(url) {
            Some(cmd) => Mode::Exit(send(cmd)),
            None => {
                eprintln!("fixgibberish: unknown URL {url:?}");
                Mode::Exit(2)
            }
        },
        Some(other) => {
            eprintln!("fixgibberish: unknown argument {other:?}\n\n{USAGE}");
            Mode::Exit(2)
        }
    }
}

fn cmd_convert(args: &[&str]) -> i32 {
    let mut to: Option<Layout> = None;
    let mut words = Vec::new();
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        match a {
            "--" => {
                words.extend(it.by_ref());
                break;
            }
            "--to" => match it.next().and_then(|v| Layout::from_code(v)) {
                Some(l) => to = Some(l),
                None => {
                    eprintln!("fixgibberish: --to expects 'he', 'en' or 'ru'");
                    return 2;
                }
            },
            _ => words.push(a),
        }
    }
    let input = if words.is_empty() {
        let mut s = String::new();
        if let Err(e) = io::stdin().take(MAX_INPUT).read_to_string(&mut s) {
            eprintln!("fixgibberish: cannot read stdin: {e}");
            return 1;
        }
        s
    } else {
        words.join(" ")
    };
    let output = match (to, dominant_layout(&input)) {
        (Some(to), Some(from)) => convert(&input, from, to),
        (Some(_), None) => input,
        (None, _) => {
            let profiles = crate::config::Config::load().profiles();
            Detector::new().convert_auto(&input, profiles).map(|(_, _, s)| s).unwrap_or(input)
        }
    };
    let mut out = io::stdout().lock();
    let _ = out.write_all(output.as_bytes());
    if words.is_empty() {
        let _ = out.flush();
    } else {
        let _ = writeln!(out);
    }
    0
}

fn cmd_send(args: &[&str]) -> i32 {
    let Some(cmd) = args.first().and_then(|n| Command::from_name(n)) else {
        eprintln!("fixgibberish: send expects a command\n\n{USAGE}");
        return 2;
    };
    send(cmd)
}

fn send(cmd: Command) -> i32 {
    match crate::platform::send_to_running_app(cmd) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("fixgibberish: {e}");
            1
        }
    }
}
