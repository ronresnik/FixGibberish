//! GibberishFix — a tiny menu-bar / tray app that notices when you typed in the
//! wrong keyboard layout (Hebrew <-> English) and fixes it.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod cli;
mod command;
mod config;
mod fixer;
mod hotkeys;
mod icon;
mod platform;
mod shared;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        platform::attach_console();
    }
    match cli::parse(&args) {
        cli::Mode::App => {
            if !platform::claim_single_instance() {
                // Already running: treat a second launch as "fix".
                let _ = platform::send_to_running_app(command::Command::Fix);
                return;
            }
            app::run()
        }
        cli::Mode::Exit(code) => std::process::exit(code),
    }
}
