//! The menu bar icon and its menu.

use std::cell::{OnceCell, RefCell};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::apps::{self, SPEAK_SELECTION, VOICE_APPS};
use crate::audio::{self, MicPermission, Target};
use crate::bundle;
use crate::engine::{Engine, LOOK_AROUND};
use crate::files::{log, log_path};
use crate::icon::Icon;
use crate::menu::{self, Header, Level, Mark, Row};
use crate::player;
use crate::settings::{LEVELS, Settings};

const TICK: f64 = 0.03;

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: i32) {
    QUIT.store(true, Relaxed);
}

/// The menu's rows, made anew each time it opens.
struct Rows {
    header: Header,
    level: Level,
    try_it: Row,
    while_i_talk: Row,
    apps: Vec<(String, Row)>,
    login: Row,
}

/// What the menu and its icon show.
#[derive(PartialEq)]
struct Shown {
    status: String,
    voice: bool,
    trying: bool,
    icon: Icon,
    settings: Settings,
}

struct Ivars {
    engine: RefCell<Engine>,
    item: OnceCell<Retained<NSStatusItem>>,
    rows: RefCell<Option<Rows>>,
    /// So they're only redrawn when something changed.
    shown: RefCell<Option<Shown>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _n: &NSNotification) {
            // If it's busy, the next start puts the volume back.
            if let Ok(mut engine) = self.ivars().engine.try_borrow_mut() {
                engine.shut_down();
            }
        }
    }

    unsafe impl NSMenuDelegate for Controller {
        /// Runs each time the menu opens. Apps may have come or gone by then.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }

        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            menu::set_open(Some(menu));
        }

        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            menu::set_open(None);
        }
    }

    impl Controller {
        #[unsafe(method(toggle:))]
        fn toggle(&self, _s: &NSMenuItem) {
            self.change(|s| s.enabled = !s.enabled);
        }
        #[unsafe(method(toggleWhileITalk:))]
        fn toggle_while_i_talk(&self, _s: &NSMenuItem) {
            self.change(|s| s.while_i_talk = !s.while_i_talk);
        }
        #[unsafe(method(pickLevel:))]
        fn pick_level(&self, sender: &NSSlider) {
            self.change(|s| s.level = sender.integerValue());
        }
        #[unsafe(method(toggleApp:))]
        fn toggle_app(&self, sender: &NSMenuItem) {
            let app = sender.representedObject().and_then(|o| o.downcast::<NSString>().ok());
            if let Some(app) = app {
                let app = app.to_string();
                self.change(|s| match s.apps.iter().position(|a| *a == app) {
                    Some(i) => _ = s.apps.remove(i),
                    None => s.apps.push(app),
                });
            }
        }
        #[unsafe(method(addApp:))]
        fn add_app(&self, _s: &NSMenuItem) {
            let app = self.ask_for_app();
            // Give the focus back, or the menu shuts itself the next time it opens.
            NSApplication::sharedApplication(self.mtm()).hide(None);
            if let Some(app) = app {
                self.change(|s| {
                    if !s.apps.contains(&app) {
                        s.apps.push(app);
                    }
                });
            }
        }
        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _s: &NSMenuItem) {
            toggle_login_item();
            if let Some(rows) = &*self.ivars().rows.borrow() {
                rows.login.set_on(opens_at_login());
            }
        }
        #[unsafe(method(tryIt:))]
        fn try_it(&self, _s: &NSMenuItem) {
            self.with_engine(Engine::try_it);
        }
        #[unsafe(method(openLog:))]
        fn open_log(&self, _s: &NSMenuItem) {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&log_path().to_string_lossy()));
            NSWorkspace::sharedWorkspace().openURL(&url);
        }
    }
);

fn opens_at_login() -> bool {
    bundle::is_bundled()
        && unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled
}

fn toggle_login_item() {
    let service = unsafe { SMAppService::mainAppService() };
    let result = unsafe {
        if opens_at_login() {
            service.unregisterAndReturnError()
        } else {
            service.registerAndReturnError()
        }
    };
    if let Err(e) = result {
        log(&format!("open at login: {}", e.localizedDescription()));
    }
    // macOS can hold a login item back until the user allows it.
    if unsafe { service.status() } == SMAppServiceStatus::RequiresApproval {
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}

impl Controller {
    fn new(mtm: MainThreadMarker, engine: Engine) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            engine: RefCell::new(engine),
            item: OnceCell::new(),
            rows: RefCell::default(),
            shown: RefCell::default(),
        });
        unsafe { msg_send![super(this), init] }
    }

    /// Runs `act` on the engine, then redraws. A permission dialog keeps the
    /// engine busy but lets clicks through, and those are ignored.
    fn with_engine(&self, act: impl FnOnce(&mut Engine)) {
        if let Ok(mut engine) = self.ivars().engine.try_borrow_mut() {
            act(&mut engine);
        } else {
            // The slider has moved by itself, so it has to be put back.
            *self.ivars().shown.borrow_mut() = None;
        }
        self.draw();
    }

    fn change(&self, edit: impl FnOnce(&mut Settings)) {
        self.with_engine(|engine| {
            edit(&mut engine.settings);
            engine.settings.save();
        });
    }

    fn add_to_menu_bar(&self) {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        self.fill(&menu);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        item.setMenu(Some(&menu));
        let _ = self.ivars().item.set(item);
        self.draw();
    }

    fn fill(&self, menu: &NSMenu) {
        let Ok(engine) = self.ivars().engine.try_borrow() else { return };
        let apps = engine.apps_can_change().then(|| apps_to_list(&engine.settings.apps));
        drop(engine);
        let mtm = self.mtm();
        let add = |row: Row| {
            menu.addItem(&row.item);
            row
        };
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.removeAllItems();

        let header = Header::new(mtm, self, sel!(toggle:));
        menu.addItem(&header.row.item);
        line();
        let level = Level::new(mtm, &LEVELS, self, sel!(pickLevel:));
        menu.addItem(&level.item);
        let play = menu::row_symbol("play.circle.fill");
        let try_it = Row::new(mtm, 26.0, "Try for 3 seconds", play, Mark::None);
        let try_it = add(try_it.does(self, sel!(tryIt:)));
        let while_i_talk = Row::new(mtm, 32.0, "Lower music while I talk", None, Mark::Switch);
        let while_i_talk = add(while_i_talk.does(self, sel!(toggleWhileITalk:)));
        line();

        let mut app_rows = Vec::new();
        if let Some(apps) = apps {
            menu.addItem(&menu::caption(mtm, "Apps to listen to"));
            for app in apps {
                let icon = if app == SPEAK_SELECTION {
                    menu::row_symbol("text.bubble")
                } else {
                    Some(apps::icon(&app))
                };
                let row = Row::new(mtm, 30.0, &apps::title(&app), icon, Mark::Tick);
                let row = add(row.does(self, sel!(toggleApp:)));
                unsafe { row.item.setRepresentedObject(Some(&NSString::from_str(&app))) };
                app_rows.push((app, row));
            }
            let other = Row::new(mtm, 30.0, "Other app…", menu::row_symbol("plus"), Mark::None);
            add(other.closes_and_does(self, sel!(addApp:)));
            line();
        }

        let login =
            add(Row::new(mtm, 32.0, "Open at login", None, Mark::Switch)
                .does(self, sel!(toggleLogin:)));
        login.set_on(opens_at_login());
        // Only an app can be a login item, not a bare binary.
        login.set_enabled(bundle::is_bundled());
        let log = Row::new(mtm, 26.0, "Open log", None, Mark::None);
        add(log.closes_and_does(self, sel!(openLog:)));
        line();
        let app = NSApplication::sharedApplication(mtm);
        let quit = Row::new(mtm, 26.0, "Quit Undertone", None, Mark::Text("⌘Q"));
        let quit = add(quit.closes_and_does(&app, sel!(terminate:)));
        quit.item.setKeyEquivalent(&NSString::from_str("q"));

        let rows = Rows { header, level, try_it, while_i_talk, apps: app_rows, login };
        *self.ivars().rows.borrow_mut() = Some(rows);
        *self.ivars().shown.borrow_mut() = None;
        self.draw();
    }

    /// Lets the user pick any app, and returns its bundle ID.
    fn ask_for_app(&self) -> Option<String> {
        let mtm = self.mtm();
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setMessage(Some(&NSString::from_str("Choose an app that talks to you.")));
        panel.setPrompt(Some(&NSString::from_str("Listen")));
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str("/Applications"))));
        // The replacements need another framework, or can leave the window behind.
        #[allow(deprecated)]
        {
            panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
                "app",
            )])));
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        }
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        let path = panel.URL()?.path()?.to_string();
        let problem = match apps::bundle_id(&path) {
            Some(app) if player::is_player(&app) => {
                "That's the music Undertone lowers, so a song would lower itself."
            }
            Some(app) => return Some(app),
            None => "It has no bundle ID, so Undertone can't recognize its sound.",
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Undertone can't listen to this app"));
        alert.setInformativeText(&NSString::from_str(problem));
        alert.runModal();
        None
    }

    fn draw(&self) {
        let Ok(engine) = self.ivars().engine.try_borrow() else { return };
        let icon = if !engine.settings.enabled {
            Icon::Off
        } else if engine.is_lowered() {
            Icon::Lowered
        } else {
            Icon::Listening
        };
        let new = Shown {
            status: engine.describe(),
            voice: engine.hears_a_voice(),
            trying: engine.is_trying(),
            icon,
            settings: engine.settings.clone(),
        };
        drop(engine);
        let mut shown = self.ivars().shown.borrow_mut();
        if shown.as_ref() == Some(&new) {
            return;
        }
        if let Some(rows) = &*self.ivars().rows.borrow() {
            let settings = &new.settings;
            rows.header.set_status(&new.status, new.voice);
            rows.header.row.set_on(settings.enabled);
            rows.level.set(settings.level);
            rows.try_it.set_enabled(settings.enabled && !new.trying);
            rows.while_i_talk.set_on(settings.while_i_talk);
            for (app, row) in &rows.apps {
                row.set_on(settings.apps.contains(app));
            }
        }
        let button = self.ivars().item.get().and_then(|item| item.button(self.mtm()));
        if let Some(button) = button {
            if let Some(image) = icon.image() {
                button.setImage(Some(&image));
            }
            let label = format!("Undertone: {}", new.status);
            button.setAccessibilityLabel(Some(&NSString::from_str(&label)));
        }
        *shown = Some(new);
    }

    fn on_timer(&self, timer: &NSTimer) {
        if QUIT.load(Relaxed) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
            return;
        }
        // A permission dialog can run the timer again while a tick is waiting.
        if let Ok(mut engine) = self.ivars().engine.try_borrow_mut() {
            engine.tick();
            if engine.is_idle() {
                timer.setFireDate(&NSDate::dateWithTimeIntervalSinceNow(LOOK_AROUND));
            }
        }
        self.draw();
    }
}

/// Voice apps that are installed, then any others chosen. A chosen app stays in
/// the list after it's deleted, so it can still be turned off.
fn apps_to_list(chosen: &[String]) -> Vec<String> {
    let offered = VOICE_APPS.into_iter().filter(|app| apps::is_installed(app));
    let mut list: Vec<String> = offered.map(String::from).collect();
    for app in chosen {
        if !list.contains(app) {
            list.push(app.clone());
        }
    }
    list
}

/// Runs the app until it's quit.
pub fn run(target: Option<Target>) {
    let mtm = MainThreadMarker::new().expect("starts on the main thread");
    log(&format!("started, version {}", env!("CARGO_PKG_VERSION")));
    let handler = on_signal as extern "C" fn(i32) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }

    let app = menu::App::shared(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    if audio::mic_permission() == MicPermission::NotAsked {
        audio::ask_for_mic();
    }
    let controller = Controller::new(mtm, Engine::new(target, Settings::load()));
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.add_to_menu_bar();

    // Without this, macOS slows the timers of apps with no window.
    let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Reacting to speech"),
    );
    let ticker = controller.retain();
    let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
        ticker.on_timer(unsafe { timer.as_ref() });
    });
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(TICK, true, &block);
        // Common modes keep it running while the menu is open.
        NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_chosen_app_once_even_if_deleted() {
        let chosen = ["com.example.deleted", apps::CLAUDE, "com.apple.finder"].map(String::from);
        let list = apps_to_list(&chosen);
        for app in &chosen {
            assert_eq!(list.iter().filter(|a| *a == app).count(), 1, "{app} in {list:?}");
        }
        assert!(!apps_to_list(&[]).contains(&chosen[0]));
    }
}
