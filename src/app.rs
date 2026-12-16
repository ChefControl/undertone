//! The menu bar icon and its menu.

use std::cell::{OnceCell, RefCell};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::apps::{self, VOICE_APPS};
use crate::audio::{self, MicPermission, Target};
use crate::bundle;
use crate::engine::{Engine, LOOK_AROUND};
use crate::files::{log, log_path};
use crate::player;
use crate::settings::{LEVELS, Settings};

const TICK: f64 = 0.03;

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: i32) {
    QUIT.store(true, Relaxed);
}

struct Ui {
    item: Retained<NSStatusItem>,
    status: Retained<NSMenuItem>,
    enabled: Retained<NSMenuItem>,
    while_i_talk: Retained<NSMenuItem>,
    levels: Vec<Retained<NSMenuItem>>,
    login: Retained<NSMenuItem>,
    /// What the menu shows now, so it's only redrawn when that changes.
    shown: RefCell<Option<(String, &'static str, Settings)>>,
}

struct Ivars {
    engine: RefCell<Engine>,
    ui: OnceCell<Ui>,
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
            self.ivars().engine.borrow_mut().shut_down();
        }
    }

    unsafe impl NSMenuDelegate for Controller {
        /// Lists the apps each time the list opens, since apps come and go.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.list_apps(menu);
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
        fn pick_level(&self, sender: &NSMenuItem) {
            self.change(|s| s.level = sender.tag());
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
            if let Some(app) = self.ask_for_app() {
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
            self.draw_login();
        }
        #[unsafe(method(tryIt:))]
        fn try_it(&self, _s: &NSMenuItem) {
            self.ivars().engine.borrow_mut().try_it();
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

fn check(item: &NSMenuItem, on: bool) {
    item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
}

impl Controller {
    fn new(mtm: MainThreadMarker, engine: Engine) -> Retained<Self> {
        let this =
            Self::alloc(mtm).set_ivars(Ivars { engine: RefCell::new(engine), ui: OnceCell::new() });
        unsafe { msg_send![super(this), init] }
    }

    fn change(&self, edit: impl FnOnce(&mut Settings)) {
        {
            let mut engine = self.ivars().engine.borrow_mut();
            edit(&mut engine.settings);
            engine.settings.save();
        }
        self.draw();
    }

    fn add(&self, menu: &NSMenu, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &NSString::from_str(title),
                action,
                &NSString::new(),
            )
        };
        if action.is_some() {
            unsafe { item.setTarget(Some(self)) };
        }
        menu.addItem(&item);
        item
    }

    fn build_menu(&self) {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));

        let status = self.add(&menu, "Starting", None);
        line();
        let enabled = self.add(&menu, "Lower music while apps speak", Some(sel!(toggle:)));
        let while_i_talk =
            self.add(&menu, "Lower music while I talk", Some(sel!(toggleWhileITalk:)));
        let can_change = self.ivars().engine.borrow().apps_can_change();
        let item = self.add(&menu, "Apps to listen to", None);
        let apps = NSMenu::new(mtm);
        // Without a submenu the item is greyed out.
        if can_change {
            apps.setDelegate(Some(ProtocolObject::from_ref(self)));
            self.list_apps(&apps);
            item.setSubmenu(Some(&apps));
        }
        self.add(&menu, "Lower music to:", None);
        let levels = LEVELS
            .iter()
            .map(|&level| {
                let title = if level == 0 { "Silent".into() } else { format!("{level}%") };
                let item = self.add(&menu, &title, Some(sel!(pickLevel:)));
                item.setTag(level);
                item.setIndentationLevel(1);
                item
            })
            .collect();
        line();
        // Only an app can be a login item, not a bare binary.
        let login = bundle::is_bundled().then_some(sel!(toggleLogin:));
        let login = self.add(&menu, "Open at login", login);
        self.add(&menu, "Try it for 3 seconds", Some(sel!(tryIt:)));
        self.add(&menu, "Open log", Some(sel!(openLog:)));
        line();
        let quit = self.add(&menu, "Quit Undertone", Some(sel!(terminate:)));
        quit.setKeyEquivalent(&NSString::from_str("q"));
        unsafe { quit.setTarget(Some(&NSApplication::sharedApplication(mtm))) };

        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setMenu(Some(&menu));
        let shown = RefCell::default();
        let ui = Ui { item, status, enabled, while_i_talk, levels, login, shown };
        let _ = self.ivars().ui.set(ui);
        self.draw();
        self.draw_login();
    }

    fn list_apps(&self, menu: &NSMenu) {
        let Ok(engine) = self.ivars().engine.try_borrow() else { return };
        let chosen = engine.settings.apps.clone();
        let offered = VOICE_APPS.into_iter().filter(|app| apps::is_installed(app));
        let others = chosen.iter().map(String::as_str).filter(|app| !VOICE_APPS.contains(app));
        // Keep a chosen app in the list after it's deleted, so it can be turned off.
        let deleted = VOICE_APPS
            .into_iter()
            .filter(|app| !apps::is_installed(app) && chosen.iter().any(|c| c == app));

        menu.removeAllItems();
        for app in offered.chain(others).chain(deleted) {
            let item = self.add(menu, &apps::name(app), Some(sel!(toggleApp:)));
            unsafe { item.setRepresentedObject(Some(&NSString::from_str(app))) };
            check(&item, chosen.iter().any(|c| c == app));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        self.add(menu, "Other app…", Some(sel!(addApp:)));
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

    fn draw_login(&self) {
        if let Some(ui) = self.ivars().ui.get() {
            check(&ui.login, opens_at_login());
        }
    }

    fn draw(&self) {
        let Some(ui) = self.ivars().ui.get() else { return };
        let Ok(engine) = self.ivars().engine.try_borrow() else { return };
        let settings = &engine.settings;
        let text = engine.describe();
        let symbol = if !settings.enabled {
            "speaker.slash"
        } else if engine.is_lowered() {
            "speaker.wave.1.fill"
        } else {
            "music.note"
        };
        let wanted = Some((text.clone(), symbol, settings.clone()));
        if *ui.shown.borrow() == wanted {
            return;
        }
        ui.status.setTitle(&NSString::from_str(&text));
        check(&ui.enabled, settings.enabled);
        check(&ui.while_i_talk, settings.while_i_talk);
        for item in &ui.levels {
            check(item, item.tag() == settings.level);
        }
        if let Some(button) = ui.item.button(self.mtm()) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&NSString::from_str(&format!("Undertone: {text}"))),
            );
            button.setImage(image.as_deref());
        }
        *ui.shown.borrow_mut() = wanted;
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

/// Runs the app until it's quit.
pub fn run(target: Option<Target>) {
    let mtm = MainThreadMarker::new().expect("starts on the main thread");
    log(&format!("started, version {}", env!("CARGO_PKG_VERSION")));
    let handler = on_signal as extern "C" fn(i32) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    if audio::mic_permission() == MicPermission::NotAsked {
        audio::ask_for_mic();
    }
    let controller = Controller::new(mtm, Engine::new(target, Settings::load()));
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.build_menu();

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
