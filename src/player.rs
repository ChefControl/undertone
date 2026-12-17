//! Spotify and Apple Music, controlled with AppleScript inside this process.

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSAppleScript, NSString};

use crate::duck::{Player, PlayerStatus};
use crate::files::log;

pub struct App {
    pub name: &'static str,
    bundle_id: &'static str,
    status_script: Option<Retained<NSAppleScript>>,
    last_error: Option<String>,
}

pub const PLAYERS: [(&str, &str); 2] =
    [("Spotify", "com.spotify.client"), ("Apple Music", "com.apple.Music")];

/// Listening to a player would let a song lower itself.
pub fn is_player(app: &str) -> bool {
    PLAYERS.iter().any(|&(_, id)| id == app)
}

impl App {
    pub fn new(name: &'static str, bundle_id: &'static str) -> Self {
        App { name, bundle_id, status_script: None, last_error: None }
    }

    /// Talking to a closed app through AppleScript would open it, so check first.
    pub fn is_running(&self) -> bool {
        let id = NSString::from_str(self.bundle_id);
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).is_empty()
    }

    fn compile(&self, body: &str) -> Option<Retained<NSAppleScript>> {
        let source = format!("tell application id \"{}\"\n{body}\nend tell", self.bundle_id);
        NSAppleScript::initWithSource(NSAppleScript::alloc(), &NSString::from_str(&source))
    }

    fn run(&mut self, script: &NSAppleScript) -> Option<i32> {
        let mut error = None;
        let result = unsafe { script.executeAndReturnError(Some(&mut error)) };
        let Some(error) = error else {
            self.last_error = None;
            return Some(result.int32Value());
        };
        let text = error
            .objectForKey(&NSString::from_str("NSAppleScriptErrorNumber"))
            .map_or("unknown error".into(), |n| format!("error {n:?}"));
        if self.last_error.as_ref() != Some(&text) {
            log(&format!("{}: can't control it, {text}", self.name));
            self.last_error = Some(text);
        }
        None
    }
}

impl Player for App {
    fn status(&mut self) -> Option<PlayerStatus> {
        if !self.is_running() {
            return None;
        }
        if self.status_script.is_none() {
            // One number carries both answers: volume, plus 1000 while playing.
            self.status_script = self.compile(
                "if player state is playing then return 1000 + sound volume\nreturn sound volume",
            );
        }
        let script = self.status_script.clone()?;
        let n = self.run(&script)?;
        Some(PlayerStatus { playing: n >= 1000, volume: n % 1000 })
    }

    fn set_volume(&mut self, volume: i32) {
        if self.is_running()
            && let Some(script) = self.compile(&format!("set sound volume to {volume}\nreturn 0"))
        {
            self.run(&script);
        }
    }
}
