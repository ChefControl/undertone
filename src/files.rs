//! Where Undertone keeps its files, and its log.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use objc2_foundation::{NSDate, NSDateFormatter, NSString};

const MAX_LOG: u64 = 1024 * 1024;

pub fn home(path: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(path)
}

fn support_dir() -> PathBuf {
    home("Library/Application Support/Undertone")
}

/// Holds the volumes to put back if the app dies while the music is lowered.
pub fn rescue_path() -> PathBuf {
    support_dir().join("restore.txt")
}

pub fn lock_path() -> PathBuf {
    support_dir().join("lock")
}

pub fn log_path() -> PathBuf {
    home("Library/Logs/Undertone/undertone.log")
}

/// Creates the folders, and starts the log over once it's large.
pub fn prepare() {
    let log = log_path();
    let _ = fs::create_dir_all(support_dir());
    let _ = fs::create_dir_all(log.parent().expect("the log is in a folder"));
    if fs::metadata(&log).is_ok_and(|m| m.len() > MAX_LOG) {
        let _ = fs::rename(&log, log.with_extension("old.log"));
    }
}

pub fn log(line: &str) {
    let format = NSDateFormatter::new();
    format.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd HH:mm:ss.SSS")));
    let line = format!("{} {line}", format.stringFromDate(&NSDate::now()));
    println!("{line}");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(f, "{line}");
    }
}
