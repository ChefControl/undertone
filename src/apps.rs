//! The apps Undertone can listen to, and which app a process belongs to.

use std::ffi::CStr;

use objc2::rc::Retained;
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::{
    NSBundle, NSFileManager, NSOperatingSystemVersion, NSProcessInfo, NSSize, NSString,
};

pub const CLAUDE: &str = "com.anthropic.claudefordesktop";

/// The part of macOS that reads selected text aloud, with Option-Esc. Older
/// versions may use another, so it's only offered from macOS 27, where this was
/// seen to work.
pub const SPEAK_SELECTION: &str = "com.apple.accessibility.AXVisualSupportAgent";

/// Apps with a voice that the menu offers when they're installed.
pub const VOICE_APPS: [&str; 5] = [
    CLAUDE,
    "com.openai.codex", // ChatGPT
    "com.openai.chat",  // ChatGPT Classic
    "com.github.githubapp",
    SPEAK_SELECTION,
];

/// Whether a bundle ID is this app's own or one of its helpers'.
pub fn covers(app: &str, id: &str) -> bool {
    id.strip_prefix(app).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn path_of(app: &str) -> Option<String> {
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(app))?;
    Some(url.path()?.to_string())
}

pub fn is_installed(app: &str) -> bool {
    let macos_27 = NSOperatingSystemVersion { majorVersion: 27, minorVersion: 0, patchVersion: 0 };
    let recent = || NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(macos_27);
    path_of(app).is_some() && (app != SPEAK_SELECTION || recent())
}

/// The name people know the app by, or its bundle ID if it isn't installed.
pub fn name(app: &str) -> String {
    if app == SPEAK_SELECTION {
        return "macOS".into();
    }
    let Some(path) = path_of(app) else { return app.into() };
    let name =
        NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(&path)).to_string();
    name.strip_suffix(".app").map_or(name.clone(), String::from)
}

/// The app's icon, or a blank app's if it isn't installed.
pub fn icon(app: &str) -> Retained<NSImage> {
    let path = path_of(app).unwrap_or_default();
    let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&path));
    icon.setSize(NSSize::new(20.0, 20.0));
    icon
}

/// What the menu calls the app.
pub fn title(app: &str) -> String {
    if app == SPEAK_SELECTION { "macOS Speak selection".into() } else { name(app) }
}

pub fn bundle_id(path: &str) -> Option<String> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(path))?;
    Some(bundle.bundleIdentifier()?.to_string())
}

/// The process macOS holds responsible for this one. A web view's sound comes
/// from a system process and a command's from its own, and this leads from both
/// to the app behind them. It isn't a documented call, so do without if it goes.
fn responsible_pid(pid: i32) -> Option<i32> {
    const NAME: &CStr = c"responsibility_get_pid_responsible_for_pid";
    let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, NAME.as_ptr()) };
    if found.is_null() {
        return None;
    }
    let ask: extern "C" fn(i32) -> i32 = unsafe { std::mem::transmute(found) };
    Some(ask(pid)).filter(|&owner| owner > 0)
}

/// The bundle ID of the app a process works for.
pub fn owner(pid: i32) -> Option<String> {
    let owner = responsible_pid(pid)?;
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(owner, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok()?);
    bundle_id(outer_app(std::str::from_utf8(&path).ok()?)?)
}

/// The outermost app in a path, since helpers are apps inside the main one.
fn outer_app(path: &str) -> Option<&str> {
    path.find(".app/").map(|end| &path[..end + 4])
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_app_kit::NSRunningApplication;

    #[test]
    fn an_app_covers_its_helpers_but_not_its_namesakes() {
        assert!(covers(CLAUDE, CLAUDE));
        assert!(covers(CLAUDE, "com.anthropic.claudefordesktop.helper"));
        assert!(!covers("com.openai.chat", "com.openai.chatter"));
        assert!(!covers("com.openai.chat", "com.openai.codex"));
        assert!(!covers(CLAUDE, ""));
    }

    #[test]
    fn finds_the_main_app_around_a_helper() {
        let helper = "/Applications/A.app/Contents/Frameworks/A Helper.app/Contents/MacOS/A Helper";
        assert_eq!(outer_app(helper), Some("/Applications/A.app"));
        assert_eq!(outer_app("/usr/bin/say"), None);
    }

    /// Fails if macOS ever drops or changes the undocumented call in `owner`.
    #[test]
    fn finds_the_app_behind_a_process() {
        let finder = NSString::from_str("com.apple.finder");
        let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&finder);
        let pid = running.firstObject().expect("Finder is running").processIdentifier();
        assert_eq!(owner(pid).as_deref(), Some("com.apple.finder"));
        assert_eq!(owner(-1), None);
    }

    #[test]
    fn names_installed_apps() {
        assert_eq!(name("com.apple.finder"), "Finder");
        assert_eq!(title("com.apple.finder"), "Finder");
        assert!(!is_installed("com.example.nothing"));
        assert_eq!(name("com.example.nothing"), "com.example.nothing");
        assert_eq!(bundle_id("/System/Applications/Music.app").as_deref(), Some("com.apple.Music"));
    }
}
