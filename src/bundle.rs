//! Builds Undertone.app from this very binary, so that `cargo install`,
//! Homebrew and the release workflow all produce the same app.
//!
//! It has to be an app: macOS only lets an app with a usage description listen
//! to another app's audio.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const INFO: &str = include_str!("../assets/Info.plist");
const ICON: &[u8] = include_bytes!("../assets/Undertone.icns");
const ID: &str = "io.github.chefcontrol.undertone";

/// Whether this process was started from inside an app bundle.
pub fn is_bundled() -> bool {
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
}

/// Writes `Undertone.app` into `folder`, replacing an older copy.
pub fn install(folder: &Path) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("can't find this program: {e}"))?;
    let app = folder.join("Undertone.app");
    if exe.starts_with(&app) {
        return Err(format!("{} is the copy you're running", app.display()));
    }
    if app.exists() {
        let info = fs::read_to_string(app.join("Contents/Info.plist")).unwrap_or_default();
        if !info.contains(ID) {
            return Err(format!("{} is a different app, so it was left alone", app.display()));
        }
    }

    // Build next to the destination, so a failure leaves the old copy working.
    let building = folder.join(".Undertone.app.new");
    let _ = fs::remove_dir_all(&building);
    let result = build(&exe, &building).and_then(|()| {
        if app.exists() {
            fs::remove_dir_all(&app).map_err(|e| format!("can't replace the old copy: {e}"))?;
        }
        fs::rename(&building, &app).map_err(|e| format!("can't move the app into place: {e}"))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&building);
    }
    result.map(|()| app)
}

fn build(exe: &Path, app: &Path) -> Result<(), String> {
    let contents = app.join("Contents");
    let write = || {
        fs::create_dir_all(contents.join("MacOS"))?;
        fs::create_dir_all(contents.join("Resources"))?;
        fs::write(contents.join("Info.plist"), INFO.replace("VERSION", env!("CARGO_PKG_VERSION")))?;
        fs::write(contents.join("Resources/Undertone.icns"), ICON)?;
        fs::copy(exe, contents.join("MacOS/undertone"))
    };
    write().map_err(|e| format!("can't write {}: {e}", app.display()))?;
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-", "--identifier", ID])
        .arg(app)
        .output()
        .map_err(|e| format!("can't run codesign: {e}"))?;
    if signed.status.success() {
        Ok(())
    } else {
        Err(format!("signing failed: {}", String::from_utf8_lossy(&signed.stderr).trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("undertone-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn makes_a_signed_app_and_can_replace_it() {
        let dir = folder("install");
        for _ in 0..2 {
            let app = install(&dir).unwrap();
            let info = fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
            assert!(info.contains(&format!("<string>{}</string>", env!("CARGO_PKG_VERSION"))));
            assert!(info.contains(ID) && !info.contains("VERSION"));
            let check =
                Command::new("/usr/bin/codesign").args(["--verify", "--strict"]).arg(&app).status();
            assert!(check.unwrap().success());
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no leftovers");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn leaves_someone_elses_app_alone() {
        let dir = folder("foreign");
        let theirs = dir.join("Undertone.app/Contents");
        fs::create_dir_all(&theirs).unwrap();
        fs::write(theirs.join("Info.plist"), "com.example.undertone").unwrap();
        assert!(install(&dir).unwrap_err().contains("different app"));
        assert!(theirs.join("Info.plist").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
