//! Undertone lowers your music while Claude or another app speaks, and while you
//! talk back.

#[cfg(not(target_os = "macos"))]
compile_error!("Undertone only runs on macOS.");

mod app;
mod apps;
mod audio;
mod bundle;
mod duck;
mod engine;
mod files;
mod icon;
mod menu;
mod player;
mod settings;
mod voice;
mod words;

use std::fs::File;
use std::path::PathBuf;
use std::process::ExitCode;

use audio::Target;

const HELP: &str = "\
Lowers your music while Claude or another app speaks, and while you talk back.

Usage:
  undertone install [--dir FOLDER]   Put Undertone.app in ~/Applications, or FOLDER
  undertone run                      Run in this terminal, without the app
  undertone --version
  undertone --help

Options for run, to ignore the apps chosen in the menu and listen to one thing:
  --bundle ID   The app with this bundle ID
  --pid PID     One process
";

#[derive(Debug, PartialEq)]
enum Cmd {
    Install(PathBuf),
    /// Listens to the apps chosen in the menu, unless given one target.
    Run(Option<Target>),
    Version,
    Help,
}

fn parse(args: &[String], bundled: bool) -> Result<Cmd, String> {
    let mut args = args.iter().map(String::as_str).peekable();
    let command = match args.peek() {
        // Opening the app passes no arguments, or only options.
        None if bundled => "run",
        None => return Ok(Cmd::Help),
        Some(a) if bundled && ["--bundle", "--pid"].contains(a) => "run",
        Some(_) => args.next().unwrap_or_default(),
    };
    let mut folder = files::home("Applications");
    let mut target = None;
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match (command, flag) {
            ("install", "--dir") => folder = value()?.into(),
            ("run", "--bundle") => target = Some(Target::App(value()?.into())),
            ("run", "--pid") => {
                let pid = value()?;
                let pid = pid.parse().map_err(|_| format!("{pid} isn't a process ID"))?;
                target = Some(Target::Pid(pid));
            }
            _ => return Err(format!("unexpected argument {flag}")),
        }
    }
    match command {
        "install" => Ok(Cmd::Install(folder)),
        "run" => Ok(Cmd::Run(target)),
        "--version" | "-V" => Ok(Cmd::Version),
        "--help" | "-h" | "help" => Ok(Cmd::Help),
        other => Err(format!("unknown command {other}")),
    }
}

fn install(folder: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let app = bundle::install(&folder)?;
    println!("Installed {0}\nOpen it with: open \"{0}\"", app.display());
    Ok(())
}

fn run(target: Option<Target>) -> Result<(), String> {
    files::prepare();
    // Two copies would fight over the volume. The lock ends with the process.
    let lock = File::create(files::lock_path()).map_err(|e| format!("can't make a lock: {e}"))?;
    if lock.try_lock().is_err() {
        return Err("already running, look for it in the menu bar".into());
    }
    app::run(target);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = parse(&args, bundle::is_bundled()).and_then(|cmd| match cmd {
        Cmd::Install(folder) => install(folder),
        Cmd::Run(target) => run(target),
        Cmd::Version => {
            println!("undertone {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Cmd::Help => {
            print!("{HELP}");
            Ok(())
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("undertone: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: &str, bundled: bool) -> Result<Cmd, String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>(), bundled)
    }

    #[test]
    fn reads_the_command_line() {
        assert_eq!(p("", true), Ok(Cmd::Run(None)), "opening the app runs it");
        assert_eq!(p("", false), Ok(Cmd::Help), "a bare binary explains itself");
        assert_eq!(p("run", false), Ok(Cmd::Run(None)));
        assert_eq!(p("--pid 42", true), Ok(Cmd::Run(Some(Target::Pid(42)))));
        assert_eq!(p("run --bundle com.x", false), Ok(Cmd::Run(Some(Target::App("com.x".into())))));
        assert_eq!(p("install --dir /tmp/a", false), Ok(Cmd::Install("/tmp/a".into())));
        assert_eq!(p("--version", false), Ok(Cmd::Version));
        assert_eq!(p("--version", true), Ok(Cmd::Version));
        for bad in ["run --pid", "run --pid x", "install --pid 4", "dance"] {
            assert!(p(bad, false).is_err(), "{bad}");
        }
    }
}
